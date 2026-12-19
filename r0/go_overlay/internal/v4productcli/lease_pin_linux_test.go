package v4productcli

import "testing"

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
