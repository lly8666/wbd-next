//go:build android && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"context"
	"log"
	"net"
	"net/netip"
	"os"
	"os/exec"
	"strings"
	"time"

	"github.com/lly8666/wobuzhidao/internal/v4productcli/rootjournal"
)

// Use a read-only FIB lookup at installation and two already-existing
// rule-counter reads before withdrawal. No probes on the wire, packet
// tracing, additional packet rules, or performance-loop sampling.
func reportAndroidTetherFIB(s androidLiveTetherScope, tun string, addrs []net.Addr, direct []string) {
	logResult := func(s string) { log.Print("V4_PUBLIC_ANDROID_TETHER_V4_FIB_" + s) }
	var src, dst netip.Addr
	for a := s.prefix.Addr().Next(); a.IsValid() && s.prefix.Contains(a) && s.prefix.Contains(a.Next()); a = a.Next() {
		inUse := false
		for _, v := range addrs {
			p, e := netip.ParsePrefix(v.String())
			inUse = inUse || e == nil && p.Addr() == a
		}
		if !inUse {
			src = a
			break
		}
	}
	for _, key := range []string{"198.18.0.1", "192.0.2.250", "203.0.113.250"} {
		a := netip.MustParseAddr(key)
		skip := s.prefix.Contains(a)
		for _, value := range direct {
			p, e := netip.ParsePrefix(value)
			skip = skip || e == nil && p.Contains(a)
		}
		if !skip {
			dst = a
			break
		}
	}
	if !src.IsValid() || !dst.IsValid() {
		logResult("UNAVAILABLE")
		return
	}
	ctx, cancel := context.WithTimeout(context.Background(), 500*time.Millisecond)
	defer cancel()
	cmd := exec.CommandContext(ctx, "ip", "-4", "route", "get", dst.String(), "from", src.String(), "iif", s.name)
	cmd.Env = append(os.Environ(), "LC_ALL=C")
	out, e := cmd.Output()
	if e != nil {
		logResult("UNAVAILABLE")
		return
	}
	if rootjournal.SelectedUIDRouteGetUsesTun(strings.TrimSpace(string(out)), tun) {
		logResult("TUN")
	} else {
		logResult("OTHER")
	}
}

func reportAndroidTetherForwarding(owner *rootjournal.TetherOwner) {
	ctx, cancel := context.WithTimeout(context.Background(), 750*time.Millisecond)
	defer cancel()
	v, e := owner.ObserveForwarding(func(a ...string) (string, error) {
		cmd := exec.CommandContext(ctx, "iptables", "-w", "1", "-t", a[0], "-vxnL", a[1])
		cmd.Env = append(os.Environ(), "LC_ALL=C")
		out, e := cmd.Output()
		return string(out), e
	})
	if e != nil {
		log.Print("V4_PUBLIC_ANDROID_TETHER_V4_FWD_UNAVAILABLE")
		return
	}
	state := "NONE"
	switch {
	case v.ToTunnel != 0 && v.ToDownstream != 0:
		state = "BOTH"
	case v.ToTunnel != 0:
		state = "OUT_ONLY"
	case v.ToDownstream != 0:
		state = "IN_ONLY"
	}
	log.Print("V4_PUBLIC_ANDROID_TETHER_V4_FWD_" + state)
	nat := "ZERO"
	if v.SNAT != 0 {
		nat = "SEEN"
	}
	log.Print("V4_PUBLIC_ANDROID_TETHER_V4_SNAT_" + nat)
}
