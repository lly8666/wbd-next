//go:build linux

package rootjournal

import (
	"encoding/binary"
	"fmt"
	"net"
	"net/netip"
	"os"
	"os/exec"
	"path/filepath"
	"strconv"
	"strings"
	"syscall"
	"testing"
	"time"

	"golang.org/x/sys/unix"
)

func TestManagedDNSProfileScope(t *testing.T) {
	p := AllAppPlan{ExcludedAppIDs: []int{10000, 10002, 19999}}
	s, e := managedScope(2, p.ranges(), "tundns", "10.66.0.1/32", true)
	if e != nil || len(s.ranges) != 2 || s.ranges[0] != (managedDNSRange{210001, 210001}) || s.ranges[1] != (managedDNSRange{210003, 219998}) {
		t.Fatalf("scope %+v %v", s, e)
	}
	for _, r := range []allRange{{10001, 10001}, {210001, 310001}, {220001, 220001}, {1000, 1000}} {
		if _, e = managedScope(2, []allRange{r}, "tundns", "10.66.0.1/32", false); e == nil {
			t.Fatal("foreign UID accepted", r)
		}
	}
	p0 := managedDNSPlan{nil, 1, 2, 15353, 101, "tundns", "10.66.0.1/32", "wbdmd0123456789", s.ranges, netip.MustParseAddr("198.18.1.53")}
	for i, x := range p0.rules() {
		attr, e := parseDNSRule(x)
		if e != nil {
			t.Fatal(e)
		}
		if binary.NativeEndian.Uint16(attr[dnsAttrDPort][:2]) != 53 || binary.NativeEndian.Uint16(attr[dnsAttrDPort][2:]) != 53 ||
			string(attr[dnsAttrIif]) != "lo\x00" {
			t.Fatalf("broad selector %d", i)
		}
		if i < 4 && binary.NativeEndian.Uint32(attr[dnsAttrMark]) != 101 {
			t.Fatal("wrong selected mark")
		}
		if i >= 4 && (x[2] != 32 || x[1] != 32 || binary.NativeEndian.Uint64(attr[dnsAttrUID]) != 0) {
			t.Fatal("broad egress")
		}
		if k, e := managedRuleKey(x, attr); e != nil || k != string(x) {
			t.Fatalf("readback key %q %v", k, e)
		}
	}
}

