//go:build windows

package windowsclient

import (
	"context"
	"errors"
	"os"
	"path/filepath"
	"testing"
)

func TestPLAN010OriginalNativeRecoveryNoShellOrLegacyFallback(t *testing.T) {
	dir := t.TempDir()
	path := filepath.Join(dir, "network-state.json")
	if err := N4NativeRecoverState(context.Background(), path); err != nil {
		t.Fatalf("absent native and old state should be a verified no-op: %v", err)
	}
	states := map[string]string{
		path + ".n4-owned-wal.routes":      "owned-intent",
		n4Plan029DefenderSidecarPath(path): "incomplete Defender record",
		path:                               `{"schema":1,"foreign_or_legacy":true}`,
		path + ".n4-owned-wal":             `{"schema":777,"identity":"unreadable post-crash state"}`,
	}
	for name, content := range states {
		if err := os.WriteFile(name, []byte(content), 0600); err != nil {
			t.Fatal(err)
		}
	}
	if err := N4NativeRecoverState(context.Background(), path); err != nil {
		t.Fatal(err)
	}
	for name, content := range states {
		if _, err := os.Stat(name); !errors.Is(err, os.ErrNotExist) {
			t.Fatalf("stale state still active: %s: %v", name, err)
		}
		got, err := os.ReadFile(name + ".recovery.bak")
		if err != nil || string(got) != content {
			t.Fatal("old state backup lost", err)
		}
	}
	if err := N4NativeRecoverState(context.Background(), path); err != nil {
		t.Fatalf("retired state falsely blocked: %v", err)
	}
	ctx, cancel := context.WithCancel(context.Background())
	cancel()
	if err := N4NativeRecoverState(ctx, path); !errors.Is(err, context.Canceled) {
		t.Fatal(err)
	}
	if err := N4NativeNetworkReady(ctx); !errors.Is(err, context.Canceled) {
		t.Fatal(err)
	}
	if err := N4NativeNetworkReady(context.Background()); !errors.Is(err, ErrN4NativeGuard) {
		t.Fatalf("unverified native WFP product unexpectedly enabled: %v", err)
	}
	if err := N4NativeRecoverState(context.Background(), "relative.json"); !errors.Is(err, ErrNetworkPlan) {
		t.Fatal(err)
	}
}
