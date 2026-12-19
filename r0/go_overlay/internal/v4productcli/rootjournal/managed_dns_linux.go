//go:build linux

package rootjournal

import (
	"crypto/rand"
	"encoding/binary"
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"log"
	"net/netip"
	"os"
	"path/filepath"
	"slices"
	"strconv"
	"strings"
	"syscall"

	"golang.org/x/sys/unix"
)

const (
	managedDNSLinkPrefix = "wbdmd"
	managedDNSMarker     = "wbd-managed-dns-v1"
	managedDNSFile       = "managed-dns-journal.json"
	managedDNSTable      = 19845
	managedDNSUpTable    = 19843
	managedDNSPref       = 9100
	managedDNSUpPref     = 9598
)

type managedDNSRange struct{ First, Last int }

// ManagedDNSScope is a snapshot of an existing authenticated route owner's
// ordinary apps in one explicitly selected Android profile.
type ManagedDNSScope struct {
	Resolvers6 []netip.Addr
	user   int
	ranges []managedDNSRange
	tun    string
	lease  string
}

func (s *Session) ManagedDNSScope(user int) (ManagedDNSScope, error) {
	if s == nil || !s.active || s.plan.LocalDNS != nil {
		return ManagedDNSScope{}, errors.New("no compatible active UID route owner")
	}
	return managedScope(user, []allRange{{s.plan.UID, s.plan.UID}}, s.plan.Tun, s.plan.Lease, false)
}
func (s *GroupSession) ManagedDNSScope(user int) (ManagedDNSScope, error) {
	if s == nil || !s.active || s.plan.LocalDNS != nil {
		return ManagedDNSScope{}, errors.New("no compatible active group route owner")
	}
	rs := make([]allRange, 0, len(s.plan.UIDs))
	for _, uid := range s.plan.UIDs {
		rs = append(rs, allRange{uid, uid})
	}
	return managedScope(user, rs, s.plan.Tun, s.plan.Lease, false)
}
func (s *AllAppSession) ManagedDNSScope(user int) (ManagedDNSScope, error) {
	if s == nil || !s.active || s.plan.LocalDNS != nil {
		return ManagedDNSScope{}, errors.New("no compatible active ordinary-app route owner")
	}
	return managedScope(user, s.plan.ranges(), s.plan.Tun, s.plan.Lease, true)
}
func managedScope(user int, rs []allRange, tun, lease string, filter bool) (ManagedDNSScope, error) {
	s := ManagedDNSScope{user: user, tun: tun, lease: lease}
	for _, r := range rs {
		if filter && r.from/allPerUserRange != user {
			continue
		}
		s.ranges = append(s.ranges, managedDNSRange{r.from, r.to})
	}
	if !validManagedScope(user, s.ranges, tun, lease) {
		return ManagedDNSScope{}, errors.New("invalid ordinary DNS UID scope")
	}
	return s, nil
}
func validManagedScope(user int, rs []managedDNSRange, tun, lease string) bool {
	ip, e := netip.ParsePrefix(lease)
	if user < 0 || user >= allMaxUserProfiles || !nameOK(tun) || e != nil ||
		!ip.Addr().Is4() || ip.Bits() != 32 || !ip.Addr().IsGlobalUnicast() || ip.String() != lease ||
		len(rs) == 0 || len(rs) > GroupMaxUIDs {
		return false
	}
	base := user * allPerUserRange
	prior := base + AllAppIDMin - 1
	for _, r := range rs {
		if r.First <= prior || r.Last < r.First || r.Last > base+AllAppIDMax {
			return false
		}
		prior = r.Last
	}
	return true
}

type managedDNSPlan struct {
	Resolvers6 []netip.Addr `json:"resolvers6,omitempty"`
	Version, User, Port int
	NetID               uint16
	Tun, Lease, Link    string
	Ranges              []managedDNSRange
	Upstream            netip.Addr
}

