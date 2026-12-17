//go:build linux && !android

package rstguard

import (
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"testing"
)

func TestIsolatedKernelScopedCarrierGuards(t *testing.T) {
	if os.Getenv("WBD_ANDROID_OWNED_NETNS_TEST") != "1" {
		t.Skip("isolated network namespace only")
	}
	own, err := os.Readlink("/proc/self/ns/net")
	if err != nil {
		t.Fatal(err)
	}
	init, err := os.Readlink("/proc/1/ns/net")
	if err != nil || own == init {
		t.Fatal("requires an isolated network namespace")
	}
	dir := filepath.Join(t.TempDir(), "owned")
	if err := os.Mkdir(dir, 0700); err != nil {
		t.Fatal(err)
	}
	mk := func(p Plan) (*Guard, Runner) {
		bin := "iptables"
		if p.IsIPv6() {
			bin = "ip6tables"
		}
		run := Runner(func(args ...string) (string, error) {
			b, e := exec.Command(bin, args...).CombinedOutput()
			if e != nil {
				return string(b), fmt.Errorf("%s: %w: %s", bin, e, b)
			}
			return string(b), nil
		})
		g, _, err := New(run, filepath.Join(dir, "rst-guard-"+p.ID()+".json"), p)
		if err != nil {
			t.Fatal(err)
		}
		return g, run
	}
	a := Plan{Version: 2, Interface: "wbdunder0", SourceIP: "192.0.2.10", PeerIP: "192.0.2.20", SourcePort: 49162, PeerPort: 443}
	b := a
	b.SourcePort++
	c := a
	c.SourceIP = "2001:db8::10"
	c.PeerIP = "2001:db8::20"
	ga, ra := mk(a)
	gb, rb := mk(b)
	gc, rc := mk(c)
	t.Cleanup(func() { _ = ga.Close(); _ = gb.Close(); _ = gc.Close() })
	if err := ga.Close(); err != nil {
		t.Fatal(err)
	}
	if _, err := ra(rule("-C", a)...); err == nil {
		t.Fatal("retired guard still in kernel")
	}
	if _, err := rb(rule("-C", b)...); err != nil {
		t.Fatal("sibling guard removed", err)
	}
	if _, err := rc(rule("-C", c)...); err != nil {
		t.Fatal("IPv6 guard removed", err)
	}
	if err := gb.Close(); err != nil {
		t.Fatal(err)
	}
	if err := gc.Close(); err != nil {
		t.Fatal(err)
	}
	if _, err := rb(rule("-C", b)...); err == nil {
		t.Fatal("IPv4 sibling guard still in kernel")
	}
	if _, err := rc(rule("-C", c)...); err == nil {
		t.Fatal("IPv6 guard still in kernel")
	}
}
