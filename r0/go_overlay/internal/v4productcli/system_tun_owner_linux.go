//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import "os"

// adoptSystemTun uses the existing inner packet owner without changing rules
// or reconfiguring an OS-managed interface. VPN authorization and the
// applied lease/MTU are owned and verified by the caller before this handoff.
func adoptSystemTun(source *os.File, name, cidr string, mtu int) (*ownedTun, error) {
	f, err := duplicateSystemTun(source, name)
	if err != nil {
		return nil, err
	}
	return &ownedTun{f: f, name: name, cidr: cidr, mtu: mtu}, nil
}
