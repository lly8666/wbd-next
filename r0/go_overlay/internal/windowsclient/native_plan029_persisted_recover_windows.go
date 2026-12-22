//go:build windows

package windowsclient

import (
	"context"
	"errors"
	"fmt"
	"os"

	"golang.org/x/sys/windows"
)

// A stopped session no longer needs lease/MTU/DNS or capture route
// rollback one field at a time: removing its Wintun releases all of them.
// Only the native physical peer exception may live on a different NIC.
func n4RecoverStoppedRoutes(ctx context.Context, path string, parent *N4UnifiedIdentity) error {
	j, err := n4NoWFPReadRouteReceipt(path)
	if errors.Is(err, os.ErrNotExist) {
		return nil
	}
	if err != nil {
		return err
	}
	if j.Schema != n4NoWFPRouteSidecarSchema || !j.Identity.valid() ||
		!n4ValidPinnedPnPHash(j.Identity.PnPInstanceSHA256) ||
		(parent != nil && j.Identity != *parent) ||
		(j.Phase != "applying" && j.Phase != "active" && j.Phase != "cleaning") ||
		len(j.Entries) > n4MaxNativeCaptureRoutes+1+n4MaxExtraDNS4+2 {
		return ErrN4JournalConflict
	}
	for i, r := range j.Entries {
		if r.State != "owned" && (r.State != "intent" || j.Phase == "active" || i != len(j.Entries)-1) {
			return ErrN4JournalConflict
		}
		// Only key 0 of the IPv4 underlay plan can ever live on another NIC.
		if i != 0 && r.Key.Interface != j.Identity.WintunIndex {
			return ErrN4JournalConflict
		}
	}
	if err := n4RemoveStoppedWintun(ctx, n4PinnedWintunMatch(j.Identity.PnPInstanceSHA256)); err != nil {
		return err
	}
	if len(j.Entries) > 0 {
		r := j.Entries[0]
		key := r.Key
		if key.Interface != j.Identity.WintunIndex {
			if key.Interface == 0 || !key.Prefix.Addr().Is4() || key.Prefix.Bits() != 32 ||
				!key.NextHop.Is4() || key.NextHop.IsUnspecified() || key.Metric != 5 {
				return ErrN4JournalConflict
			}
			backend := N4WindowsRouteBackend{}
			present, exact, e := backend.Lookup(ctx, key)
			// An adapter index can cease to exist across a reboot. Validate the
			// interface independently instead of guessing from a failed lookup.
			if e != nil {
				if _, interfaceErr := n4NativeInterfaceGUID(key.Interface); !errors.Is(interfaceErr, windows.ERROR_NOT_FOUND) {
					return e
				}
				present = false
			}
			if present {
				if !exact || r.State != "owned" {
					return ErrN4RouteAmbiguous
				}
				if err := backend.RemoveOwned(ctx, key); err != nil {
					return fmt.Errorf("restore server route: %w", err)
				}
			}
		}
	}
	return os.Remove(path)
}
