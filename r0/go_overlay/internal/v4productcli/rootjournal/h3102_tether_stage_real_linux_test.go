//go:build linux && !android

package rootjournal

import (
	"fmt"
	"os/exec"
	"strconv"
	"strings"
	"testing"
)

func TestH3102MarksStableOrIndeterminate(t *testing.T) {
	data := TetherStageCounts{"icmp-PRE_END": 3, "icmp-DNS_END": 3, "icmp-NONZERO_END": 3}
	want := uint32(SystemDNSInputMark) | 0x1012
	for i := 0; i < 32; i++ {
		var n uint64
		if want&(1<<i) != 0 {
			n = 3
		}
		data["icmp-bit"+strconv.Itoa(i)] = n
	}
	if value, ok := data.ICMPMark(); !ok || value != want {
		t.Fatalf("uniform mark not observed: %#x, %v", value, ok)
	}
	data["icmp-bit0"] = 1
	if _, ok := data.ICMPMark(); ok {
		t.Fatal("different marks cannot be reported as one mark")
	}
	delete(data, "icmp-bit0")
	if _, ok := data.ICMPMark(); ok {
		t.Fatal("missing row cannot be reported as a zero bit")
	}
	for _, r := range (TetherPathPlan{Slot: 1, Downstream: "ap0", Tun: "wbdtun0", IPv4CIDR: "192.168.43.0/24"}).stageRows() {
		if strings.Contains(" "+strings.Join(r.change("-I"), " ")+" ", " -j ") ||
			strings.Contains(" "+strings.Join(r.change("-I"), " ")+" ", " -g ") {
			t.Fatalf("a verdict in a diagnostic rule: %s", r.marker)
		}
	}
}

