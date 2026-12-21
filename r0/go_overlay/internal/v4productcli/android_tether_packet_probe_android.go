//go:build android && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"context"
	"log"
	"net"
	"net/netip"
	"os"
	"os/exec"
	"path/filepath"
	"strconv"
	"strings"
	"time"

	"github.com/lly8666/wobuzhidao/internal/v4productcli/rootjournal"
)

const androidTetherPathJournal = "tether-packet-witness.json"

type androidTetherPathProbe struct {
	selected        *rootjournal.TetherProbeTap
	members         []*rootjournal.TetherProbeTap
	counters        *rootjournal.TetherPathOwner
	stages          *rootjournal.TetherPathOwner
	kernelStart     map[string]uint64
	membersUntested bool
	scope           androidLiveTetherScope
	tun             string
}

func androidTetherPathLog(stage string) {
	log.Print("V4_PUBLIC_ANDROID_TETHER_PATH_" + stage)
}
func startAndroidTetherPathProbe(dir string, scope androidLiveTetherScope, slot int, tun, physical string) *androidTetherPathProbe {
	p := &androidTetherPathProbe{scope: scope, tun: tun}
	var e error
	p.selected, _ = rootjournal.StartTetherProbeTap(scope.index, scope.prefix)
	// Observe only the Android-selected interface and confirmed ports of
	// that same bridge, never the outer server carrier or unrelated Wi-Fi.
	children, de := os.ReadDir(filepath.Join("/sys/class/net", scope.name, "brif"))
	p.membersUntested = de != nil && !os.IsNotExist(de)
	for _, child := range children {
		name := child.Name()
		if !androidTetherInterfaceName.MatchString(name) || name == tun || name == physical || len(p.members) >= 6 {
			p.membersUntested = true
			continue
		}
		iface, e := net.InterfaceByName(name)
		b, f := os.ReadFile(filepath.Join("/sys/class/net", name, "master/ifindex"))
		if e != nil || f != nil || strings.TrimSpace(string(b)) != strconv.Itoa(scope.index) {
			p.membersUntested = true
			continue
		}
		a, e := rootjournal.StartTetherProbeTap(iface.Index, scope.prefix)
		if e != nil {
			p.membersUntested = true
			continue
		}
		p.members = append(p.members, a)
	}
	plan := rootjournal.TetherPathPlan{Slot: slot, Downstream: scope.name, Tun: tun, IPv4CIDR: scope.prefix.String()}
	p.counters, e = rootjournal.NewTetherPathProbe(androidOwnedDNSFirewall, filepath.Join(dir, androidTetherPathJournal), plan)
	if e != nil {
		androidTetherPathLog("COUNTERS_UNAVAILABLE")
	}
	p.stages, e = rootjournal.NewTetherStageProbe(androidOwnedDNSFirewall, androidTetherStageBatch, dir, plan)
	if e != nil {
		androidTetherStageLog("UNAVAILABLE")
	} else {
		p.kernelStart = androidTetherKernelClues()
		androidTetherStageLog("ARMED")
	}
	androidTetherPathLog("ARMED")
	return p
}

