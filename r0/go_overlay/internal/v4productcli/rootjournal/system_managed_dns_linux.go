//go:build linux

package rootjournal

import (
	"encoding/binary"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net/netip"
	"os"
	"path/filepath"
	"strconv"
	"strings"
	"syscall"

	"golang.org/x/sys/unix"
)

const (
	systemDNSLocalTable    = 19847
	systemDNSUpstreamTable = 19848
	// A delete with no fwmark attribute can match a marked sibling.
	// Never share a priority with marked selectors of the same tuple.
	// Android's dns_tether daemon forwards unmanaged clients on the
	// network selected by netd. Its own upstream sockets are local OUTPUT.
	// These priority slots are distinct from the reverse-path rules.
	systemDNSTetherPref = 8382
	// A bounded earlier window for exact unmarked stock IPv4 return lookups.
	systemDNSStockReversePref = 8360
	MaxSystemDNSStockReverse = 8
	dnsTetherUID = 1052
	systemDNSReverseTunnelPref   = 8384
	systemDNSReversePhysicalPref = 8386
	// Shared mark values are not assumed exclusive; tether input also matches TCP/UDP DNS port.
	SystemDNSUpstreamMark = 0x10000000
	SystemDNSReplyMark    = 0x08000000
	SystemDNSInputMark    = 0x04000000
	SystemDNSJournal      = "system-dns-journal.json"
	systemDNSMarker       = "wbd-system-dns-local-v1"
	systemDNSHookMarker   = "wbd-system-dns-tproxy-v2"
)

// SystemDNSStockReverse is not an upstream permission. It supplies the stock
// physical route for the kernel's unmarked IPv4 source validation, which has
// no dns_tether socket UID. The old OUTPUT guard still governs emitted packets.
type SystemDNSStockReverse struct {
	Local, Upstream netip.Addr
	Table uint32
}

type SystemDNSPlan struct {
	Tun                     string
	Lease, Physical, Tunnel netip.Addr
	RelayPort uint16 `json:",omitempty"`
	// Old persisted plans must identify their exact unqualified rules for recovery.
	TetherDNSPortOnly bool `json:",omitempty"`
	// New owners delegate the marked-input RPDB selectors to each live,
	// explicitly opted-in sharing interface. Older journals still own the
	// historical all-interface rows and must restore them exactly.
	ScopedTetherInput bool `json:",omitempty"`
	// New-format owner: port-specific tether rules trigger ingress
	// flow dissection, including reverse DNS validation. Persist the
	// new exact reply lookups separately from historic journal rules.
	ScopedDNSReverse bool `json:",omitempty"`
	// Absent in prior journals. Restore must reconstruct the original rows.
	SeparateTetherForwarder bool `json:",omitempty"`
	StockIPv4Reverse []SystemDNSStockReverse `json:",omitempty"`
	PhysicalSource netip.Addr `json:",omitempty"`
	// Populated only when the verified outer carrier itself uses TCP port 53.
	CarrierLocal, CarrierPeer netip.Addr
}

