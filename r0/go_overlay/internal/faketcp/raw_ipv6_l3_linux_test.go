//go:build linux

package faketcp

import (
	"encoding/binary"
	"net"
	"os"
	"os/exec"
	"testing"
	"time"

	"golang.org/x/sys/unix"
)

func TestColdIPv6LimitsNativeL3ToKnownAndroidLinkTypes(t *testing.T) {
	for _, hardware := range []uint16{unix.ARPHRD_NONE, unix.ARPHRD_RAWIP} {
		ipOffset, socket, err := coldIPv6FramePath(true, 0, false, hardware)
		if err != nil || ipOffset != 0 || socket != unix.SOCK_DGRAM {
			t.Fatal("native link not accepted", hardware, ipOffset, socket, err)
		}
	}
	for _, tc := range []struct {
		android  bool
		macLen   int
		hardware uint16
	}{
		{false, 0, unix.ARPHRD_NONE},
		{true, 0, unix.ARPHRD_ETHER},
		{true, 0, unix.ARPHRD_PPP},
		{true, 5, unix.ARPHRD_RAWIP},
	} {
		if _, _, err := coldIPv6FramePath(tc.android, tc.macLen, false, tc.hardware); err == nil {
			t.Fatal("unknown or non-Android native framing accepted", tc)
		}
	}
	for _, android := range []bool{false, true} {
		ipOffset, socket, err := coldIPv6FramePath(android, 6, false, unix.ARPHRD_ETHER)
		if err != nil || ipOffset != 14 || socket != unix.SOCK_RAW {
			t.Fatal("Ethernet framing changed")
		}
	}
}