func (p managedDNSPlan) valid() bool {
	if len(p.Resolvers6) > 4 {
		return false
	}
	for i, ip := range p.Resolvers6 {
		if !ip.Is6() || ip.Is4In6() || ip.Zone() != "" || ip.IsUnspecified() || ip.IsLoopback() || ip.IsMulticast() || slices.Contains(p.Resolvers6[:i], ip) {
			return false
		}
	}
	_, nameErr := hex.DecodeString(strings.TrimPrefix(p.Link, managedDNSLinkPrefix))
	return nameErr == nil && len(p.Link) == 15 && strings.HasPrefix(p.Link, managedDNSLinkPrefix) && p.Link != p.Tun && p.Version == 1 && p.Port >= 1024 && p.Port <= 65535 && p.NetID != 0 &&
		validManagedScope(p.User, p.Ranges, p.Tun, p.Lease) &&
		(!p.Upstream.IsValid() || p.Upstream.Is4() && p.Upstream.IsGlobalUnicast())
}
func (p managedDNSPlan) rules() [][]byte {
	out := make([][]byte, 0, len(p.Ranges)*2+2)
	for k, r := range p.Ranges {
		for i, proto := range []byte{unix.IPPROTO_UDP, unix.IPPROTO_TCP} {
			out = append(out, managedDNSRule(managedDNSPref+2*k+i, managedDNSTable, r, proto, p.NetID, netip.Addr{}, netip.Addr{}))
		}
	}
	if p.Upstream.IsValid() {
		lease := netip.MustParsePrefix(p.Lease).Addr()
		for _, proto := range []byte{unix.IPPROTO_UDP, unix.IPPROTO_TCP} {
			out = append(out, managedDNSRule(managedDNSUpPref, managedDNSUpTable, managedDNSRange{}, proto, 0, lease, p.Upstream))
		}
	}
	return out
}
func managedDNSRule(priority, table int, r managedDNSRange, proto byte, mark uint16, src, dst netip.Addr) []byte {
	a := dnsRule{
		dnsAttrIif: []byte("lo\x00"), dnsAttrOrigin: {dnsOriginProtocol}, dnsAttrPriority: dnsU32(uint32(priority)),
		dnsAttrTable: dnsU32(uint32(table)), dnsAttrUID: binary.NativeEndian.AppendUint32(dnsU32(uint32(r.First)), uint32(r.Last)),
		dnsAttrIPProto: {proto}, dnsAttrDPort: binary.NativeEndian.AppendUint16(binary.NativeEndian.AppendUint16(nil, 53), 53),
	}
	if mark != 0 {
		a[dnsAttrMark] = dnsU32(uint32(mark))
		a[dnsAttrMask] = dnsU32(0xffff)
	}
	dstBits := byte(0)
	if dst.IsValid() {
		v := dst.As4()
		a[dnsAttrDst] = v[:]
		dstBits = 32
	}
	body := dnsRuleBody(1, dstBits, a)
	if src.IsValid() {
		v := src.As4()
		a[2] = v[:]
		body = dnsRuleBody(1, dstBits, a)
		body[2] = 32
	}
	return body
}
func managedRuleKey(data []byte, attrs dnsRule) (string, error) {
	c := append([]byte(nil), data...)
	// Newer Linux dumps the implicit exact destination-port mask.
	// Normalize only the exact full mask on the rule's single DNS port.
	const fraDPortMask = 29
	if mask, port := attrs[fraDPortMask], attrs[dnsAttrDPort]; len(mask) == 2 &&
		binary.NativeEndian.Uint16(mask) == 0xffff && len(port) == 4 &&
		binary.NativeEndian.Uint16(port[:2]) == 53 && binary.NativeEndian.Uint16(port[2:]) == 53 {
		delete(attrs, fraDPortMask)
	}
	// Linux stores tables >255 in FRA_TABLE and dumps RT_TABLE_COMPAT in the header.
	if c[4] == 252 && len(attrs[dnsAttrTable]) == 4 {
		c[4] = 0
	}
	if c[2] == 32 {
		// dnsRuleKey normalizes dump defaults but normally handles no source prefix.
		c[2] = 0
		k, bad := dnsRuleKey(c, attrs)
		if k == "" || bad {
			return "", fmt.Errorf("invalid managed DNS rule header %x", data[:12])
		}
		x := []byte(k)
		x[2] = 32
		return string(x), nil
	}
	k, bad := dnsRuleKey(c, attrs)
	if k == "" || bad {
		return "", fmt.Errorf("invalid managed DNS rule header %x", data[:12])
	}
	return k, nil
}
func managedRuleState(n *dnsNetlink, p managedDNSPlan) (map[string]bool, error) {
	expect := map[string]bool{}
	for _, r := range p.rules() {
		expect[string(r)] = true
	}
	found := map[string]bool{}
	err := n.request(unix.RTM_GETRULE, unix.NLM_F_DUMP, dnsRuleBody(0, 0, nil), func(b []byte) error {
		a, e := parseDNSRule(b)
		if e != nil {
			return e
		}
		pref, tbl := uint32(0), uint32(b[4])
		if raw := a[dnsAttrPriority]; len(raw) == 4 {
			pref = binary.NativeEndian.Uint32(raw)
		}
		if raw := a[dnsAttrTable]; len(raw) == 4 {
			tbl = binary.NativeEndian.Uint32(raw)
		}
		if (pref < managedDNSPref || pref >= managedDNSPref+2*GroupMaxUIDs) && pref != managedDNSUpPref && tbl != managedDNSTable && tbl != managedDNSUpTable {
			return nil
		}
		k, e := managedRuleKey(b, a)
		if e != nil {
			return e
		}
		if !expect[k] || found[k] {
			return errors.New("managed DNS rule slot contains another owner")
		}
		found[k] = true
		return nil
	})
	return found, err
}
func (p managedDNSPlan) route(action string, up bool) []string {
	if up {
		return []string{"-4", "route", action, p.Upstream.String() + "/32", "dev", p.Tun, "table", strconv.Itoa(managedDNSUpTable)}
	}
	return []string{"-4", "route", action, "default", "dev", p.Link, "src", strings.TrimSuffix(p.Lease, "/32"), "table", strconv.Itoa(managedDNSTable)}
}
func (p managedDNSPlan) redirects() [][]string {
	var out [][]string
	for _, proto := range []string{"udp", "tcp"} {
		out = append(out, []string{"OUTPUT", "-o", p.Link, "-p", proto, "-m", proto, "--dport", "53", "-m", "comment", "--comment", managedDNSMarker, "-j", "REDIRECT", "--to-ports", strconv.Itoa(p.Port)})
	}
	return out
}
func (p managedDNSPlan) guards() [][]string {
	var out [][]string
	for _, proto := range []string{"udp", "tcp"} {
		base := []string{"INPUT", "-i", "lo", "-d", "127.0.0.1/32", "-p", proto, "-m", proto, "--dport", strconv.Itoa(p.Port), "-m", "conntrack"}
		for _, test := range [][]string{{"!", "--ctstate", "DNAT"}, {"!", "--ctorigdstport", "53"}} {
			row := append(slices.Clone(base), test...)
			out = append(out, append(row, "-m", "comment", "--comment", managedDNSMarker, "-j", "DROP"))
		}
	}
	return out
}
func managedFirewallKey(row []string) string {
	// iptables prints --ctstate and --ctorigdstport canonically with
	// optional quote marks and inferred protocol match. Preserve ! pairing.
	out := []string{row[0]}
	for i := 1; i < len(row); i++ {
		var invert string
		if row[i] == "!" {
			invert = "!"
			i++
		}
		if i+1 >= len(row) {
			return ""
		}
		value := strings.Trim(row[i+1], "\"")
		out = append(out, invert+row[i]+" "+value)
		i++
	}
	slices.Sort(out[1:])
	return strings.Join(out, "|")
}
func managedKernelLink(name string) error {
	// Atomically create the unpredictable name already recorded in the
	// owner journal. Android kernel variants may ignore alias on creation.
	info := make([]byte, 16)
	linkInfo := dnsRuleBody(0, 0, dnsRule{1: []byte("dummy\x00")})[12:]
	info = append(info, dnsRuleBody(0, 0, dnsRule{3: []byte(name + "\x00"), 0x8012: linkInfo})[12:]...)
	n, e := openDNSNetlink()
	if e != nil {
		return e
	}
	defer unix.Close(n.fd)
	return n.request(unix.RTM_NEWLINK, unix.NLM_F_ACK|unix.NLM_F_CREATE|unix.NLM_F_EXCL, info, nil)
}

