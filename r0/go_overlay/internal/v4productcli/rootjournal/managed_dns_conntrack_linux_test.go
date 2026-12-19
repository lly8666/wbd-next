//go:build linux

package rootjournal

import (
	"bytes"
	"io"
	"net"
	"os"
	"os/exec"
	"strconv"
	"strings"
	"testing"
	"time"

	"golang.org/x/sys/unix"
)

func TestManagedDNSConntrackExactDelete(t *testing.T) {
	local := []byte{198, 18, 53, 1}
	remote := []byte{198, 18, 53, 53}
	tuple := func(src, dst []byte, proto byte, sp, dp uint16) []byte {
		addr := dnsCTAttr(nil, dnsCTIPv4Src, src)
		addr = dnsCTAttr(addr, dnsCTIPv4Dst, dst)
		ports := dnsCTAttr(nil, dnsCTProtoNum, []byte{proto})
		ports = dnsCTAttrU16(ports, dnsCTProtoSrc, sp)
		ports = dnsCTAttrU16(ports, dnsCTProtoDst, dp)
		b := dnsCTAttr(nil, dnsCTTupleIP|dnsCTNested, addr)
		return dnsCTAttr(b, dnsCTTupleProto|dnsCTNested, ports)
	}
	const port = 53123
	orig := tuple(local, remote, unix.IPPROTO_UDP, 49001, 53)
	reply := tuple(dnsCTLoop4[:], local, unix.IPPROTO_UDP, port, 49001)
	id := []byte{1, 2, 3, 4}
	entry := func(o, r []byte, nat uint32, ctID []byte) []byte {
		a := dnsCTAttr([]byte{unix.AF_INET, 0, 0, 0}, dnsCTOrig|dnsCTNested, o)
		a = dnsCTAttr(a, dnsCTReply|dnsCTNested, r)
		a = dnsCTAttrU32(a, dnsCTStatus, nat)
		a = dnsCTAttrU16(a, dnsCTZone, 7)
		return dnsCTAttr(a, dnsCTID, ctID)
	}
	got, err := dnsCTUDPDelete(entry(orig, reply, dnsCTDestNAT|8, id), port)
	if err != nil {
		t.Fatal(err)
	}
	attrs, err := dnsCTAttributes(got[4:])
	if err != nil || len(attrs) != 3 || !bytes.Equal(attrs[dnsCTOrig], orig) ||
		!bytes.Equal(attrs[dnsCTID], id) || !bytes.Equal(attrs[dnsCTZone], []byte{0, 7}) {
		t.Fatal("exact original tuple, zone, and kernel ID are required for each deletion")
	}
	for name, rows := range map[string][]byte{
		"wrong loopback port": entry(orig, tuple(dnsCTLoop4[:], local, unix.IPPROTO_UDP, port+1, 49001), dnsCTDestNAT, id),
		"unrelated reply":     entry(orig, tuple(remote, local, unix.IPPROTO_UDP, port, 49001), dnsCTDestNAT, id),
		"not destination NAT": entry(orig, reply, 8, id),
		"wrong protocol":      entry(tuple(local, remote, unix.IPPROTO_TCP, 49001, 53), reply, dnsCTDestNAT, id),
		"wrong original port": entry(tuple(local, remote, unix.IPPROTO_UDP, 49001, 443), reply, dnsCTDestNAT, id),
		"no conntrack ID":     entry(orig, reply, dnsCTDestNAT, nil),
	} {
		if got, err := dnsCTUDPDelete(rows, port); got != nil || err == nil {
			t.Fatal(name, "was not excluded")
		}
	}
}

