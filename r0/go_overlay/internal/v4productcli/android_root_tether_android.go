//go:build android && cgo && wbd_v4_embedded_go

package v4productcli

import (
    "fmt"
    "net"
    "net/netip"
    "os"
    "strings"

    "github.com/lly8666/wobuzhidao/internal/v4productcli/rootjournal"
)

// The Android App selects an active OS-owned downstream. Recheck its identity
// and attached subnet just before installing the authenticated lease's scope.
func startAndroidOwnedTether(c config, tun string, lease netip.Prefix, direct []string) (*rootjournal.TetherOwner, error) {
    downstream, err := net.InterfaceByName(c.tetherInterface)
    if err != nil || downstream.Index != c.tetherIfIndex || downstream.Flags&net.FlagUp == 0 ||
        downstream.Name == c.rawInterface || downstream.Name == tun {
        return nil, fmt.Errorf("Android selected sharing downstream changed")
    }
    subnet, err := netip.ParsePrefix(c.tetherSubnet)
    if err != nil || !subnet.Addr().Is4() || subnet != subnet.Masked() {
        return nil, fmt.Errorf("Android selected sharing subnet invalid")
    }
    addresses, err := downstream.Addrs()
    if err != nil { return nil, err }
    found := false
    for _, address := range addresses {
        p, e := netip.ParsePrefix(address.String())
        if e == nil && p.Masked() == subnet && p.Addr() != subnet.Addr() {
            found = true
            break
        }
    }
    if !found { return nil, fmt.Errorf("Android selected sharing subnet changed") }
    forwarding, err := os.ReadFile("/proc/sys/net/ipv4/ip_forward")
    if err != nil || strings.TrimSpace(string(forwarding)) != "1" {
        return nil, fmt.Errorf("Android IPv4 system sharing must already be active")
    }
    return rootjournal.NewTether(androidOwnedIP, androidOwnedDNSFirewall, androidOwnedTetherJournal,
        rootjournal.TetherPlan{Tun: tun, Downstream: downstream.Name, Subnet: subnet.String(), Lease: lease.String(), DirectCIDRs: direct},
        androidOwnedIPBatch)
}
