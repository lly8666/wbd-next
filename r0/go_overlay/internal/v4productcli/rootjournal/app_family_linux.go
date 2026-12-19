//go:build linux

package rootjournal

import (
	"encoding/binary"
	"encoding/hex"
	"errors"
	"log"
	"net/netip"

	"golang.org/x/sys/unix"
)

const (
	appFamilyFirstPriority = uint32(8400)
	appFamilyPrioritySlots = uint32(190)
	appFamilyPriorityWidth = uint32(3)
)

type AppFamilyPlan struct {
	DNS6 []netip.Addr `json:"dns6,omitempty"`
	// Old journals omit this field and still decode to their nonce-derived slot.
	PriorityBase uint32 `json:"priority_base,omitempty"`
}

func appFamilyFreeBase(preferred uint32, occupied [appFamilyPrioritySlots]bool) uint32 {
	for i := uint32(0); i < appFamilyPrioritySlots; i++ {
		slot := (preferred + i) % appFamilyPrioritySlots
		if !occupied[slot] {
			return appFamilyFirstPriority + slot*appFamilyPriorityWidth
		}
	}
	return 0
}

// The Android resolver checks family usability via a UDP connect without
// sending a packet. OUTPUT alone cannot influence that lookup. Leave lo
// (local table at pref 0) and advertised resolvers reachable until OUTPUT.
// A mark change may trigger a second lookup with no transport ports.
// The mandatory OUTPUT guard still rejects every nonlocal app IPv6 send.
func (plan *AppFamilyPlan) rules(nonce string, scope []dnsUIDRange) (uint32, [][]byte, error) {
	id, err := hex.DecodeString(nonce)
	if err != nil || len(id) != 16 || len(scope) == 0 || len(scope) > AllMaxRules {
		return 0, nil, errors.New("invalid app family scope")
	}
	base := plan.PriorityBase
	if base == 0 {
		base = appFamilyFirstPriority + appFamilyPriorityWidth*(uint32(binary.BigEndian.Uint16(id))%appFamilyPrioritySlots)
	}
	if shift := base - appFamilyFirstPriority; shift >= appFamilyPriorityWidth*appFamilyPrioritySlots || shift%appFamilyPriorityWidth != 0 {
		return 0, nil, errors.New("invalid app family priority")
	}
	var rules [][]byte
	add := func(pref uint32, action byte, a dnsRule) {
		a[dnsAttrIif] = []byte("lo\x00")
		a[dnsAttrOrigin] = []byte{197}
		a[dnsAttrPriority] = dnsU32(pref)
		b := dnsRuleBody(action, 0, a)
		b[0] = unix.AF_INET6
		if a[dnsAttrDst] != nil {
			b[1] = 128
		}
		rules = append(rules, b)
	}
	if len(plan.DNS6) > 4 {
		return 0, nil, errors.New("invalid family DNS count")
	}
	if len(plan.DNS6) > 0 {
		add(base+2, dnsRuleNop, dnsRule{})
		for _, addr := range plan.DNS6 {
			if !addr.Is6() || addr.Is4In6() || addr.Zone() != "" || addr.IsUnspecified() || addr.IsMulticast() || addr.IsLoopback() {
				return 0, nil, errors.New("invalid family DNS address")
			}
			add(base, dnsRuleGoto, dnsRule{dnsAttrGoto: dnsU32(base + 2), dnsAttrDst: addr.AsSlice()})
		}
	}
	const unreachable = 7 // FR_ACT_UNREACHABLE
	for _, u := range scope {
		if u.first <= 0 || u.last < u.first {
			return 0, nil, errors.New("invalid app family UID")
		}
		add(base+1, unreachable, dnsRule{dnsAttrUID: binary.NativeEndian.AppendUint32(dnsU32(uint32(u.first)), uint32(u.last))})
	}
	return base, rules, nil
}

