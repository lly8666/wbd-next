//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"fmt"
	"net"
	"net/netip"
	"strconv"
	"strings"
)

// AOSP's stock ip can accept -j yet return text. This parser accepts only a
// single successful route-get result for the requested numeric peer, with
// optional cache continuation. It does not infer route ownership.
func parseAndroidRouteText(raw []byte, peer netip.Addr, tunName string, getInterface func(string) (*net.Interface, error)) (originalLinuxUnderlay, error) {
	var zero originalLinuxUnderlay
	if len(raw) == 0 || len(raw) > 4096 {
		return zero, fmt.Errorf("Android route readback size invalid")
	}
	lines := strings.Split(strings.TrimSpace(string(raw)), "\n")
	first := strings.Fields(lines[0])
	if len(first) == 0 {
		return zero, fmt.Errorf("Android route readback empty")
	}
	addr, e := netip.ParseAddr(first[0])
	if e != nil {
		prefix, prefixErr := netip.ParsePrefix(first[0])
		if prefixErr != nil || prefix.Bits() != peer.BitLen() {
			return zero, fmt.Errorf("Android route readback lacks exact requested destination")
		}
		addr = prefix.Addr()
	}
	if addr != peer {
		return zero, fmt.Errorf("Android route readback destination mismatch")
	}
	tokens := append([]string(nil), first[1:]...)
	for _, line := range lines[1:] {
		continuation := strings.Fields(line)
		if len(continuation) == 0 {
			continue
		}
		if continuation[0] != "cache" {
			return zero, fmt.Errorf("Android route readback has multiple routes")
		}
		tokens = append(tokens, continuation[1:]...)
	}
	r := originalRouteJSON{Dst: peer.String()}
	seen := map[string]bool{}
	for i := 0; i < len(tokens); i++ {
		switch tokens[i] {
		case "local", "blackhole", "unreachable", "prohibit", "throw", "nexthop", "linkdown":
			return zero, fmt.Errorf("Android route readback is not a usable physical route")
		case "dev", "src", "via", "mtu":
			key := tokens[i]
			if seen[key] || i+1 >= len(tokens) {
				return zero, fmt.Errorf("invalid Android route %s readback", key)
			}
			seen[key] = true
			i++
			switch key {
			case "dev":
				r.Dev = tokens[i]
			case "src":
				r.Src = tokens[i]
			case "via":
				r.Gateway = tokens[i]
			case "mtu":
				if tokens[i] == "lock" {
					i++
					if i >= len(tokens) {
						return zero, fmt.Errorf("missing locked Android route MTU")
					}
				}
				size, err := strconv.Atoi(tokens[i])
				if err != nil || size <= 0 {
					return zero, fmt.Errorf("invalid Android route MTU readback")
				}
				r.MTU = size
			}
		}
	}
	return validateOriginalRoute(r, peer, tunName, getInterface)
}
