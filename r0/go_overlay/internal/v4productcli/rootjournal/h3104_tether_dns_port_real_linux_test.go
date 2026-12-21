//go:build linux && !android

package rootjournal

import (
	"encoding/binary"
	"encoding/json"
	"fmt"
	"net/netip"
	"os"
	"path/filepath"
	"runtime"
	"strings"
	"testing"

	"golang.org/x/sys/unix"
)

func h3104InNetns(t *testing.T, ns string, fn func()) {
	t.Helper()
	runtime.LockOSThread()
	defer runtime.UnlockOSThread()
	old, e := unix.Open("/proc/thread-self/ns/net", unix.O_RDONLY|unix.O_CLOEXEC, 0)
	if e != nil {
		t.Fatal(e)
	}
	defer unix.Close(old)
	f, e := unix.Open("/var/run/netns/"+ns, unix.O_RDONLY|unix.O_CLOEXEC, 0)
	if e != nil {
		t.Fatal(e)
	}
	defer unix.Close(f)
	if e = unix.Setns(f, unix.CLONE_NEWNET); e != nil {
		t.Fatal(e)
	}
	defer func() {
		if e = unix.Setns(old, unix.CLONE_NEWNET); e != nil {
			t.Fatalf("restore isolated kernel test: %v", e)
		}
	}()
	fn()
}

func TestH3104SystemDNSPortQualificationAndLegacyRecovery(t *testing.T) {
	pd := SystemDNSPlan{RelayPort: 51052}
	keys := map[[2]byte]bool{}
	for _, qualified := range []bool{false, true} {
		pd.TetherDNSPortOnly = qualified
		n := 0
		for _, rule := range pd.rules() {
			if rule.pref != 8393 {
				continue
			}
			n++
			attrs, err := parseDNSRule(rule.body)
			if err != nil || (rule.family != unix.AF_INET && rule.family != unix.AF_INET6) ||
				string(attrs[dnsAttrMark]) != string(dnsU32(SystemDNSInputMark)) ||
				string(attrs[dnsAttrMask]) != string(dnsU32(SystemDNSInputMark)) ||
				string(attrs[dnsAttrTable]) != string(dnsU32(systemDNSLocalTable)) {
				t.Fatalf("unexpected DNS sharing rule ownership: %v", err)
			}
			if !qualified {
				if len(attrs[dnsAttrIPProto]) != 0 || len(attrs[dnsAttrDPort]) != 0 {
					t.Fatal("old disk owner no longer describes the exact historical rule")
				}
				continue
			}
			proto, port := attrs[dnsAttrIPProto], attrs[dnsAttrDPort]
			if len(proto) != 1 || (proto[0] != unix.IPPROTO_UDP && proto[0] != unix.IPPROTO_TCP) ||
				len(port) != 4 || binary.NativeEndian.Uint16(port) != 53 ||
				binary.NativeEndian.Uint16(port[2:]) != 53 {
				t.Fatal("a new marked-input rule can match ordinary non-DNS traffic")
			}
			k := [2]byte{rule.family, proto[0]}
			if keys[k] {
				t.Fatalf("duplicate sharing DNS selector: %v", k)
			}
			keys[k] = true
		}
		if (!qualified && n != 2) || (qualified && (n != 4 || len(keys) != 4)) {
			t.Fatalf("unexpected mark selector count: qualified=%v count=%d", qualified, n)
		}
	}
}