func TestManagedDNSOwnedNamespace(t *testing.T) {
	// Opt-in: execute only in a fresh, isolated network namespace. No
	// host or device networking is changed by this test.
	if os.Getenv("WBD_MANAGED_DNS_TEST_NS") != "1" {
		t.Skip("set WBD_MANAGED_DNS_TEST_NS=1 within unshare -n")
	}
	self, _ := os.Readlink("/proc/self/ns/net")
	pid1, _ := os.Readlink("/proc/1/ns/net")
	links, _ := net.Interfaces()
	if self == "" || self == pid1 || len(links) != 1 || links[0].Name != "lo" {
		t.Fatal("refuse non-private test namespace")
	}
	ip4, fw4 := managedTestRunner("ip"), managedTestRunner("iptables")
	fw6 := managedTestRunner("ip6tables")
	ip := func(args ...string) (string, error) {
		if args[0] == IPv6GuardList { return fw6("-t","filter","-S","OUTPUT") }
		if args[0] != IPv6GuardBatch {
			return ip4(args...)
		}
		cmd := exec.Command("ip6tables-restore", "-w", "2", "-n")
		cmd.Stdin = strings.NewReader(args[1])
		b, err := cmd.CombinedOutput()
		if err != nil { return "", fmt.Errorf("restore: %w %s",err,b) }
		return "", nil
	}
	fw := func(args ...string) (string, error) {
		if args[0] == DNS6Tool { return fw6(args[1:]...) }
		return fw4(args...)
	}
	must := func(r Runner, args ...string) string {
		t.Helper()
		s, e := r(args...)
		if e != nil {
			t.Fatal(args, e)
		}
		return s
	}
	must(ip, "link", "set", "dev", "lo", "up")
	must(ip, "link", "add", "name", "tundns", "type", "dummy")
	must(ip, "link", "set", "dev", "tundns", "up")
	must(ip, "-4", "addr", "add", "10.66.0.1/32", "dev", "tundns")
	must(ip, "link", "add", "name", "otherdns", "type", "dummy")
	must(ip, "link", "set", "dev", "otherdns", "up")
	must(ip, "-4", "addr", "add", "198.18.1.1/24", "dev", "otherdns")
	// Preserve an unrelated firewall row across both phases and Stop.
	must(fw, "-t", "filter", "-A", "INPUT", "-p", "udp", "--dport", "15354", "-j", "ACCEPT")
	baseline := must(fw, "-t", "filter", "-S", "INPUT")
	path := filepath.Join(t.TempDir(), "state", "route-journal.json")
	scope, e := managedScope(2, []allRange{{210001, 210001}, {210003, 210003}}, "tundns", "10.66.0.1/32", false)
	if e != nil {
		t.Fatal(e)
	}
	must(ip, "-6", "addr", "add", "fd12:abc::1/64", "dev", "otherdns", "nodad")
	scope.Resolvers6 = []netip.Addr{netip.MustParseAddr("fd12:abc::53")}
	// Private netns only. Give two test UIDs the same simulated Network mark.
	for _, uid := range []string{"210001","210002","210003"} {
		mark := "101"
		if uid == "210003" { mark = "102" }
		must(fw6, "-t", "mangle", "-A", "OUTPUT", "-m", "owner", "--uid-owner", uid, "-j", "MARK", "--set-mark", mark)

	}
	before6 := must(fw6, "-t", "nat", "-S") + must(fw6, "-t", "filter", "-S")
	const nonce = "0123456789abcdef0123456789abcdef"
	ranges := []dnsUIDRange{{210001,210001},{210003,210003}}
	if err := changeIPv6Guard(ip,true,nonce,ranges,"add"); err != nil {t.Fatal(err)}
	family := &AppFamilyPlan{DNS6:scope.Resolvers6}
    lookup6 := func(uid, port string, ok bool) {
        t.Helper()
        dst := "fd12:abc::54"
        if port=="53" {dst="fd12:abc::53"}
        out, err := ip("-6","route","get",dst,"ipproto","udp","dport",port,"uid",uid)
        if (err==nil)!=ok { t.Fatalf("family route %s %s: %s %v",uid,port,out,err) }
    }
    lookup6("210001","443",true)
    preferred,_,err := family.rules(nonce,ranges)
    if err!=nil {t.Fatal(err)}
    occupied := strconv.FormatUint(uint64(preferred+1),10)
    must(ip, "-6", "rule", "add", "priority", occupied, "uidrange", "210009-210009", "lookup", "main")
    if !family.available(nonce,ranges) || family.PriorityBase==preferred { t.Fatal("did not find a spare priority") }
    if err := family.change(nonce,ranges,dnsApply); err!=nil { t.Fatal(err) }
    if family.available(nonce,ranges) { t.Fatal("claiming live priorities") }
    lookup6("210001","443",false)
    lookup6("210003","443",false)
    lookup6("210001","53",true)
    lookup6("210002","443",true)
    lookup6("0","443",true)
    owner, e := PrepareManagedDNS(ip, fw, path, scope, 101, 15353, netip.MustParseAddr("198.18.1.53"))
	if e != nil {
		t.Fatal(e)
	}
	t.Cleanup(func() { _ = owner.Stop() })
	udp, e := net.ListenPacket("udp4", "127.0.0.1:15353")
	if e != nil {
		t.Fatal(e)
	}
	defer udp.Close()
	tcp, e := net.Listen("tcp4", "127.0.0.1:15353")
	if e != nil {
		t.Fatal(e)
	}
	defer tcp.Close()
	go func() {
		buf := make([]byte, 32)
		for {
			n, a, e := udp.ReadFrom(buf)
			if e != nil {
				return
			}
			_, _ = udp.WriteTo(buf[:n], a)
		}
	}()
	go func() {
		for {
			c, e := tcp.Accept()
			if e != nil {
				return
			}
			_ = c.SetDeadline(time.Now().Add(time.Second))
			buf := make([]byte, 5)
			_, e = ioReadFullManaged(c, buf)
			if e == nil {
				_, _ = c.Write(buf)
			}
			c.Close()
		}
	}()
	u6, err := net.ListenPacket("udp6", "[::1]:15353")
	if err != nil { t.Fatal(err) }
	defer u6.Close()
	t6, err := net.Listen("tcp6", "[::1]:15353")
	if err != nil { t.Fatal(err) }
	defer t6.Close()
	go func() {
		for {
			buf := make([]byte, 32)
			n, a, err := u6.ReadFrom(buf)
			if err != nil { return }
			if _, e := u6.WriteTo(buf[:n], a); e != nil { fmt.Println("fixture UDP6 write",e) } else {fmt.Println("fixture UDP6 reply sent")}
		}
	}()
	go func() {
		for {
			c, err := t6.Accept()
			if err != nil { return }
			_ = c.SetDeadline(time.Now().Add(time.Second))
			buf := make([]byte, 5)
			if _, err := ioReadFullManaged(c, buf); err == nil { _, _ = c.Write(buf) }
			c.Close()
		}
	}()
	if e = owner.Activate(); e != nil {
		t.Log(must(ip, "-d", "-o", "link", "show", "dev", owner.plan.Link))
        t.Log(must(ip, "-4", "-details", "rule", "show"))
        if nl, err := openDNSNetlink(); err == nil {
            defer unix.Close(nl.fd)
            for _, rule := range owner.plan.rules() {
                t.Logf("owned test expected rule=%x", rule)
            }
            _ = nl.request(unix.RTM_GETRULE, unix.NLM_F_DUMP, dnsRuleBody(0, 0, nil), func(b []byte) error {
                a, err := parseDNSRule(b)
                if err == nil {
                    key, err := managedRuleKey(b, a)
                    t.Logf("namespace rule header=%x normalized=%x err=%v", b[:12], key, err)
                }
                return nil
            })
        }
		t.Fatal(e)
	}
	route := func(uid int, mark, dst, proto, port string) string {
		return must(ip, "-4", "route", "get", dst, "mark", mark, "ipproto", proto, "dport", port, "uid", fmt.Sprint(uid))
	}
	for _, proto := range []string{"udp", "tcp"} {
		if !strings.Contains(route(210001, "0x65", "198.18.1.53", proto, "53"), owner.plan.Link) ||
			strings.Contains(route(210002, "0x65", "198.18.1.53", proto, "53"), owner.plan.Link) ||
			strings.Contains(route(310001, "0x65", "198.18.1.53", proto, "53"), owner.plan.Link) ||
			strings.Contains(route(210001, "0x66", "198.18.1.53", proto, "53"), owner.plan.Link) ||
			strings.Contains(route(210001, "0x65", "198.18.1.53", proto, "443"), owner.plan.Link) {
			t.Fatal("incorrect DNS route scope", proto)
		}
		if got := must(ip, "-4", "route", "get", "198.18.1.53", "from", "10.66.0.1", "uid", "0", "ipproto", proto, "dport", "53"); !strings.Contains(got, "dev tundns") {
			t.Fatal("owned upstream did not select TUN", got)
		}
		if e = managedDNSExchange(proto, "198.18.1.53", 53, 210001, 101); e != nil {
			t.Fatalf("real selected %s DNS datagram/stream: %v", proto, e)
		}
		if e = managedDNSExchange(proto, "127.0.0.1", 15353, 210001, 101); e == nil {
			t.Fatal("direct relay connection allowed", proto)
		}
	}
	for _, uid := range []int{210001, 210002, 210003} {
		probe := exec.Command("python3", "-c", `
import os,socket,sys
os.setuid(int(sys.argv[1]))
for proto in (socket.SOCK_DGRAM,socket.SOCK_STREAM):
    for addr,port in (("fd12:abc::53",53),("fd12:abc::54",53),("fd12:abc::53",443),("::1",15353)):
        with socket.socket(socket.AF_INET6,proto) as s:
            s.settimeout(0.35)
            try:
                s.connect((addr,port))
                s.sendall(b"owned")
                got=s.recv(5)==b"owned"
            except OSError as err:
                if os.getuid()==210001 and addr=="fd12:abc::53" and port==53: print("positive probe",err)
                got=False
            assert got==(os.getuid()==210001 and addr=="fd12:abc::53" and port==53),(os.getuid(),proto,addr,port,got)
`, fmt.Sprint(uid))
		if out,err := probe.CombinedOutput(); err != nil {
			for _, table := range []string{"mangle","nat","filter"} {
				t.Log(must(fw6, "-t", table, "-nvxL"))
			}
			t.Log(must(ip, "-6","route","get","fd12:abc::53","uid",fmt.Sprint(uid)))
			t.Fatalf("DNS6 scope: %v %s",err,out)
		}
	}
	t.Log("DNS6_LOCAL_ONLY_TCP_UDP_PASS")
	if e = owner.Deactivate(); e != nil {
		t.Fatal(e)
	}
	if got := must(fw, "-t", "filter", "-S", "INPUT"); !strings.Contains(got, managedDNSMarker) {
		t.Fatal("guard disappeared before relay close")
	}
	u6.Close()
	t6.Close()
	udp.Close()
	tcp.Close()
	// Simulate loss of process ownership after successful withdrawal and
	// before final guard removal; startup recovery must complete cleanup.
	_ = owner.lock.Close()
	owner.lock = nil
	if e = RecoverManagedDNS(ip, fw, path); e != nil {
		t.Fatal(e)
	}
	for i:=0;i<2;i++ {
        if err := family.change(nonce,ranges,dnsRemove); err!=nil {t.Fatal(err)}
    }
    lookup6("210001","443",true)
    if !strings.Contains(must(ip, "-6", "rule", "show"),occupied+":") {t.Fatal("foreign priority removed")}
    must(ip, "-6", "rule", "del", "priority", occupied, "uidrange", "210009-210009", "lookup", "main")
    plain := &AppFamilyPlan{}
    if err:=plain.change(nonce,ranges,dnsApply); err!=nil {t.Fatal(err)}
    lookup6("210001","53",false)
    lookup6("210002","53",true)
    if err:=plain.change(nonce,ranges,dnsRemove); err!=nil {t.Fatal(err)}
    lookup6("210001","53",true)
    if err := changeIPv6Guard(ip,true,nonce,ranges,"remove"); err != nil {t.Fatal(err)}
	if after := must(fw6, "-t", "nat", "-S") + must(fw6, "-t", "filter", "-S"); after != before6 {
		t.Fatal("IPv6 DNS Stop did not restore baseline",after)
	}
	if got := must(fw, "-t", "filter", "-S", "INPUT"); got != baseline {
		t.Fatalf("foreign firewall changed: %s", got)
	}
	if _, e = os.Stat(filepath.Join(filepath.Dir(path), managedDNSFile)); !os.IsNotExist(e) {
		t.Fatal("journal not removed", e)
	}
	if got := route(210001, "0x65", "198.18.1.53", "udp", "53"); strings.Contains(got, owner.plan.Link) {
		t.Fatal(got)
	}
	t.Log("kernel verified: IPv4 UDP and TCP selected UID receive echo; direct relay, other UID/profile, other mark, and port 443 remain outside capture; exact withdrawal and journal recovery")
}

