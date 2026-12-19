//go:build linux

package rootjournal

import (
	"net/netip"
	"testing"
)

func TestAppFamilyPrioritySkipAndWrap(t *testing.T) {
	var slots [appFamilyPrioritySlots]bool
	last := appFamilyPrioritySlots - 1
	if got := appFamilyFreeBase(last, slots); got != appFamilyFirstPriority+last*appFamilyPriorityWidth {
		t.Fatalf("free preferred priority: %d", got)
	}
	slots[last] = true
	slots[0] = true
	if got := appFamilyFreeBase(last, slots); got != appFamilyFirstPriority+appFamilyPriorityWidth {
		t.Fatalf("wrapped and skipped occupied slots: %d", got)
	}
	for i := range slots {
		slots[i] = true
	}
	if got := appFamilyFreeBase(last, slots); got != 0 {
		t.Fatalf("claimed occupied priority: %d", got)
	}
}

func TestAppFamilyOldJournalAndExplicitPriority(t *testing.T) {
	nonce := "0123456789abcdef0123456789abcdef"
	scope := []dnsUIDRange{{210001, 210001}}
	p := AppFamilyPlan{DNS6: []netip.Addr{netip.MustParseAddr("fd12:abc::53")}}
	old, _, err := p.rules(nonce, scope)
	if err != nil || old != appFamilyFirstPriority+appFamilyPriorityWidth*(0x0123%appFamilyPrioritySlots) {
		t.Fatal(old, err)
	}
	p.PriorityBase = appFamilyFirstPriority + appFamilyPriorityWidth
	explicit, rules, err := p.rules(nonce, scope)
	if err != nil || explicit != p.PriorityBase || len(rules) != 3 {
		t.Fatal(explicit, len(rules), err)
	}
	p.PriorityBase++
	if _, _, err := p.rules(nonce, scope); err == nil {
		t.Fatal("non-slot priority accepted")
	}
}
