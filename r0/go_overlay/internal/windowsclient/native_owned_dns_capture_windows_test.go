//go:build windows

package windowsclient

import (
	"net/netip"
	"slices"
	"testing"
)

func TestH3091DedicatedDNSCapture4Parsing(t *testing.T) {
	if keys, err := ParseDedicatedDNSCapture4(""); err != nil || len(keys) != 0 {
		t.Fatalf("default: %v %v", keys, err)
	}
	two, err := ParseDedicatedDNSCapture4(" 192.168.2.53 , 192.0.2.53 ")
	if err != nil || !slices.Equal(two, []netip.Addr{netip.MustParseAddr("192.0.2.53"), netip.MustParseAddr("192.168.2.53")}) {
		t.Fatalf("canonical: %v %v", two, err)
	}
	for _, bad := range []string{"192.0.2.53,192.0.2.53", "192.0.2.53,", "127.0.0.1", "169.254.0.1", "198.19.7.1", "ff02::53", "0.0.0.0", "192.0.2.53/32", "192.0.2.53:53", "192.0.2.1,192.0.2.2,192.0.2.3,192.0.2.4,192.0.2.5"} {
		if _, err := ParseDedicatedDNSCapture4(bad); err == nil {
			t.Fatalf("accepted %q", bad)
		}
	}
}

func TestH3091DedicatedDNSCapture4ExactOwnedRoutes(t *testing.T) {
	cfg := Config{
		AdapterAlias: "WBD-h3091-test", StatePath: "owned.json",
		Lease4: netip.MustParsePrefix("10.66.0.2/32"), TunnelMTU: 1300,
		Physical:    PhysicalPath{InterfaceIndex: 11, NextHop4: netip.MustParseAddr("192.0.2.1")},
		DNSServers4: []netip.Addr{netip.MustParseAddr("192.0.2.42")},
	}
	dns := netip.MustParseAddr("192.0.2.53")
	v4 := netip.MustParseAddr("192.0.2.56")
	for _, peer := range []netip.Addr{v4, netip.MustParseAddr("fd42:4::27")} {
		for _, bad := range []netip.Addr{v4, cfg.Physical.NextHop4, cfg.DNSServers4[0], cfg.Lease4.Addr()} {
			if bad == v4 && peer != v4 {
				continue
			}
			if _, err := BuildNativeOuterNetworkPlan(cfg, peer, bad); err == nil {
				t.Fatalf("peer %v accepted collision %v", peer, bad)
			}
		}
		plan, err := BuildNativeOuterNetworkPlan(cfg, peer, dns)
		if err != nil {
			t.Fatal(err)
		}
		keys, err := n4NoWFPCompactRouteKeys(plan, 22)
		if err != nil {
			t.Fatal(err)
		}
		extra := keys[len(keys)-1]
		if extra != (NativeRouteKey{Prefix: netip.PrefixFrom(dns, 32), Interface: 22, NextHop: netip.IPv4Unspecified(), Metric: n4ExtraDNSMetric}) {
			t.Fatalf("wrong DNS route %+v", extra)
		}
		keys, err = n4NoWFPWithSyntheticTCPKey(keys, plan, netip.MustParseAddr("198.19.2.1"))
		if err != nil {
			t.Fatal(err)
		}
		keys, err = n4NoWFPAppendIPv6Capture(keys, 22)
		if err != nil {
			t.Fatal(err)
		}
		if keys[len(keys)-2].Prefix != netip.MustParsePrefix("::/1") ||
			keys[len(keys)-1].Prefix != netip.MustParsePrefix("8000::/1") {
			t.Fatal("IPv6 boundary changed")
		}
		i := len(keys) - 4
		bad := append([]NativeRouteKey(nil), keys...)
		bad[i].Interface = 11
		if n4NoWFPValidateRouteBatch(bad, 22) == nil {
			t.Fatal("accepted foreign DNS route")
		}
		bad[i] = extra
		bad[i].Prefix = netip.MustParsePrefix("192.0.2.0/24")
		if n4NoWFPValidateRouteBatch(bad, 22) == nil {
			t.Fatal("accepted broader than a single DNS address")
		}
		bad[i] = extra
		bad[i].Prefix = netip.PrefixFrom(cfg.DNSServers4[0], 32)
		if n4NoWFPValidateRouteBatch(bad, 22) == nil {
			t.Fatal("accepted duplicate primary DNS route")
		}
	}
}
