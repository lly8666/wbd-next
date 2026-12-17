//go:build linux && !android && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"fmt"
	"github.com/lly8666/wobuzhidao/internal/faketcp"
	"net/netip"
)

func prepareAndroidCarrierRST(config, uint16) (func() error, error) { return nil, nil }

type androidOwnedRoute struct{}

func (*androidOwnedRoute) close() error                        { return nil }
func activateAndroidRootRoute(config, *ownedTun, uint32) error { return nil }
func bindOriginalAndroidNetwork(int, uint64) error             { return nil }
func readAndroidOriginalUnderlay(_ config, p netip.Addr, t string) (originalLinuxUnderlay, error) {
	return readOriginalLinuxUnderlay(p, t)
}
func androidRootRecover() error { return fmt.Errorf("Android route recovery is unsupported on Linux") }
func androidReadOwnedTunIPv4(string) (netip.Prefix, error) {
	return netip.Prefix{}, fmt.Errorf("Android TUN readback is unsupported")
}
func androidReadOwnedTunMTU(string) (int, error) {
	return 0, fmt.Errorf("Android TUN readback is unsupported")
}
func androidCheckOwnedTunQueue(string, int) error {
	return fmt.Errorf("Android TUN readback is unsupported")
}

func bindAndroidColdSender(faketcp.ColdRawEndpoint, config) error { return nil }
