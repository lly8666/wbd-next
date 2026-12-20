//go:build linux && !android

package rootjournal

import (
	"bufio"
	"io"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
)

// Test only: disposable routed Ethernet segments stand for the Android
// downstream, WBD IPv4 data path, and stock physical upstream.
const h3099Shared = "192.168.43.2"
const h3099Physical = "172.20.0.1"
const h3099Lease = "10.66.0.2"
const h3099TestEndpoint = "192.0.2.10"

type h3099ReadyTopology struct {
	*b104Topology
	down, router, tunnel, wan string
}

func h3099ReadySetup(t *testing.T) h3099ReadyTopology {
	x := b104Setup(t)
	z := h3099ReadyTopology{x, x.newNS("down"), x.newNS("router"), x.newNS("tunnel"), x.newNS("wan")}
	x.link(z.down, "down0", z.router, "ap0")
	x.link(z.router, "wbdtun0", z.tunnel, "tunpeer0")
	x.link(z.router, "wan0", z.wan, "wanpeer0")
	z.addr(z.down, "down0", h3099Shared+"/24")
	z.addr(z.router, "ap0", "192.168.43.1/24")
	z.addr(z.router, "wbdtun0", h3099Lease+"/32")
	z.addr(z.tunnel, "tunpeer0", "10.66.0.1/24")
	z.addr(z.router, "wan0", h3099Physical+"/24")
	z.addr(z.wan, "wanpeer0", "172.20.0.2/24")
	z.addr(z.wan, "wanpeer0", h3099TestEndpoint+"/32")
	z.addr(z.tunnel, "tunpeer0", h3099TestEndpoint+"/32")
	z.in(z.down, "ip", "route", "add", "default", "via", "192.168.43.1")
	z.in(z.router, "ip", "route", "add", h3099TestEndpoint+"/32", "dev", "wan0")
	z.in(z.router, "sysctl", "-qw", "net.ipv4.ip_forward=1")
	for _, dev := range []string{"all", "wbdtun0", "wan0", "ap0"} {
		z.in(z.router, "sysctl", "-qw", "net.ipv4.conf."+dev+".rp_filter=0")
	}
	z.in(z.router, "iptables", "-t", "nat", "-A", "POSTROUTING", "-o", "wan0", "-j", "MASQUERADE")
	z.server(z.wan, h3099TestEndpoint, "18080", h3099Physical, "direct")
	z.server(z.tunnel, h3099TestEndpoint, "18080", h3099Lease, "tunnel")
	return z
}

func (z h3099ReadyTopology) establish(t *testing.T, legacy bool) *TetherOwner {
	ip := z.runner(z.router, "ip")
	fw := func(a ...string) (string, error) {
		if len(a) != 0 && a[0] == DNS6Tool {
			return z.runner(z.router, "ip6tables")(a[1:]...)
		}
		return z.runner(z.router, "iptables")(a...)
	}
	o, e := NewTether(ip, fw, filepath.Join(t.TempDir(), "owner", "tether-journal.json"),
		TetherPlan{Tun: "wbdtun0", Downstream: "ap0", Subnet: "192.168.43.0/24", Lease: h3099Lease + "/32", Slot: 1, LegacyPriority: legacy})
	if e != nil {
		t.Fatal(e)
	}
	t.Cleanup(func() {
		if e := o.Stop(); e != nil {
			t.Error(e)
		}
	})
	if route := z.in(z.router, "ip", "-4", "route", "get", h3099TestEndpoint, "from", h3099Shared, "iif", "ap0"); !strings.Contains(route, "dev wbdtun0") {
		t.Fatalf("should prove installed FIB before datapath comparison: %s", route)
	}
	return o
}

const h3099FreshUDP = `import socket
with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as s:
    s.settimeout(1.1)
    s.sendto(b'h3099',('192.0.2.10',18080))
    assert s.recv(1024)==b'tunnel:h3099'`