// Run only inside an explicitly isolated local network namespace:
// unshare -n env WBD_OWNED_NETNS_IPV6_COLD=1 go test ./internal/faketcp -run TestColdIPv6KernelReceivesNativeL3
func TestColdIPv6KernelReceivesNativeL3(t *testing.T) {
	if os.Getenv("WBD_OWNED_NETNS_IPV6_COLD") != "1" {
		t.Skip("requires an isolated owned network namespace")
	}
	fd, err := unix.Open("/dev/net/tun", unix.O_RDWR|unix.O_CLOEXEC, 0)
	if err != nil {
		t.Fatal(err)
	}
	defer unix.Close(fd)
	req, err := unix.NewIfreq("wbdl3test")
	if err != nil {
		t.Fatal(err)
	}
	req.SetUint16(unix.IFF_TUN | unix.IFF_NO_PI)
	if err = unix.IoctlIfreq(fd, unix.TUNSETIFF, req); err != nil {
		t.Fatal(err)
	}
	nic, err := net.InterfaceByName(req.Name())
	if err != nil {
		t.Fatal(err)
	}
	hw, err := coldIPv6HardwareType(nic)
	if err != nil {
		t.Fatal(err)
	}
	offset, sock, err := coldIPv6FramePath(true, len(nic.HardwareAddr), false, hw)
	if err != nil || offset != 0 {
		t.Fatal("kernel TUN type not recognized", hw, err)
	}
	for _, args := range [][]string{{"link", "set", nic.Name, "up"}, {"-6", "addr", "add", "fd42:b0d:16::1/64", "dev", nic.Name, "nodad"}} {
		if out, err := exec.Command("ip", args...).CombinedOutput(); err != nil {
			t.Fatalf("private fixture ip: %v %s", err, out)
		}
	}
	rx, err := unix.Socket(unix.AF_PACKET, sock|unix.SOCK_CLOEXEC, 0)
	if err != nil {
		t.Fatal(err)
	}
	defer unix.Close(rx)
	if err = unix.SetsockoptTimeval(rx, unix.SOL_SOCKET, unix.SO_RCVTIMEO, &unix.Timeval{Sec: 1}); err != nil {
		t.Fatal(err)
	}
	dst := [16]byte{0xfd, 0x42, 0x0b, 0x0d, 0, 0x16, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1}
	src := dst
	src[15] = 2
	o := StartIPv6ColdObservation(uint32(nic.Index), ClientFlow{LocalIP6: dst, PeerIP6: src, LocalPort: 443, PeerPort: 51000})
	defer o.Close()
	if o.tap != "ready" {
		t.Fatal(o.tap)
	}
	if err = attachColdIPv6Filter(rx, dst, 443, nil, offset); err != nil {
		t.Fatal(err)
	}
	if err = unix.Bind(rx, &unix.SockaddrLinklayer{Ifindex: nic.Index, Protocol: rawHTONS(unix.ETH_P_IPV6)}); err != nil {
		t.Fatal(err)
	}
	wire := make([]byte, 60)
	wire[0], wire[6], wire[7], wire[52], wire[53] = 0x60, 6, 64, 0x50, FlagSYN
	binary.BigEndian.PutUint16(wire[4:], 20)
	copy(wire[8:24], src[:])
	copy(wire[24:40], dst[:])
	binary.BigEndian.PutUint16(wire[40:], 51000)
	binary.BigEndian.PutUint16(wire[42:], 444)
	if _, err = unix.Write(fd, wire); err != nil {
		t.Fatal(err)
	}
	binary.BigEndian.PutUint16(wire[42:], 443)
	if _, err = unix.Write(fd, wire); err != nil {
		t.Fatal(err)
	}
	buf := make([]byte, 128)
	n, from, err := unix.Recvfrom(rx, buf, 0)
	if err != nil {
		t.Fatal(err)
	}
	ll, ok := from.(*unix.SockaddrLinklayer)
	payload := coldIPv6Packet(buf[:n], offset)
	if !ok || ll.Ifindex != nic.Index || len(payload) != 60 || binary.BigEndian.Uint16(payload[42:44]) != 443 {
		t.Fatalf("owned L3 ingress framing/filter wrong: %T bytes=%d", from, n)
	}
	// A standard TCP socket emits a genuine SYN into the isolated L3 TUN.
	// The controlled endpoint is intentionally silent, not a real network.
	dial := net.Dialer{Timeout: 200 * time.Millisecond, LocalAddr: &net.TCPAddr{IP: net.IP(dst[:]), Port: 443}}
	c, e := dial.Dial("tcp6", (&net.TCPAddr{IP: net.IP(src[:]), Port: 51000}).String())
	if c != nil {
		_ = c.Close()
	}
	if e == nil {
		t.Fatal("isolated silent peer answered")
	}
	// Give the passive observer a fixture-local packet-too-big receipt
	// quoting exactly the original IPv6 flow; unrelated quotes never match.
	quote := make([]byte, 92)
	quote[0], quote[6], quote[7], quote[40], quote[48], quote[54] = 0x60, unix.IPPROTO_ICMPV6, 64, 2, 0x60, unix.IPPROTO_TCP
	binary.BigEndian.PutUint16(quote[4:], 52)
	copy(quote[8:24], src[:])
	copy(quote[24:40], dst[:])
	copy(quote[56:72], dst[:])
	copy(quote[72:88], src[:])
	binary.BigEndian.PutUint16(quote[88:], 443)
	binary.BigEndian.PutUint16(quote[90:], 51001)
	if _, err = unix.Write(fd, quote); err != nil {
		t.Fatal(err)
	}
	binary.BigEndian.PutUint16(quote[90:], 51000)
	if _, err = unix.Write(fd, quote); err != nil {
		t.Fatal(err)
	}
	counts := o.collect()
	if counts.tx < 1 || counts.rx != 1 || counts.synack != 0 || counts.rst != 0 || counts.tooBig != 1 || counts.dropped != 0 {
		t.Fatalf("native L3 passive receipt: %+v tap=%s", counts, o.tap)
	}
	t.Logf("isolated native L3 exact counters: %+v", counts)
}
