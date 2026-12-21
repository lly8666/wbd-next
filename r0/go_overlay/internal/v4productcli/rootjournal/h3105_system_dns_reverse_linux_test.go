//go:build linux && !android

package rootjournal

import (
	"encoding/binary"
	"net/netip"
	"testing"

	"golang.org/x/sys/unix"
)

func TestH3105ExactRootReverseRouteOnlyForConfiguredUpstreams(t *testing.T) {
	addr := netip.MustParseAddr
	p := SystemDNSPlan{Tun: "wbdtun0", Lease: addr("10.66.0.128"),
		Physical: addr("192.0.2.53"), PhysicalSource: addr("192.0.2.2"),
		Tunnel: addr("198.18.0.53"), RelayPort: 51052, TetherDNSPortOnly: true}
	count := func(plan SystemDNSPlan) int {
		n := 0
		for _, r := range plan.rules() {
			if r.pref < systemDNSReverseTunnelPref || r.pref > 8391 {
				continue
			}
			a, err := parseDNSRule(r.body)
			if err != nil {
				t.Fatal(err)
			}
			if _, marked := a[dnsAttrMark]; marked {
				continue
			}
			n++
			if r.family != unix.AF_INET || r.body[1] != 32 || r.body[2] != 32 ||
				string(a[dnsAttrIif]) != "lo\x00" || string(a[dnsAttrUID]) != string(make([]byte, 8)) {
				t.Fatal("address/uid/loopback scope was widened")
			}
			proto, port := a[dnsAttrIPProto], a[dnsAttrDPort]
			if len(proto) != 1 || (proto[0] != unix.IPPROTO_UDP && proto[0] != unix.IPPROTO_TCP) ||
				len(port) != 4 || binary.NativeEndian.Uint16(port) != 53 ||
				binary.NativeEndian.Uint16(port[2:]) != 53 {
				t.Fatal("reverse selector can match non-DNS")
			}
			if r.pref >= 8388 {
				t.Fatal("new unmarked lookup shares a priority range with a marked sibling")
			}
			if r.pref < systemDNSReversePhysicalPref {
				if string(a[2]) != string(plan.Lease.AsSlice()) || string(a[dnsAttrDst]) != string(plan.Tunnel.AsSlice()) ||
					string(a[dnsAttrTable]) != string(dnsU32(systemDNSUpstreamTable)) || r.body[7] != 1 {
					t.Fatal("wrong tunnel resolver/lease/table")
				}
			} else if string(a[2]) != string(plan.PhysicalSource.AsSlice()) ||
				string(a[dnsAttrDst]) != string(plan.Physical.AsSlice()) ||
				string(a[dnsAttrGoto]) != string(dnsU32(8396)) || r.body[7] != dnsRuleGoto {
				t.Fatal("wrong direct resolver/source/routing window")
			}
		}
		return n
	}
	if count(p) != 0 {
		t.Fatal("a legacy journal was interpreted as containing new routes")
	}
	p.ScopedDNSReverse = true
	if count(p) != 4 {
		t.Fatal("missing IPv4 TCP/UDP reverse lookup for a configured upstream")
	}
	p.PhysicalSource = netip.Addr{}
	if count(p) != 2 {
		t.Fatal("an unknown physical source widened the exemption")
	}
	for _, g := range p.guards() {
		// The newly valid synthetic FIB lookup must not authorize actual
		// unmarked physical or tunnel DNS egress.
		found := false
		for i, v := range g.row {
			if v == "--mark" && i+1 < len(g.row) && i > 0 && g.row[i-1] == "!" &&
				g.row[i+1] == "0x10000000/0x10000000" {
				found = true
			}
		}
		if g.family == unix.AF_INET && !found {
			t.Fatal("original egress guard no longer requires the real relay mark")
		}
	}
}
