//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"bytes"
	"encoding/binary"
	"errors"
	"net/netip"
	"strings"
	"testing"
	"time"
)

func testFullConeChecksum(chunks ...[]byte) uint16 {
	var sum uint32
	for _, b := range chunks {
		for len(b) >= 2 {
			sum += uint32(binary.BigEndian.Uint16(b))
			b = b[2:]
		}
		if len(b) != 0 {
			sum += uint32(b[0]) << 8
		}
	}
	for sum>>16 != 0 {
		sum = (sum & 0xffff) + (sum >> 16)
	}
	return ^uint16(sum)
}

func testFullConeUDPPseudoHeader(b []byte, ihl int) []byte {
	p := make([]byte, 12)
	copy(p, b[12:20])
	p[9] = 17
	copy(p[10:], b[ihl+4:ihl+6])
	return p
}

func TestFullConeIPTablesRewriteChecksumsAndPayload(t *testing.T) {
	const ihl = 60
	for _, tc := range []struct {
		name     string
		out      bool
		checksum string
	}{
		{"outbound", true, "valid"},
		{"inbound", false, "valid"},
		{"udp zero remains zero", true, "zero"},
		{"invalid checksum remains invalid", false, "bad"},
	} {
		t.Run(tc.name, func(t *testing.T) {
			b := fcqTestUDP(ihl, ihl+8+137)
			for i := 20; i < ihl; i++ {
				b[i] = byte(i)
			}
			for i := ihl + 8; i < len(b); i++ {
				b[i] = byte(i)
			}
			binary.BigEndian.PutUint16(b[10:12], testFullConeChecksum(b[:ihl]))
			if tc.checksum != "zero" {
				udp := testFullConeChecksum(testFullConeUDPPseudoHeader(b, ihl), b[ihl:])
				if tc.checksum == "bad" {
					udp ^= 1
				}
				binary.BigEndian.PutUint16(b[ihl+6:], udp)
			}
			original := bytes.Clone(b)
			d, ok := fullConeDatagram(fcqQueuedPacket{payload: b, size: uint32(len(b))})
			if !ok {
				t.Fatal("valid complete IPv4 UDP datagram refused")
			}
			want := netip.MustParseAddrPort("192.0.2.15:32769")
			d.rewrite(tc.out, want)
			got, ok := fullConeDatagram(fcqQueuedPacket{payload: b, size: uint32(len(b))})
			if !ok || (tc.out && (got.src != want || got.dst != d.dst)) || (!tc.out && (got.dst != want || got.src != d.src)) {
				t.Fatalf("rewrite changed the wrong endpoint: %+v", got)
			}
			if testFullConeChecksum(b[:ihl]) != 0 || !bytes.Equal(b[20:ihl], original[20:ihl]) || !bytes.Equal(b[ihl+8:], original[ihl+8:]) {
				t.Fatal("IP checksum, options or UDP payload changed incorrectly")
			}
			udp := testFullConeChecksum(testFullConeUDPPseudoHeader(b, ihl), b[ihl:])
			if (tc.checksum == "valid" && udp != 0) || (tc.checksum == "bad" && udp == 0) || (tc.checksum == "zero" && binary.BigEndian.Uint16(b[ihl+6:]) != 0) {
				t.Fatalf("wrong UDP checksum semantics: got verification %04x", udp)
			}
		})
	}
}

func TestFullConeIPTablesRejectsTruncatedPayload(t *testing.T) {
	b := fcqTestUDP(20, 137)
	for _, p := range []fcqQueuedPacket{
		{size: 137, payload: b[:68]},
		{size: 68, payload: b[:68]},
		{size: 136, payload: b},
		{size: 138, payload: append(bytes.Clone(b), 0)},
	} {
		if _, ok := fullConeDatagram(p); ok {
			t.Fatal("cannot reinject a truncated or length-mismatched datagram")
		}
	}
}

func TestFullConeIPTablesReadbackFailureOnlyUnwindsOwnedRules(t *testing.T) {
	const tableID = "wbd_fc_test"
	var calls []string
	f := &ownedIPTablesFullCone{id: tableID,
		inside: netip.MustParsePrefix("10.66.0.0/24"), outside: netip.MustParseAddr("192.0.2.2"),
		out: &fullConeQueue{number: 35778}}
	f.cmd.run = func(args ...string) error {
		call := strings.Join(args, " ")
		calls = append(calls, call)
		if strings.HasPrefix(call, "-t security -C FORWARD ") {
			return errors.New("injected readback failure")
		}
		return nil
	}
	if err := f.installRules("tun0", "wan0"); err == nil {
		t.Fatal("install ignored a failed kernel readback")
	}
	if err := f.removeRules(); err != nil {
		t.Fatal(err)
	}
	want := []string{
		"-t security -D FORWARD -i tun0 -o wan0 -s 10.66.0.0/24 -p udp -j " + tableID,
		"-t raw -D PREROUTING -i wan0 -d 192.0.2.2 -p udp -j " + tableID,
		"-t security -D " + tableID + " -j NFQUEUE --queue-num 35778",
		"-t security -X " + tableID,
		"-t raw -X " + tableID,
	}
	if !strings.HasSuffix(strings.Join(calls, "\n"), strings.Join(want, "\n")) {
		t.Fatalf("incorrect scoped rollback:\n%s", strings.Join(calls, "\n"))
	}
}

func TestFullConeIPTablesOnlyActiveMappingsReceive(t *testing.T) {
	var (
		outside = netip.MustParseAddr("192.0.2.2")
		inside  = netip.MustParsePrefix("10.66.0.0/24")
		s       = netip.MustParseAddrPort("10.66.0.2:5511")
	)
	f := &ownedIPTablesFullCone{inside: inside, outside: outside, byPort: make(map[uint16]*fcqIPTablesMapping)}
	check := func(name string, hook byte, source netip.Addr, last time.Time, want uint32) {
		t.Helper()
		b := fcqTestUDP(20, 29)
		copy(b[16:20], source.AsSlice())
		const port = 44991
		binary.BigEndian.PutUint16(b[22:24], port)
		delete(f.byPort, port)
		if !last.IsZero() {
			f.byPort[port] = &fcqIPTablesMapping{source: s, last: last}
		}
		action, payload := f.packet(fcqQueuedPacket{hook: hook, size: uint32(len(b)), payload: b}, false)
		if action != want || (want == fcqDrop && payload != nil) {
			t.Fatalf("%s: wrong verdict %d (%x)", name, action, payload)
		}
		if action == fcqRepeat {
			rewritten, ok := fullConeDatagram(fcqQueuedPacket{size: uint32(len(b)), payload: payload})
			if !ok || rewritten.dst != s {
				t.Fatalf("%s: wrong destination: %+v", name, rewritten)
			}
		}
	}
	now := time.Now()
	check("unmapped", fcqIPv4PreRouting, outside, time.Time{}, fcqDrop)
	check("expired", fcqIPv4PreRouting, outside, now.Add(-fullConeIdle), fcqDrop)
	check("incorrect hook", fcqIPv4Forward, outside, now, fcqDrop)
	check("incorrect destination", fcqIPv4PreRouting, netip.MustParseAddr("192.0.2.3"), now, fcqDrop)
	check("active unfamiliar peer", fcqIPv4PreRouting, outside, now, fcqRepeat)
}
