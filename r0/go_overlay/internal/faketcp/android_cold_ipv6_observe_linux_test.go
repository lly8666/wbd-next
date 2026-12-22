//go:build linux

package faketcp

import (
	"errors"
	"net"
	"net/netip"
	"os"
	"os/exec"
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
