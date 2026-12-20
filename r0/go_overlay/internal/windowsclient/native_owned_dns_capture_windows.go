//go:build windows

package windowsclient

import (
	"context"
	"fmt"
	"net/netip"
	"slices"
	"strings"
	"syscall"
	"unsafe"

	"golang.org/x/sys/windows"
)

const (
	n4MaxExtraDNS4 = 4
	// Separate only the supplemental /32s from the existing compact route
	// receipt. This is a cold route lookup, not an IP/port packet rule.
	n4ExtraDNSMetric     = 4
	n4ExtraDNSKind       = "dns-capture"
	n4GAAIncludeGateways = 0x0080 // winsock2/iphlpapi GetAdaptersAddresses
)

var n4ReservedDNSCapture4 = netip.MustParsePrefix("198.18.0.0/15")

func n4DedicatedDNS4(a netip.Addr) bool {
	return a.Is4() && a.IsGlobalUnicast() && !n4ReservedDNSCapture4.Contains(a)
}

// ParseDedicatedDNSCapture4 accepts only explicitly designated IPv4 DNS
// endpoints. A host route affects every protocol to that one address;
// never synthesize it for arbitrary advertised adapter addresses.
func ParseDedicatedDNSCapture4(text string) ([]netip.Addr, error) {
	if strings.TrimSpace(text) == "" {
		return nil, nil
	}
	parts := strings.Split(text, ",")
	if len(parts) > n4MaxExtraDNS4 {
		return nil, fmt.Errorf("dns.capture4: at most %d dedicated IPv4 resolvers", n4MaxExtraDNS4)
	}
	addrs := make([]netip.Addr, 0, len(parts))
	for _, raw := range parts {
		a, err := netip.ParseAddr(strings.TrimSpace(raw))
		if err != nil || !n4DedicatedDNS4(a) || slices.Contains(addrs, a) {
			return nil, fmt.Errorf("dns.capture4: requires distinct dedicated IPv4 resolver addresses (no CIDR, port, local or product-reserved address)")
		}
		addrs = append(addrs, a)
	}
	slices.SortFunc(addrs, netip.Addr.Compare)
	return addrs, nil
}

// ValidateDedicatedDNSCapture4 reads only OS routing facts. In particular
// a router that also answers DNS must not have its general host traffic
// redirected to Wintun. Repeat once before the exact route Apply, not
// per packet. No physical interface DNS or policy is changed.
func ValidateDedicatedDNSCapture4(ctx context.Context, extra []netip.Addr, peer netip.Addr) error {
	if len(extra) == 0 {
		return nil
	}
	if len(extra) > n4MaxExtraDNS4 {
		return ErrNetworkPlan
	}
	for i, a := range extra {
		if !n4DedicatedDNS4(a) || a == peer || (i > 0 && extra[i-1].Compare(a) >= 0) {
			return fmt.Errorf("dns.capture4: an address conflicts with the outer server or is not a distinct dedicated IPv4 DNS")
		}
	}
	size := uint32(16 * 1024)
	for attempt := 0; attempt < 3 && size > 0 && size <= 1<<20; attempt++ {
		if err := ctx.Err(); err != nil {
			return err
		}
		buf := make([]byte, size)
		adapters := (*windows.IpAdapterAddresses)(unsafe.Pointer(&buf[0]))
		err := windows.GetAdaptersAddresses(windows.AF_INET, n4GAAIncludeGateways, 0, adapters, &size)
		if err == windows.ERROR_BUFFER_OVERFLOW {
			continue
		}
		if err != nil {
			return fmt.Errorf("dns.capture4: enumerate Windows local addresses and gateways: %w", err)
		}
		conflict := func(ip []byte) bool {
			a, ok := netip.AddrFromSlice(ip)
			return ok && slices.Contains(extra, a.Unmap())
		}
		for a := adapters; a != nil; a = a.Next {
			for u := a.FirstUnicastAddress; u != nil; u = u.Next {
				if conflict(u.Address.IP()) {
					return fmt.Errorf("dns.capture4: a resolver address is local to this computer")
				}
			}
			for g := a.FirstGatewayAddress; g != nil; g = g.Next {
				if conflict(g.Address.IP()) {
					return fmt.Errorf("dns.capture4: a resolver is an existing gateway; do not route that address to Wintun")
				}
			}
		}
		return nil
	}
	return fmt.Errorf("dns.capture4: Windows addresses changed during route preparation")
}

func n4AddDedicatedDNS4(plan NetworkPlan, extra []netip.Addr) (NetworkPlan, error) {
	if len(extra) == 0 {
		return plan, nil
	}
	if len(extra) > n4MaxExtraDNS4 || len(plan.DNSServers4) != 1 {
		return NetworkPlan{}, ErrNetworkPlan
	}
	plan.CaptureRoutes = append([]OwnedRoute(nil), plan.CaptureRoutes...)
	for i, a := range extra {
		if !n4DedicatedDNS4(a) || (i > 0 && extra[i-1].Compare(a) >= 0) ||
			a == plan.Server4 || a == plan.Lease4.Addr() || a == plan.Physical.NextHop4 ||
			a == plan.DNSServers4[0] {
			return NetworkPlan{}, fmt.Errorf("dns.capture4: conflicts with the server, lease, gateway or primary tunnel DNS")
		}
		plan.CaptureRoutes = append(plan.CaptureRoutes, OwnedRoute{
			Kind: n4ExtraDNSKind, Prefix: netip.PrefixFrom(a, 32), AdapterAlias: plan.AdapterAlias,
		})
	}
	return plan, nil
}

func n4VerifyDedicatedDNSBestInterface(keys []NativeRouteKey) (int, error) {
	count := 0
	for _, key := range keys {
		if key.Metric != n4ExtraDNSMetric {
			continue
		}
		if err := n4BestInterfaceEx.Find(); err != nil {
			return 0, err
		}
		dst := n4NativeRouteIPv4(key.Prefix.Addr())
		var i uint32
		rc, _, _ := n4BestInterfaceEx.Call(uintptr(unsafe.Pointer(&dst)), uintptr(unsafe.Pointer(&i)))
		if rc != 0 {
			return 0, fmt.Errorf("dns.capture4: GetBestInterfaceEx: %w", syscall.Errno(rc))
		}
		if i != key.Interface {
			return 0, fmt.Errorf("dns.capture4: the winning default-socket route is not on the owned Wintun")
		}
		count++
	}
	return count, nil
}
