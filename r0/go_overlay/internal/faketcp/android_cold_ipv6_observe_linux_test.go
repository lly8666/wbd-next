//go:build linux

package faketcp

import (
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"net"
	"net/netip"
	"os"
	"os/exec"
	"strings"
	"syscall"
	"testing"
	"time"
)

func TestAndroidColdIPv6ObserveOwnedTCP(t *testing.T) {
	if os.Getenv("WBD_OWNED_NETNS_IPV6_COLD") != "1" {
		t.Skip("requires CI-owned empty network namespace")
	}
	if b, e := exec.Command("ip", "link", "set", "lo", "up").CombinedOutput(); e != nil {
		t.Fatalf("isolated loopback: %v %s", e, b)
	}
	ip := net.IPv6loopback
	iface, e := net.InterfaceByName("lo")
	if e != nil {
		t.Fatal(e)
	}
	listener := func() *net.TCPListener {
		l, e := net.ListenTCP("tcp6", &net.TCPAddr{IP: ip})
		if e != nil {
			t.Fatal(e)
		}
		return l
	}
	for _, mode := range []string{"open", "refused"} {
		t.Run(mode, func(t *testing.T) {
			server := listener()
			defer server.Close()
			dst := server.Addr().(*net.TCPAddr)
			srcLease := listener()
			src := srcLease.Addr().(*net.TCPAddr)
			_ = srcLease.Close()
			if mode == "refused" {
				_ = server.Close()
			}
			flow := ClientFlow{LocalPort: uint16(src.Port), PeerPort: uint16(dst.Port)}
			copy(flow.LocalIP6[:], ip)
			copy(flow.PeerIP6[:], ip)
			obs := StartIPv6ColdObservation(uint32(iface.Index), flow)
			defer obs.Close()
			if obs.tap != "ready" {
				t.Fatal(obs.tap)
			}
			// A real unrelated connection may not increment the observed tuple.
			other := listener()
			noise, e := net.DialTimeout("tcp6", other.Addr().String(), time.Second)
			if e != nil {
				t.Fatal(e)
			}
			_ = noise.Close()
			_ = other.Close()
			d := net.Dialer{Timeout: time.Second, LocalAddr: src}
			conn, e := d.Dial("tcp6", dst.String())
			if mode == "open" {
				if e != nil {
					t.Fatal(e)
				}
				defer conn.Close()
			} else if !errors.Is(e, syscall.ECONNREFUSED) {
				t.Fatal(e)
			}
			c := obs.collect()
			if c.tx != 1 || c.rx < 1 || c.dropped != 0 || obs.tap != "ready" ||
				mode == "open" && (c.synack != 1 || c.rst != 0) ||
				mode == "refused" && (c.synack != 0 || c.rst != 1) {
				t.Fatalf("tuple receipt %+v tap=%s", c, obs.tap)
			}
			if mode == "open" && (c.witnesses.n != 1 || !strings.ContainsRune("nvp", rune(c.witnesses.items[0].aux))) {
				t.Fatalf("inbound SYN-ACK and its actual socket metadata not captured: %+v", c.witnesses)
			}
			if mode == "open" && (c.witnesses.items[0].stampMS == 0 ||
				c.witnesses.items[0].tcpControl == "" || c.witnesses.items[0].options == "" ||
				c.auxCounts[0]+c.auxCounts[1]+c.auxCounts[2]+c.auxCounts[3]+c.auxCounts[4]+c.auxCounts[5] != c.synack) {
				t.Fatal("missing actual arrival timestamp, header fields or metadata counts")
			}
			if mode == "refused" && c.witnesses.n != 0 {
				t.Fatal("RST is not a SYN-ACK header witness")
			}
			t.Logf("exact header-only %s application flow: %+v", mode, c)
		})
	}
}

func TestAndroidColdIPv6RejectDiagnostics(t *testing.T) {
	local := netip.MustParseAddr("2001:db8:7::1").As16()
	peer := netip.MustParseAddr("2001:db8:7::2").As16()
	other := netip.MustParseAddr("2001:db8:7::3").As16()
	flow := ClientFlow{LocalIP6: local, PeerIP6: peer, LocalPort: 49151, PeerPort: 443}
	o := &IPv6ColdObservation{fd: -1, flow: flow}
	endpoint := &rawIPv6Endpoint{local: local, io: RawIPv4Endpoint{receivePort: flow.LocalPort}}
	o.AttachIPv6ColdReceive(endpoint)
	if endpoint.coldObservation != o {
		t.Fatal("exact cold receiver did not attach")
	}
	segment := Segment{SrcIP6: peer, DstIP6: local, SrcPort: 443, DstPort: 49151, Flags: FlagSYN | FlagACK}
	wire := marshalIPv6TCPSegment(segment, nil, PacketPersonaLegacy)
	if _, err := ParseIPv6TCP(wire); err != nil {
		t.Fatal("ordinary SYN-ACK no longer parses", err)
	}
	// Feed fixed error categories to the passive observer. No invalid
	// traffic is sent to any network or accepted by the cold parser.
	o.recordReceiveReject(wire, ErrBadTCPHeader)
	segment.SrcIP6 = other
	o.recordReceiveReject(marshalIPv6TCPSegment(segment, nil, PacketPersonaLegacy), ErrBadTCPHeader)
	o.recordReceiveReject(nil, nil)
	o.recordReceiveReject(wire[:44], ErrShortPacket)
	o.recordReceiveReject(wire, ErrNotIPv6TCP)
	o.recordReceiveReject(wire, nil)
	brief, attached := o.finishReceive()
	if !attached || brief.all[cold6TCPChecksum] != 2 || brief.exact[cold6TCPChecksum] != 1 ||
		brief.all[cold6Frame] != 1 || brief.exact[cold6Frame] != 0 ||
		brief.all[cold6IPLength] != 1 || brief.exact[cold6IPLength] != 0 ||
		brief.all[cold6IPHeader] != 1 || brief.exact[cold6IPHeader] != 1 ||
		brief.all[cold6Local] != 1 || brief.exactSYNACK != 3 {
		t.Fatalf("rejection attribution %+v", brief)
	}
	o.recordReceiveReject(wire, ErrBadTCPHeader)
	frozen, _ := o.finishReceive()
	if frozen != brief {
		t.Fatal("late receive must not rewrite the cold summary")
	}
	// A missing header cannot be classified as a checksum rejection.
	if got := cold6RejectReason(make([]byte, 60), ErrBadTCPHeader); got != cold6TCPHeader {
		t.Fatal("TCP data offset must be distinct from checksum", got)
	}
}