func (p SystemDNSPlan) valid() bool {
	usable := func(a netip.Addr) bool { return a.Is4() && a.IsGlobalUnicast() && !a.IsLoopback() }
	carrier := !p.CarrierLocal.IsValid() && !p.CarrierPeer.IsValid() ||
		p.CarrierLocal.IsGlobalUnicast() && p.CarrierPeer.IsGlobalUnicast() &&
			!p.CarrierLocal.Is4In6() && !p.CarrierPeer.Is4In6() && p.CarrierLocal.Zone() == "" && p.CarrierPeer.Zone() == "" &&
			p.CarrierLocal.BitLen() == p.CarrierPeer.BitLen()
	if len(p.StockIPv4Reverse) > MaxSystemDNSStockReverse || len(p.StockIPv4Reverse) != 0 && !p.SeparateTetherForwarder {
		return false
	}
	for i, r := range p.StockIPv4Reverse {
		if !usable(r.Local) || !usable(r.Upstream) || r.Local == r.Upstream || r.Local == p.Lease ||
			r.Table <= 1000 || r.Table == systemDNSLocalTable || r.Table == systemDNSUpstreamTable {
			return false
		}
		for _, prior := range p.StockIPv4Reverse[:i] {
			if prior.Local == r.Local && prior.Upstream == r.Upstream { return false }
		}
	}
	return (p.RelayPort==0 || p.RelayPort>=49152) && carrier && nameOK(p.Tun) && usable(p.Lease) && (!p.Physical.IsValid() || usable(p.Physical)) &&
		(!p.Tunnel.IsValid() || usable(p.Tunnel)) && (p.Physical.IsValid() || p.Tunnel.IsValid()) &&
		(!p.PhysicalSource.IsValid() ||
			p.Physical.IsValid() && usable(p.PhysicalSource) && p.PhysicalSource != p.Lease)
}

type systemDNSRule struct {
	pref   uint32
	family byte
	body   []byte
}

