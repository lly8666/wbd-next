//go:build linux

package rootjournal

import (
	"encoding/binary"
	"errors"
	"fmt"
	"net/netip"
	"os"
	"sort"
	"syscall"

	"golang.org/x/sys/unix"
)

// SystemLocalDNS contains only the selected Android Network's existing
// on-link IPv4 resolvers. Native route policy never redirects DNS or supplies
// a resolver; the temporary selectors only step around WBD's own UID rules.
type SystemLocalDNS struct {
	NetID     uint16       `json:"net_id"`
	Resolvers []netip.Addr `json:"resolvers"`
}

const MaxSystemLocalDNS = 4

func (p *SystemLocalDNS) valid() bool {
	if p == nil {
		return true
	}
	if p.NetID == 0 || len(p.Resolvers) == 0 || len(p.Resolvers) > MaxSystemLocalDNS {
		return false
	}
	for i, ip := range p.Resolvers {
		if !ip.Is4() || !ip.IsGlobalUnicast() || ip.IsLoopback() || (i > 0 && p.Resolvers[i-1].Compare(ip) >= 0) {
			return false
		}
	}
	return true
}

type dnsUIDRange struct{ first, last int }

func dnsUIDs(uids ...int) []dnsUIDRange {
	ranges := make([]dnsUIDRange, len(uids))
	for i, uid := range uids {
		ranges[i] = dnsUIDRange{uid, uid}
	}
	return ranges
}

func (p AllAppPlan) LocalDNSUIDRangeCount() int { return len(p.ranges()) }

func (p AllAppPlan) dnsRanges() []dnsUIDRange {
	rs := p.ranges()
	out := make([]dnsUIDRange, len(rs))
	for i, r := range rs {
		out[i] = dnsUIDRange{r.from, r.to}
	}
	return out
}

// Linux uapi/linux/fib_rules.h. Android's shipped ip(8) cannot encode or
// display the per-protocol destination port attributes, so own their typed
// ACK/dump/delete through NETLINK_ROUTE directly.
const (
	dnsSkipPref       = Priority - 1
	dnsOriginProtocol = 196
	dnsRuleGoto       = 2
	dnsRuleNop        = 3
	dnsRuleUnresolved = 4
	dnsAttrDst        = 1
	dnsAttrIif        = 3
	dnsAttrGoto       = 4
	dnsAttrPriority   = 6
	dnsAttrMark       = 10
	dnsAttrSuppressIf = 13
	dnsAttrSuppress   = 14
	dnsAttrTable      = 15
	dnsAttrMask       = 16
	dnsAttrUID        = 20
	dnsAttrOrigin     = 21
	dnsAttrIPProto    = 22
	dnsAttrDPort      = 24
)

type dnsRule map[uint16][]byte

func dnsU32(v uint32) []byte { return binary.NativeEndian.AppendUint32(nil, v) }

func dnsRuleBody(action byte, dstBits byte, attrs dnsRule) []byte {
	b := make([]byte, 12, 112)
	b[0], b[1], b[7] = unix.AF_INET, dstBits, action
	keys := make([]int, 0, len(attrs))
	for k := range attrs {
		keys = append(keys, int(k))
	}
	sort.Ints(keys)
	for _, k := range keys {
		a := attrs[uint16(k)]
		n := 4 + len(a)
		b = binary.NativeEndian.AppendUint16(b, uint16(n))
		b = binary.NativeEndian.AppendUint16(b, uint16(k))
		b = append(b, a...)
		var pad [3]byte
		b = append(b, pad[:(-n)&3]...)
	}
	return b
}