func TestAndroidColdIPv6ChecksumWitness(t *testing.T) {
	local := netip.MustParseAddr("2001:db8:7::1").As16()
	peer := netip.MustParseAddr("2001:db8:7::2").As16()
	o := &IPv6ColdObservation{flow: ClientFlow{LocalIP6: local, PeerIP6: peer, LocalPort: 41003, PeerPort: 443}}
	endpoint := &rawIPv6Endpoint{local: local, io: RawIPv4Endpoint{receivePort: 41003}}
	o.AttachIPv6ColdReceive(endpoint)
	seg := Segment{SrcIP6: peer, DstIP6: local, SrcPort: 443, DstPort: 41003, Flags: FlagSYN | FlagACK,
		Seq: 0x01020304, Ack: 0xb0b1b2b3, MSSSet: true, MSS: 1220, SACKPermitted: true,
		WindowScaleSet: true, WindowScale: 8}
	original := MarshalSegment(seg, 0, PacketPersonaLegacy)
	if _, err := ParseIPv6TCP(original); err != nil {
		t.Fatal(err)
	}
	o.recordAcceptedSYNACK(original)
	wire := append([]byte(nil), original...)
	wire[57] ^= 1 // an in-memory malformed input, never sent
	if _, err := ParseIPv6TCP(wire); err != ErrBadTCPHeader {
		t.Fatal("the real parser must still reject invalid TCP checksums")
	} else {
		o.recordReceiveReject(wire, err)
		o.recordReceiveReject(wire, err) // duplicate sample does not consume a slot
	}
	sample, _ := o.finishReceive()
	if sample.witnesses.n != 2 || sample.exact[cold6TCPChecksum] != 2 {
		t.Fatalf("expected bounded witnesses and unchanged counters: %+v", sample)
	}
	good, bad := sample.witnesses.items[0], sample.witnesses.items[1]
	if good.match != bad.match || good.header != bad.header || good.seen != good.expected ||
		bad.seen == bad.expected || good.verdict != 'a' || bad.verdict != 'c' || good.length != 32 {
		t.Fatalf("expected same header with an isolated integrity difference: %+v %+v", good, bad)
	}
	var tap cold6Witnesses
	tap.add(original, 'v', 0, 1760000000001)
	original[7] -= 1 // an ordinary hop-limit change is not a TCP header change
	tap.add(original, 'v', 0, 1760000000001)
	seg.Payload = []byte("private fixture content")
	tap.add(MarshalSegment(seg, 0, PacketPersonaLegacy), 'v', 0, 1760000000001)
	tap.add(original[:70], 'v', 0, 1760000000001)
	if tap.n != 1 || tap.items[0].verdict != 's' || tap.items[0].header != good.header ||
		tap.items[0].options != good.options || tap.items[0].tcpControl != good.tcpControl ||
		tap.items[0].stampMS != 1760000000001 {
		t.Fatalf("observer must compare only complete, payload-free headers: %+v", tap)
	}
}

func TestAndroidColdIPv6FieldOptions(t *testing.T) {
	var ordinary = []byte{2, 4, 0x04, 0xc4, 1, 1, 3, 3, 8, 4, 2, 8, 10, 1, 2, 3, 4, 5, 6, 7, 8}
	private := append([]byte{34, 8}, []byte("OPAQUE")...)
	end := []byte{0, 0}
	sum := sha256.Sum256(private)
	pad := sha256.Sum256(end)
	want := "m04c4_n02_w08_s_t0102030405060708_h2208" + hex.EncodeToString(sum[:8]) +
		"_p02" + hex.EncodeToString(pad[:8])
	got := cold6OptionFields(append(append(ordinary, private...), end...))
	if got != want || strings.Contains(got, hex.EncodeToString(private[2:])) || strings.Contains(got, "OPAQUE") {
		t.Fatalf("unexpected typed options %q", got)
	}
	different := append([]byte(nil), ordinary...)
	different[3] ^= 1 // pure comparison of a standard MSS value; no network traffic
	if cold6OptionFields(different) == cold6OptionFields(ordinary) {
		t.Fatal("a changed MSS must be distinguishable")
	}
	for _, x := range [][]byte{{34}, {34, 0}, {34, 3}} {
		h := sha256.Sum256(x)
		if f := cold6OptionFields(x); f != "x0"+string('0'+rune(len(x)))+hex.EncodeToString(h[:8]) {
			t.Fatalf("opaque incomplete option prefix: %s", f)
		}
	}
	if cold6OptionFields(nil) != "-" {
		t.Fatal("empty options must not produce a digest or payload")
	}
}