// Stage instrumentation that is not in the product: the analogue of an
// OEM jump with a terminal drop before an appended local rule.
func TestH3099ReadyWithEarlierForwardTerminal(t *testing.T) {
	z := h3099ReadySetup(t)
	z.in(z.router, "iptables", "-N", "fixture_oem_forward")
	z.in(z.router, "iptables", "-A", "FORWARD", "-j", "fixture_oem_forward")
	z.in(z.router, "iptables", "-A", "fixture_oem_forward", "-i", "ap0", "-o", "wan0", "-j", "ACCEPT")
	z.in(z.router, "iptables", "-A", "fixture_oem_forward", "-i", "wan0", "-o", "ap0", "-j", "ACCEPT")
	z.in(z.router, "iptables", "-A", "fixture_oem_forward", "-j", "DROP")
	z.client(z.down, h3099TestEndpoint, "18080", "direct")
	o := z.establish(t, false)
	for _, fn := range [][]string{{"-c", h3099FreshUDP}, {"-c", "import socket;socket.create_connection(('192.0.2.10',18080),1.0).close()"}} {
		if _, e := z.runner(z.down, "python3")(fn...); e == nil {
			t.Fatal("forward terminal control must discard a fresh flow with present WBD rules")
		}
	}
	t.Log("H3099_FIB_AND_RULES_PRESENT_BUT_FRESH_TCP_UDP_BLOCKED")
	read := func(a ...string) (string, error) {
		return z.runner(z.router, "iptables")("-w", "1", "-t", a[0], "-vxnL", a[1])
	}
	oOld, e := o.ObserveForwarding(read)
	if e != nil || oOld != (TetherForwardObservation{}) {
		t.Fatalf("automatic owner unexpectedly forwarded around earlier terminal: %#v %v", oOld, e)
	}
	if e := o.Stop(); e != nil {
		t.Fatal(e)
	}
	selected := z.establish(t, true)
	z.client(z.down, h3099TestEndpoint, "18080", "tunnel")
	oNew, e := selected.ObserveForwarding(read)
	if e != nil || oNew.ToTunnel == 0 || oNew.ToDownstream == 0 || oNew.SNAT == 0 {
		t.Fatalf("real Linux newly selected compatibility owner counters: %#v %v", oNew, e)
	}
	z.in(z.router, "iptables", "-C", "fixture_oem_forward", "-j", "DROP")
	// Cleanup is deliberately done from disk to exercise recovery without
	// knowing the placement boolean. File/tuple shape is still H3098 v3.
	if err := selected.lock.Close(); err != nil {
		t.Fatal(err)
	}
	selected.lock = nil
	if e := RecoverTether(z.runner(z.router, "ip"), selected.fw, selected.path); e != nil {
		t.Fatal(e)
	}
	z.client(z.down, h3099TestEndpoint, "18080", "direct")
	t.Log("H3099_PRODUCT_LEGACY_PRIORITY_COUNTS_AND_RECOVERY_PASS")
}

const h3099HoldUDP = `import socket,sys
with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as s:
    s.bind(('192.168.43.2',48888))
    s.connect(('192.0.2.10',18080))
    s.settimeout(1.25)
    for line in sys.stdin:
        data=line.strip().encode()
        s.send(data)
        try: got=s.recv(1024).decode()
        except TimeoutError: got='TIMEOUT'
        print(got,flush=True)`

func TestH3099ReadyWithExistingStockSNAT(t *testing.T) {
	z := h3099ReadySetup(t)
	cmd := exec.Command("ip", "netns", "exec", z.down, "python3", "-u", "-c", h3099HoldUDP)
	input, e := cmd.StdinPipe()
	if e != nil {
		t.Fatal(e)
	}
	out, e := cmd.StdoutPipe()
	if e != nil {
		t.Fatal(e)
	}
	cmd.Stderr = os.Stderr
	if e = cmd.Start(); e != nil {
		t.Fatal(e)
	}
	defer func() { _ = input.Close(); _ = cmd.Process.Kill(); _ = cmd.Wait() }()
	read := bufio.NewReader(out)
	pulse := func(n, expected string) {
		t.Helper()
		if _, e := io.WriteString(input, n+"\n"); e != nil {
			t.Fatal(e)
		}
		line, e := read.ReadString('\n')
		if e != nil || strings.TrimSpace(line) != expected {
			t.Fatalf("%s: got %q (%v), want %q", n, line, e, expected)
		}
	}
	pulse("before", "direct:before")
	rows := func() string {
		return z.in(z.router, "conntrack", "-L", "-f", "ipv4", "-p", "udp", "-o", "extended,id")
	}
	original := "src=" + h3099Shared + " dst=" + h3099TestEndpoint + " sport=48888 dport=18080"
	oldReply := "src=" + h3099TestEndpoint + " dst=" + h3099Physical + " sport=18080"
	newReply := "src=" + h3099TestEndpoint + " dst=" + h3099Lease + " sport=18080"
	count := func(table, reply string) int {
		n := 0
		for _, line := range strings.Split(table, "\n") {
			if strings.Contains(line, original) && (reply == "" || strings.Contains(line, reply)) {
				n++
			}
		}
		return n
	}
	if table := rows(); count(table, oldReply) != 1 {
		t.Fatalf("non-representative pre-takeover MASQUERADE state: %s", table)
	}
	z.establish(t, false)
	pulse("first_after_switch", "TIMEOUT")
	// Linux MASQUERADE records the outbound ifindex. On a different
	// output it drops the first packet and retires the old conntrack.
	// Never delete application flows to manufacture the recovered result.
	if table := rows(); count(table, "") != 0 {
		t.Fatalf("old tuple still alive in this stock MASQUERADE variant: %s", table)
	}
	pulse("same_socket_retried", "tunnel:same_socket_retried")
	if table := rows(); count(table, newReply) != 1 {
		t.Fatalf("same socket did not acquire the tunnel NAT mapping: %s", table)
	}
	z.client(z.down, h3099TestEndpoint, "18080", "tunnel")
	t.Log("H3099_STOCK_MASQUERADE_DROPS_FIRST_PACKET_RETIRES_OLD_ENTRY_AND_REUSES_SOCKET")
}