func (p *androidTetherPathProbe) Close() {
	seen := p.selected.Stop()
	if p.selected == nil {
		androidTetherPathLog("SELECTED_UNAVAILABLE")
	} else if seen.Received {
		androidTetherPathLog("SELECTED_SEEN")
	} else {
		androidTetherPathLog("SELECTED_NONE")
	}
	member, wrong := false, seen.OtherSource
	for _, child := range p.members {
		v := child.Stop()
		member = member || v.Received
		wrong = wrong || v.OtherSource
	}
	if member {
		androidTetherPathLog("MEMBER_SEEN")
	} else if p.membersUntested {
		androidTetherPathLog("MEMBER_UNAVAILABLE")
	} else {
		androidTetherPathLog("MEMBER_NONE")
	}
	if wrong {
		androidTetherPathLog("SOURCE_OTHER_SUBNET")
	}
	if seen.Last.IsValid() {
		p.reportRealFIB(seen.Last)
	}
	root := filepath.Join("/proc/sys/net/ipv4/conf", p.scope.name)
	if b, e := os.ReadFile(filepath.Join(root, "forwarding")); e == nil && strings.TrimSpace(string(b)) == "0" {
		androidTetherPathLog("FORWARDING_DISABLED")
	}
	rpf, rpfValid := 0, true
	for _, name := range []string{p.scope.name, "all"} {
		b, e := os.ReadFile(filepath.Join("/proc/sys/net/ipv4/conf", name, "rp_filter"))
		i, er := strconv.Atoi(strings.TrimSpace(string(b)))
		rpfValid = rpfValid && e == nil && er == nil && i >= 0 && i <= 2
		if i > rpf {
			rpf = i
		}
	}
	if rpfValid && rpf == 1 {
		androidTetherPathLog("RPF_STRICT")
	}
	p.closeStages(seen.Last)
	if p.counters == nil {
		return
	}
	ctx, cancel := context.WithTimeout(context.Background(), 900*time.Millisecond)
	c, e := p.counters.Counters(func(args ...string) (string, error) {
		cmd := exec.CommandContext(ctx, "iptables", "-w", "1", "-t", args[0], "-vxnL", args[1])
		cmd.Env = append(os.Environ(), "LC_ALL=C")
		out, e := cmd.Output()
		return string(out), e
	})
	cancel()
	if e != nil {
		androidTetherPathLog("COUNTERS_UNAVAILABLE")
	} else {
		switch {
		case c.RawSelected != 0:
			androidTetherPathLog("RAW_SELECTED")
		case c.RawAny != 0:
			androidTetherPathLog("RAW_OTHER_IF")
		default:
			androidTetherPathLog("RAW_NONE")
		}
		switch {
		case c.ForwardTun != 0:
			androidTetherPathLog("FORWARD_TUN")
		case c.ForwardAny != 0:
			androidTetherPathLog("FORWARD_OTHER")
		default:
			androidTetherPathLog("FORWARD_NONE")
		}
	}
	if e = p.counters.Stop(); e != nil {
		androidTetherPathLog("CLEANUP_UNAVAILABLE")
	}
}

func (p *androidTetherPathProbe) reportRealFIB(a netip.Addr) {
	ctx, cancel := context.WithTimeout(context.Background(), 500*time.Millisecond)
	defer cancel()
	cmd := exec.CommandContext(ctx, "ip", "-4", "route", "get", rootjournal.TetherPathProbeIPv4, "from", a.String(), "iif", p.scope.name)
	cmd.Env = append(os.Environ(), "LC_ALL=C")
	x, e := cmd.Output()
	switch {
	case e != nil:
		androidTetherPathLog("REAL_FIB_UNAVAILABLE")
	case rootjournal.SelectedUIDRouteGetUsesTun(string(x), p.tun):
		androidTetherPathLog("REAL_FIB_TUN")
	default:
		androidTetherPathLog("REAL_FIB_OTHER")
	}
}

func androidTetherStageLog(stage string) {
	log.Print("V4_PUBLIC_ANDROID_TETHER_STAGE_" + stage)
}

