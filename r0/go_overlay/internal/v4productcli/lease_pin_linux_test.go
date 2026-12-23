package v4productcli

import (
	"encoding/hex"
	"net/netip"
	"testing"
)

func TestGameColdRetryDoesNotPinPlaceholder(t *testing.T) {
	var lease ownedIPv4LeaseState
	for generation := 1; generation <= 8; generation++ {
		if lease.keepForGeneration(true, false) {
			t.Fatalf("unauthenticated Game attempt %d pinned the placeholder", generation)
		}
	}
	if !lease.keepForGeneration(true, true) || !lease.keepForGeneration(false, true) {
		t.Fatal("a live overlap must retain the existing lease")
	}
	lease.markVerified()
	if !lease.keepForGeneration(true, false) || !lease.keepForGeneration(true, true) {
		t.Fatal("Game lost the previously verified IPv4 lease")
	}
	if lease.keepForGeneration(false, false) {
		t.Fatal("standalone Normal compatibility changed")
	}
}

func TestAutomaticPrivateLeaseReservations(t *testing.T) {
	users := map[string]string{"test-a": "fixture-a", "test-b": "fixture-b"}
	legacy := map[string]string{"test-b": "10.67.0.3/32"}
	tun := netip.MustParsePrefix("10.66.0.1/15")
	pool := netip.MustParsePrefix("10.66.128.0/17")
	idA := "010000000000000000000000000000a1"
	idB := "020000000000000000000000000000b1"
	valid := automaticClientReservationConfig{"test-a", idA, "10.67.0.42/32"}
	sibling := automaticClientReservationConfig{"test-a", idB, "10.67.0.43/32"}
	checked, err := checkAutomaticClientReservations([]automaticClientReservationConfig{valid, sibling}, users, legacy, tun, pool)
	if err != nil {
		t.Fatal(err)
	}
	for _, row := range []struct{ who, id, want string }{
		{"test-a", idA, valid.Lease4},
		{"test-a", idB, sibling.Lease4},
		{"test-b", idA, ""},
		{"test-a", "030000000000000000000000000000c1", ""},
		{"test-a", "01", ""},
	} {
		id, _ := hex.DecodeString(row.id)
		p, ok := checked.lookup(row.who, id)
		if ok != (row.want != "") || (ok && p.String() != row.want) {
			t.Fatalf("lookup(%s,%s)=%v %v, want %s", row.who, row.id, p, ok, row.want)
		}
	}
	checks := []struct{ name, key, value string }{
		{"unknown-account", "user", "unknown"},
		{"short-installation", "id", "0123"},
		{"zero-installation", "id", "00000000000000000000000000000000"},
		{"non-host-mask", "lease", "10.67.0.42/24"},
		{"public", "lease", "203.0.113.12/32"},
		{"outside-tun", "lease", "10.68.1.1/32"},
		{"server", "lease", "10.66.0.1/32"},
		{"network", "lease", "10.66.0.0/32"},
		{"broadcast", "lease", "10.67.255.255/32"},
		{"inside-auto-pool", "lease", "10.66.128.42/32"},
		{"existing-manual", "lease", "10.67.0.3/32"},
	}
	for _, row := range checks {
		t.Run(row.name, func(t *testing.T) {
			invalid := valid
			switch row.key {
			case "user":
				invalid.Username = row.value
			case "id":
				invalid.InstallationID = row.value
			case "lease":
				invalid.Lease4 = row.value
			}
			if _, err := checkAutomaticClientReservations([]automaticClientReservationConfig{invalid}, users, legacy, tun, pool); err == nil {
				t.Fatal("invalid reservation passed")
			}
		})
	}
	dupAddr := sibling
	dupAddr.Lease4 = valid.Lease4
	if _, err := checkAutomaticClientReservations([]automaticClientReservationConfig{valid, dupAddr}, users, legacy, tun, pool); err == nil {
		t.Fatal("reserved address shared by two installations")
	}
	if _, err := checkAutomaticClientReservations([]automaticClientReservationConfig{valid, valid}, users, legacy, tun, pool); err == nil {
		t.Fatal("duplicate device assignment accepted")
	}
	if _, err := checkAutomaticClientReservations([]automaticClientReservationConfig{valid}, users, legacy, tun, netip.Prefix{}); err == nil {
		t.Fatal("reservation without fallback pool accepted")
	}
	if _, ok := (automaticClientReservations(nil)).lookup("test-a", make([]byte, 16)); ok {
		t.Fatal("missing reservations changed old behavior")
	}
}

func TestExpectedClientLease4Selection(t *testing.T) {
	fixed := netip.MustParseAddr("10.67.0.42")
	ordinary := netip.MustParseAddr("10.66.128.12")
	for _, raw := range []string{"10.67.0.42", " 10.67.0.42/32 "} {
		a, err := parseExpectedClientLease4(raw)
		if err != nil || a != fixed {
			t.Fatalf("fixed IPv4: got %s, %v", a, err)
		}
		if err := expectedClientLease4Matches(a, fixed); err != nil {
			t.Fatal(err)
		}
		if err := expectedClientLease4Matches(a, ordinary); err == nil {
			t.Fatal("different authenticated address was accepted as the fixed lease")
		}
	}
	automatic, err := parseExpectedClientLease4(" ")
	if err != nil || automatic.IsValid() || expectedClientLease4Matches(automatic, ordinary) != nil {
		t.Fatal("blank must keep existing automatic assignment")
	}
	for _, value := range []string{"10.67.0.42/24", "10.067.0.42", "10.67.0.42/32/32",
		"2001:db8::1", "203.0.113.42", "127.0.0.1", "private-lan.test"} {
		if _, err := parseExpectedClientLease4(value); err == nil {
			t.Fatalf("invalid fixed IPv4 accepted: %s", value)
		}
	}
}
