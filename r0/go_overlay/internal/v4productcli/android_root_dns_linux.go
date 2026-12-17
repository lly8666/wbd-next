//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"fmt"
	"net/netip"
	"sort"
	"strings"

	"github.com/lly8666/wobuzhidao/internal/v4productcli/rootjournal"
)

// Only the authorized launcher passes this cold LinkProperties snapshot;
// it is not a user/profile resolver choice, fallback, or peer bootstrap.
func parseAndroidSystemLocalDNS(raw string) ([]netip.Addr, error) {
	if raw == "" {
		return nil, nil
	}
	if len(raw) > rootjournal.MaxSystemLocalDNS*16-1 {
		return nil, fmt.Errorf("invalid bounded Android local DNS snapshot")
	}
	parts := strings.Split(raw, ",")
	if len(parts) > rootjournal.MaxSystemLocalDNS {
		return nil, fmt.Errorf("too many Android local DNS addresses")
	}
	out := make([]netip.Addr, 0, len(parts))
	for _, s := range parts {
		ip, err := netip.ParseAddr(s)
		if err != nil || !ip.Is4() || !ip.IsGlobalUnicast() || ip.IsLoopback() || ip.String() != s {
			return nil, fmt.Errorf("invalid Android local IPv4 resolver")
		}
		out = append(out, ip)
	}
	sort.Slice(out, func(i, j int) bool { return out[i].Compare(out[j]) < 0 })
	n := 0
	for _, ip := range out {
		if n == 0 || out[n-1] != ip {
			out[n] = ip
			n++
		}
	}
	return out[:n], nil
}