func managedTestRunner(tool string) Runner {
	return func(args ...string) (string, error) {
		b, e := exec.Command(tool, args...).CombinedOutput()
		if e != nil {
			return "", fmt.Errorf("%s: %w: %s", tool, e, b)
		}
		return string(b), nil
	}
}
func ioReadFullManaged(c net.Conn, b []byte) (n int, e error) {
	for n < len(b) && e == nil {
		var k int
		k, e = c.Read(b[n:])
		n += k
	}
	return
}
func managedDNSExchange(proto, ip string, port, uid, mark int) error {
	d := net.Dialer{Timeout: 400 * time.Millisecond, Control: func(_, _ string, rc syscall.RawConn) (e error) {
		e2 := rc.Control(func(fd uintptr) {
			e = unix.Fchown(int(fd), uid, -1)
			if e == nil {
				e = unix.SetsockoptInt(int(fd), unix.SOL_SOCKET, unix.SO_MARK, mark)
			}
		})
		if e == nil {
			e = e2
		}
		return
	}}
	c, e := d.Dial(proto+"4", net.JoinHostPort(ip, fmt.Sprint(port)))
	if e != nil {
		return e
	}
	defer c.Close()
	_ = c.SetDeadline(time.Now().Add(400 * time.Millisecond))
	want := []byte("owned")
	if _, e = c.Write(want); e != nil {
		return e
	}
	b := make([]byte, 5)
	if _, e = ioReadFullManaged(c, b); e != nil {
		return e
	}
	if string(b) != string(want) {
		return fmt.Errorf("bad reply %q", b)
	}
	return nil
}
