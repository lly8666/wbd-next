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

// Only this server's authenticated TUN may forward new private-TCP input.
// This neither accepts traffic nor overrides the host's forwarding policy.
func privatePeerGuardRule(tun, tag string) []string {
	return []string{"FORWARD", "!", "-i", tun, "-o", tun, "-d", privatePeerPrefix.String(),
		"-p", "tcp", "-m", "comment", "--comment", tag, "-j", "DROP"}
}

func installPrivatePeerGuard(c config) (func() error, error) {
	var token [8]byte
	if _, err := rand.Read(token[:]); err != nil {
		return nil, err
	}
	r := serverRuleReceipt{Kind: "private-peer", Device: c.tunName, Tag: "wbd-next-peer-" + hex.EncodeToString(token[:])}
	tool, table, rule, err := r.command()
	if err != nil {
		return nil, err
	}
	owner := c.serviceNet()
	if err = owner.rule(r, true); err != nil {
		return nil, err
	}
	closeRule := func() error {
		if err := removeServiceIPRule(serviceNetworkExec, tool, table, rule); err != nil {
			return err
		}
		return owner.rule(r, false)
	}
	args := append([]string{"-w", "3", "-t", table, "-I"}, rule...)
	if _, err = serviceNetworkExec(tool, args...); err != nil {
		return nil, errors.Join(fmt.Errorf("start private-peer TCP forwarding boundary: %w", err), closeRule())
	}
	return closeRule, nil
}
