//go:build linux && !android

package rootjournal

import (
	"bytes"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
)

func TestIsolatedKernelSelectedAndroidRoutes(t *testing.T) {
	if os.Getenv("WBD_ANDROID_OWNED_NETNS_TEST") != "1" {
		t.Skip("isolated network namespace only")
	}
	own, err := os.Readlink("/proc/self/ns/net")
	if err != nil {
		t.Fatal(err)
	}
	init, err := os.Readlink("/proc/1/ns/net")
	if err != nil || init == own {
		t.Fatal("requires an isolated network namespace")
	}
	run := func(args ...string) (string, error) {
		b, e := exec.Command("ip", args...).CombinedOutput()
		if e != nil && strings.Join(args, " ") == strings.Join(routeShow(), " ") && strings.Contains(string(b), "FIB table does not exist") {
			return "", nil
		}
		if e != nil {
			return string(b), fmt.Errorf("ip %v: %w: %s", args, e, b)
		}
		return string(b), nil
	}
	batch := func(rows [][]string) error {
		var data bytes.Buffer
		for _, row := range rows {
			if len(row) < 2 || row[0] != "-4" {
				return fmt.Errorf("wrong family")
			}
			fmt.Fprintln(&data, strings.Join(row[1:], " "))
		}
		c := exec.Command("ip", "-4", "-batch", "-")
		c.Stdin = &data
		out, e := c.CombinedOutput()
		if e != nil {
			return fmt.Errorf("ip batch: %w: %s", e, out)
		}
		return nil
	}
	path := filepath.Join(t.TempDir(), "owned", "route-journal.json")
	plan := GroupPlan{UIDs: []int{10101, 10102}, Tun: "wbdtun0", Lease: "10.66.0.9/32", ServerIP: "192.0.2.20",
		DirectCIDRs: []string{"198.51.100.0/24"}, Underlay: "wbdunder0", NetworkHandle: 1, IfIndex: 2}
	g, err := NewGroup(run, path, plan, batch)
	if err != nil {
		t.Fatal(err)
	}
	defer g.Stop()
	check := func(dst, uid, dev string) {
		t.Helper()
		got, e := run("-4", "route", "get", dst, "uid", uid)
		if e != nil || !strings.Contains(got, " dev "+dev+" ") {
			t.Fatalf("%s uid %s route must use %s: %v %s", dst, uid, dev, e, got)
		}
	}
	check("203.0.113.5", "10101", "wbdtun0")
	check("203.0.113.5", "10102", "wbdtun0")
	check("203.0.113.5", "10103", "wbdunder0")
	check("192.0.2.20", "10101", "wbdunder0")
	check("198.51.100.20", "10101", "wbdunder0")
	if err := g.Stop(); err != nil {
		t.Fatal(err)
	}
	check("203.0.113.5", "10101", "wbdunder0")
	if _, err := os.Stat(path); !os.IsNotExist(err) {
		t.Fatal("owned journal retained after real route cleanup")
	}
}
