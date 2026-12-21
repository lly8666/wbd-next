//go:build linux && !android

package rootjournal

import (
	"net"
	"net/netip"
	"path/filepath"
	"runtime"
	"strings"
	"testing"

	"golang.org/x/sys/unix"
)

func h3100TapIn(t *testing.T, ns, iface string, subnet netip.Prefix) *TetherProbeTap {
	t.Helper()
	runtime.LockOSThread()
	original, e := unix.Open("/proc/thread-self/ns/net", unix.O_RDONLY|unix.O_CLOEXEC, 0)
	if e != nil {
		runtime.UnlockOSThread()
		t.Fatal(e)
	}
	defer unix.Close(original)
	nsfd, e := unix.Open("/var/run/netns/"+ns, unix.O_RDONLY|unix.O_CLOEXEC, 0)
	if e != nil {
		runtime.UnlockOSThread()
		t.Fatal(e)
	}
	defer unix.Close(nsfd)
	if e = unix.Setns(nsfd, unix.CLONE_NEWNET); e != nil {
		runtime.UnlockOSThread()
		t.Fatal(e)
	}
	dev, e := net.InterfaceByName(iface)
	var tap *TetherProbeTap
	if e == nil {
		tap, e = StartTetherProbeTap(dev.Index, subnet)
	}
	if err := unix.Setns(original, unix.CLONE_NEWNET); err != nil {
		t.Fatalf("restore diagnostic thread netns: %v", err)
	}
	runtime.UnlockOSThread()
	if e != nil {
		t.Fatal(e)
	}
	t.Cleanup(func() { _ = tap.Stop() })
	return tap
}

func TestH3100ObservationReportsWireRawForwardAndDoesNotChangeVerdict(t *testing.T) {
	z := h3099ReadySetup(t)
	o := z.establish(t, true)
	fw := z.runner(z.router, "iptables")
	capture := func() (*TetherPathOwner, *TetherProbeTap) {
		v, e := NewTetherPathProbe(fw, filepath.Join(t.TempDir(), "owner", tetherPathJournal),
			TetherPathPlan{Slot: 1, Downstream: "ap0", Tun: "wbdtun0", IPv4CIDR: "192.168.43.0/24"})
		if e != nil {
			t.Fatal(e)
		}
		t.Cleanup(func() {
			if e := v.Stop(); e != nil {
				t.Error(e)
			}
		})
		return v, h3100TapIn(t, z.router, "ap0", netip.MustParsePrefix("192.168.43.0/24"))
	}
	read := func(a ...string) (string, error) { return fw("-w", "1", "-t", a[0], "-vxnL", a[1]) }
	ping := func(target string) error {
		_, e := z.runner(z.down, "ping")("-c", "2", "-W", "1", target)
		return e
	}
	v, tap := capture()
	z.client(z.down, h3099TestEndpoint, "18080", "tunnel")
	if e := ping("192.168.43.1"); e != nil {
		t.Fatal(e)
	}
	if c, e := v.Counters(read); e != nil || c != (TetherPathCounters{}) {
		t.Fatalf("observer matched unrelated traffic %+v %v", c, e)
	}
	if e := ping(TetherPathProbeIPv4); e != nil {
		t.Fatal(e)
	}
	c, e := v.Counters(read)
	b := tap.Stop()
	if e != nil || c.RawSelected != 2 || c.RawAny != 2 || c.ForwardTun != 2 || c.ForwardAny != 2 || !b.Received ||
		b.OtherSource || b.Last != netip.MustParseAddr(h3099Shared) {
		t.Fatalf("real TUN path witness: %+v %+v %v", c, b, e)
	}
	t.Log("H3100_REAL_IPV4_LINK_RAW_FORWARD_POSITIVE")
	if e = v.Stop(); e != nil {
		t.Fatal(e)
	}
	// Same real downstream and same FIB; a pre-existing fixture raw
	// veto remains effective when the observation is installed earlier.
	drop := []string{"PREROUTING", "-i", "ap0", "-d", TetherPathProbeIPv4 + "/32", "-p", "icmp", "-j", "DROP"}
	z.in(z.router, "iptables", append([]string{"-t", "raw", "-I"}, drop...)...)
	if f := z.in(z.router, "ip", "-4", "route", "get", TetherPathProbeIPv4, "from", h3099Shared, "iif", "ap0"); !strings.Contains(f, "dev wbdtun0") {
		t.Fatalf("test FIB mismatch: %s", f)
	}
	v, tap = capture()
	if e := ping(TetherPathProbeIPv4); e == nil {
		t.Fatal("observation changed the pre-existing raw DROP verdict")
	}
	c, e = v.Counters(read)
	if e != nil || c.RawAny != 2 || c.RawSelected != 2 || c.ForwardTun != 0 || c.ForwardAny != 0 || !tap.Stop().Received {
		t.Fatalf("early drop not distinguished: %+v %v", c, e)
	}
	if e = v.lock.Close(); e != nil {
		t.Fatal(e)
	}
	v.lock = nil
	if e = RecoverTetherPathProbe(fw, v.path); e != nil {
		t.Fatal(e)
	}
	z.in(z.router, "iptables", append([]string{"-t", "raw", "-C"}, drop...)...)
	z.in(z.router, "iptables", append([]string{"-t", "raw", "-D"}, drop...)...)
	if e := ping(TetherPathProbeIPv4); e != nil {
		t.Fatal(e)
	}
	for _, a := range [][]string{{"raw", "PREROUTING"}, {"mangle", "FORWARD"}} {
		if x := z.in(z.router, "iptables", "-t", a[0], "-S", a[1]); strings.Contains(x, "wbd-tether-probe-") {
			t.Fatalf("probe state not withdrawn: %s", x)
		}
	}
	if e = o.Stop(); e != nil {
		t.Fatal(e)
	}
	t.Log("H3100_FIB_READY_RAW_SEEN_FORWARD_ABSENT_EXACT_RESTORE")
}