func TestH3104RealMarkedSharingIPv4AndPortQualifiedDNSOwnership(t *testing.T) {
	z := h3099ReadySetup(t)
	ip := z.runner(z.router, "ip")
	fw := func(a ...string) (string, error) {
		if len(a) > 0 && a[0] == DNS6Tool {
			return z.runner(z.router, "ip6tables")(a[1:]...)
		}
		return z.runner(z.router, "iptables")(a...)
	}
	z.addr(z.router, "ap0", "fd42:43::1/64")
	z.in(z.router, "sysctl", "-qw", "net.ipv6.conf.all.forwarding=1")
	z.in(z.router, "ip", "-4", "route", "add", "198.18.0.153/32", "dev", "wan0")
	const clash = "0x04000012"
	// In the owner's isolated fixture only: simulate an existing ingress
	// mark independent of WBD. Do not remove or modify this rule when fixed.
	mark := []string{"PREROUTING", "-i", "ap0", "-j", "MARK", "--set-mark", clash}
	z.in(z.router, "iptables", append([]string{"-t", "mangle", "-I"}, mark...)...)
	z.in(z.router, "iptables", "-I", "INPUT", "-i", "ap0", "-d", TetherPathProbeIPv4+"/32", "-p", "icmp", "-j", "DROP")
	root := filepath.Join(t.TempDir(), "owner")
	tetherPath := filepath.Join(root, tetherJournal)
	routePath := filepath.Join(root, "route-journal.json")
	current := SystemDNSPlan{Tun: "wbdtun0", Lease: netip.MustParseAddr(h3099Lease),
		Tunnel: netip.MustParseAddr("198.18.0.53"), RelayPort: 51052}
	p := TetherPlan{Slot: 1, Tun: "wbdtun0", Downstream: "ap0", Subnet: "192.168.43.0/24",
		Lease: h3099Lease + "/32", LegacyPriority: true}
	read := func(a ...string) (string, error) { return fw("-w", "1", "-t", a[0], "-vxnL", a[1]) }
	ping := func() error { _, e := z.runner(z.down, "ping")("-c", "2", "-W", "1", TetherPathProbeIPv4); return e }
	lookup := func(family, target, source, iface string, tail ...string) (string, error) {
		args := []string{family, "route", "get", target, "from", source, "iif", iface, "mark", clash}
		return ip(append(args, tail...)...)
	}
	checkPath := func(x, want string, e error) {
		t.Helper()
		if e != nil || !strings.Contains(x, want) {
			t.Fatalf("want %q: %q %v", want, x, e)
		}
	}

	h3104InNetns(t, z.router, func() {
		legacy, e := openSystemDNS(ip, fw, routePath)
		if e != nil {
			t.Fatal(e)
		}
		legacy.plan = current
		raw, e := json.Marshal(current)
		if e != nil {
			t.Fatal(e)
		}
		if e = os.WriteFile(legacy.owner.path, raw, 0600); e != nil {
			t.Fatal(e)
		}
		if e = legacy.active(); e != nil {
			t.Fatal(e)
		}
		if e = legacy.owner.lock.Close(); e != nil {
			t.Fatal(e)
		}
		old, e := NewTether(ip, fw, tetherPath, p)
		if e != nil {
			t.Fatal(e)
		}
		probe, e := NewTetherStageProbe(fw, nil, root,
			TetherPathPlan{Slot: p.Slot, Tun: p.Tun, Downstream: p.Downstream, IPv4CIDR: p.Subnet})
		if e != nil {
			t.Fatal(e)
		}
		if e = ping(); e == nil {
			t.Fatal("old broad DNS rule received an already-marked non-DNS probe locally")
		}
		got, e := probe.StageCounts(read)
		if e != nil || got["icmp-DNS_END"] == 0 || got["icmp-INPUT_DNS"] == 0 || got["icmp-FORWARD"] != 0 {
			t.Fatalf("old fault did not match observed field pattern: %v %v", got, e)
		}
		if e = probe.Stop(); e != nil {
			t.Fatal(e)
		}
		if e = old.Stop(); e != nil {
			t.Fatal(e)
		}
		// Recover a legacy disk journal, rather than silently leaving the
		// unsafe preference from the old build in the kernel.
		if e = RecoverSystemDNS(ip, fw, routePath); e != nil {
			t.Fatal(e)
		}
		if rows := z.in(z.router, "ip", "-4", "rule", "show"); strings.Contains(rows, "8393:") {
			t.Fatalf("stale mark-only rule: %s", rows)
		}
		t.Log("H3104_REPRODUCED_FIELD_MARKED_LOCAL_AND_RECOVERED_OLD_JOURNAL")
		system, e := StartSystemDNS(ip, fw, routePath, current)
		if e != nil {
			t.Fatal(e)
		}
		p.DNSPort = 51053
		fixed, e := NewTether(ip, fw, tetherPath, p)
		if e != nil {
			t.Fatal(e)
		}
		probe, e = NewTetherStageProbe(fw, nil, root,
			TetherPathPlan{Slot: p.Slot, Tun: p.Tun, Downstream: p.Downstream, IPv4CIDR: p.Subnet})
		if e != nil {
			t.Fatal(e)
		}
		z.server(z.tunnel, TetherPathProbeIPv4, fmt.Sprint(TetherStageProbePort), h3099Lease, "tunnel")
		if e = ping(); e != nil {
			t.Fatal(e)
		}
		z.client(z.down, TetherPathProbeIPv4, fmt.Sprint(TetherStageProbePort), "tunnel")
		got, e = probe.StageCounts(read)
		if e != nil || got["icmp-DNS_END"] == 0 || got["icmp-INPUT_ORIG"] != 0 {
			t.Fatalf("same marker must remain, without local interception: %v %v", got, e)
		}
		for _, proto := range []string{"icmp", "tcp", "udp"} {
			if got[proto+"-FORWARD_TUN"] == 0 || got[proto+"-INPUT_ORIG"] != 0 {
				t.Fatalf("non-DNS %s did not use TUN with the same mark: %v", proto, got)
			}
		}
		if e = probe.Stop(); e != nil {
			t.Fatal(e)
		}
		for _, proto := range []string{"tcp", "udp"} {
			v, e := lookup("-4", "198.18.0.153", h3099Shared, p.Downstream, "ipproto", proto, "dport", "53")
			checkPath(v, "local ", e)
			v, e = lookup("-6", "fd42:77::53", "fd42:43::2", p.Downstream, "ipproto", proto, "dport", "53")
			checkPath(v, "local ", e)
			// A non-DNS packet on another ingress must not match the retained port-only routing rule.
			v, e = lookup("-4", "198.18.0.153", "172.20.0.2", "wan0", "ipproto", proto, "dport", "54")
			checkPath(v, "dev wan0", e)
			if strings.HasPrefix(v, "local ") {
				t.Fatalf("unowned ingress unexpectedly redirected: %q", v)
			}
			v, e = lookup("-4", "198.18.0.153", h3099Shared, p.Downstream, "ipproto", proto, "dport", "54")
			checkPath(v, "dev wbdtun0", e)
			if v, e = lookup("-6", "fd42:77::53", "fd42:43::2", p.Downstream, "ipproto", proto, "dport", "54"); e == nil {
				t.Fatalf("ordinary downstream IPv6 policy unexpectedly forwards: %q", v)
			}
		}
		t.Log("H3104_REAL_TCP_UDP_ICMP_FORWARD_AND_ONLY_QUALIFIED_DNS53_LOCAL")
		// The Android interface can disappear before Stop; recovery still
		// removes the exact detached selector and never the fixture mark.
		z.in(z.router, "ip", "link", "del", "ap0")
		if e = fixed.Stop(); e != nil {
			t.Fatal(e)
		}
		if e = system.Stop(); e != nil {
			t.Fatal(e)
		}
		for _, family := range []string{"-4", "-6"} {
			if rows := z.in(z.router, "ip", family, "rule", "show"); strings.Contains(rows, "lookup 19861") || strings.Contains(rows, "8393:") {
				t.Fatalf("owned WBD DNS selector not restored: %s", rows)
			}
			if rows := z.in(z.router, "ip", family, "route", "show", "table", "all"); strings.Contains(rows, "table 19847") || strings.Contains(rows, "table 19848") {
				t.Fatalf("owned WBD DNS table remains after detach: %s", rows)
			}
		}
		z.in(z.router, "iptables", append([]string{"-t", "mangle", "-C"}, mark...)...)
		t.Log("H3104_DETACHED_INTERFACE_RECOVERY_PRESERVES_EXTERNAL_MARK")
	})
}
