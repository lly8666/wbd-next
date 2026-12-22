//go:build windows

package windowsclient

import (
	"errors"
	"fmt"
	"net"
	"net/netip"
	"unsafe"

	"golang.org/x/sys/windows"
)

// PhysicalSystemSplitDNS4 reads the ordinary IPv4 DNS configured on the
// selected underlay. Call after owned-state recovery and before Wintun apply.
// It does not invoke the DNS Client service (which would use the managed
// Wintun after Apply), modify the underlay, or change encrypted DNS settings.
func PhysicalSystemSplitDNS4(ifindex uint32, outerIPv6 bool, tunAlias string) (resolver, source netip.Addr, index uint32, err error) {
	if ifindex == 0 {
		return resolver, source, 0, ErrPhysicalUnderlay
	}
	const flags = windows.GAA_FLAG_SKIP_ANYCAST | windows.GAA_FLAG_SKIP_MULTICAST
	size := uint32(16 * 1024)
	for attempt := 0; attempt < 3; attempt++ {
		buf := make([]byte, size)
		first := (*windows.IpAdapterAddresses)(unsafe.Pointer(&buf[0]))
		e := windows.GetAdaptersAddresses(windows.AF_UNSPEC, flags, 0, first, &size)
		if errors.Is(e, windows.ERROR_BUFFER_OVERFLOW) {
			continue
		}
		if e != nil {
			return resolver, source, 0, fmt.Errorf("GetAdaptersAddresses: %w", e)
		}
		for a := first; a != nil; a = a.Next {
			matches := (!outerIPv6 && a.IfIndex == ifindex) || (outerIPv6 && a.Ipv6IfIndex == ifindex)
			if !matches || a.IfIndex == 0 || a.OperStatus != windows.IfOperStatusUp || a.IfType == windows.IF_TYPE_SOFTWARE_LOOPBACK {
				continue
			}
			if tun, e := net.InterfaceByName(tunAlias); e == nil && uint32(tun.Index) == a.IfIndex {
				break
			}
			for n := a.FirstDnsServerAddress; n != nil; n = n.Next {
				ip, ok := netip.AddrFromSlice(n.Address.IP().To4())
				if !ok || !ip.IsGlobalUnicast() || ip == preferredAdapterIPv4(a) {
					continue
				}
				src, idx, e := SelectDirectIPv4SourceOnInterface(ip, tunAlias, a.IfIndex)
				if e == nil {
					return ip, src, idx, nil
				}
			}
			break
		}
		return resolver, source, 0, fmt.Errorf("selected Windows uplink %d has no usable ordinary IPv4 DNS", ifindex)
	}
	return resolver, source, 0, errors.New("GetAdaptersAddresses buffer size changed repeatedly")
}