func (p SystemDNSPlan) rules() []systemDNSRule {
	var all []systemDNSRule
	port := binary.NativeEndian.AppendUint16(binary.NativeEndian.AppendUint16(nil, 53), 53)
	root := make([]byte, 8)
	add := func(family byte, pref uint32, action byte, table int, proto byte, mark int, src, dst netip.Addr, jump int, rootOnly bool) {
		a := dnsRule{dnsAttrPriority: dnsU32(pref), dnsAttrIif: []byte("lo\x00"), dnsAttrOrigin: {dnsOriginProtocol}}
		if table != 0 {
			a[dnsAttrTable] = dnsU32(uint32(table))
		}
		if jump != 0 {
			a[dnsAttrGoto] = dnsU32(uint32(jump))
		}
		if proto != 0 {
			a[dnsAttrIPProto] = []byte{proto}
			a[dnsAttrDPort] = port
		}
		if mark != 0 {
			a[dnsAttrMark] = dnsU32(uint32(mark))
			a[dnsAttrMask] = dnsU32(uint32(mark))
		}
		if mark != 0 || rootOnly {
			a[dnsAttrUID] = root
		}
		bits := byte(0)
		if dst.IsValid() {
			a[dnsAttrDst] = dst.AsSlice()
			bits = 32
		}
		if src.IsValid() {
			a[2] = src.AsSlice()
		}
		body := dnsRuleBody(action, bits, a)
		body[0] = family
		if src.IsValid() {
			body[2] = 32
		}
		all = append(all, systemDNSRule{pref, family, body})
	}
	const v4, v6 = unix.AF_INET, unix.AF_INET6
	none := netip.Addr{}
	for i, r := range p.StockIPv4Reverse {
		for j, proto := range []byte{unix.IPPROTO_UDP, unix.IPPROTO_TCP} {
			pref := uint32(systemDNSStockReversePref + 2*i + j)
			b := dnsRuleBody(1, 32, dnsRule{
				dnsAttrPriority: dnsU32(pref), dnsAttrIif: []byte("lo\x00"), dnsAttrOrigin: {dnsOriginProtocol},
				dnsAttrIPProto: {proto}, dnsAttrDPort: port, dnsAttrUID: root, dnsAttrMask: dnsU32(^uint32(0)),
				dnsAttrTable: dnsU32(r.Table), 2: r.Local.AsSlice(), dnsAttrDst: r.Upstream.AsSlice(),
			})
			b[0], b[2] = v4, 32
			all = append(all, systemDNSRule{pref, v4, b})
		}
	}
	if p.SeparateTetherForwarder {
		// AOSP TetherController::setDnsForwarders sets explicitlySelected
		// and protectedFromVpn. Do not exempt system Resolver, root, an app,
		// an entire mark, or forwarded packets. Managed downstream DNS has
		// already been selected by its own ingress TPROXY before dnsmasq.
		for _, family := range []byte{v4, v6} {
			add(family, 8396, dnsRuleNop, 0, 0, 0, none, none, 0, false)
			for i, proto := range []byte{unix.IPPROTO_UDP, unix.IPPROTO_TCP} {
				pref := uint32(systemDNSTetherPref+i)
				b := dnsRuleBody(dnsRuleGoto, 0, dnsRule{
					dnsAttrIif: []byte("lo\x00"), dnsAttrOrigin: {dnsOriginProtocol},
					dnsAttrPriority: dnsU32(pref), dnsAttrGoto: dnsU32(8396),
					dnsAttrIPProto: {proto}, dnsAttrDPort: port,
					dnsAttrUID: binary.NativeEndian.AppendUint32(dnsU32(dnsTetherUID), dnsTetherUID),
					dnsAttrMark: dnsU32(systemTunMarkMask), dnsAttrMask: dnsU32(systemTunMarkMask),
				})
				b[0] = family
				all = append(all, systemDNSRule{pref, family, b})
			}
		}
	} else if p.Physical.IsValid() {
		// The NOP sits immediately after our selectors; never jump past an
		// Android or a different route owner's policy window.
		add(v4, 8396, dnsRuleNop, 0, 0, 0, none, none, 0, false)
	}
	add(v6, 8392, 1, systemDNSLocalTable, 0, SystemDNSReplyMark, none, none, 0, false)
	for i, proto := range []byte{unix.IPPROTO_UDP, unix.IPPROTO_TCP} {
		if p.Tunnel.IsValid() {
			add(v4, uint32(8388+i), 1, systemDNSUpstreamTable, proto, SystemDNSUpstreamMark, p.Lease, p.Tunnel, 0, false)
			if p.ScopedDNSReverse {
				// The kernel reconstructs a reverse route from the lease to
				// the selected DNS server, without our outbound socket mark.
				// The same exact root/addresses/protocol/port still apply.
				// This is a route, not permission to send: OUTPUT still
				// requires the relay's original mark on actual DNS packets.
				add(v4, uint32(systemDNSReverseTunnelPref+i), 1, systemDNSUpstreamTable, proto, 0, p.Lease, p.Tunnel, 0, true)
			}
		}
		if p.Physical.IsValid() {
			add(v4, uint32(8390+i), dnsRuleGoto, 0, proto, SystemDNSUpstreamMark, none, p.Physical, 8396, false)
			if p.ScopedDNSReverse && p.PhysicalSource.IsValid() {
				add(v4, uint32(systemDNSReversePhysicalPref+i), dnsRuleGoto, 0, proto, 0, p.PhysicalSource, p.Physical, 8396, true)
			}
		}
	}
	// TPROXY selects the actual sharing interface and retains the original
	// port. Keep its stable local table and priority, but never classify
	// packets by a vendor-shared skb mark alone.
	for _, family := range []byte{v4, v6} {
		if p.RelayPort != 0 && !p.ScopedTetherInput {
			mark := dnsU32(SystemDNSInputMark)
			attrs := dnsRule{dnsAttrPriority: dnsU32(8393), dnsAttrMark: mark,
				dnsAttrMask: mark, dnsAttrTable: dnsU32(systemDNSLocalTable), dnsAttrOrigin: {dnsOriginProtocol}}
			emit := func() {
				b := dnsRuleBody(1, 0, attrs)
				b[0] = family
				all = append(all, systemDNSRule{8393, family, b})
			}
			if p.TetherDNSPortOnly {
				attrs[dnsAttrDPort] = port
				for _, protocol := range []byte{unix.IPPROTO_UDP, unix.IPPROTO_TCP} {
					attrs[dnsAttrIPProto] = []byte{protocol}
					emit()
				}
			} else {
				emit() // solely for exact recovery from older journals
			}
		}
		for i, proto := range []byte{unix.IPPROTO_UDP, unix.IPPROTO_TCP} {
			add(family, uint32(8394+i), 1, systemDNSLocalTable, proto, 0, none, none, 0, false)
		}
	}
	return all
}