func (plan *AppFamilyPlan) change(nonce string, scope []dnsUIDRange, action dnsRuleAction) error {
	base, rules, err := plan.rules(nonce, scope)
	if err != nil {
		return err
	}
	n, err := openDNSNetlink()
	if err != nil {
		return err
	}
	defer unix.Close(n.fd)
	expected := map[string]bool{}
	for _, b := range rules {
		expected[string(b)] = true
	}
	read := func() (dnsRuleState, error) {
		state := dnsRuleState{found: map[string]bool{}}
		header := dnsRuleBody(0, 0, nil)
		header[0] = unix.AF_INET6
		err := n.request(unix.RTM_GETRULE, unix.NLM_F_DUMP, header, func(data []byte) error {
			a, e := parseDNSRule(data)
			if e != nil {
				return e
			}
			p := a[dnsAttrPriority]
			if data[0] != unix.AF_INET6 || len(p) != 4 || binary.NativeEndian.Uint32(p)-base > 2 {
				return nil
			}
			// Check AF_INET6 above, then reuse dump-default normalization.
			h := append([]byte(nil), data[:12]...)
			h[0] = unix.AF_INET
			k, unresolved := dnsRuleKey(h, a)
			if unresolved || k == "" {
				state.foreign = true
				return nil
			}
			key := string([]byte{unix.AF_INET6}) + k[1:]
			if !expected[key] {
				state.foreign = true
				return nil
			}
			if state.found[key] {
				state.duplicate = true
			}
			state.found[key] = true
			return nil
		})
		return state, err
	}
	s, err := read()
	if err != nil {
		return err
	}
	if s.duplicate || (action != dnsRemove && (s.foreign || len(s.found) > 0)) {
		return errors.New("app family priority occupied")
	}
	if action == dnsRequireEmpty {
		return nil
	}
	if action == dnsApply {
		for _, rule := range rules {
			if err = n.request(unix.RTM_NEWRULE, unix.NLM_F_ACK|unix.NLM_F_CREATE|unix.NLM_F_EXCL, rule, nil); err != nil {
				return err
			}
		}
		s, err = read()
		if err != nil || s.foreign || s.duplicate || len(s.found) != len(rules) {
			return errors.Join(errors.New("app family readback mismatch"), err)
		}
		return nil
	}
	// Remove only an exact receipt match, also after a partial write.
	for i := len(rules) - 1; i >= 0; i-- {
		if s.found[string(rules[i])] {
			if err = n.request(unix.RTM_DELRULE, unix.NLM_F_ACK, rules[i], nil); err != nil {
				return err
			}
		}
	}
	s, err = read()
	if err != nil || len(s.found) != 0 {
		return errors.Join(errors.New("app family cleanup mismatch"), err)
	}
	return nil
}

// Reserve by inspection before writing the owner journal. One dump classifies
// all slots, so a foreign rule at the initial slot does not arbitrarily disable
// early IPv6 failure for a session. enable() still checks the exact chosen slot
// before writing anything, and only exact journal-owned rules are removed.
func (plan *AppFamilyPlan) choosePriority(nonce string, scope []dnsUIDRange) error {
	if plan.PriorityBase != 0 {
		return plan.change(nonce, scope, dnsRequireEmpty)
	}
	preferred, _, err := plan.rules(nonce, scope)
	if err != nil {
		return err
	}
	n, err := openDNSNetlink()
	if err != nil {
		return err
	}
	defer unix.Close(n.fd)
	var occupied [appFamilyPrioritySlots]bool
	header := dnsRuleBody(0, 0, nil)
	header[0] = unix.AF_INET6
	err = n.request(unix.RTM_GETRULE, unix.NLM_F_DUMP, header, func(data []byte) error {
		a, e := parseDNSRule(data)
		if e != nil {
			return e
		}
		p := a[dnsAttrPriority]
		if data[0] == unix.AF_INET6 && len(p) == 4 {
			shift := binary.NativeEndian.Uint32(p) - appFamilyFirstPriority
			if shift < appFamilyPriorityWidth*appFamilyPrioritySlots {
				occupied[shift/appFamilyPriorityWidth] = true
			}
		}
		return nil
	})
	if err != nil {
		return err
	}
	base := appFamilyFreeBase((preferred-appFamilyFirstPriority)/appFamilyPriorityWidth, occupied)
	if base == 0 {
		return errors.New("no free app family priority")
	}
	plan.PriorityBase = base
	return nil
}

func (plan *AppFamilyPlan) available(nonce string, scope []dnsUIDRange) bool {
	if plan.choosePriority(nonce, scope) != nil {
		log.Print("V4_PUBLIC_ANDROID_APP_FAMILY_FALLBACK")
		return false
	}
	return true
}

func (plan *AppFamilyPlan) enable(nonce string, scope []dnsUIDRange) error {
	if err := plan.change(nonce, scope, dnsApply); err != nil {
		if undo := plan.change(nonce, scope, dnsRemove); undo != nil {
			return errors.Join(err, undo)
		}
		log.Print("V4_PUBLIC_ANDROID_APP_FAMILY_FALLBACK")
		return nil
	}
	log.Print("V4_PUBLIC_ANDROID_APP_FAMILY_READY")
	return nil
}
