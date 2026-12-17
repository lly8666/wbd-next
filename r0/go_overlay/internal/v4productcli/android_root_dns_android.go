//go:build android && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"fmt"
	"net"
	"net/netip"

	"github.com/lly8666/wobuzhidao/internal/v4productcli/rootjournal"
	"golang.org/x/sys/unix"
)

func selectedAndroidLocalDNS(c config, link *net.Interface, addrs []net.Addr, tun string) (*rootjournal.SystemLocalDNS, error) {
	o := c.androidRoot
	if len(o.systemLocalDNS) == 0 {
		return nil, nil
	}
	fd, err := unix.Socket(unix.AF_INET, unix.SOCK_DGRAM|unix.SOCK_CLOEXEC, 0)
	if err != nil {
		return nil, err
	}
	defer unix.Close(fd)
	// Read the selected Network mark installed by Android's public API,
	// never derive it from the private representation of a Network handle.
	if err = bindOriginalAndroidNetwork(fd, o.handle); err != nil {
		return nil, err
	}
	mark, err := unix.GetsockoptInt(fd, unix.SOL_SOCKET, unix.SO_MARK)
	if err != nil || uint16(mark) == 0 {
		return nil, fmt.Errorf("selected Android Network lacks an IPv4 route mark")
	}
	plan := &rootjournal.SystemLocalDNS{NetID: uint16(mark)}
	markText := fmt.Sprintf("0x%x", uint32(mark))
	for _, resolver := range o.systemLocalDNS {
		if resolver == c.peerIP {
			continue // existing owned peer /32 already falls through
		}
		onLink := false
		for _, a := range addrs {
			p, e := netip.ParsePrefix(a.String())
			if e == nil && p.Addr().Is4() && p.Addr() != resolver && p.Contains(resolver) {
				onLink = true
				break
			}
		}
		if !onLink {
			continue
		}
		path, e := readOriginalLinuxUnderlayScoped(resolver, tun, markText)
		if e == nil && path.iface == link.Name && path.ifindex == uint32(link.Index) && !path.gateway.IsValid() {
			plan.Resolvers = append(plan.Resolvers, resolver)
		}
	}
	if len(plan.Resolvers) == 0 {
		return nil, nil
	}
	return plan, nil
}