func (p *SystemLocalDNS) rules(scope []dnsUIDRange) (uint32, [][]byte) {
	// The ordinary WBD rules occupy one contiguous window; its adjacent
	// NOP target skips that window, never a higher/later Android/foreign row.
	next := uint32(Priority + len(scope))
	lo := []byte{'l', 'o', 0}
	origin := []byte{dnsOriginProtocol}
	out := [][]byte{dnsRuleBody(dnsRuleNop, 0, dnsRule{
		dnsAttrIif: lo, dnsAttrOrigin: origin, dnsAttrPriority: dnsU32(next),
	})}
	for _, resolver := range p.Resolvers {
		a := resolver.As4()
		for _, uid := range scope {
			r := binary.NativeEndian.AppendUint32(dnsU32(uint32(uid.first)), uint32(uid.last))
			for _, proto := range []byte{unix.IPPROTO_UDP, unix.IPPROTO_TCP} {
				dport := binary.NativeEndian.AppendUint16(binary.NativeEndian.AppendUint16(nil, 53), 53)
				out = append(out, dnsRuleBody(dnsRuleGoto, 32, dnsRule{
					dnsAttrIif: lo, dnsAttrOrigin: origin, dnsAttrDst: a[:],
					dnsAttrPriority: dnsU32(dnsSkipPref), dnsAttrGoto: dnsU32(next),
					dnsAttrMark: dnsU32(uint32(p.NetID)), dnsAttrMask: dnsU32(0xffff),
					dnsAttrUID: r, dnsAttrIPProto: {proto}, dnsAttrDPort: dport,
				}))
			}
		}
	}
	return next, out
}

func parseDNSRule(data []byte) (dnsRule, error) {
	if len(data) < 12 {
		return nil, errors.New("short IPv4 rule header")
	}
	attrs := make(dnsRule)
	for b := data[12:]; len(b) != 0; {
		if len(b) < 4 {
			return nil, errors.New("short IPv4 rule attribute")
		}
		n, k := int(binary.NativeEndian.Uint16(b)), binary.NativeEndian.Uint16(b[2:])
		step := (n + 3) &^ 3
		if n < 4 || step > len(b) || attrs[k] != nil {
			return nil, errors.New("invalid IPv4 rule attribute")
		}
		attrs[k] = b[4:n]
		b = b[step:]
	}
	return attrs, nil
}

func dnsRuleKey(data []byte, attrs dnsRule) (key string, unresolved bool) {
	flags := binary.NativeEndian.Uint32(data[8:12])
	if data[0] != unix.AF_INET || data[2] != 0 || data[3] != 0 || data[4] != 0 ||
		data[5] != 0 || data[6] != 0 || flags&^dnsRuleUnresolved != 0 {
		return "", false
	}
	// Kernel dumps these inactive defaults even when absent at create.
	for k, value := range map[uint16]uint32{dnsAttrTable: 0, dnsAttrSuppressIf: ^uint32(0), dnsAttrSuppress: ^uint32(0)} {
		if a := attrs[k]; len(a) == 4 && binary.NativeEndian.Uint32(a) == value {
			delete(attrs, k)
		}
	}
	return string(dnsRuleBody(data[7], data[1], attrs)), flags&dnsRuleUnresolved != 0
}

type dnsNetlink struct {
	fd  int
	seq uint32
}

func openDNSNetlink() (*dnsNetlink, error) {
	return openDNSNetlinkFamily(unix.NETLINK_ROUTE)
}

func openDNSNetlinkFamily(family int) (*dnsNetlink, error) {
	fd, err := unix.Socket(unix.AF_NETLINK, unix.SOCK_RAW|unix.SOCK_CLOEXEC, family)
	if err != nil {
		return nil, err
	}
	if err = unix.Bind(fd, &unix.SockaddrNetlink{Family: unix.AF_NETLINK}); err == nil {
		err = unix.SetsockoptTimeval(fd, unix.SOL_SOCKET, unix.SO_RCVTIMEO, &unix.Timeval{Sec: 2})
	}
	if err != nil {
		unix.Close(fd)
		return nil, err
	}
	return &dnsNetlink{fd: fd}, nil
}

