//go:build linux

package rootjournal

import (
	"bytes"
	"encoding/binary"
	"net/netip"
	"testing"

	"golang.org/x/sys/unix"
)

func TestSystemLocalDNSRulesStayInsideOwnedRange(t *testing.T) {
	plan := &SystemLocalDNS{NetID: 42, Resolvers: []netip.Addr{netip.MustParseAddr("192.0.2.53")}}
	if !plan.valid() {
		t.Fatal("invalid valid resolver configuration")
	}
	for _, scope := range [][]dnsUIDRange{dnsUIDs(10123), dnsUIDs(10123, 10125), (AllAppPlan{ExcludedAppIDs: []int{10124, 10126}}).dnsRanges()} {
		target, rules := plan.rules(scope)
		if target != uint32(Priority+len(scope)) || len(rules) != 1+2*len(scope) {
			t.Fatalf("scope=%d target=%d rules=%d", len(scope), target, len(rules))
		}
		for i, body := range rules {
			a, err := parseDNSRule(body)
			if err != nil || !bytes.Equal(a[dnsAttrIif], []byte{'l', 'o', 0}) || !bytes.Equal(a[dnsAttrOrigin], []byte{dnsOriginProtocol}) {
				t.Fatalf("rule %d attrs=%v err=%v", i, a, err)
			}
			if i == 0 {
				if body[7] != dnsRuleNop || binary.NativeEndian.Uint32(a[dnsAttrPriority]) != target || a[dnsAttrDst] != nil {
					t.Fatal("anchor is not the immediately adjacent no-op")
				}
				continue
			}
			r := scope[(i-1)/2]
			proto := byte(unix.IPPROTO_UDP)
			if i%2 == 0 {
				proto = unix.IPPROTO_TCP
			}
			if body[1] != 32 || body[7] != dnsRuleGoto ||
				binary.NativeEndian.Uint32(a[dnsAttrPriority]) != dnsSkipPref ||
				binary.NativeEndian.Uint32(a[dnsAttrGoto]) != target ||
				binary.NativeEndian.Uint32(a[dnsAttrMark]) != 42 ||
				binary.NativeEndian.Uint32(a[dnsAttrMask]) != 0xffff ||
				binary.NativeEndian.Uint32(a[dnsAttrUID]) != uint32(r.first) ||
				binary.NativeEndian.Uint32(a[dnsAttrUID][4:]) != uint32(r.last) ||
				!bytes.Equal(a[dnsAttrDst], []byte{192, 0, 2, 53}) ||
				!bytes.Equal(a[dnsAttrIPProto], []byte{proto}) ||
				binary.NativeEndian.Uint16(a[dnsAttrDPort]) != 53 ||
				binary.NativeEndian.Uint16(a[dnsAttrDPort][2:]) != 53 {
				t.Fatalf("invalid DNS rule %d: %x", i, body)
			}
		}
	}
}

func TestSystemLocalDNSKernelReadbackOnlyOwnExactRules(t *testing.T) {
	p := &SystemLocalDNS{NetID: 42, Resolvers: []netip.Addr{netip.MustParseAddr("192.0.2.53")}}
	target, rules := p.rules(dnsUIDs(10123))
	expected := map[string]bool{string(rules[0]): true, string(rules[1]): true, string(rules[2]): true}
	state := dnsRuleState{found: make(map[string]bool)}
	a, err := parseDNSRule(rules[1])
	if err != nil {
		t.Fatal(err)
	}
	a[dnsAttrTable] = dnsU32(0)
	a[dnsAttrSuppress] = dnsU32(^uint32(0))
	wire := dnsRuleBody(dnsRuleGoto, 32, a)
	if err := state.record(wire, target, expected); err != nil || !state.found[string(rules[1])] || state.foreign || state.duplicate || state.unresolved {
		t.Fatalf("correct kernel dump not owned: %+v %v", state, err)
	}
	if err := state.record(wire, target, expected); err != nil || !state.duplicate {
		t.Fatal("duplicate owned tuple must not be deleted by recovery")
	}

	state = dnsRuleState{found: make(map[string]bool)}
	a[dnsAttrDPort] = binary.NativeEndian.AppendUint16(binary.NativeEndian.AppendUint16(nil, 853), 853)
	foreign := dnsRuleBody(dnsRuleGoto, 32, a)
	if err := state.record(foreign, target, expected); err != nil || !state.foreign || len(state.found) != 0 {
		t.Fatal("different destination port was identified as our rule")
	}
	const otherPriority = Priority + 100
	unrelated := dnsRuleBody(8, 32, dnsRule{dnsAttrPriority: dnsU32(otherPriority)})
	if err := state.record(unrelated, target, expected); err != nil || len(state.found) != 0 {
		t.Fatal("foreign later policy was processed as an owned entry")
	}
	if _, err := parseDNSRule(wire[:len(wire)-1]); err == nil {
		t.Fatal("invalid attribute framing accepted")
	}
}

func TestGroupRuleReadbackKeepsDNSAnchorSeparate(t *testing.T) {
	p := GroupPlan{UIDs: []int{10123, 10125}, LocalDNS: &SystemLocalDNS{NetID: 42, Resolvers: []netip.Addr{netip.MustParseAddr("192.0.2.53")}}}
	base := "9600: from all uidrange 10123-10123 lookup 19842\n9601: from all uidrange 10125-10125 lookup 19842\n"
	for _, optionalProto := range []string{"", " proto 196"} {
		readback := base + "9602: from all iif lo nop" + optionalProto + "\n"
		got, err := groupRuleState(readback, p)
		if err != nil || !allRules(got) {
			t.Fatalf("group lost its ordinary exact UID rules: %v %v", got, err)
		}
		if _, err := groupRuleState(readback+"9602: from all lookup 123\n", p); err == nil {
			t.Fatal("accepted a foreign row in the reserved group window")
		}
	}
	p.LocalDNS = nil
	if _, err := groupRuleState(base+"9602: from all iif lo nop\n", p); err == nil {
		t.Fatal("accepted a DNS anchor without this route journal's DNS plan")
	}
}
