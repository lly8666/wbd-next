//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"net/netip"
	"reflect"
	"testing"
)

func TestAndroidSystemLocalDNSSnapshot(t *testing.T) {
	got, err := parseAndroidSystemLocalDNS("192.168.1.9,192.168.1.1,192.168.1.9")
	want := []netip.Addr{netip.MustParseAddr("192.168.1.1"), netip.MustParseAddr("192.168.1.9")}
	if err != nil || !reflect.DeepEqual(got, want) {
		t.Fatalf("snapshot=%v err=%v", got, err)
	}
	for _, bad := range []string{"0.0.0.0", "127.0.0.1", "224.0.0.1", "::ffff:192.168.1.1", "192.168.1.1:53", " 192.168.1.1", "1.1.1.1,", "1.1.1.1,2.2.2.2,3.3.3.3,4.4.4.4,5.5.5.5"} {
		if _, err := parseAndroidSystemLocalDNS(bad); err == nil {
			t.Errorf("accepted invalid snapshot %q", bad)
		}
	}
	noScope := androidRootOptions{handle: 1, systemLocalDNSText: "192.168.1.1"}
	if err := noScope.validate(); err == nil {
		t.Fatal("accepted DNS input without an owned UID scope")
	}
}