type systemDNSRoute struct {
	family, table, typ, dst, dev, src string
}

func (p SystemDNSPlan) routes() []systemDNSRoute {
	tab := strconv.Itoa(systemDNSLocalTable)
	out := []systemDNSRoute{{"-4", tab, "local", "default", "lo", "127.0.0.1"},
		{"-6", tab, "local", "default", "lo", "::1"}}
	if p.Tunnel.IsValid() {
		out = append(out, systemDNSRoute{"-4", strconv.Itoa(systemDNSUpstreamTable), "unicast", p.Tunnel.String() + "/32", p.Tun, p.Lease.String()})
	}
	return out
}
func (r systemDNSRoute) change(action string) []string {
	a := []string{r.family, "route", action, r.typ, r.dst, "dev", r.dev, "src", r.src,
		"table", r.table, "proto", strconv.Itoa(dnsOriginProtocol)}
	return a
}
func (r systemDNSRoute) matches(typ, dst string, a map[string]string) bool {
	if r.typ != typ || (r.dst != dst && strings.TrimSuffix(r.dst, "/32") != dst) ||
		a["table"] != r.table || a["dev"] != r.dev || a["src"] != r.src ||
		a["proto"] != strconv.Itoa(dnsOriginProtocol) {
		return false
	}
	for k, v := range a {
		switch k {
		case "table", "dev", "src", "proto":
		case "scope":
			if typ == "local" && v != "host" || typ == "unicast" && v != "link" {
				return false
			}
		case "metric":
			if r.family != "-6" || v != "1024" {
				return false
			}
		case "pref":
			if r.family != "-6" || v != "medium" {
				return false
			}
		default:
			return false
		}
	}
	return true
}

type systemDNSGuard struct {
	family byte
	row    []string
}

func (p SystemDNSPlan) guards() []systemDNSGuard {
	var out []systemDNSGuard
	for _, family := range []byte{unix.AF_INET, unix.AF_INET6} {
		for _, proto := range []string{"udp", "tcp"} {
			row := []string{"OUTPUT", "!", "-o", "lo", "-p", proto, "-m", proto, "--dport", "53"}
			reject := "icmp6-port-unreachable"
			if family == unix.AF_INET {
				// Only rooted relay sockets can carry this reserved mark.
				// Its RPDB exemptions additionally require the exact chosen
				// upstream; application sockets never receive it.
				mark := fmt.Sprintf("%#x/%#x", SystemDNSUpstreamMark, SystemDNSUpstreamMark)
				row = append(row, "-m", "mark", "!", "--mark", mark)
				reject = "icmp-port-unreachable"
			}
			if p.SeparateTetherForwarder {
				// Keep OUTPUT closed if either the UID or the network flags
				// are wrong. Never insert an ACCEPT ahead of Android rules.
				uid := strconv.Itoa(dnsTetherUID)
				unauthorized := []string{"OUTPUT", "!", "-o", "lo", "-p", proto, "-m", proto,
					"--dport", "53", "-m", "owner", "--uid-owner", uid, "-m", "mark", "!",
					"--mark", fmt.Sprintf("%#x/%#x", systemTunMarkMask, systemTunMarkMask),
					"-m", "comment", "--comment", systemDNSMarker, "-j", "REJECT", "--reject-with", reject}
				out = append(out, systemDNSGuard{family, unauthorized})
				row = append(row, "-m", "owner", "!", "--uid-owner", uid)
			}
			add := func(extra ...string) {
				r := append(append([]string(nil), row...), extra...)
				r = append(r, "-m", "comment", "--comment", systemDNSMarker, "-j", "REJECT", "--reject-with", reject)
				out = append(out, systemDNSGuard{family, r})
			}
			if proto == "tcp" && p.CarrierPeer.IsValid() && p.CarrierPeer.Is4() == (family == unix.AF_INET) {
				// Ordinary TCP/53 is still selected by the RPDB. Only the
				// filter's last-resort rejection exempts this exact authenticated
				// address pair, owned by Root. AF_INET(6) raw TCP must not be
				// misclassified as DNS merely because its server chose port 53.
				width := strconv.Itoa(p.CarrierPeer.BitLen())
				dst := p.CarrierPeer.String() + "/" + width
				src := p.CarrierLocal.String() + "/" + width
				add("!", "-d", dst)
				add("-d", dst, "!", "-s", src)
				add("-d", dst, "-s", src, "-m", "owner", "!", "--uid-owner", "0")
			} else {
				add()
			}
		}
	}
	return out
}

