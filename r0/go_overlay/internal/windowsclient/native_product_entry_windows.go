//go:build windows

package windowsclient

// PLAN-010: original Windows product CLI entry points. Neither an old
// PowerShell journal nor unverified host-wide WFP gets a fallback executor.
import (
	"context"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"strings"
)

// N4NativeNetworkReady is the product admission barrier. Never promote the
// v2 assemblyOnly transaction by a command-line flag; old WFP is not a new-session dependency.
// Actual four-stage Win32 and signed Wintun Rust/Stop require independent evidence.
func N4NativeNetworkReady(ctx context.Context) error {
	if ctx == nil {
		return ErrNetworkPlan
	}
	if err := ctx.Err(); err != nil {
		return err
	}
	return fmt.Errorf("%w: no-WFP four-stage Win32 Apply, Rust ingress and authenticated Stop have not been qualified", ErrN4NativeGuard)
}

// N4NativeRecoverState is the common stopped-session path for Connect and
// manual repair. The caller owns the client slot; the existing machine gate
// serializes the actual device and network cleanup.
func N4NativeRecoverState(ctx context.Context, statePath string) error {
	if ctx == nil || strings.TrimSpace(statePath) == "" || !filepath.IsAbs(statePath) {
		return ErrNetworkPlan
	}
	if err := ctx.Err(); err != nil {
		return err
	}
	nativePath := statePath + ".n4-owned-wal"
	primaryExists, err := n4RecoveryFile(nativePath)
	if err != nil {
		return err
	}
	var parent *N4UnifiedJournal
	if primaryExists {
		j, e := n4UnifiedRead(nativePath)
		switch {
		case e == nil && j.Schema == n4UnifiedSchema:
			// The genuine older WFP WAL still uses its original recovery.
			return N4WindowsRecoverPersistedPreRouteWAL(ctx, nativePath, j.Identity)
		case e == nil:
			parent = &j
		case !errors.Is(e, ErrN4JournalConflict):
			return e
		}
	}
	release, err := (N4WindowsMachineGate{}).Acquire(ctx)
	if err != nil {
		return err
	}
	defer release()
	// Prefer the existing exact receipt. The app-owned Wintun type also
	// covers interruption before writing the receipt or damaged records.
	if parent != nil && n4ValidPinnedPnPHash(parent.Identity.PnPInstanceSHA256) {
		if err = n4RemoveStoppedWintun(ctx, n4PinnedWintunMatch(parent.Identity.PnPInstanceSHA256)); err != nil {
			return err
		}
	}
	if err = n4RemoveStoppedWintun(ctx, nil); err != nil {
		return fmt.Errorf("reset WBD Wintun: %w", err)
	}
	routes := nativePath + ".routes"
	var identity *N4UnifiedIdentity
	if parent != nil {
		identity = &parent.Identity
	}
	if exists, e := n4RecoveryFile(routes); e != nil {
		return e
	} else if exists {
		err = n4RecoverStoppedRoutes(ctx, routes, identity)
		if err != nil {
			if !n4CanRetireRecoveryRecord(err) {
				return err
			}
			if err = n4RecoverStoppedParentRoute(ctx, parent); err != nil && !n4CanRetireRecoveryRecord(err) {
				return err
			}
			if err = n4ArchiveRecoveryFile(routes); err != nil {
				return err
			}
		}
	} else if err = n4RecoverStoppedParentRoute(ctx, parent); err != nil {
		if !n4CanRetireRecoveryRecord(err) {
			return err
		}
		// Preserve the only record for an unverified, unchanged system route.
		if err = n4ArchiveRecoveryFile(nativePath); err != nil {
			return err
		}
		primaryExists = false
	}
	defender := n4Plan029DefenderSidecarPath(statePath)
	if exists, e := n4RecoveryFile(defender); e != nil {
		return e
	} else if exists {
		err = n4Plan029DefenderRecoverOrphan(ctx, defender, n4Plan029DefenderCOM{})
		switch {
		case errors.Is(err, ErrN4JournalConflict), errors.Is(err, ErrN4RouteAmbiguous), errors.Is(err, ErrN4ForeignRoute):
			if err = n4ArchiveRecoveryFile(defender); err != nil {
				return err
			}
		case err != nil:
			return err
		}
	}
	if primaryExists {
		if parent == nil {
			if err = n4ArchiveRecoveryFile(nativePath); err != nil {
				return err
			}
		} else if err = os.Remove(nativePath); err != nil {
			return err
		}
	}
	// Old shell files are never executed or treated as ownership proof.
	for _, old := range []string{statePath, statePath + ".routes"} {
		if exists, e := n4RecoveryFile(old); e != nil {
			return e
		} else if exists {
			if err = n4ArchiveRecoveryFile(old); err != nil {
				return err
			}
		}
	}
	return nil
}

func n4RecoveryFile(path string) (bool, error) {
	info, err := os.Lstat(path)
	if errors.Is(err, os.ErrNotExist) {
		return false, nil
	}
	if err != nil {
		return false, err
	}
	if !info.Mode().IsRegular() || info.Mode()&os.ModeSymlink != 0 {
		return false, ErrN4JournalConflict
	}
	return true, nil
}

func n4ArchiveRecoveryFile(path string) error {
	// Retire unusable evidence rather than enforcing it as a permanent
	// lock. Keep one local copy of each file; don't claim unknown OS rows
	// were cleaned and never use them as a reason to reset all networking.
	if err := os.Rename(path, path+".recovery.bak"); err != nil {
		return err
	}
	fmt.Println("WBD_WINDOWS_RECOVERY_RETIRED_STATE")
	return nil
}

func n4CanRetireRecoveryRecord(err error) bool {
	return errors.Is(err, ErrN4JournalConflict) || errors.Is(err, ErrN4RouteAmbiguous) || errors.Is(err, ErrN4ForeignRoute)
}
