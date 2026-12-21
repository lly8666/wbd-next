//go:build windows

package windowsclient

import (
	"net/netip"
	"os"
	"testing"
)

func TestH3111WindowsSelectedUplinkIdentity(t *testing.T) {
	if n, err := WindowsUplinkIndex(""); err != nil || n != 0 {
		t.Fatalf("automatic changed: %d, %v", n, err)
	}
	if ValidateWindowsUplinkGUID("0") == nil || ValidateWindowsUplinkGUID("00000000-0000-0000-0000-000000000000") == nil {
		t.Fatal("invalid explicit adapter was accepted")
	}
	if n, err := WindowsUplinkIndex("e27c67dc-2c46-4f38-a22c-a03128bab0cb"); err == nil || n != 0 {
		t.Fatalf("unavailable explicit adapter did not fail: %d, %v", n, err)
	}
	f := map[uint32]nativeAdapterInfo{4: {interfaceIndex: 4}, 5: {interfaceIndex: 5}}
	if len(scopeWindowsIPv4Adapters(f, 0)) != 2 || len(scopeWindowsIPv4Adapters(f, 5)) != 1 ||
		scopeWindowsIPv4Adapters(f, 5)[5].interfaceIndex != 5 || len(scopeWindowsIPv4Adapters(f, 6)) != 0 {
		t.Fatal("explicit route candidates must never use another interface")
	}
}

func TestH3111WindowsSelectedUplinkLive(t *testing.T) {
	a, b := os.Getenv("WBD_H3111_NIC_A"), os.Getenv("WBD_H3111_NIC_B")
	if a == "" || b == "" {
		t.Skip("requires the two owned internal Hyper-V adapters created by CI")
	}
	first, err := WindowsUplinkIndex(a)
	if err != nil || first == 0 {
		t.Fatalf("GUID A: %d %v", first, err)
	}
	second, err := WindowsUplinkIndex(b)
	if err != nil || second == 0 || second == first {
		t.Fatalf("GUID B: %d %v", second, err)
	}
	raw, err := nativeIPv4Adapters()
	if err != nil {
		t.Fatal(err)
	}
	peer4 := netip.MustParseAddr("198.18.111.90")
	for _, x := range []struct{ pin, want uint32 }{{0, first}, {second, second}} {
		routes, e := nativeIPv4Routes(scopeWindowsIPv4Adapters(raw, x.pin), peer4, 0)
		if e != nil {
			t.Fatal(e)
		}
		got, e := selectPhysicalRoute(routes)
		if e != nil || got.interfaceIndex != x.want {
			t.Fatalf("IPv4 required %d: index %d; want %d: %v / candidates %v", x.pin, got.interfaceIndex, x.want, e, routes)
		}
	}
	peer6 := netip.MustParseAddr("fd52:5742:3111:90::9")
	best, err := SelectIPv6PhysicalRoute(peer6)
	if err != nil || best.InterfaceIndex != first {
		t.Fatalf("IPv6 default got %v: %v", best, err)
	}
	got, _, _, err := IPv6PhysicalRouteOnInterface(peer6, second)
	if err != nil || got.InterfaceIndex != second || got.Source != netip.MustParseAddr("fd52:5742:3111:2::1") {
		t.Fatalf("IPv6 pinned got %v: %v", got, err)
	}
	source, idx, err := SelectDirectIPv4SourceOnInterface(peer4, "no-owned-wintun", second)
	if err != nil || idx != second || source != netip.MustParseAddr("198.18.111.9") {
		t.Fatalf("IPv4 direct selected %s/%d: %v", source, idx, err)
	}
	t.Logf("H3111_REAL_WINDOWS_UPLINK_ROUTE_PASS automatic=%d selected=%d ipv4=PASS ipv6=PASS direct_resolver_path=PASS", first, second)
}
