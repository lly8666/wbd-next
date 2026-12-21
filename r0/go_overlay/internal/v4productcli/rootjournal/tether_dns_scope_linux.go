//go:build linux

package rootjournal

import (
	"encoding/binary"
	"errors"
	"fmt"
	"net/netip"
	"strconv"
	"strings"

	"golang.org/x/sys/unix"
)

// Each currently managed downstream owns its DNS-only policy. The fwmark
// bit is a hint, not an exclusive namespace: OEMs may set the same bit.
const (
	tetherDNSPrefBase  = 8370
	tetherDNSTableBase = 19860
	fibRuleIIFDetached = 8
)

type tetherDNSState struct {
	rules    map[string]bool
	routes   map[systemDNSRoute]bool
	detached bool
}

func (p TetherPlan) tetherDNSPref() uint32 { return uint32(tetherDNSPrefBase + p.Slot*2) }
func (p TetherPlan) tetherDNSTable() int   { return tetherDNSTableBase + p.Slot }

func (p TetherPlan) tetherDNSRules() []systemDNSRule {
	port := binary.NativeEndian.AppendUint16(binary.NativeEndian.AppendUint16(nil, 53), 53)
	mark := dnsU32(SystemDNSInputMark)
	src := netip.MustParsePrefix(p.Subnet)
	var rules []systemDNSRule
	for _, family := range []byte{unix.AF_INET, unix.AF_INET6} {
		for i, proto := range []byte{unix.IPPROTO_UDP, unix.IPPROTO_TCP} {
			pref := p.tetherDNSPref() + uint32(i)
			a := dnsRule{
				dnsAttrPriority: dnsU32(pref), dnsAttrIif: append([]byte(p.Downstream), 0),
				dnsAttrMark: mark, dnsAttrMask: mark, dnsAttrIPProto: {proto}, dnsAttrDPort: port,
				dnsAttrTable: dnsU32(uint32(p.tetherDNSTable())), dnsAttrOrigin: {dnsOriginProtocol},
			}
			if family == unix.AF_INET {
				// FRA_SRC; same IPv4 subnet as the scoped TPROXY ingress hook.
				a[2] = src.Addr().AsSlice()
			}
			b := dnsRuleBody(1, 0, a)
			b[0] = family
			if family == unix.AF_INET {
				b[2] = byte(src.Bits())
			}
			rules = append(rules, systemDNSRule{pref, family, b})
		}
	}
	return rules
}

func (p TetherPlan) tetherDNSRoutes() []systemDNSRoute {
	id := strconv.Itoa(p.tetherDNSTable())
	return []systemDNSRoute{
		{"-4", id, "local", "default", "lo", "127.0.0.1"},
		{"-6", id, "local", "default", "lo", "::1"},
	}
}

func tetherDNSRuleKey(data []byte, a dnsRule) (string, bool, error) {
	c := append([]byte(nil), data...)
	family, from := c[0], c[2]
	flags := binary.NativeEndian.Uint32(c[8:12])
	detached := flags&fibRuleIIFDetached != 0
	if detached {
		binary.NativeEndian.PutUint32(c[8:12], flags&^fibRuleIIFDetached)
	}
	c[0], c[2] = unix.AF_INET, 0
	k, e := managedRuleKey(c, a)
	if e != nil || k == "" {
		return "", false, errors.Join(e, errors.New("tether DNS selector readback invalid"))
	}
	c = []byte(k)
	c[0], c[2] = family, from
	return string(c), detached, nil
}

