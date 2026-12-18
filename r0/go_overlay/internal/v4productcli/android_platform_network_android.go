//go:build android && cgo && wbd_v4_embedded_go

package v4productcli

/*
#cgo LDFLAGS: -landroid
#include <android/multinetwork.h>
*/
import "C"

import (
	"fmt"
	"net/netip"

	"github.com/lly8666/wobuzhidao/internal/faketcp"
	"golang.org/x/sys/unix"
)

func bindOriginalAndroidNetwork(fd int, handle uint64) error {
	if handle == 0 {
		return nil
	} // standalone CLI, no explicit Android Network scope
	rc, err := C.android_setsocknetwork(C.net_handle_t(handle), C.int(fd))
	if rc != 0 {
		if err == nil {
			return fmt.Errorf("Android selected Network rejected socket binding")
		}
		return fmt.Errorf("Android selected Network rejected socket binding: %w", err)
	}
	return nil
}

func readAndroidOriginalUnderlay(c config, peer netip.Addr, tunName string) (originalLinuxUnderlay, error) {
	var zero originalLinuxUnderlay
	handle := c.androidRoot.handle
	if handle == 0 {
		return readOriginalLinuxUnderlay(peer, tunName)
	}
	family := unix.AF_INET
	if nativeOuterIPv6(peer) {
		family = unix.AF_INET6
	}
	fd, err := unix.Socket(family, unix.SOCK_DGRAM|unix.SOCK_CLOEXEC, 0)
	if err != nil {
		return zero, startupFault("SCOPE_SOCKET", err)
	}
	defer unix.Close(fd)
	// Read the mark that the official Android API installed on our socket.
	// Do not manufacture a netd mark from a presumed NetworkHandle layout.
	if err := bindOriginalAndroidNetwork(fd, handle); err != nil {
		return zero, startupFault("SCOPE_BIND", err)
	}
	mark, err := unix.GetsockoptInt(fd, unix.SOL_SOCKET, unix.SO_MARK)
	if err != nil {
		return zero, startupFault("SCOPE_MARK", err)
	}
	if mark == 0 {
		return zero, startupFault("SCOPE_MARK",fmt.Errorf("Android selected Network socket lacks an OS route mark"))
	}
	path, err := readOriginalLinuxUnderlayScoped(peer, tunName, fmt.Sprintf("0x%x", uint32(mark)))
	if err != nil {
		return zero, err
	}
	if nativeOuterIPv6(peer) && peer.IsGlobalUnicast() && !path.src.IsGlobalUnicast() {
		return zero, startupFault("MARKED_ROUTE_SOURCE",fmt.Errorf("Android selected Network has no usable routable IPv6 source"))
	}
	if path.iface != c.rawInterface {
		return zero, startupFault("MARKED_ROUTE_INTERFACE",fmt.Errorf("Android selected Network path does not match requested physical interface"))
	}
	if c.localIP.IsValid() && path.src != c.localIP {
		return zero, startupFault("MARKED_ROUTE_SOURCE",fmt.Errorf("Android selected Network path does not match requested physical source"))
	}
	return path, nil
}

// The public Android Network is applied to only the original cold TX FD;
// no permission is acquired here and the same OS-bound socket sends SYN/TLS.
func bindAndroidColdSender(raw faketcp.ColdRawEndpoint, c config) error {
	if c.androidRoot.handle == 0 {
		return nil
	}
	return faketcp.ConfigureOwnedColdTX(raw, func(fd int) error {
		if err := bindOriginalAndroidNetwork(fd, c.androidRoot.handle); err != nil {
			return err
		}
		if err := unix.BindToDevice(fd, c.rawInterface); err != nil {
			return err
		}
		mark, err := unix.GetsockoptInt(fd, unix.SOL_SOCKET, unix.SO_MARK)
		if err != nil {
			return err
		}
		if mark == 0 {
			return fmt.Errorf("original Android cold sender has no selected Network mark")
		}
		return nil
	})
}
