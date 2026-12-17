//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"net"
	"net/netip"
	"strings"
	"testing"
)

func TestFullConeScopedKernelRules(t *testing.T) {
	p := netip.MustParsePrefix("10.66.0.0/24")
	addr := netip.MustParseAddr("192.0.2.1")
	got := fullConeRules("wbd_fc_test", "wbdv40", "wan0", p, addr, 34565)
	for _, want := range []string{
		"table ip wbd_fc_test",
		"iifname \"wbdv40\" oifname \"wan0\" ip saddr 10.66.0.0/24 ip protocol udp",
		"ip saddr . udp sport != @known queue num 34565",
		"update @active { ip saddr . udp sport }",
		"udp sport set ip saddr . udp sport map @external ip saddr set 192.0.2.1",
		"iifname \"wan0\" ip daddr 192.0.2.1 udp dport @external_ports",
		"ip daddr . udp dport != @active drop",
		"timeout 120s",
	} {
		if !strings.Contains(got, want) {
			t.Fatalf("missing %q in %s", want, got)
		}
	}
	if strings.Contains(got, "bypass") || strings.Contains(got, "flush") || strings.Contains(got, "table ip6") {
		t.Fatalf("program escaped owned IPv4 UDP scope: %s", got)
	}
}

func TestFullConeOwnershipElements(t *testing.T) {
	source := netip.MustParseAddrPort("10.66.0.2:4567")
	add := fullConeElementScript("wbd_fc_test", source, 31026, true)
	remove := fullConeElementScript("wbd_fc_test", source, 31026, false)
	for _, want := range []string{
		"known { 10.66.0.2 . 4567 }",
		"external { 10.66.0.2 . 4567 : 31026 }",
		"external_ports { 31026 }",
		"inside_addr { 31026 : 10.66.0.2 }",
		"inside_port { 31026 : 4567 }",
	} {
		if !strings.Contains(add, want) {
			t.Fatalf("missing owned element %q in %s", want, add)
		}
	}
	if strings.Count(remove, "delete element ip wbd_fc_test") != 5 || strings.Contains(remove, "flush") {
		t.Fatalf("incorrect scoped removal: %s", remove)
	}
}

func TestFullConeActiveNftJSON(t *testing.T) {
	got, err := fullConeActive([]byte("{\"nftables\":[{\"metainfo\":{}},{\"set\":{\"name\":\"active\",\"elem\":[{\"elem\":{\"val\":{\"concat\":[\"10.66.0.2\",4567]},\"expires\":118921}},{\"concat\":[\"10.66.0.3\",4567]}]}}]}"))
	if err != nil || len(got) != 2 || !got[netip.MustParseAddrPort("10.66.0.2:4567")] || !got[netip.MustParseAddrPort("10.66.0.3:4567")] {
		t.Fatalf("got %v: %v", got, err)
	}
	empty, err := fullConeActive([]byte("{\"nftables\":[{\"set\":{\"name\":\"active\"}}]}"))
	if err != nil || len(empty) != 0 {
		t.Fatalf("empty: %v %v", empty, err)
	}
	if _, err = fullConeActive([]byte("{\"nftables\":[{\"set\":{\"name\":\"unrelated\"}}]}")); err == nil {
		t.Fatal("missing active set must not expire live mappings")
	}
}

func TestFullConeExplicitOffKeepsLegacyMasquerade(t *testing.T) {
	cfg := config{role: "server", tunCIDR: "10.66.0.1/24", tunName: "wbdv40", rawInterface: "wan0"}
	off, e := linuxMasqueradeRule(cfg, "wbd-v4-test")
	if e != nil || strings.Join(off, " ") != "-s 10.66.0.0/24 -o wan0 -m comment --comment wbd-v4-test -j MASQUERADE" {
		t.Fatalf("default: %v %v", off, e)
	}
	cfg.fullCone = true
	on, e := linuxMasqueradeRule(cfg, "wbd-v4-test")
	if e != nil || strings.Join(on, " ") != "-s 10.66.0.0/24 -o wan0 -m comment --comment wbd-v4-test ! -p udp -j MASQUERADE" {
		t.Fatalf("Full Cone: %v %v", on, e)
	}
}

func TestFullConeServerEgressAvailability(t *testing.T) {
	addresses := func(values ...string) []net.Addr {
		var out []net.Addr
		for _, raw := range values {
			ip, network, err := net.ParseCIDR(raw)
			if err != nil {
				t.Fatal(err)
			}
			network.IP = ip
			out = append(out, network)
		}
		return out
	}
	v6 := addresses("2001:db8::4/64", "fe80::2/64")
	dual := addresses("2001:db8::4/64", "192.0.2.91/24", "192.0.2.10/24")
	for _, tc := range []struct {
		name              string
		cfg               config
		addresses         []net.Addr
		want              netip.Addr
		remainsOn, errors bool
	}{
		{"default v6 without v4", config{role: "server", fullCone: true}, v6, netip.Addr{}, false, false},
		{"explicit request without v4", config{role: "server", fullCone: true, fullConeExplicit: true}, v6, netip.Addr{}, true, true},
		{"explicit off remains off", config{role: "server", fullConeExplicit: true}, dual, netip.Addr{}, false, false},
		{"auto primary v4", config{role: "server", fullCone: true}, dual, netip.MustParseAddr("192.0.2.91"), true, false},
		{"v6 listener retains v4 NAT", config{role: "server", fullCone: true, localIP: netip.MustParseAddr("2001:db8::4")}, dual, netip.MustParseAddr("192.0.2.91"), true, false},
		{"explicit v4 retained", config{role: "server", fullCone: true, localIP: netip.MustParseAddr("192.0.2.10")}, dual, netip.MustParseAddr("192.0.2.10"), true, false},
	} {
		t.Run(tc.name, func(t *testing.T) {
			got, e := configureServerFullCone(&tc.cfg, tc.addresses)
			if got != tc.want || tc.cfg.fullCone != tc.remainsOn || (e != nil) != tc.errors {
				t.Fatalf("got %s/%t err=%v want %s/%t error=%t", got, tc.cfg.fullCone, e, tc.want, tc.remainsOn, tc.errors)
			}
		})
	}
}
