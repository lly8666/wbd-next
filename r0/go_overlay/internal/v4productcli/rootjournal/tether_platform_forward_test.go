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

func TestH3101BridgePortsPauseOnlyScopedTetherIngress(t *testing.T) {
	hook := func(iface string, index int, id uint32) TetherBPFHook {
		const name = "prog_offload_schedcls_tether_upstream4_ether"
		return TetherBPFHook{
			Interface: iface, Index: index, ProgramID: id, Handle: id, Info: 1<<16 | 8,
			Flags: 1, Name: name, Pin: tetherBPFPinDir + name,
		}
	}
	bridge, member, other := hook("apbridge", 10, 1), hook("apport", 11, 2), hook("otherap", 12, 3)
	store := map[uint32]TetherBPFHook{1: bridge, 2: member, 3: other}
	history := []TetherBPFHook{}
	k := TetherBPFIO{
		Read: func() ([]TetherBPFHook, error) {
			v := []TetherBPFHook{}
			for _, h := range store {
				v = append(v, h)
			}
			return v, nil
		},
		PinID: func(path string) (uint32, error) {
			// A platform pin of one specific program may be attached to several links.
			if path != bridge.Pin {
				t.Fatalf("foreign program path %s", path)
			}
			return 22, nil
		},
		Change: func(h TetherBPFHook, add bool) error {
			history = append(history, h)
			if h.Index == 12 {
				t.Fatal("controller changed non-member")
			}
			if add {
				store[uint32(h.Index)-9] = h
			} else {
				delete(store, uint32(h.Index)-9)
			}
			return nil
		},
		Current: func(h TetherBPFHook) bool { return h.Index >= 10 && h.Index <= 12 },
		BootID:  func() (string, error) { return "same fixture boot", nil },
	}
	bridge.ProgramID, member.ProgramID, other.ProgramID = 22, 22, 22
	store[1], store[2], store[3] = bridge, member, other
	path := filepath.Join(t.TempDir(), "owner", "tether-bpf-journal.json")
	b, e := NewTetherBPFPause(k, path, bridge.Interface, member.Interface)
	if e != nil || len(store) != 1 || store[3] != other || b.Count() != 2 {
		t.Fatalf("mis-scoped bridge preparation: %+v %v", store, e)
	}
	if e = VerifyTetherBPFPause(k, path, bridge.Interface, member.Interface); e != nil {
		t.Fatal(e)
	}
	if e = b.Stop(true); e != nil || len(history) != 4 || len(store) != 3 || store[1] != bridge || store[2] != member || store[3] != other {
		t.Fatalf("scoped restore did not preserve all original hooks: %+v %v", store, e)
	}
}
