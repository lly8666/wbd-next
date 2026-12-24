//go:build linux

package rootjournal

import (
	"encoding/binary"
	"errors"
	"net/netip"

	"golang.org/x/sys/unix"
)

const tetherDNSInputPref = 8393

// The local DNS table belongs to the system DNS owner; only the selectors
// for an actual sharing interface belong to this live sharing journal.
// The system owner is started first and removed after all sharing owners.
func (p TetherPlan) scopedDNSInputRules() []systemDNSRule {
	if !p.ScopedDNSInput {
		return nil
	}
	subnet := netip.MustParsePrefix(p.Subnet)
	port := binary.NativeEndian.AppendUint16(binary.NativeEndian.AppendUint16(nil, 53), 53)
	mark := dnsU32(SystemDNSInputMark)
	out := make([]systemDNSRule, 0, 4)
	for _, family := range []byte{unix.AF_INET, unix.AF_INET6} {
		for _, proto := range []byte{unix.IPPROTO_UDP, unix.IPPROTO_TCP} {
			a := dnsRule{
				dnsAttrPriority: dnsU32(tetherDNSInputPref),
				dnsAttrOrigin:   {dnsOriginProtocol},
				dnsAttrIif:      append([]byte(p.Downstream), 0),
				dnsAttrMark:     mark, dnsAttrMask: mark,
				dnsAttrTable:   dnsU32(systemDNSLocalTable),
				dnsAttrIPProto: {proto}, dnsAttrDPort: port,
			}
			if family == unix.AF_INET {
				a[2] = subnet.Addr().AsSlice()
			}
			b := dnsRuleBody(1, 0, a)
			b[0] = family
			if family == unix.AF_INET {
				b[2] = byte(subnet.Bits())
			}
			out = append(out, systemDNSRule{tetherDNSInputPref, family, b})
		}
	}
	return out
}

// Reuse the same exact attribute normalization as the system DNS owner.
// An ingress interface can disappear before recovery; the rule's detached
// flag describes that interface state, not a different owned selector.
func tetherScopedDNSKey(b []byte, a dnsRule) (string, error) {
	h := append([]byte(nil), b...)
	f, bits := h[0], h[2]
	if (f != unix.AF_INET && f != unix.AF_INET6) || (f == unix.AF_INET && bits > 32) || (f == unix.AF_INET6 && bits != 0) {
		return "", errors.New("invalid sharing DNS source prefix")
	}
	h[0], h[2] = unix.AF_INET, 0
	binary.NativeEndian.PutUint32(h[8:12], binary.NativeEndian.Uint32(h[8:12])&^uint32(dnsRuleUnresolved))
	key, e := managedRuleKey(h, a)
	if e != nil {
		return "", e
	}
	x := []byte(key)
	x[0], x[2] = f, bits
	return string(x), nil
}

func tetherScopedDNSInputState(p TetherPlan) (map[string]bool, error) {
	found := map[string]bool{}
	rules := p.scopedDNSInputRules()
	if len(rules) == 0 {
		return found, nil
	}
	expect := map[string]bool{}
	for _, r := range rules {
		expect[string(r.body)] = true
	}
	n, e := openDNSNetlink()
	if e != nil {
		return nil, e
	}
	defer unix.Close(n.fd)
	for _, family := range []byte{unix.AF_INET, unix.AF_INET6} {
		req := dnsRuleBody(0, 0, nil)
		req[0] = family
		if e = n.request(unix.RTM_GETRULE, unix.NLM_F_DUMP, req, func(b []byte) error {
			a, e := parseDNSRule(b)
			if e != nil {
				return e
			}
			if pref := a[dnsAttrPriority]; len(pref) != 4 || binary.NativeEndian.Uint32(pref) != tetherDNSInputPref || string(a[dnsAttrIif]) != p.Downstream+"\x00" {
				return nil
			}
			if b[0] != family {
				return errors.New("wrong sharing DNS family")
			}
			key, e := tetherScopedDNSKey(b, a)
			if e != nil {
				return e
			}
			if !expect[key] || found[key] {
				return errors.New("foreign sharing DNS input selector")
			}
			found[key] = true
			return nil
		}); e != nil {
			return nil, e
		}
	}
	return found, nil
}

func changeTetherScopedDNSInput(p TetherPlan, add bool) error {
	rules := p.scopedDNSInputRules()
	if len(rules) == 0 {
		return nil
	}
	found, e := tetherScopedDNSInputState(p)
	if e != nil {
		return e
	}
	n, e := openDNSNetlink()
	if e != nil {
		return e
	}
	defer unix.Close(n.fd)
	for _, r := range rules {
		present := found[string(r.body)]
		if add && !present {
			e = n.request(unix.RTM_NEWRULE, unix.NLM_F_ACK|unix.NLM_F_CREATE|unix.NLM_F_EXCL, r.body, nil)
		} else if !add && present {
			e = n.request(unix.RTM_DELRULE, unix.NLM_F_ACK, r.body, nil)
		}
		if e != nil {
			return e
		}
	}
	found, e = tetherScopedDNSInputState(p)
	want := 0
	if add {
		want = len(rules)
	}
	if len(found) != want {
		return errors.Join(e, errors.New("sharing DNS input rule readback incomplete"))
	}
	return e
}