func (s *TetherOwner) tetherDNSState(n *dnsNetlink, p TetherPlan) (tetherDNSState, error) {
	x := tetherDNSState{rules: make(map[string]bool), routes: make(map[systemDNSRoute]bool)}
	expect := make(map[string]bool)
	for _, r := range p.tetherDNSRules() {
		expect[string(r.body)] = true
	}
	for _, family := range []byte{unix.AF_INET, unix.AF_INET6} {
		req := dnsRuleBody(0, 0, nil)
		req[0] = family
		if e := n.request(unix.RTM_GETRULE, unix.NLM_F_DUMP, req, func(b []byte) error {
			a, e := parseDNSRule(b)
			if e != nil {
				return e
			}
			pref, table := uint32(0), uint32(b[4])
			if v := a[dnsAttrPriority]; len(v) == 4 {
				pref = binary.NativeEndian.Uint32(v)
			}
			if v := a[dnsAttrTable]; len(v) == 4 {
				table = binary.NativeEndian.Uint32(v)
			}
			if (pref != p.tetherDNSPref() && pref != p.tetherDNSPref()+1) &&
				table != uint32(p.tetherDNSTable()) {
				return nil
			}
			if b[0] != family {
				return errors.New("tether DNS selector family changed")
			}
			k, detached, e := tetherDNSRuleKey(b, a)
			if e != nil || !expect[k] || x.rules[k] {
				return errors.Join(e, errors.New("tether DNS route slot is not ours"))
			}
			x.rules[k] = true
			x.detached = x.detached || detached
			return nil
		}); e != nil {
			return x, e
		}
	}
	for _, route := range p.tetherDNSRoutes() {
		rows, e := s.ip(route.family, "route", "show", "table", "all")
		if e != nil {
			return x, e
		}
		for _, row := range strings.Split(rows, "\n") {
			if !strings.Contains(" "+row+" ", " table "+route.table+" ") {
				continue
			}
			words := strings.Fields(row)
			if len(words) < 2 || words[0] != "local" || len(words)%2 != 0 || x.routes[route] {
				return x, errors.New("tether DNS local table contains another route")
			}
			fields := make(map[string]string)
			for i := 2; i+1 < len(words); i += 2 {
				if _, exists := fields[words[i]]; exists {
					return x, errors.New("ambiguous tether DNS route")
				}
				fields[words[i]] = words[i+1]
			}
			if !route.matches(words[0], words[1], fields) {
				return x, errors.New("foreign tether DNS local table")
			}
			x.routes[route] = true
		}
	}
	return x, nil
}

func (s *TetherOwner) tetherDNSCheckVacant(p TetherPlan) error {
	n, e := openDNSNetlink()
	if e != nil {
		return e
	}
	defer unix.Close(n.fd)
	x, e := s.tetherDNSState(n, p)
	if e != nil || len(x.rules)+len(x.routes) != 0 {
		return errors.Join(e, errors.New("tether DNS already owned"))
	}
	return nil
}

func (s *TetherOwner) tetherDNSInstall(p TetherPlan) error {
	n, e := openDNSNetlink()
	if e != nil {
		return e
	}
	defer unix.Close(n.fd)
	for _, route := range p.tetherDNSRoutes() {
		if _, e = s.ip(route.change("add")...); e != nil {
			return e
		}
	}
	for _, rule := range p.tetherDNSRules() {
		if e = n.request(unix.RTM_NEWRULE, unix.NLM_F_ACK|unix.NLM_F_CREATE|unix.NLM_F_EXCL, rule.body, nil); e != nil {
			return e
		}
	}
	x, e := s.tetherDNSState(n, p)
	if e != nil || x.detached || len(x.rules) != 4 || len(x.routes) != 2 {
		return errors.Join(e, errors.New("tether DNS selectors not verified"))
	}
	return nil
}

func (s *TetherOwner) tetherDNSWithdraw(p TetherPlan) error {
	n, e := openDNSNetlink()
	if e != nil {
		return e
	}
	defer unix.Close(n.fd)
	x, e := s.tetherDNSState(n, p)
	if e != nil {
		return e
	}
	for _, rule := range p.tetherDNSRules() {
		if x.rules[string(rule.body)] {
			if e = n.request(unix.RTM_DELRULE, unix.NLM_F_ACK, rule.body, nil); e != nil {
				return fmt.Errorf("withdraw owned tether DNS selector: %w", e)
			}
		}
	}
	for _, route := range p.tetherDNSRoutes() {
		if x.routes[route] {
			if _, e = s.ip(route.change("del")...); e != nil {
				return e
			}
		}
	}
	x, e = s.tetherDNSState(n, p)
	if e != nil || len(x.rules)+len(x.routes) != 0 {
		return errors.Join(e, errors.New("tether DNS removal not verified"))
	}
	return nil
}
