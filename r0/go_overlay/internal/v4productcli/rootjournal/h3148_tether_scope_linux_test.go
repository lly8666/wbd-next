//go:build linux && !android

package rootjournal

import (
	"encoding/binary"
	"golang.org/x/sys/unix"
	"net/netip"
	"testing"
)

func TestH3148ScopedDNSInputAndLegacyRecovery(t *testing.T) {
	p := SystemDNSPlan{RelayPort: 51052, TetherDNSPortOnly: true}
	count := func(q SystemDNSPlan) int {
		n := 0
		for _, r := range q.rules() {
			if r.pref == tetherDNSInputPref {
				n++
			}
		}
		return n
	}
	if count(p) != 4 {
		t.Fatal("legacy journal no longer describes prior rules")
	}
	p.ScopedTetherInput = true
	if count(p) != 0 {
		t.Fatal("new system owner still directs marked packets globally")
	}
	a := TetherPlan{Version: 5, Slot: 1, Tun: "tun0", Downstream: "ap0", Subnet: "192.168.49.0/24", Lease: "10.66.0.128/32", DNSPort: 51053, ScopedDNSInput: true}
	if !a.valid() {
		t.Fatal("bad test plan")
	}
	for _, r := range a.scopedDNSInputRules() {
		attrs, e := parseDNSRule(r.body)
		if e != nil || string(attrs[dnsAttrIif]) != "ap0\x00" || string(attrs[dnsAttrMark]) != string(dnsU32(SystemDNSInputMark)) ||
			string(attrs[dnsAttrTable]) != string(dnsU32(systemDNSLocalTable)) || binary.NativeEndian.Uint16(attrs[dnsAttrDPort]) != 53 || binary.NativeEndian.Uint16(attrs[dnsAttrDPort][2:]) != 53 {
			t.Fatal("incorrect interface/port/mark scope", e)
		}
		if r.family == unix.AF_INET && (r.body[2] != 24 || string(attrs[2]) != string(netip.MustParseAddr("192.168.49.0").AsSlice())) {
			t.Fatal("scope includes an unrelated IPv4 source")
		}
		k, e := tetherScopedDNSKey(r.body, attrs)
		if e != nil || k != string(r.body) {
			t.Fatal("canonical rule mismatch", e)
		}
	}
	if len(a.scopedDNSInputRules()) != 4 {
		t.Fatal("missing TCP/UDP family")
	}
	a.ScopedDNSInput = false
	if len(a.scopedDNSInputRules()) != 0 {
		t.Fatal("old sharing journal acquired new rules")
	}
	a.ScopedDNSInput = true
	a.DNSPort = 0
	if a.valid() {
		t.Fatal("unused input redirect accepted")
	}
}