// DNSProxyRow is shared by the local and downstream plan. TPROXY
// retains original destination/source tuples without requiring IPv6 NAT.
func DNSProxyRow(ipv6 bool, iface, source, marker string, port uint16, forwarded bool) []string {
    target,mark:="127.0.0.1","0x0/0x0"
    if ipv6 { target="::1" }
    if forwarded { mark="0x4000000/0x4000000" }
    row:=[]string{"PREROUTING","-i",iface}
    if source!="" {row=append(row,"-s",source)}
    return append(row,"-m","comment","--comment",marker,"-j","TPROXY",
        "--on-ip",target,"--on-port",strconv.Itoa(int(port)),"--tproxy-mark",mark)
}

func SystemDNSProxyRow(ipv6 bool, iface, source, marker, proto string, port uint16, forwarded bool) []string {
    r:=DNSProxyRow(ipv6,iface,source,marker,port,forwarded)
    // Keep protocol selectors explicit; states printed by iptables -S
    // canonicalize the mapped port, not the original transport port.
    head:=[]string{r[0],"-p",proto,"-m",proto,"--dport","53"}
    return append(head,r[1:]...)
}

func (p SystemDNSPlan) hooks() []systemDNSGuard {
    if p.RelayPort==0 { return nil } // old system-dns journal.
    var out []systemDNSGuard
    for _,f:=range []byte{unix.AF_INET,unix.AF_INET6} {
        for _,proto:=range []string{"tcp","udp"} {
            out=append(out,systemDNSGuard{f,SystemDNSProxyRow(f==unix.AF_INET6,"lo","",systemDNSHookMarker,proto,p.RelayPort,false)})
        }
    }
    return out
}

type SystemDNSOwner struct {
	owner *ManagedDNSOwner
	plan  SystemDNSPlan
}

type systemDNSState struct {
	head   bool
	rules  map[string]bool
	routes map[systemDNSRoute]bool
	guards []systemDNSGuard
	hooks []systemDNSGuard
}

