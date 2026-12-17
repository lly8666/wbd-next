//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"net"
	"net/netip"
	"os"
	"os/exec"
	"testing"
)

func TestStockAndroidRouteReadback(t *testing.T) {
	lookup := func(name string) (*net.Interface, error) { return &net.Interface{Name: name, Index: 8, MTU: 1500}, nil }
	cases := []struct {
		peer, text string
		mtu        int
		good       bool
	}{
		{"10.248.79.2", "10.248.79.2 dev wlan0 src 10.248.79.3 mark 0x10065 uid 0 \\    cache", 1500, true},
		// Captured from the authorized stock AOSP guest: its -j route
		// command produces this plain text including the named netd table.
		{"10.0.2.2", "10.0.2.2 dev wlan0 table wlan0 src 10.0.2.16 uid 0 \n    cache ", 1500, true},
		{"10.248.79.2", "10.248.79.2 dev wlan0 src 10.248.79.3\n    cache mtu 1348", 1348, true},
		{"10.248.79.2", "10.248.79.2 dev wlan0 src 10.248.79.3\n    cache mtu lock 1368", 1368, true},
		{"fd42:30::2", "fd42:30::2 from :: via fe80::1 dev wlan0 src fd42:30::3 metric 1024\n    cache", 1500, true},
		{"fd42:30::2", "fd42:30::2 dev wlan0 src fd42:30::3 mtu 1279", 0, false},
		{"10.248.79.2", "10.248.79.8 dev wlan0 src 10.248.79.3", 0, false},
		{"10.248.79.2", "10.248.79.2 dev wlan0 src 10.248.79.3\n10.248.79.2 dev eth0 src 10.248.79.3", 0, false},
		{"10.248.79.2", "10.248.79.2 dev wlan0 dev eth0 src 10.248.79.3", 0, false},
		{"10.248.79.2", "10.248.79.2 dev wbdv40 src 10.248.79.3", 0, false},
		{"10.248.79.2", "local 10.248.79.2 dev lo src 10.248.79.2", 0, false},
	}
	for _, tt := range cases {
		p, e := parseAndroidRouteText([]byte(tt.text), netip.MustParseAddr(tt.peer), "wbdv40", lookup)
		if tt.good && (e != nil || p.mtu != tt.mtu || p.iface != "wlan0" || p.ifindex != 8) {
			t.Fatalf("%q => %+v %v", tt.text, p, e)
		}
		if !tt.good && e == nil {
			t.Fatalf("accepted ambiguous/unusable route %q", tt.text)
		}
	}
}

func TestStockAndroidFormatRealKernelPath(t *testing.T) {
	if os.Getenv("WBD_ANDROID_OWNED_NETNS_TEST") != "1" {
		t.Skip("isolated network namespace only")
	}
	me, e := os.Readlink("/proc/self/ns/net")
	if e != nil {
		t.Fatal(e)
	}
	init, e := os.Readlink("/proc/1/ns/net")
	if e != nil || me == init {
		t.Fatal("requires distinct network namespace")
	}
	for _, x := range []struct{ peer, family string }{
		{"192.0.2.53", "-4"}, {"fd73:12::53", "-6"},
	} {
		b, e := exec.Command("ip", "-o", x.family, "route", "get", x.peer, "mark", "0x10065").CombinedOutput()
		if e != nil {
			t.Fatalf("kernel lookup: %s %v", b, e)
		}
		got, e := parseAndroidRouteText(b, netip.MustParseAddr(x.peer), "wbdv40", net.InterfaceByName)
		if e != nil || got.iface != "wbdunder0" || got.mtu != 1320 {
			t.Fatalf("real typed path: %+v %v (%s)", got, e, b)
		}
	}
}