func (n *dnsNetlink) request(typ, flags uint16, body []byte, visit func([]byte) error) error {
	return n.requestNetlink(typ, flags, unix.RTM_NEWRULE, 0, body, visit)
}

func (n *dnsNetlink) requestNetlink(typ, flags, reply, requiredFlags uint16, body []byte, visit func([]byte) error) error {
	n.seq++
	b := make([]byte, unix.NLMSG_HDRLEN, unix.NLMSG_HDRLEN+len(body))
	binary.NativeEndian.PutUint32(b, uint32(len(b)+len(body)))
	binary.NativeEndian.PutUint16(b[4:], typ)
	binary.NativeEndian.PutUint16(b[6:], flags|unix.NLM_F_REQUEST)
	binary.NativeEndian.PutUint32(b[8:], n.seq)
	b = append(b, body...)
	if err := unix.Sendto(n.fd, b, 0, &unix.SockaddrNetlink{Family: unix.AF_NETLINK}); err != nil {
		return err
	}
	size := 4096
	if visit != nil {
		size = 64 << 10
	}
	buf := make([]byte, size)
	for {
		count, _, msgFlags, from, err := unix.Recvmsg(n.fd, buf, nil, 0)
		if err == unix.EINTR {
			continue
		}
		if err != nil {
			return err
		}
		sender, ok := from.(*unix.SockaddrNetlink)
		if !ok || sender.Pid != 0 || sender.Groups != 0 || msgFlags&unix.MSG_TRUNC != 0 || count < unix.NLMSG_HDRLEN {
			return errors.New("invalid IPv4 route netlink datagram")
		}
		msgs, err := syscall.ParseNetlinkMessage(buf[:count])
		if err != nil {
			return err
		}
		for _, msg := range msgs {
			if msg.Header.Seq != n.seq || msg.Header.Flags&unix.NLM_F_DUMP_INTR != 0 {
				return errors.New("interrupted IPv4 rule transaction")
			}
			switch msg.Header.Type {
			case unix.NLMSG_ERROR, unix.NLMSG_DONE:
				if len(msg.Data) < 4 {
					return errors.New("short IPv4 rule acknowledgment")
				}
				code := int32(binary.NativeEndian.Uint32(msg.Data))
				if code < 0 {
					return syscall.Errno(-int64(code))
				}
				if code != 0 || (msg.Header.Type == unix.NLMSG_DONE) != (visit != nil) {
					return errors.New("invalid IPv4 rule acknowledgment")
				}
				return nil
			case reply:
				if visit == nil || msg.Header.Flags&requiredFlags != requiredFlags {
					return errors.New("unexpected IPv4 rule data")
				}
				if err := visit(msg.Data); err != nil {
					return err
				}
			default:
				return errors.New("unexpected IPv4 rule reply")
			}
		}
	}
}

type dnsRuleState struct {
	found      map[string]bool
	foreign    bool
	duplicate  bool
	unresolved bool
}

func (d *dnsRuleState) record(data []byte, target uint32, expected map[string]bool) error {
	attrs, err := parseDNSRule(data)
	if err != nil {
		return err
	}
	p := attrs[dnsAttrPriority]
	if len(p) != 4 {
		if p != nil {
			return errors.New("invalid IPv4 rule priority")
		}
		return nil
	}
	pref := binary.NativeEndian.Uint32(p)
	if pref != dnsSkipPref && pref != target {
		return nil
	}
	key, unresolved := dnsRuleKey(data, attrs)
	if !expected[key] {
		d.foreign = true
		return nil
	}
	if d.found[key] {
		d.duplicate = true
		return nil
	}
	d.found[key] = true
	d.unresolved = d.unresolved || unresolved
	return nil
}

func (n *dnsNetlink) state(target uint32, expected map[string]bool) (dnsRuleState, error) {
	state := dnsRuleState{found: make(map[string]bool)}
	err := n.request(unix.RTM_GETRULE, unix.NLM_F_DUMP, dnsRuleBody(0, 0, nil), func(data []byte) error {
		return state.record(data, target, expected)
	})
	return state, err
}