func (s *SystemDNSOwner) state() (systemDNSState, error) {
	out := systemDNSState{head: true, rules: map[string]bool{}, routes: map[systemDNSRoute]bool{}}
	n, err := openDNSNetlink()
	if err != nil {
		return out, err
	}
	defer unix.Close(n.fd)
	expected := map[string]bool{}
	firstPref := uint32(systemDNSReverseTunnelPref)
	if s.plan.SeparateTetherForwarder { firstPref = systemDNSTetherPref }
	if len(s.plan.StockIPv4Reverse) != 0 { firstPref = systemDNSStockReversePref }
	for _, r := range s.plan.rules() {
		expected[string(r.body)] = true
	}
	for _, family := range []byte{unix.AF_INET, unix.AF_INET6} {
		req := dnsRuleBody(0, 0, nil)
		req[0] = family
		err = n.request(unix.RTM_GETRULE, unix.NLM_F_DUMP, req, func(b []byte) error {
			attrs, e := parseDNSRule(b)
			if e != nil {
				return e
			}
			pref, table := uint32(0), uint32(b[4])
			if raw := attrs[dnsAttrPriority]; len(raw) == 4 {
				pref = binary.NativeEndian.Uint32(raw)
			}
			if raw := attrs[dnsAttrTable]; len(raw) == 4 {
				table = binary.NativeEndian.Uint32(raw)
			}
			if (pref < firstPref || pref > 8396) && table != systemDNSLocalTable && table != systemDNSUpstreamTable {
				return nil
			}
			// Same canonical defaults as the existing DNS owner; this
			// readback additionally fences the address family.
			if b[0] != family {
				return errors.New("system DNS received foreign rule family")
			}
			if pref >= systemDNSStockReversePref && pref < systemDNSTetherPref {
				if m:=attrs[dnsAttrMark]; len(m)==4 && binary.NativeEndian.Uint32(m)==0 { delete(attrs,dnsAttrMark) }
			}
			v4 := append([]byte(nil), b...)
			v4[0] = unix.AF_INET
			k, e := managedRuleKey(v4, attrs)
			if e != nil {
				return e
			}
			key := string([]byte{family}) + k[1:]
			if !expected[key] || out.rules[key] {
				return errors.New("system DNS rule slot owned by another route")
			}
			out.rules[key] = true
			return nil
		})
		if err != nil {
			return out, err
		}
	}
	for _, family := range []string{"-4", "-6"} {
		result, e := s.owner.ip(family, "route", "show", "table", "all")
		if e != nil {
			return out, e
		}
		for _, line := range strings.Split(result, "\n") {
			if !strings.Contains(" "+line+" ", " table "+strconv.Itoa(systemDNSLocalTable)+" ") &&
				!strings.Contains(" "+line+" ", " table "+strconv.Itoa(systemDNSUpstreamTable)+" ") {
				continue
			}
			fields := strings.Fields(line)
			typ := "unicast"
			if len(fields) > 0 && fields[0] == "local" {
				typ = "local"
				fields = fields[1:]
			}
			if len(fields) == 0 || len(fields)%2 == 0 {
				return out, errors.New("invalid system DNS route readback")
			}
			a := map[string]string{}
			for i := 1; i < len(fields); i += 2 {
				if _, dup := a[fields[i]]; dup {
					return out, errors.New("ambiguous system DNS route")
				}
				a[fields[i]] = fields[i+1]
			}
			match := false
			for _, r := range s.plan.routes() {
				if r.family == family && r.matches(typ, fields[0], a) && !out.routes[r] {
					out.routes[r] = true
					match = true
					break
				}
			}
			if !match {
				return out, errors.New("system DNS table owned by another route")
			}
		}
	}
	for _, family := range []byte{unix.AF_INET, unix.AF_INET6} {
		prefix := []string{}
		if family == unix.AF_INET6 {
			prefix = append(prefix, DNS6Tool)
		}
		result, e := s.owner.fw(append(prefix, "-w", "2", "-t", "filter", "-S", "OUTPUT")...)
		if e != nil {
			return out, e
		}
		want := map[string]systemDNSGuard{}
		for _, g := range s.plan.guards() {
			if g.family == family {
				want[managedFirewallKey(g.row)] = g
			}
		}
		foreign := false
		for _, line := range strings.Split(result, "\n") {
			f := strings.Fields(line)
			if len(f) < 3 || f[0] != "-A" || f[1] != "OUTPUT" {
				continue
			}
			if !strings.Contains(line, systemDNSMarker) {
				foreign = true
				continue
			}
			key := managedFirewallKey(f[1:])
			g, ok := want[key]
			if !ok {
				return out, errors.New("system DNS egress guard owned by another route")
			}
			// While active all exact guards must be first. Recovery can
			// still remove these exact rows after another actor adds one.
			out.head = out.head && !foreign
			out.guards = append(out.guards, g)
			delete(want, key)
		}
	}
    if s.plan.RelayPort!=0 {
        for _, f:=range []byte{unix.AF_INET,unix.AF_INET6} {
            result,e:=s.kernelHookList(f)
            if e!=nil{return out,e}
            want:=map[string]systemDNSGuard{}
            for _,g:=range s.plan.hooks(){ if g.family==f { want[managedFirewallKey(g.row)]=g } }
            foreign:=false
            for _,line:=range strings.Split(result,"\n") {
                row:=strings.Fields(line)
                if len(row)<3 || row[0]!="-A" || row[1]!="PREROUTING" {continue}
                if !strings.Contains(line,systemDNSHookMarker) { foreign=true;continue }
                got,ok:=want[managedFirewallKey(row[1:])]
                if !ok {return out,errors.New("system DNS transparent hook belongs to another owner")}
                out.head=out.head&&!foreign
                out.hooks=append(out.hooks,got)
                delete(want,managedFirewallKey(row[1:]))
            }
        }
    }
	return out, nil
}
func (s *SystemDNSOwner) kernelHookList(f byte)(string,error) {
    a:=[]string{}
    if f==unix.AF_INET6 {a=append(a,DNS6Tool)}
    return s.owner.fw(append(a,"-w","2","-t","mangle","-S","PREROUTING")...)
}
func (s *SystemDNSOwner) hook(action string,g systemDNSGuard) error {
    a:=[]string{}
    if g.family==unix.AF_INET6 {a=append(a,DNS6Tool)}
    _,e:=s.owner.fw(append(append(a,"-w","2","-t","mangle",action),g.row...)...)
    return e
}
func (s *SystemDNSOwner) guard(action string, g systemDNSGuard) error {
	a := []string{}
	if g.family == unix.AF_INET6 {
		a = append(a, DNS6Tool)
	}
	a = append(a, "-w", "2", "-t", "filter", action)
	_, e := s.owner.fw(append(a, g.row...)...)
	return e
}
func (s *SystemDNSOwner) active() error {
	for _, g := range s.plan.guards() {
		if e := s.guard("-I", g); e != nil {
			return e
		}
	}
    // Bind was established by the caller. Publish hooks before sending
    // original DNS destinations to lo, with the existing output guard in place.
    for _,g:=range s.plan.hooks(){if e:=s.hook("-I",g);e!=nil{return e}}
	for _, r := range s.plan.routes() {
		if _, e := s.owner.ip(r.change("add")...); e != nil {
			return e
		}
	}
	n, e := openDNSNetlink()
	if e != nil {
		return e
	}
	defer unix.Close(n.fd)
	for _, r := range s.plan.rules() {
		if e = n.request(unix.RTM_NEWRULE, unix.NLM_F_ACK|unix.NLM_F_CREATE|unix.NLM_F_EXCL, r.body, nil); e != nil {
			return e
		}
	}
	x, e := s.state()
	if e != nil || !x.head || len(x.rules) != len(s.plan.rules()) || len(x.routes) != len(s.plan.routes()) || len(x.guards) != len(s.plan.guards()) || len(x.hooks)!=len(s.plan.hooks()) {
		return errors.Join(e, errors.New("system DNS install not verified"))
	}
	return nil
}
func (s *SystemDNSOwner) withdraw() error {
	x, e := s.state()
	if e != nil {
		return e
	}
	n, e := openDNSNetlink()
	if e != nil {
		return e
	}
	defer unix.Close(n.fd)
	rules := s.plan.rules()
	for i := len(rules) - 1; i >= 0; i-- {
		r := rules[i]
		if x.rules[string(r.body)] {
			if e = n.request(unix.RTM_DELRULE, unix.NLM_F_ACK, r.body, nil); e != nil {
				return fmt.Errorf("remove system DNS rule family=%d priority=%d: %w", r.family, r.pref, e)
			}
		}
	}
	for _, r := range s.plan.routes() {
		if x.routes[r] {
			if _, e = s.owner.ip(r.change("del")...); e != nil {
				return e
			}
		}
	}
    for _,g:=range x.hooks {if e=s.hook("-D",g);e!=nil{return e}}
	for _, g := range x.guards {
		if e = s.guard("-D", g); e != nil {
			return e
		}
	}
	x, e = s.state()
	if e != nil || len(x.rules)+len(x.routes)+len(x.guards)+len(x.hooks) != 0 {
		return errors.Join(e, errors.New("system DNS removal not verified"))
	}
	if e = os.Remove(s.owner.path); e != nil {
		return e
	}
	return parentSync(s.owner.path)
}
func openSystemDNS(ip, fw Runner, path string) (*SystemDNSOwner, error) {
	o, e := managedDNSOpen(ip, fw, path)
	if e != nil {
		return nil, e
	}
	o.path = filepath.Join(filepath.Dir(path), SystemDNSJournal)
	return &SystemDNSOwner{owner: o}, nil
}
func RecoverSystemDNS(ip, fw Runner, path string) error {
	s, e := openSystemDNS(ip, fw, path)
	if e != nil {
		return e
	}
	defer s.owner.lock.Close()
	f, e := openNoFollow(s.owner.path, syscall.O_RDONLY, 0)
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
	uid, ok := st.Sys().(*syscall.Stat_t)
	if !ok || uid.Uid != uint32(os.Geteuid()) || st.Mode().Perm() != 0600 || !st.Mode().IsRegular() ||
		st.Size() > maxJournalBytes {
		return errors.New("invalid system DNS journal")
	}
	dec := json.NewDecoder(io.LimitReader(f, maxJournalBytes+1))
	dec.DisallowUnknownFields()
	if e = dec.Decode(&s.plan); e != nil || !s.plan.valid() || dec.Decode(&struct{}{}) != io.EOF {
		return errors.New("invalid system DNS owner")
	}
	return s.withdraw()
}