func TestH3102ScopedPreForwardCausesRealLinux(t *testing.T) {
	z := h3099ReadySetup(t)
	z.establish(t, true)
	fw := z.runner(z.router, "iptables")
	batch := func(table string, commands [][]string) error {
		var b strings.Builder
		b.WriteString("*" + table + "\n")
		for _, row := range commands {
			b.WriteString(strings.Join(row, " ") + "\n")
		}
		b.WriteString("COMMIT\n")
		cmd := exec.Command("ip", "netns", "exec", z.router, "iptables-restore", "-w", "2", "-n")
		cmd.Stdin = strings.NewReader(b.String())
		if out, e := cmd.CombinedOutput(); e != nil {
			return fmt.Errorf("fixture batch table %s: %w %s", table, e, out)
		}
		return nil
	}
	p := TetherPathPlan{Slot: 1, Downstream: "ap0", Tun: "wbdtun0", IPv4CIDR: "192.168.43.0/24"}
	arm := func(t *testing.T) *TetherPathOwner {
		t.Helper()
		o, e := NewTetherStageProbe(fw, batch, t.TempDir()+"/owner", p)
		if e != nil {
			t.Fatal(e)
		}
		t.Cleanup(func() {
			if e := o.Stop(); e != nil {
				t.Error(e)
			}
		})
		return o
	}
	read := func(t *testing.T, o *TetherPathOwner) TetherStageCounts {
		t.Helper()
		x, e := o.StageCounts(func(a ...string) (string, error) { return fw("-w", "1", "-t", a[0], "-vxnL", a[1]) })
		if e != nil {
			t.Fatal(e)
		}
		return x
	}
	icmp := func(expect bool) {
		t.Helper()
		if _, e := z.runner(z.down, "ping")("-c", "2", "-W", "1", TetherPathProbeIPv4); (e == nil) != expect {
			t.Fatalf("unexpected real ICMP result %v", e)
		}
	}
	base := []string{"PREROUTING", "-i", p.Downstream, "-p", "icmp", "-d", TetherPathProbeIPv4 + "/32"}
	inject := func(t *testing.T, table string, args ...string) {
		t.Helper()
		a := append(append([]string{}, base...), args...)
		z.in(z.router, "iptables", append([]string{"-t", table, "-I"}, a...)...)
		t.Cleanup(func() { z.in(z.router, "iptables", append([]string{"-t", table, "-D"}, a...)...) })
	}
	t.Run("ordinary_scoped_three_protocols", func(t *testing.T) {
		o := arm(t)
		z.server(z.tunnel, TetherPathProbeIPv4, strconv.Itoa(TetherStageProbePort), h3099Lease, "tunnel")
		z.client(z.down, h3099TestEndpoint, "18080", "tunnel")
		for k, n := range read(t, o) {
			if n != 0 {
				t.Fatalf("an unrelated flow hit %s", k)
			}
		}
		icmp(true)
		z.client(z.down, TetherPathProbeIPv4, strconv.Itoa(TetherStageProbePort), "tunnel")
		x := read(t, o)
		for _, p := range []string{"icmp", "tcp", "udp"} {
			for _, stage := range []string{"RAW", "RAW_END", "PRE", "PRE_END", "FORWARD_TUN", "FORWARD_TUN_ORIG"} {
				if x[p+"-"+stage] == 0 {
					t.Fatalf("real %s never hit %s", p, stage)
				}
			}
			if x[p+"-INPUT"] != 0 || x[p+"-DNS_END"] != 0 {
				t.Fatalf("healthy %s unexpectedly local or DNS-marked", p)
			}
		}
		if mark, ok := x.ICMPMark(); !ok || mark != 0 {
			t.Fatalf("healthy packet's exact unmarked sample: %v %#x", ok, mark)
		}
		// Simulate dead observer; only the separately owned stage rules are
		// recovered, not routes, old receipts or unrelated hooks.
		if e := o.lock.Close(); e != nil {
			t.Fatal(e)
		}
		o.lock = nil
		if e := RecoverTetherStageProbe(fw, strings.TrimSuffix(o.path, "/"+TetherStageJournal)); e != nil {
			t.Fatal(e)
		}
		t.Log("H3102_NATIVE_ICMP_TCP_UDP_THREE_PROTOCOLS_NO_UNRELATED_MATCH")
	})
	t.Run("raw_drop_vs_raw_accept", func(t *testing.T) {
		for _, target := range []string{"DROP", "ACCEPT"} {
			t.Run(target, func(t *testing.T) {
				inject(t, "raw", "-j", target)
				o := arm(t)
				ok := target == "ACCEPT"
				icmp(ok)
				x := read(t, o)
				if x["icmp-RAW"] != 2 || x["icmp-RAW_END"] != 0 ||
					(x["icmp-PRE"] > 0) != ok || (x["icmp-FORWARD_TUN"] > 0) != ok {
					t.Fatalf("raw terminal behavior ambiguous: %v", x)
				}
			})
		}
		t.Log("H3102_NATIVE_RAW_DROP_AND_RAW_ACCEPT_DISTINGUISHED")
	})
	t.Run("marked_policy_local_not_dnat", func(t *testing.T) {
		z.in(z.router, "ip", "-4", "route", "add", "local", "default", "dev", "lo", "table", "19847")
		z.in(z.router, "ip", "-4", "rule", "add", "pref", "8393", "fwmark", "0x4000000/0x4000000", "lookup", "19847")
		t.Cleanup(func() {
			z.in(z.router, "ip", "-4", "rule", "del", "pref", "8393", "fwmark", "0x4000000/0x4000000", "lookup", "19847")
			z.in(z.router, "ip", "-4", "route", "del", "local", "default", "dev", "lo", "table", "19847")
		})
		inject(t, "mangle", "-j", "MARK", "--set-mark", "0x04000012")
		o := arm(t)
		// It may generate a local ICMP reply; INPUT vs FORWARD, not
		// successful ping, is the discriminating kernel evidence.
		_, _ = z.runner(z.down, "ping")("-c", "2", "-W", "1", TetherPathProbeIPv4)
		x := read(t, o)
		if x["icmp-PRE"] != 2 || x["icmp-DNS_PRE"] != 0 || x["icmp-DNS_END"] != 2 ||
			x["icmp-INPUT"] != 2 || x["icmp-INPUT_ORIG"] != 2 ||
			x["icmp-INPUT_DNS"] != 2 || x["icmp-FORWARD"] != 0 {
			t.Fatalf("did not distinguish marked local input: %v", x)
		}
		if mark, ok := x.ICMPMark(); !ok || mark != 0x04000012 {
			t.Fatalf("actual private test mark: %#x %v", mark, ok)
		}
		args := []string{"-4", "route", "get", TetherPathProbeIPv4, "from", h3099Shared, "iif", "ap0", "ipproto", "icmp"}
		if clean, marked := z.in(z.router, "ip", args...), z.in(z.router, "ip", append(args, "mark", "0x4000012")...); !strings.Contains(clean, "dev wbdtun0") || !strings.HasPrefix(strings.TrimSpace(marked), "local ") {
			t.Fatalf("fixture does not separate address-only routing and observed mark: %q %q", clean, marked)
		}
		t.Log("H3102_NATIVE_REAL_MARK_VS_UNMARKED_LOCAL_INPUT_DISTINGUISHED")
	})
	t.Run("original_tuple_after_prerouting_dnat", func(t *testing.T) {
		inject(t, "nat", "-j", "DNAT", "--to-destination", "192.168.43.1")
		o := arm(t)
		icmp(true)
		x := read(t, o)
		if x["icmp-PRE_END"] != 2 || x["icmp-INPUT"] != 0 || x["icmp-INPUT_ORIG"] != 2 ||
			x["icmp-INPUT_DNS"] != 0 || x["icmp-FORWARD_ORIG"] != 0 {
			t.Fatalf("original tuple was not preserved through a laboratory DNAT: %v", x)
		}
		t.Log("H3102_NATIVE_UNMARKED_DNAT_INPUT_DISTINGUISHED")
	})
	for _, pair := range [][2]string{{"raw", "PREROUTING"}, {"mangle", "PREROUTING"},
		{"mangle", "INPUT"}, {"mangle", "FORWARD"}} {
		if text := z.in(z.router, "iptables", "-t", pair[0], "-S", pair[1]); strings.Contains(text, "wbd-tether-stage-") {
			t.Fatalf("orphaned observation rules in %s:%s", pair[0], pair[1])
		}
	}
}