type managedDNSState struct {
	link, route, up   bool
	rules             map[string]bool
	guards, redirects [][]string
	guards6, redirects6 [][]string
}
type ManagedDNSOwner struct {
	ip, fw Runner
	path   string
	lock   *os.File
	plan   managedDNSPlan
}

func (s *ManagedDNSOwner) firewall(table, action string, row []string) error {
	_, e := s.fw(append([]string{"-w", "2", "-t", table, action}, row...)...)
	return e
}
func (s *ManagedDNSOwner) checkFirewall(table, chain string, expect [][]string) ([][]string, error) {
	result, err := s.fw("-w", "2", "-t", table, "-S", chain)
	if err != nil {
		return nil, err
	}
	index := map[string][]string{}
	for _, r := range expect {
		index[managedFirewallKey(r)] = r
	}
	var found [][]string
	for _, line := range strings.Split(result, "\n") {
		if !strings.Contains(line, managedDNSMarker) && !strings.Contains(line, s.plan.Link) {
			continue
		}
		fields := strings.Fields(line)
		if len(fields) < 2 || fields[0] != "-A" {
			return nil, errors.New("invalid managed DNS firewall readback")
		}
		key := managedFirewallKey(fields[1:])
		row, ok := index[key]
		if !ok {
			return nil, errors.New("managed DNS firewall row belongs to another owner")
		}
		delete(index, key)
		found = append(found, row)
	}
	return found, nil
}
func (s *ManagedDNSOwner) state() (managedDNSState, error) {
	var x managedDNSState
	p := s.plan
	links, e := s.ip("-d", "-o", "link", "show")
	if e != nil {
		return x, e
	}
	for _, line := range strings.Split(links, "\n") {
		f := strings.Fields(line)
		if len(f) < 2 || f[1] != p.Link+":" {
			continue
		}
		if x.link || !strings.Contains(" "+line+" ", " dummy ") {
			return x, errors.New("managed DNS device belongs to another owner")
		}
		x.link = true
	}
	routes, e := s.ip("-4", "route", "show", "table", "all")
	if e != nil {
		return x, e
	}
	for _, line := range strings.Split(routes, "\n") {
		f := strings.Fields(line)
		if len(f) == 0 {
			continue
		}
		fields := map[string]string{}
		for i := 1; i < len(f); {
			if f[i] == "linkdown" || f[i] == "onlink" {
				if f[i] == "onlink" {
					fields[f[i]] = "true"
				}
				i++
				continue
			}
			if i+1 >= len(f) {
				break
			}
			if _, dup := fields[f[i]]; dup {
				fields["duplicate"] = "true"
			}
			fields[f[i]] = f[i+1]
			i += 2
		}
		tab := fields["table"]
		if tab != strconv.Itoa(managedDNSTable) && tab != strconv.Itoa(managedDNSUpTable) {
			continue
		}
		up := tab == strconv.Itoa(managedDNSUpTable)
		if fields["scope"] == "link" {
			delete(fields, "scope")
		}
		if fields["proto"] == "boot" {
			delete(fields, "proto")
		}
		if up {
			if x.up || !p.Upstream.IsValid() || !(f[0] == p.Upstream.String() || f[0] == p.Upstream.String()+"/32") ||
				fields["dev"] != p.Tun || len(fields) != 2 {
				return x, errors.New("foreign managed DNS egress route")
			}
			x.up = true
		} else {
			if x.route || f[0] != "default" || fields["dev"] != p.Link || fields["src"] != strings.TrimSuffix(p.Lease, "/32") ||
				len(fields) != 3 {
				return x, errors.New("foreign managed DNS lookup route")
			}
			x.route = true
		}
	}
	n, e := openDNSNetlink()
	if e != nil {
		return x, e
	}
	defer unix.Close(n.fd)
	x.rules, e = managedRuleState(n, p)
	if e != nil {
		return x, e
	}
	x.guards, e = s.checkFirewall("filter", "INPUT", p.guards())
	if e != nil {
		return x, e
	}
	x.redirects, e = s.checkFirewall("nat", "OUTPUT", p.redirects())
	if e == nil && len(p.Resolvers6) != 0 {
		x.guards6, e = s.checkDNS6("filter", "INPUT", p.dns6Guards())
		if e == nil {
			x.redirects6, e = s.checkDNS6("nat", "OUTPUT", p.dns6Redirects())
		}
	}
	return x, e
}
func (s *ManagedDNSOwner) withdraw(x managedDNSState) error {
	if err := s.batch6("nat", "-D", x.redirects6); err != nil {
		return err
	}
	n, e := openDNSNetlink()
	if e != nil {
		return e
	}
	defer unix.Close(n.fd)
	for _, r := range s.plan.rules() {
		if x.rules[string(r)] {
			if e = n.request(unix.RTM_DELRULE, unix.NLM_F_ACK, r, nil); e != nil {
				return e
			}
		}
	}
	for _, r := range x.redirects {
		if e = s.firewall("nat", "-D", r); e != nil {
			return e
		}
	}
	// Removing a REDIRECT rule does not retire its established UDP NAT
	// mappings. A client retaining the same socket can still hit the old
	// random loopback port on the next Start. Only an actual owned UDP
	// REDIRECT readback authorizes cleanup of that listener's mappings.
	udpRule := managedFirewallKey(s.plan.redirects()[0])
	for _, r := range x.redirects {
		if managedFirewallKey(r) != udpRule {
			continue
		}
		if count, err := retireManagedDNSUDP4(uint16(s.plan.Port)); err != nil {
			log.Print("V4_PUBLIC_ANDROID_DNS4_UDP_STOP_FLOW_UNAVAILABLE")
		} else {
			log.Printf("V4_PUBLIC_ANDROID_DNS4_UDP_STOP_FLOW_RETIRED count=%d", count)
		}
		break
	}
	if x.up {
		if _, e = s.ip(s.plan.route("del", true)...); e != nil {
			return e
		}
	}
	if x.route {
		if _, e = s.ip(s.plan.route("del", false)...); e != nil {
			return e
		}
	}
	if x.link {
		if _, e = s.ip("link", "del", "dev", s.plan.Link); e != nil {
			return e
		}
	}
	return nil
}
func (s *ManagedDNSOwner) Deactivate() error {
	if s == nil || s.lock == nil {
		return nil
	}
	x, e := s.state()
	if e != nil {
		return e
	}
	if e = s.withdraw(x); e != nil {
		return e
	}
	x, e = s.state()
	if e != nil || x.link || x.route || x.up || len(x.rules) != 0 || len(x.redirects)+len(x.redirects6) != 0 {
		return errors.Join(e, errors.New("managed DNS withdrawal not verified"))
	}
	return nil
}
func (s *ManagedDNSOwner) Stop() error {
	if s == nil || s.lock == nil {
		return nil
	}
	e := s.stop()
	e = errors.Join(e, s.lock.Close())
	s.lock = nil
	return e
}
func (s *ManagedDNSOwner) stop() error {
	x, e := s.state()
	if e != nil {
		return e
	}
	if e = s.withdraw(x); e != nil {
		return e
	}
	if err := s.batch6("filter", "-D", x.guards6); err != nil {
		return err
	}
	for _, r := range x.guards {
		if e = s.firewall("filter", "-D", r); e != nil {
			return e
		}
	}
	x, e = s.state()
	if e != nil || x.link || x.route || x.up || len(x.rules)+len(x.redirects)+len(x.guards)+len(x.redirects6)+len(x.guards6) != 0 {
		return errors.Join(e, errors.New("managed DNS Stop readback incomplete"))
	}
	if e = os.Remove(s.path); e != nil {
		return e
	}
	return parentSync(s.path)
}
func managedDNSOpen(ip, fw Runner, routeJournalPath string) (*ManagedDNSOwner, error) {
	if ip == nil || fw == nil || filepath.Base(routeJournalPath) != "route-journal.json" {
		return nil, errors.New("invalid managed DNS owner path")
	}
	if e := ownedDirectory(routeJournalPath); e != nil {
		return nil, e
	}
	base := filepath.Dir(routeJournalPath)
	f, e := openNoFollow(filepath.Join(base, "managed-dns-owner.lock"), syscall.O_RDWR|syscall.O_CREAT, 0600)
	if e != nil {
		return nil, e
	}
	fail := func(e error) (*ManagedDNSOwner, error) { f.Close(); return nil, e }
	st, e := f.Stat()
	if e != nil {
		return fail(e)
	}
	owner, ok := st.Sys().(*syscall.Stat_t)
	if !ok || owner.Uid != uint32(os.Geteuid()) || !st.Mode().IsRegular() || st.Mode().Perm() != 0600 {
		return fail(errors.New("foreign managed DNS lock"))
	}
	if e = syscall.Flock(int(f.Fd()), syscall.LOCK_EX|syscall.LOCK_NB); e != nil {
		return fail(e)
	}
	return &ManagedDNSOwner{ip: ip, fw: fw, path: filepath.Join(base, managedDNSFile), lock: f}, nil
}
func (s *ManagedDNSOwner) recover() error {
	f, e := openNoFollow(s.path, syscall.O_RDONLY, 0)
	if errors.Is(e, syscall.ENOENT) {
		return nil
	}
	if e != nil {
		return e
	}
	defer f.Close()
	st, e := f.Stat()
	if e != nil {
		return e
	}
	owner, ok := st.Sys().(*syscall.Stat_t)
	if !ok || owner.Uid != uint32(os.Geteuid()) || !st.Mode().IsRegular() || st.Mode().Perm() != 0600 || st.Size() > maxJournalBytes {
		return errors.New("invalid managed DNS journal")
	}
	d := json.NewDecoder(io.LimitReader(f, maxJournalBytes+1))
	d.DisallowUnknownFields()
	if d.Decode(&s.plan) != nil || !s.plan.valid() || d.Decode(&struct{}{}) != io.EOF {
		return errors.New("invalid managed DNS record")
	}
	return s.stop()
}

