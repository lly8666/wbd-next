//go:build windows

package windowsclient

import (
	"context"
	"encoding/json"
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
		if err := n4RecoverStoppedPhysicalRoute(ctx, j.Identity, j.Entries[0]); err != nil {
			return err
		}
	}
	return os.Remove(path)
}

// A completed main stage is independently authoritative. It is enough to
// recover the exact peer route if its child receipt was lost during shutdown.
func n4RecoverStoppedParentRoute(ctx context.Context, j *n4UnifiedJournal) error {
	if j == nil || len(j.Records) == 0 || !n4ValidPinnedPnPHash(j.Identity.PnPInstanceSHA256) {
		return nil
	}
	rec := j.Records[len(j.Records)-1]
	if rec.Name != "routes" || rec.State != "owned" {
		return nil
	}
	var saved n4CompactRouteBaseline
	if json.Unmarshal(rec.Before, &saved) != nil || n4NoWFPValidateRouteBatch(saved.Keys, j.Identity.WintunIndex) != nil {
		return ErrN4JournalConflict
	}
	return n4RecoverStoppedPhysicalRoute(ctx, j.Identity, n4NoWFPRouteReceipt{Key: saved.Keys[0], State: "owned"})
}

func n4RecoverStoppedPhysicalRoute(ctx context.Context, id N4UnifiedIdentity, r n4NoWFPRouteReceipt) error {
	key := r.Key
	if key.Interface == id.WintunIndex {
		return nil
	}
	valid4:=key.Interface!=0&&key.Prefix.Addr().Is4()&&key.Prefix.Bits()==32&&
  key.NextHop.Is4()&&!key.NextHop.IsUnspecified()&&key.Metric==5
 if !valid4&&!n4DivertIPv6EscapeKey(key){
		return ErrN4JournalConflict
	}
	backend := n4NoWFPNativeRouteBackend{}
	present, exact, e := backend.Lookup(ctx, key)
	// An adapter index can cease to exist across a reboot. Validate the
	// interface independently instead of guessing from a failed lookup.
	if e != nil {
		if _, interfaceErr := n4NativeInterfaceGUID(key.Interface); !errors.Is(interfaceErr, windows.ERROR_NOT_FOUND) {
			return e
		}
		return nil
	}
	if !present {
		return nil
	}
	if !exact || r.State != "owned" {
		return ErrN4RouteAmbiguous
	}
	if err := backend.RemoveOwned(ctx, key); err != nil {
		return fmt.Errorf("restore server route: %w", err)
	}
	return nil
}
