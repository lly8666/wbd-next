//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"flag"
	"fmt"
	"net/netip"
	"path/filepath"
	"slices"
	"strings"
)

type androidManagedDNSOptions struct {
	system                                    bool
	dns6Text                                  string
	dns6                                      []netip.Addr
	mode, physicalText, tunnelText, rulesPath string
	user                                      int
	physical, tunnel                          netip.Addr
}

func (a *androidManagedDNSOptions) register(flags *flag.FlagSet) {
	flags.BoolVar(&a.system, "android-system-dns-managed", false, "Claim local Android plain DNS after authenticated Root route activation")
	flags.StringVar(&a.dns6Text, "android-app-dns-ipv6", "", "Selected Network IPv6 DNS destinations for local plain DNS only")
	flags.StringVar(&a.mode, "android-app-dns-mode", "system", "Android application DNS: system, tunnel, physical, or cn")
	flags.StringVar(&a.physicalText, "android-app-dns-physical", "", "IPv4 upstream for direct application DNS")
	flags.StringVar(&a.tunnelText, "android-app-dns-tunnel", "", "IPv4 upstream for tunneled application DNS")
	flags.StringVar(&a.rulesPath, "android-app-dns-cn-rules", "", "Absolute local CN domain rules asset for cn mode")
	flags.IntVar(&a.user, "android-app-dns-user", -1, "Android user of the application DNS scope")
}

func (a androidManagedDNSOptions) active() bool { return a.mode != "" && a.mode != "system" }

func androidManagedIPv4(raw string) (netip.Addr, error) {
	ip, err := netip.ParseAddr(raw)
	if err != nil || !ip.Is4() || ip.IsLoopback() || ip.IsUnspecified() || ip.IsMulticast() {
		return netip.Addr{}, fmt.Errorf("application DNS needs a usable IPv4 server")
	}
	return ip, nil
}

func (a *androidManagedDNSOptions) validate(o *androidRootOptions) error {
	if a.mode == "" || a.mode == "system" {
		if a.system || a.dns6Text != "" || a.physicalText != "" || a.tunnelText != "" || a.rulesPath != "" {
			return fmt.Errorf("system DNS does not take application DNS upstreams")
		}
		return nil
	}
	if !o.enabled() || a.user < 0 || a.user >= 20 || len(o.systemLocalDNS) != 0 {
		return fmt.Errorf("application DNS must use the current Android user and an owned app route")
	}
	a.dns6 = nil
	if a.dns6Text != "" {
		if a.system {
			return fmt.Errorf("system DNS does not take external IPv6 resolver destinations")
		}
		for _, literal := range strings.Split(a.dns6Text, ",") {
			ip, e := netip.ParseAddr(literal)
			if e != nil || !ip.Is6() || ip.Is4In6() || ip.Zone() != "" || ip.IsUnspecified() || ip.IsLoopback() || ip.IsMulticast() || len(a.dns6) >= 4 || slices.Contains(a.dns6, ip) {
				return fmt.Errorf("invalid selected IPv6 DNS destination")
			}
			a.dns6 = append(a.dns6, ip)
		}
	}
	belongs := func(uid int) bool { return uid/100000 == a.user && uid%100000 >= 10000 && uid%100000 < 20000 }
	if o.uid != 0 && !belongs(o.uid) {
		return fmt.Errorf("application DNS UID is outside the current Android user")
	}
	for _, uid := range o.group {
		if !belongs(uid) {
			return fmt.Errorf("application DNS group is outside the current Android user")
		}
	}
	var err error
	switch a.mode {
	case "tunnel", "physical", "cn":
	default:
		return fmt.Errorf("unknown Android application DNS mode")
	}
	if a.mode == "cn" {
		if !filepath.IsAbs(a.rulesPath) || len(a.rulesPath) > 512 {
			return fmt.Errorf("domain DNS needs a local rules file")
		}
	} else if a.rulesPath != "" {
		return fmt.Errorf("only domain DNS uses domain rules")
	}
	if a.mode == "physical" || a.mode == "cn" {
		a.physical, err = androidManagedIPv4(a.physicalText)
		if err != nil {
			return err
		}
	} else if a.physicalText != "" {
		return fmt.Errorf("the selected DNS mode does not use a direct upstream")
	}
	if a.mode == "tunnel" || a.mode == "cn" {
		a.tunnel, err = androidManagedIPv4(a.tunnelText)
		if err != nil {
			return err
		}
	} else if a.tunnelText != "" {
		return fmt.Errorf("the selected DNS mode does not use a tunnel upstream")
	}
	return nil
}
