//go:build windows

package windowsclient

import (
	"net/netip"
	"path/filepath"
	"strings"
)

// IPv4 /1 captures never redirect IPv6. With an IPv6 server there is no
// IPv4 server escape to install, journal, or remove. Keep the real /128 as
// read-only path identity, not a route we claim to own. The v1/WFP and
// ordinary IPv4 compact plan and their recovery rules are unchanged.
func BuildNativeOuterNetworkPlan(cfg Config, peer netip.Addr) (NetworkPlan, error) {
	if peer.Is4() {
		cfg.Server4 = peer
		return BuildCompactNetworkPlan(cfg)
	}
	cfg.AdapterAlias = strings.TrimSpace(cfg.AdapterAlias)
	if !nativeIPv6Host(peer) || cfg.Server4.IsValid() || cfg.Physical.InterfaceIndex == 0 ||
		cfg.AdapterAlias == "" || strings.ContainsAny(cfg.AdapterAlias, "\r\n") ||
		strings.TrimSpace(cfg.StatePath) == "" || cfg.TunnelMTU < 576 || cfg.TunnelMTU > 1500 ||
		!cfg.Lease4.IsValid() || !cfg.Lease4.Addr().Is4() || cfg.Lease4.Bits() != 32 ||
		len(cfg.DNSServers4) != 1 || !cfg.DNSServers4[0].Is4() || !cfg.DNSServers4[0].IsGlobalUnicast() {
		return NetworkPlan{}, ErrNetworkPlan
	}
	p := NetworkPlan{
		Schema: StateSchema, AdapterAlias: cfg.AdapterAlias, StatePath: filepath.Clean(cfg.StatePath),
		Lease4: cfg.Lease4, TunnelMTU: cfg.TunnelMTU, Physical: cfg.Physical,
		UnderlayRoute: OwnedRoute{Kind: "outer6", Prefix: netip.PrefixFrom(peer, 128), InterfaceIndex: cfg.Physical.InterfaceIndex},
		DNSServers4:   []netip.Addr{cfg.DNSServers4[0]},
	}
	for _, prefix := range []netip.Prefix{
		netip.MustParsePrefix("0.0.0.0/1"), netip.MustParsePrefix("128.0.0.0/1"),
		netip.PrefixFrom(p.DNSServers4[0], 32),
	} {
		p.CaptureRoutes = append(p.CaptureRoutes, OwnedRoute{Kind: "capture", Prefix: prefix, AdapterAlias: p.AdapterAlias})
	}
	return p, nil
}

func n4NoWFPCompactRouteKeys(plan NetworkPlan, idx uint32) ([]NativeRouteKey, error) {
	if plan.UnderlayRoute.Kind != "outer6" {
		return N4BuildCompactNativeRouteKeys(plan, idx)
	}
	u := plan.UnderlayRoute
	if !nativeIPv6Host(u.Prefix.Addr()) || u.Prefix.Bits() != 128 || u.InterfaceIndex == 0 ||
		u.InterfaceIndex != plan.Physical.InterfaceIndex || idx == u.InterfaceIndex || plan.Server4.IsValid() ||
		len(plan.DirectRoutes) != 0 || len(plan.CaptureRoutes) != 3 || len(plan.DNSServers4) != 1 ||
		plan.CaptureRoutes[2].Prefix != netip.PrefixFrom(plan.DNSServers4[0], 32) {
		return nil, ErrNetworkPlan
	}
	keys := make([]NativeRouteKey, 0, 4)
	for _, r := range plan.CaptureRoutes {
		if r.Kind != "capture" || r.InterfaceIndex != 0 || r.AdapterAlias != plan.AdapterAlias {
			return nil, ErrNetworkPlan
		}
		keys = append(keys, NativeRouteKey{Prefix: r.Prefix, Interface: idx, NextHop: netip.IPv4Unspecified(), Metric: 5})
	}
	if err := n4NoWFPValidateRouteBatch(keys, idx); err != nil {
		return nil, err
	}
	return keys, nil
}

// A v2 capture-only receipt is unambiguous: the very first key is the
// lower /1, not a physical /32. On crash recovery require EVERY entry on
// the exact prior Wintun, with just the two halves, one DNS and optional
// owned TCP peer. Never reinterpret a malformed physical escape as a /1.
var n4IPv6CaptureHalves = [...]netip.Prefix{
	netip.MustParsePrefix("::/1"), netip.MustParsePrefix("8000::/1"),
}

func n4NoWFPAppendIPv6Capture(keys []NativeRouteKey, idx uint32) ([]NativeRouteKey, error) {
	keys = append([]NativeRouteKey(nil), keys...)
	for _, prefix := range n4IPv6CaptureHalves {
		keys = append(keys, NativeRouteKey{Prefix: prefix, Interface: idx, NextHop: netip.IPv6Unspecified(), Metric: 5})
	}
	if err := n4NoWFPValidateRouteBatch(keys, idx); err != nil {
		return nil, err
	}
	return keys, nil
}

func n4NoWFPValidateRouteBatch(keys []NativeRouteKey, idx uint32) error {
	// Only the exact two on-link routes on our Wintun may extend a
	// previously valid IPv4 receipt. Never mutate a physical IPv6 route.
	if n := len(keys); n >= 2 && keys[n-1].Prefix.Addr().Is6() {
		if idx == 0 {
			return ErrNetworkPlan
		}
		for i, prefix := range n4IPv6CaptureHalves {
			if keys[n-2+i] != (NativeRouteKey{Prefix: prefix, Interface: idx, NextHop: netip.IPv6Unspecified(), Metric: 5}) {
				return ErrNetworkPlan
			}
		}
		keys = keys[:n-2]
	}
	for _, k := range keys {
		if !k.Prefix.Addr().Is4() {
			return ErrNetworkPlan
		}
	}
	if len(keys) == 0 || keys[0].Prefix.Bits() != 1 {
		return n4ValidateRouteBatch(keys)
	}
	if idx == 0 || (len(keys) != 3 && len(keys) != 4) ||
		keys[0].Prefix != netip.MustParsePrefix("0.0.0.0/1") ||
		keys[1].Prefix != netip.MustParsePrefix("128.0.0.0/1") {
		return ErrNetworkPlan
	}
	for i, k := range keys {
		if k.Interface != idx || k.Metric != 5 || k.NextHop != netip.IPv4Unspecified() {
			return ErrNetworkPlan
		}
		if i < 2 {
			continue
		}
		a := k.Prefix.Addr()
		if !a.Is4() || !a.IsGlobalUnicast() || k.Prefix.Bits() != 32 {
			return ErrNetworkPlan
		}
		if i == 3 {
			ip := a.As4()
			if ip[0] != 198 || ip[1] != 19 || ip[3] == 0 || ip[3] == 255 || k.Prefix == keys[2].Prefix {
				return ErrNetworkPlan
			}
		}
	}
	return nil
}
