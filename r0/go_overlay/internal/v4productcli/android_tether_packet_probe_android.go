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
	p.counters, e = rootjournal.NewTetherPathProbe(androidOwnedDNSFirewall, filepath.Join(dir, androidTetherPathJournal),
		rootjournal.TetherPathPlan{Slot: slot, Downstream: scope.name, Tun: tun, IPv4CIDR: scope.prefix.String()})
	if e != nil {
		androidTetherPathLog("COUNTERS_UNAVAILABLE")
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
