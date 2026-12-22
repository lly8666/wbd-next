//go:build windows

package windowsclient

import (
	"context"
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"time"
	"unsafe"

	"golang.org/x/sys/windows"
)

func n4PinnedWintunMatch(pin string) func(string) bool {
	return func(instance string) bool {
		sum := sha256.Sum256([]byte(instance))
		return hex.EncodeToString(sum[:]) == pin
	}
}

// Recovery runs after taking the original client slot. Use the exact PnP
// instance in a valid receipt or the WBD tunnel type set by CreateAdapter.
// The tunnel type is not the user-editable network adapter name or alias.
func n4FindStoppedWintun(ctx context.Context, match func(string) bool, remove bool) (bool, error) {
	if err := ctx.Err(); err != nil {
		return false, err
	}
	netClass, err := windows.GUIDFromString("{4d36e972-e325-11ce-bfc1-08002be10318}")
	if err != nil {
		return false, err
	}
	devs, err := windows.SetupDiGetClassDevsEx(&netClass, "SWD\\Wintun", 0, 0, 0, "")
	if err != nil {
		return false, err
	}
	defer devs.Close()
	for i := 0; ; i++ {
		if err := ctx.Err(); err != nil {
			return false, err
		}
		row, err := devs.EnumDeviceInfo(i)
		if errors.Is(err, windows.ERROR_NO_MORE_ITEMS) {
			return false, nil
		}
		if err != nil {
			return false, err
		}
		instance, err := devs.DeviceInstanceID(row)
		if err != nil {
			return false, err
		}
		if match != nil {
			if !match(instance) {
				continue
			}
		} else {
			label, err := devs.DeviceRegistryProperty(row, windows.SPDRP_FRIENDLYNAME)
			if errors.Is(err, windows.ERROR_INVALID_DATA) || errors.Is(err, windows.ERROR_NOT_FOUND) {
				continue
			}
			if err != nil {
				return false, err
			}
			if label != "WBD Tunnel" {
				continue
			}
		}
		if !remove {
			return true, nil
		}
		params := windows.RemoveDeviceParams{
			ClassInstallHeader: *windows.MakeClassInstallHeader(windows.DIF_REMOVE),
			Scope:              windows.DI_REMOVEDEVICE_GLOBAL,
		}
		if err := devs.SetClassInstallParams(row, &params.ClassInstallHeader, uint32(unsafe.Sizeof(params))); err != nil {
			return true, err
		}
		if err := devs.CallClassInstaller(windows.DIF_REMOVE, row); err != nil {
			// Wintun may disappear as Windows finishes closing its old owner.
			if !errors.Is(err, windows.ERROR_NO_SUCH_DEVINST) && !errors.Is(err, windows.ERROR_NOT_FOUND) {
				return true, err
			}
		}
		return true, nil
	}
}

func n4RemoveStoppedWintun(ctx context.Context, match func(string) bool) error {
	found, err := n4FindStoppedWintun(ctx, match, true)
	if !found || err != nil {
		return err
	}
	for i := 0; i < 40; i++ {
		found, err = n4FindStoppedWintun(ctx, match, match == nil)
		if !found || err != nil {
			return err
		}
		select {
		case <-ctx.Done():
			return ctx.Err()
		case <-time.After(100 * time.Millisecond):
		}
	}
	return errors.New("Windows still lists this WBD adapter after removal")
}