// RecoverManagedDNS withdraws only that exact earlier owner. Call before
// recovering the ordinary UID session so its original TUN/lease is intact.
func RecoverManagedDNS(ip, fw Runner, routeJournalPath string) error {
	s, e := managedDNSOpen(ip, fw, routeJournalPath)
	if e != nil {
		return e
	}
	defer s.lock.Close()
	return s.recover()
}

// PrepareManagedDNS protects the exact loopback port before a caller opens
// the IPv4 TCP and UDP listeners. Pass an invalid Addr for physical-only DNS.
func PrepareManagedDNS(ip, fw Runner, routeJournalPath string, scope ManagedDNSScope, netID uint16, port int, tunnelUpstream netip.Addr) (*ManagedDNSOwner, error) {
	var nonce [5]byte
	if _, e := rand.Read(nonce[:]); e != nil {
		return nil, e
	}
	p := managedDNSPlan{slices.Clone(scope.Resolvers6), 1, scope.user, port, netID, scope.tun, scope.lease, managedDNSLinkPrefix + hex.EncodeToString(nonce[:]), slices.Clone(scope.ranges), tunnelUpstream}
	if !p.valid() {
		return nil, errors.New("invalid managed DNS scope")
	}
	s, e := managedDNSOpen(ip, fw, routeJournalPath)
	if e != nil {
		return nil, e
	}
	fail := func(e error) (*ManagedDNSOwner, error) { s.lock.Close(); return nil, e }
	if e = s.recover(); e != nil {
		return fail(e)
	}
	s.plan = p
	x, e := s.state()
	if e != nil || x.link || x.route || x.up || len(x.rules)+len(x.redirects)+len(x.guards)+len(x.redirects6)+len(x.guards6) != 0 {
		return fail(errors.Join(e, errors.New("unowned managed DNS state")))
	}
	b, e := json.Marshal(p)
	if e != nil {
		return fail(e)
	}
	f, e := openNoFollow(s.path, syscall.O_WRONLY|syscall.O_CREAT|syscall.O_EXCL, 0600)
	if e != nil {
		return fail(e)
	}
	n, e := f.Write(b)
	if e == nil && n != len(b) {
		e = io.ErrShortWrite
	}
	if e == nil {
		e = f.Sync()
	}
	if e = errors.Join(e, f.Close()); e != nil {
		return fail(e)
	}
	if e = parentSync(s.path); e != nil {
		return fail(e)
	}
	if e = s.batch6("filter", "-I", p.dns6Guards()); e != nil {
		return fail(errors.Join(e, s.stop()))
	}
	for _, r := range p.guards() {
		if e = s.firewall("filter", "-I", r); e != nil {
			return fail(errors.Join(e, s.stop()))
		}
	}
	x, e = s.state()
	if e != nil || len(x.guards) != len(p.guards()) || len(x.guards6) != len(p.dns6Guards()) {
		return fail(errors.Join(e, errors.New("managed DNS input guard not verified"), s.stop()))
	}
	return s, nil
}

