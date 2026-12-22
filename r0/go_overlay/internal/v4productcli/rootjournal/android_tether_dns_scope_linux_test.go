//go:build linux && !android

package rootjournal

import (
	"encoding/binary"
	"net/netip"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
)

// The old journal may include tunnel-only or split DNS. It must never gain
// exceptions or additional owner guards when an interrupted session is restored.
func TestTetherForwarderDNSRules(t *testing.T) {
	p := SystemDNSPlan{Tunnel: netip.MustParseAddr("198.18.0.53"), RelayPort: 51052, TetherDNSPortOnly: true, ScopedDNSReverse: true}
	for _, separate := range []bool{false, true} {
		p.SeparateTetherForwarder = separate
		n := 0
		for _, r := range p.rules() {
			if r.pref >= systemDNSReverseTunnelPref {
				continue
			}
			n++
			a, e := parseDNSRule(r.body)
			if e != nil || len(a[dnsAttrUID]) != 8 || binary.NativeEndian.Uint32(a[dnsAttrUID]) != 1052 ||
				binary.NativeEndian.Uint32(a[dnsAttrUID][4:]) != 1052 || string(a[dnsAttrIif]) != "lo\x00" ||
				string(a[dnsAttrGoto]) != string(dnsU32(8396)) || string(a[dnsAttrMask]) != string(dnsU32(0x30000)) ||
				string(a[dnsAttrMark]) != string(dnsU32(0x30000)) ||
				binary.NativeEndian.Uint16(a[dnsAttrDPort]) != 53 || binary.NativeEndian.Uint16(a[dnsAttrDPort][2:]) != 53 {
				t.Fatal("unexpected DNS scope")
			}
		}
		if (!separate && (n != 0 || len(p.guards()) != 4)) || (separate && (n != 4 || len(p.guards()) != 8)) {
			t.Fatalf("scope %t rules %d", separate, n)
		}
	}
}

// Run the actual netlink/firewall owner only inside a disposable netns.
// No externally reachable server or actual device configuration is used.
func TestTetherForwarderDNSNetns(t *testing.T) {
	if os.Getenv("WBD_DNS_NETNS") != "1" {
		t.Skip("run with unshare -n")
	}
	if os.Getenv("WBD_DNS_CHILD") != "1" {
		sub := exec.Command("unshare", "-n", os.Args[0], "-test.run=^TestTetherForwarderDNSNetns$", "-test.v")
		sub.Env = append(os.Environ(), "WBD_DNS_CHILD=1")
		if b, e := sub.CombinedOutput(); e != nil {
			t.Fatalf("%s %v", b, e)
		}
		return
	}
	run := func(tool string, args ...string) (string, error) {
		b, e := exec.Command(tool, args...).CombinedOutput()
		if e != nil {
			t.Log(tool, args, string(b))
		}
		return string(b), e
	}
	ip := func(a ...string) (string, error) { return run("ip", a...) }
	fw := func(a ...string) (string, error) {
		if a[0] == DNS6Tool {
			return run("ip6tables-legacy", a[1:]...)
		}
		return run("iptables-legacy", a...)
	}
	for _, cmd := range []string{"link set lo up", "link add lab0 type dummy", "link set lab0 up", "addr add 192.0.2.1/24 dev lab0", "route add 192.0.2.0/24 dev lab0 table 1042", "-6 addr add fd42:16::1/64 dev lab0 nodad", "link add wbdtun0 type dummy", "link set wbdtun0 up", "addr add 10.66.0.128/32 dev wbdtun0"} {
		if _, e := ip(strings.Fields(cmd)...); e != nil {
			t.Fatal(e)
		}
	}
	for _, port53 := range []bool{false, true} {
		path := filepath.Join(t.TempDir(), "owner", "route-journal.json")
		plan := SystemDNSPlan{Tun: "wbdtun0", Lease: netip.MustParseAddr("10.66.0.128"), Tunnel: netip.MustParseAddr("198.18.0.53"), RelayPort: 51052,
			StockIPv4Reverse: []SystemDNSStockReverse{{Local:netip.MustParseAddr("192.0.2.1"),Upstream:netip.MustParseAddr("192.0.2.53"),Table:1042}}}
		if port53 {
			plan.CarrierPeer = netip.MustParseAddr("fd42:16::2")
			plan.CarrierLocal = netip.MustParseAddr("fd42:16::1")
		}
		owner, e := StartSystemDNS(ip, fw, path, plan)
		if e != nil {
			t.Fatal(port53, e)
		}
		for _, dst := range []string{"192.0.2.53", "fd42:16::53"} {
			for _, proto := range []string{"tcp", "udp"} {
				for _, tc := range [][3]string{{"1052", "0xf0064", "lab0"}, {"1052", "0", "lo"}, {"1052", "0x10000", "lo"}, {"0", "0xf0064", "lo"}, {"1051", "0xf0064", "lo"}, {"10001", "0xf0064", "lo"}} {
					v, e := ip("route", "get", dst, "mark", tc[1], "uid", tc[0], "ipproto", proto, "dport", "53")
					if e != nil || !strings.Contains(v, "dev "+tc[2]+" ") {
						t.Fatalf("%s %s %v got %q: %v", dst, proto, tc, v, e)
					}
				}
			}
		}
		for _, proto := range []string{"udp", "tcp"} {
			for _, tc := range [][4]string{{"192.0.2.53","0","0","lab0"},{"192.0.2.53","1051","0","lo"},{"192.0.2.53","0","0xf0064","lo"},{"192.0.2.54","0","0","lo"}} {
				v, err := ip("-4","route","get",tc[0],"from","192.0.2.1","uid",tc[1],"mark",tc[2],"ipproto",proto,"dport","53")
				if err!=nil || !strings.Contains(v,"dev "+tc[3]+" ") { t.Fatalf("stock reverse selector %v: %q %v",tc,v,err) }
			}
		}
		if e = owner.Stop(); e != nil {
			t.Fatal(e)
		}
		if e = owner.Stop(); e != nil {
			t.Fatal(e)
		}
	}
}
