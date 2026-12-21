package rootjournal

import (
	"fmt"
	"path/filepath"
	"strings"
	"testing"
)

func TestH3101NamedNetdForwardingOnlyReleasesOwnRequester(t *testing.T) {
	const boot = "12345678-abcd-5555-4444-123456789abc"
	const generation = "12345678abcdef1234567890abcdef00"
	owners := map[string]bool{"tethering": true}
	run := func(a ...string) (string, error) {
		if len(a) != 3 || a[0] != "ipfwd" || !strings.HasPrefix(a[2], "wbdshare_") {
			t.Fatalf("foreign operation %v", a)
		}
		switch a[1] {
		case "enable":
			owners[a[2]] = true
		case "disable":
			delete(owners, a[2])
		default:
			return "", fmt.Errorf("unknown test operation")
		}
		return "200 0 ipfwd operation succeeded\n", nil
	}
	path := filepath.Join(t.TempDir(), "owner", TetherPlatformForwardJournal)
	first, e := NewTetherPlatformForward(run, path, generation, boot, func() bool { return true })
	if e != nil || !owners["wbdshare_"+generation] || !owners["tethering"] {
		t.Fatalf("owner start: %v %v", e, owners)
	}
	if e = first.Stop(); e != nil || len(owners) != 1 || !owners["tethering"] {
		t.Fatalf("owner removed foreign forwarding: %v %v", e, owners)
	}
	second, e := NewTetherPlatformForward(run, path, generation, boot, func() bool { return true })
	if e != nil {
		t.Fatal(e)
	}
	if e = second.lock.Close(); e != nil {
		t.Fatal(e)
	}
	second.lock = nil
	if e = RecoverTetherPlatformForward(run, path, boot); e != nil || len(owners) != 1 || !owners["tethering"] {
		t.Fatalf("owner recovery: %v %v", e, owners)
	}
	if _, e = NewTetherPlatformForward(run, path, generation, boot, func() bool { return false }); e == nil || len(owners) != 1 {
		t.Fatalf("unverified forwarding changed netd state: %v %v", e, owners)
	}
}