type dnsRuleAction uint8

const (
	dnsRequireEmpty dnsRuleAction = iota
	dnsApply
	dnsRemove
)

func (p *SystemLocalDNS) change(scope []dnsUIDRange, action dnsRuleAction) error {
	if p == nil {
		return nil
	}
	if !p.valid() || len(scope) == 0 || len(scope) > AllMaxRules {
		return errors.New("invalid selected IPv4 DNS route plan")
	}
	target, rules := p.rules(scope)
	expected := make(map[string]bool, len(rules))
	for _, rule := range rules {
		expected[string(rule)] = true
	}
	n, err := openDNSNetlink()
	if err != nil {
		return fmt.Errorf("open selected IPv4 DNS route netlink: %w", err)
	}
	defer unix.Close(n.fd)
	state, err := n.state(target, expected)
	if err != nil {
		return fmt.Errorf("read selected IPv4 DNS rules: %w", err)
	}
	if action != dnsRemove && (state.foreign || state.duplicate || len(state.found) != 0) {
		return errors.New("selected IPv4 DNS rule priority occupied")
	}
	if action == dnsRequireEmpty {
		return nil
	}
	if action == dnsApply {
		for _, rule := range rules {
			if err = n.request(unix.RTM_NEWRULE, unix.NLM_F_ACK|unix.NLM_F_CREATE|unix.NLM_F_EXCL, rule, nil); err != nil {
				return fmt.Errorf("install selected IPv4 DNS rule: %w", err)
			}
		}
		state, err = n.state(target, expected)
		if err != nil || state.foreign || state.duplicate || state.unresolved || len(state.found) != len(rules) {
			return errors.Join(errors.New("selected IPv4 DNS rule readback mismatch"), err)
		}
		return nil
	}
	// Remove only exact entries, even for a partial write after a crash.
	// The adjacent NOP is removed last (never leave our gotos unresolved).
	if state.duplicate {
		return errors.New("selected IPv4 DNS rule differs from durable owner")
	}
	for i := len(rules) - 1; i >= 0; i-- {
		if state.found[string(rules[i])] {
			if err = n.request(unix.RTM_DELRULE, unix.NLM_F_ACK, rules[i], nil); err != nil {
				return fmt.Errorf("remove selected IPv4 DNS rule: %w", err)
			}
		}
	}
	state, err = n.state(target, expected)
	if err != nil || state.duplicate || len(state.found) != 0 {
		return errors.Join(errors.New("selected IPv4 DNS rule cleanup readback mismatch"), err)
	}
	return nil
}

// The callers hold the original owner.lock, have proved WBD's UID/FIB
// window empty, and have not installed any ordinary route yet. Record the
// optional plan in the SAME durable journal. Unsupported or occupied DNS
// policy leaves the ordinary connection untouched. A failed partial
// install may degrade only after exact kernel readback proves it gone.
func prepareOptionalDNS(path string, p **SystemLocalDNS, scope []dnsUIDRange, write func() error) error {
	if *p != nil && (*p).change(scope, dnsRequireEmpty) != nil {
		*p = nil
	}
	if err := write(); err != nil {
		return err
	}
	if *p == nil {
		return nil
	}
	if err := (*p).change(scope, dnsApply); err != nil {
		if undo := (*p).change(scope, dnsRemove); undo != nil {
			return errors.Join(err, undo)
		}
		if err = os.Remove(path); err != nil {
			return err
		}
		if err = parentSync(path); err != nil {
			return err
		}
		*p = nil
		return write()
	}
	return nil
}

func (s *Session) LocalDNSApplied() bool       { return s.active && s.plan.LocalDNS != nil }
func (s *GroupSession) LocalDNSApplied() bool  { return s.active && s.plan.LocalDNS != nil }
func (s *AllAppSession) LocalDNSApplied() bool { return s.active && s.plan.LocalDNS != nil }
