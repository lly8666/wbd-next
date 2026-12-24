//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"crypto/rand"
	"encoding/hex"
	"errors"
	"fmt"
	"net/netip"
)

var privatePeerPrefix = netip.MustParsePrefix("10.66.0.0/15")

// A normal server with a different subnet keeps its original behavior. The
// dedicated /15 is already an explicit server topology with authenticated
// lease routing. Device VPN is not the Root TUN path covered by this policy.
func privatePeerTCPPolicy(c config, tun netip.Prefix, enabled, explicit bool) (bool, bool, error) {
	if !enabled {
		return false, false, nil
	}
	var eligible bool
	var reason string
	if c.role == "server" {
		eligible = tun.Masked() == privatePeerPrefix && c.leasePool.IsValid()
		reason = "a dedicated 10.66.0.0/15 TUN and an authenticated IPv4 lease pool"
	} else {
		eligible = c.autoIP && c.tlsVerifyServer && !c.systemVPN.enabled()
		reason = "auto-ip, tls-verify-server and the native TUN path"
	}
	if explicit && !eligible {
		return false, false, fmt.Errorf("private-peer-tcp requires %s", reason)
	}
	return eligible, explicit, nil
}

func privatePeerTCPNativeMode(c config) string {
	switch {
	case !c.privatePeerTCP:
		return "0"
	case c.role == "server" || c.privatePeerTCPRequired:
		return "1"
	default:
		// The native owner activates this only for a valid authenticated /32
		// in the dedicated LAN, without rejecting a different genuine lease.
		return "auto"
	}
}

// Only this server's authenticated TUN may forward new private-TCP input.
// This neither accepts traffic nor overrides the host's forwarding policy.
func privatePeerGuardRule(tun, tag string) []string {
	return []string{"FORWARD", "!", "-i", tun, "-o", tun, "-d", privatePeerPrefix.String(),
		"-p", "tcp", "-m", "comment", "--comment", tag, "-j", "DROP"}
}

// Permit ordinary forwarding within the dedicated authenticated TUN only.
// No public/device ingress, global firewall policy, or unrelated chain is changed.
func privatePeerForwardRule(tun, tag string) []string {
	return []string{"FORWARD", "-i", tun, "-o", tun, "-s", privatePeerPrefix.String(), "-d", privatePeerPrefix.String(),
		"-m", "comment", "--comment", tag, "-j", "ACCEPT"}
}

func installPrivatePeerGuard(c config) (func() error, error) {
	var token [8]byte
	if _, err := rand.Read(token[:]); err != nil {
		return nil, err
	}
	id := hex.EncodeToString(token[:])
	receipts := []serverRuleReceipt{
		{Kind: "private-peer", Device: c.tunName, Tag: "wbd-next-peer-" + id},
		{Kind: "private-peer-forward", Device: c.tunName, Tag: "wbd-next-peer-forward-" + id},
	}
	owner := c.serviceNet()
	var installed []serverRuleReceipt
	closeRules := func() error {
		var result error
		for i := len(installed) - 1; i >= 0; i-- {
			r := installed[i]
			tool, table, rule, err := r.command()
			if err == nil {
				err = removeServiceIPRule(serviceNetworkExec, tool, table, rule)
			}
			if err == nil {
				err = owner.rule(r, false)
			}
			result = errors.Join(result, err)
		}
		return result
	}
	for _, r := range receipts {
		tool, table, rule, err := r.command()
		if err != nil {
			return nil, errors.Join(err, closeRules())
		}
		if err = owner.rule(r, true); err != nil {
			return nil, errors.Join(err, closeRules())
		}
		installed = append(installed, r)
		args := append([]string{"-w", "3", "-t", table, "-I"}, rule...)
		if _, err = serviceNetworkExec(tool, args...); err != nil {
			return nil, errors.Join(fmt.Errorf("start private-peer forwarding boundary: %w", err), closeRules())
		}
	}
	return closeRules, nil
}