// Activate routes managed DNS only after the loopback listeners are ready.
func (s *ManagedDNSOwner) Activate() error {
	if s == nil || s.lock == nil {
		return errors.New("no prepared managed DNS owner")
	}
	x, e := s.state()
	if e != nil {
		return e
	}
	p := s.plan
	if x.link || x.route || x.up || len(x.rules)+len(x.redirects)+len(x.redirects6) != 0 || len(x.guards) != len(p.guards()) || len(x.guards6) != len(p.dns6Guards()) {
		return errors.New("unexpected before-start DNS owner state")
	}
	rollback := func(e error) error { return errors.Join(e, s.Deactivate()) }
	if e = managedKernelLink(p.Link); e != nil {
		return rollback(e)
	}
	if _, e = s.ip("link", "set", "dev", p.Link, "up"); e != nil {
		return rollback(e)
	}
	if _, e = s.ip(p.route("add", false)...); e != nil {
		return rollback(e)
	}
	if p.Upstream.IsValid() {
		if _, e = s.ip(p.route("add", true)...); e != nil {
			return rollback(e)
		}
	}
	if e = s.batch6("nat", "-I", p.dns6Redirects()); e != nil {
		return rollback(e)
	}
	for _, r := range p.redirects() {
		if e = s.firewall("nat", "-I", r); e != nil {
			return rollback(e)
		}
	}
	n, e := openDNSNetlink()
	if e != nil {
		return rollback(e)
	}
	defer unix.Close(n.fd)
	for _, r := range p.rules() {
		if e = n.request(unix.RTM_NEWRULE, unix.NLM_F_ACK|unix.NLM_F_CREATE|unix.NLM_F_EXCL, r, nil); e != nil {
			return rollback(e)
		}
	}
	x, e = s.state()
	if e != nil || !x.link || !x.route || x.up != p.Upstream.IsValid() || len(x.rules) != len(p.rules()) || len(x.redirects) != 2 || len(x.redirects6) != len(p.dns6Redirects()) || len(x.guards) != len(p.guards()) || len(x.guards6) != len(p.dns6Guards()) {
		return rollback(errors.Join(e, fmt.Errorf("managed DNS installation readback mismatch: link=%t route=%t up=%t rules=%d redirect=%d guard=%d", x.link, x.route, x.up, len(x.rules), len(x.redirects), len(x.guards))))
	}
	return nil
}