// StartSystemDNS is called only after lease and ordinary route readback,
// and after both loopback DNS listener pairs are accepting.
func StartSystemDNS(ip, fw Runner, path string, plan SystemDNSPlan) (*SystemDNSOwner, error) {
	plan.TetherDNSPortOnly = true
	plan.ScopedDNSReverse = true
	plan.SeparateTetherForwarder = true
	if !plan.valid() {
		return nil, errors.New("invalid system DNS plan")
	}
	s, e := openSystemDNS(ip, fw, path)
	if e != nil {
		return nil, e
	}
	fail := func(err error) (*SystemDNSOwner, error) { return nil, errors.Join(err, s.owner.lock.Close()) }
	s.plan = plan
	x, e := s.state()
	if e != nil || len(x.rules)+len(x.routes)+len(x.guards)+len(x.hooks) != 0 {
		return fail(errors.Join(e, errors.New("system DNS already owned")))
	}
	data, e := json.Marshal(plan)
	if e != nil {
		return fail(e)
	}
	f, e := openNoFollow(s.owner.path, syscall.O_WRONLY|syscall.O_CREAT|syscall.O_EXCL, 0600)
	if e != nil {
		return fail(e)
	}
	written, e := f.Write(data)
	if e == nil && written != len(data) {
		e = io.ErrShortWrite
	}
	if e == nil {
		e = f.Sync()
	}
	e = errors.Join(e, f.Close())
	if e != nil {
		return fail(errors.Join(e, os.Remove(s.owner.path)))
	}
	if e = parentSync(s.owner.path); e != nil {
		return fail(errors.Join(e, os.Remove(s.owner.path)))
	}
	if e = s.active(); e != nil {
		return fail(errors.Join(e, s.withdraw()))
	}
	return s, nil
}
func (s *SystemDNSOwner) Stop() error {
	if s == nil || s.owner.lock == nil {
		return nil
	}
	if e := s.withdraw(); e != nil {
		return e
	}
	e := s.owner.lock.Close()
	s.owner.lock = nil
	return e
}
