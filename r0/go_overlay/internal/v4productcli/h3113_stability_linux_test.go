//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"context"
	"errors"
	"fmt"
	"net/netip"
	"os"
	"path/filepath"
	"reflect"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/lly8666/wobuzhidao/internal/realityfront"
	"golang.org/x/sys/unix"
)

func TestH3113LocalGameFaultIsOneSession(t *testing.T) {
	groups := map[string]bool{"retiringA": true, "healthyB": true}
	for name := range groups {
		var err error
		if name == "retiringA" {
			err = errors.New("local native group status unavailable")
		}
		if reason := serverGameRetirementReason(realityfront.V4GameM4Live, err); reason != "" {
			if reason != "native-game-session-status" || name != "retiringA" {
				t.Fatalf("unexpected retirement of %s: %s", name, reason)
			}
			delete(groups, name) // the product performs its real owned Stop here
		}
	}
	if len(groups) != 1 || !groups["healthyB"] || serverGameRetirementReason(realityfront.V4GameM4AuthenticatedPeerDead, nil) != "authenticated-rust-game-health90" {
		t.Fatal("one group may not change an independent sibling or normal health outcome")
	}
}

func TestH3358GameLocalWorkerTerminalDistinctFromAuthDeath(t *testing.T) {
    if !errors.Is(gameNativeTerminalError(realityfront.V4GameM4LocalStopped),errPublicNativeWorkersStopped) ||
        errors.Is(gameNativeTerminalError(realityfront.V4GameM4LocalStopped),errPublicNativePeerDead) ||
        !errors.Is(gameNativeTerminalError(realityfront.V4GameM4AuthenticatedPeerDead),errPublicNativePeerDead) ||
        gameNativeTerminalError(realityfront.V4GameM4Live)!=nil ||
        serverGameRetirementReason(realityfront.V4GameM4LocalStopped,nil)!="local-rust-game-workers-stopped"{
        t.Fatal("Game local exit must not fabricate authenticated peer death")
    }
}

func TestH3113QueuePressureAndSharedFailureAreDistinct(t *testing.T) {
	ordered := fullConeQueue{copyLen: fcqCopyLength, resumeOnDrops: true}
	sharing := fullConeQueue{copyLen: fcqCopyLength}
	full := fullConeQueue{copyLen: fcqCopyFull}
	for _, q := range []*fullConeQueue{&ordered, &sharing, &full} {
		if !q.transientReadError(unix.EAGAIN) || !q.transientReadError(unix.EINTR) || q.transientReadError(unix.EBADF) {
			t.Fatalf("bad queue error disposition: %+v", q)
		}
	}
	if !ordered.transientReadError(unix.ENOBUFS) || sharing.transientReadError(unix.ENOBUFS) ||
		!full.transientReadError(unix.ENOBUFS) {
		t.Fatal("continue the server queue after a local surplus without changing Android policy")
	}
	failed := make(chan error, 1)
	ctx, stop := watchServerFullCone(context.Background(), failed)
	defer stop()
	select {
	case <-ctx.Done():
		t.Fatal("healthy queue ended the owning process")
	default:
	}
	want := errors.New("owned queue I/O ended")
	failed <- want
	select {
	case <-ctx.Done():
		if !errors.Is(context.Cause(ctx), want) {
			t.Fatal(context.Cause(ctx))
		}
	case <-time.After(time.Second):
		t.Fatal("fatal queue stop did not reach the owner")
	}
	cold, cancel := context.WithCancel(context.Background())
	wait, joined := watchServerFullCone(cold, make(chan error))
	cancel()
	joined()
	if !errors.Is(context.Cause(wait), context.Canceled) {
		t.Fatal("normal operator Stop was reported as failure")
	}
}

