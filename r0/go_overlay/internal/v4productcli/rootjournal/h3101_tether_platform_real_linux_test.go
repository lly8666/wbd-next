//go:build linux && !android

package rootjournal

import (
	"fmt"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
)

func h3101FirewallBatch(z h3099ReadyTopology, table string, lines [][]string) error {
	var b strings.Builder
	b.WriteString("*" + table + "\n")
	for _, line := range lines {
		b.WriteString(strings.Join(line, " ") + "\n")
	}
	b.WriteString("COMMIT\n")
	c := exec.Command("ip", "netns", "exec", z.router, "iptables-restore", "-w", "2", "-n")
	c.Stdin = strings.NewReader(b.String())
	out, e := c.CombinedOutput()
	if e != nil {
		return fmt.Errorf("owned table %s: %w %s", table, e, out)
	}
	return nil
}
func TestH3101PlatformChainsRealForwardingAndAtomicRollback(t *testing.T) {
	for _, fail := range []bool{false, true} {
		t.Run(fmt.Sprint(fail), func(t *testing.T) {
			z := h3099ReadySetup(t)
			z.in(z.router, "iptables", "-N", "fixture_previous_forward")
			z.in(z.router, "iptables", "-A", "FORWARD", "-j", "fixture_previous_forward")
			z.in(z.router, "iptables", "-A", "fixture_previous_forward", "-i", "ap0", "-o", "wbdtun0", "-j", "DROP")
			z.client(z.down, h3099TestEndpoint, "18080", "direct")
			ip := z.runner(z.router, "ip")
			fw := func(a ...string) (string, error) {
				if len(a) != 0 && a[0] == DNS6Tool {
					return z.runner(z.router, "ip6tables")(a[1:]...)
				}
				return z.runner(z.router, "iptables")(a...)
			}
			batch := func(table string, lines [][]string) error {
				if fail && table == "nat" {
					return fmt.Errorf("test failure before NAT commit")
				}
				return h3101FirewallBatch(z, table, lines)
			}
			path := filepath.Join(t.TempDir(), "owner", "tether-journal.json")
			p := TetherPlan{Tun: "wbdtun0", Downstream: "ap0", Subnet: "192.168.43.0/24", Lease: h3099Lease + "/32", Slot: 1}
			owner, e := NewAndroidTetherPlatform(ip, fw, batch, path, p, nil)
			if fail {
				if e == nil || owner != nil {
					t.Fatalf("half-installed platform route accepted")
				}
			} else {
				if e != nil {
					t.Fatal(e)
				}
				defer owner.Stop()
				rules := z.in(z.router, "ip", "-4", "rule", "show")
				if !strings.Contains(rules, "20504:") || !strings.Contains(rules, "lookup 19851") {
					t.Fatalf("platform route preference missing: %s", rules)
				}
				z.client(z.down, h3099TestEndpoint, "18080", "tunnel")
				read := func(a ...string) (string, error) { return fw("-w", "1", "-t", a[0], "-vxnL", a[1]) }
				c, e := owner.ObserveForwarding(read)
				if e != nil || c.ToTunnel == 0 || c.ToDownstream == 0 || c.SNAT == 0 {
					t.Fatalf("owned platform counters %+v %v", c, e)
				}
				// Recover only WBD's two chains and rules; do not flush Android.
				if e = owner.lock.Close(); e != nil {
					t.Fatal(e)
				}
				owner.lock = nil
				if e = RecoverTether(ip, fw, path); e != nil {
					t.Fatal(e)
				}
				t.Log("H3101_PLATFORM_OWNED_BASE_CHAIN_TRUE_FORWARDING_AND_CRASH_RECOVERY")
			}
			z.in(z.router, "iptables", "-C", "fixture_previous_forward", "-i", "ap0", "-o", "wbdtun0", "-j", "DROP")
			if x := z.in(z.router, "iptables", "-t", "filter", "-S"); strings.Contains(x, "wbd_share_") {
				t.Fatalf("partial platform filter: %s", x)
			}
			if x := z.in(z.router, "iptables", "-t", "nat", "-S"); strings.Contains(x, "wbd_share_") {
				t.Fatalf("partial platform NAT: %s", x)
			}
			z.client(z.down, h3099TestEndpoint, "18080", "direct")
			if fail {
				t.Log("H3101_PARTIAL_NETFILTER_TRANSACTION_RESTORES_STOCK_SHARING")
			}
		})
	}
}