func (p *androidTetherPathProbe) closeStages(source netip.Addr) {
	if p.stages == nil {
		return
	}
	ctx, cancel := context.WithTimeout(context.Background(), 1800*time.Millisecond)
	data, e := p.stages.StageCounts(func(args ...string) (string, error) {
		cmd := exec.CommandContext(ctx, "iptables", "-w", "1", "-t", args[0], "-vxnL", args[1])
		cmd.Env = append(os.Environ(), "LC_ALL=C")
		o, e := cmd.Output()
		return string(o), e
	})
	cancel()
	if e != nil {
		androidTetherStageLog("COUNTERS_UNAVAILABLE")
	} else {
		for _, s := range rootjournal.TetherStageResults(data) {
			androidTetherStageLog(s)
		}
		if data["icmp-PRE_END"] != 0 {
			if mark, ok := data.ICMPMark(); ok {
				switch {
				case mark&rootjournal.SystemDNSInputMark != 0:
					androidTetherStageLog("ICMP_MARK_DNSBIT")
				case mark == 0:
					androidTetherStageLog("ICMP_MARK_ZERO")
				default:
					androidTetherStageLog("ICMP_MARK_OTHER")
				}
				p.reportICMPMarkFIB(source, mark)
			} else {
				androidTetherStageLog("ICMP_MARK_MIXED_OR_UNAVAILABLE")
			}
		}
		for k, now := range androidTetherKernelClues() {
			if then, ok := p.kernelStart[k]; ok && now > then {
				androidTetherStageLog("SHARED_" + k + "_DELTA")
			}
		}
	}
	if e = p.stages.Stop(); e != nil {
		androidTetherStageLog("CLEANUP_UNAVAILABLE")
	}
}

func (p *androidTetherPathProbe) reportICMPMarkFIB(source netip.Addr, mark uint32) {
	if !source.IsValid() {
		androidTetherStageLog("ICMP_MARK_FIB_UNAVAILABLE")
		return
	}
	ctx, cancel := context.WithTimeout(context.Background(), 550*time.Millisecond)
	defer cancel()
	cmd := exec.CommandContext(ctx, "ip", "-4", "route", "get", rootjournal.TetherPathProbeIPv4,
		"from", source.String(), "iif", p.scope.name, "ipproto", "icmp", "mark",
		"0x"+strconv.FormatUint(uint64(mark), 16))
	cmd.Env = append(os.Environ(), "LC_ALL=C")
	b, e := cmd.Output()
	switch {
	case e != nil:
		androidTetherStageLog("ICMP_MARK_FIB_UNAVAILABLE")
	case strings.HasPrefix(strings.TrimSpace(string(b)), "local "):
		androidTetherStageLog("ICMP_MARK_FIB_LOCAL")
	case rootjournal.SelectedUIDRouteGetUsesTun(string(b), p.tun):
		androidTetherStageLog("ICMP_MARK_FIB_TUN")
	default:
		androidTetherStageLog("ICMP_MARK_FIB_OTHER")
	}
}

// These kernel counters are network-namespace wide. A delta is a clue
// only and is never represented as an exact probe's drop reason.
func androidTetherKernelClues() map[string]uint64 {
	r := make(map[string]uint64)
	save := func(k, x string) {
		if v, e := strconv.ParseUint(x, 10, 64); e == nil {
			r[k] = v
		}
	}
	wanted := map[string]string{
		"Ip.InHdrErrors": "IP_HEADER", "Ip.InAddrErrors": "IP_ADDRESS",
		"IpExt.InNoRoutes": "NO_ROUTE", "TcpExt.IPReversePathFilter": "RPF",
		"XfrmInPolBlock": "PLATFORM_POLICY_IN", "XfrmOutPolBlock": "PLATFORM_POLICY_OUT",
	}
	for _, node := range []string{"snmp", "netstat", "xfrm_stat"} {
		b, e := os.ReadFile("/proc/net/" + node)
		if e != nil || len(b) > 90000 {
			continue
		}
		prev := make(map[string][]string)
		for _, line := range strings.Split(string(b), "\n") {
			words := strings.Fields(line)
			if len(words) < 2 {
				continue
			}
			key := words[0]
			if node == "xfrm_stat" {
				if label := wanted[key]; label != "" {
					save(label, words[1])
				}
				continue
			}
			if header, ok := prev[key]; ok && len(header) == len(words) {
				for i := 1; i < len(header); i++ {
					if label := wanted[strings.TrimSuffix(key, ":")+"."+header[i]]; label != "" {
						save(label, words[i])
					}
				}
				delete(prev, key)
			} else {
				prev[key] = words
			}
		}
	}
	return r
}