func TestManagedDNSConntrackRetirementNamespace(t *testing.T) {
	stock := os.Getenv("WBD_DNS_CONNTRACK_TEST_NS") == "stock-avd"
	if os.Getenv("WBD_DNS_CONNTRACK_TEST_NS") != "1" && !stock {
		t.Skip("requires an empty disposable network namespace or the dedicated stock AVD")
	}
	if stock {
		// The CI harness owns the entire offline AVD. Restrict this test
		// entry to an official stock developer test image, not a handset.
		prop := func(k string) string {
			out, err := exec.Command("getprop", k).Output()
			if err != nil {
				t.Fatal("stock Android property unavailable", k)
			}
			return strings.TrimSpace(string(out))
		}
		if os.Geteuid() != 0 || prop("ro.kernel.qemu") != "1" || prop("ro.build.type") != "userdebug" ||
			prop("ro.build.version.sdk") != "36" || prop("ro.product.cpu.abi") != "x86_64" {
			t.Fatal("refuse stock-only fixture outside the dedicated AVD")
		}
	} else {
		self, _ := os.Readlink("/proc/self/ns/net")
		pid1, _ := os.Readlink("/proc/1/ns/net")
		links, err := net.Interfaces()
		if self == "" || self == pid1 || err != nil || len(links) != 1 || links[0].Name != "lo" {
			t.Fatal("refuse non-private test namespace")
		}
	}
	const link = "wbdmd0123456789"
	const src = "198.18.53.1/24"
	const target = "198.18.53.53"
	const other = "198.18.53.54"
	ip, fw := managedTestRunner("ip"), managedTestRunner("iptables")
	must := func(r Runner, args ...string) {
		t.Helper()
		if _, err := r(args...); err != nil {
			t.Fatal(err)
		}
	}
	if !stock {
		must(ip, "link", "set", "lo", "up")
	}
	must(ip, "link", "add", "name", link, "type", "dummy")
	t.Cleanup(func() { _, _ = ip("link", "del", "dev", link) })
	must(ip, "addr", "add", src, "dev", link)
	must(ip, "link", "set", link, "up")
	relay := func(tag byte) *net.UDPConn {
		t.Helper()
		socket, err := net.ListenUDP("udp4", &net.UDPAddr{IP: net.IPv4(127, 0, 0, 1)})
		if err != nil {
			t.Fatal(err)
		}
		t.Cleanup(func() { _ = socket.Close() })
		go func() {
			b := []byte{tag, 0, 0}
			for {
				n, peer, err := socket.ReadFromUDP(b[1:])
				if err != nil {
					return
				}
				_, _ = socket.WriteToUDP(b[:1+n], peer)
			}
		}()
		return socket
	}
	old, next, foreign := relay('A'), relay('B'), relay('C')
	oldPort := old.LocalAddr().(*net.UDPAddr).Port
	nextPort := next.LocalAddr().(*net.UDPAddr).Port
	otherPort := foreign.LocalAddr().(*net.UDPAddr).Port
	add := func(row []string) {
		t.Helper()
		head := []string{"-w", "3", "-t", "nat"}
		must(fw, append(append([]string(nil), head...), append([]string{"-A"}, row...)...)...)
		t.Cleanup(func() { _, _ = fw(append(append([]string(nil), head...), append([]string{"-D"}, row...)...)...) })
	}
	add([]string{"OUTPUT", "-o", link, "-p", "udp", "-d", other,
		"--dport", "53", "-j", "REDIRECT", "--to-ports", strconv.Itoa(otherPort)})
	p := managedDNSPlan{Link: link, Port: oldPort}
	row := p.redirects()[0]
	add(row)
	connect := func(dest string) *net.UDPConn {
		t.Helper()
		s, err := net.DialUDP("udp4", nil, &net.UDPAddr{IP: net.ParseIP(dest), Port: 53})
		if err != nil {
			t.Fatal(err)
		}
		t.Cleanup(func() { _ = s.Close() })
		return s
	}
	send := func(s *net.UDPConn, witness, expected byte) {
		t.Helper()
		_ = s.SetDeadline(time.Now().Add(time.Second))
		if _, err := s.Write([]byte{witness}); err != nil {
			t.Fatal(err)
		}
		var b [2]byte
		if _, err := io.ReadFull(s, b[:]); err != nil || b != [2]byte{expected, witness} {
			t.Fatalf("expected live relay %c, got %q or error %v", expected, b, err)
		}
	}
	held, unrelated := connect(target), connect(other)
	send(held, '1', 'A')
	send(unrelated, '2', 'C')
	owner := &ManagedDNSOwner{ip: ip, fw: fw, plan: p}
	if err := owner.withdraw(managedDNSState{redirects: [][]string{row}}); err != nil {
		t.Fatal(err)
	}
	if err := old.Close(); err != nil {
		t.Fatal(err)
	}
	p.Port = nextPort
	add(p.redirects()[0])
	send(held, '3', 'B')
	send(connect(target), '4', 'B')
	send(unrelated, '5', 'C')
}