func TestH3113ServiceRecoveryUsesOnlyRecordedObjects(t *testing.T) {
	dir := t.TempDir()
	path, forwardPath := filepath.Join(dir, "network.json"), filepath.Join(dir, "forward")
	j, err := openServiceNetwork(path)
	if err != nil {
		t.Fatal(err)
	}
	nat := serverRuleReceipt{Kind: "masquerade", Tag: "wbd-v4-0123456789abcdef", Device: "svc0", Source: "10.66.0.1/24", FullCone: true}
	rst := serverRuleReceipt{Kind: "rst", Tag: "wbd-next-managed-1123456789abcdef", Device: "svc0", Source: "2001:db8::5", Port: 443}
	if err = errors.Join(j.rule(nat, true), j.rule(rst, true), j.update(func(row *serviceNetworkReceipt) {
		row.Forward0 = true
	})); err != nil {
		t.Fatal(err)
	}
	if dup, e := openServiceNetwork(path); e == nil {
		dup.lock.Close()
		t.Fatal("second process would overwrite a live receipt")
	}
	j.lock.Close() // abandon the exact receipt, like an exited process
	if err = os.WriteFile(forwardPath, []byte("1\n"), 0600); err != nil {
		t.Fatal(err)
	}
	j, err = openServiceNetwork(path)
	if err != nil {
		t.Fatal(err)
	}
	defer j.lock.Close()
	var replay []string
	mock := func(tool string, args ...string) ([]byte, error) {
		replay = append(replay, tool+" "+strings.Join(args, " "))
		if slices.Contains(args, "-D") && slices.Contains(args, rst.Tag) {
			return nil, errors.New("owned RST removal blocked")
		}
		return nil, nil
	}
	if err = j.reapWith(mock, forwardPath); err == nil {
		t.Fatal("incomplete rollback must report a failure")
	}
	if st, e := os.Stat(path); e != nil || st.Mode().Perm() != 0600 {
		t.Fatal("receipt absent after partial recovery", e)
	}
	if v, _ := os.ReadFile(forwardPath); string(v) != "1\n" {
		t.Fatal("forwarding changed before rollback completed")
	}
	replay = nil
	mock = func(tool string, args ...string) ([]byte, error) {
		replay = append(replay, tool+" "+strings.Join(args, " "))
		if slices.Contains(args, nat.Tag) {
			return []byte("iptables: Bad rule (does a matching rule exist in that chain?)."), errors.New("already absent")
		}
		return nil, nil
	}
	for i := 0; i < 2; i++ {
		if err = j.reapWith(mock, forwardPath); err != nil {
			t.Fatal(err)
		}
	}
	want := []string{
		"ip6tables -w 3 -t filter -C OUTPUT -o svc0 -s 2001:db8::5 -p tcp --sport 443 --tcp-flags RST RST -m comment --comment " + rst.Tag + " -j DROP",
		"ip6tables -w 3 -t filter -D OUTPUT -o svc0 -s 2001:db8::5 -p tcp --sport 443 --tcp-flags RST RST -m comment --comment " + rst.Tag + " -j DROP",
		"iptables -w 3 -t nat -C POSTROUTING -s 10.66.0.0/24 -o svc0 -m comment --comment " + nat.Tag + " ! -p udp -j MASQUERADE",
	}
	if !reflect.DeepEqual(replay, want) {
		t.Fatalf("wrong scoped recovery: %q", replay)
	}
	if v, _ := os.ReadFile(forwardPath); string(v) != "0\n" {
		t.Fatal("original IPv4 forwarding was not restored")
	}
	if _, e := os.Stat(path); !errors.Is(e, os.ErrNotExist) {
		t.Fatal("completed receipt left behind", e)
	}
}

func TestH3113OwnedConeRecoveryKeepsForeignState(t *testing.T) {
	c := serverConeReceipt{Backend: "iptables-nft", ID: "wbd_fc_0123456789abcdef", Tun: "tun0", Underlay: "svc0",
		Inside: netip.MustParsePrefix("10.66.0.0/24"), Outside: netip.MustParseAddr("192.0.2.8"), Queue: 45454}
	chain := "-N " + c.ID + "\n"
	raw := fmt.Sprintf("-A %s -p udp -m udp --dport 34859 -j NFQUEUE --queue-num 45455\n", c.ID)
	security := fmt.Sprintf("-A %s -j NFQUEUE --queue-num 45454\n", c.ID)
	if !ownedConeChain(chain, "raw", c) || !ownedConeChain(chain+raw, "raw", c) || !ownedConeChain(chain+security, "security", c) {
		t.Fatal("its own policy should be recognizable")
	}
	if ownedConeChain(chain+raw+security, "raw", c) || ownedConeChain(chain+raw, "security", c) ||
		ownedConeChain(chain+raw+fmt.Sprintf("-A %s -j ACCEPT\n", c.ID), "raw", c) {
		t.Fatal("an unrelated rule must not be withdrawn")
	}
}
