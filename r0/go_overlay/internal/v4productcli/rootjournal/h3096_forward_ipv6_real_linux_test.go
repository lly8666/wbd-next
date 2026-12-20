//go:build linux && !android

package rootjournal

import (
	"path/filepath"
	"regexp"
	"strings"
	"testing"
)

func TestH3096IPv6ActualDownstreamAndUnselectedScope(t *testing.T) {
	x := b104Setup(t)
	wifi, usb := x.newNS("wifi6"), x.newNS("usb6")
	r, tun, wan := x.newNS("router6"), x.newNS("tun6"), x.newNS("wan6")
	x.link(wifi, "host0", r, "ap0")
	x.link(usb, "host0", r, "usb0")
	x.link(r, "wbdtun0", tun, "peer0")
	x.link(r, "wan0", wan, "peer0")
	x.addr(r, "ap0", "192.168.43.1/24")
	x.addr(r, "usb0", "192.168.44.1/24")
	x.addr(r, "wbdtun0", "10.66.0.2/32")
	x.addr(r, "ap0", "fd42:43::1/64")
	x.addr(wifi, "host0", "fd42:43::2/64")
	x.addr(r, "usb0", "fd42:44::1/64")
	x.addr(usb, "host0", "fd42:44::2/64")
	x.addr(r, "wan0", "fd42:77::1/64")
	x.addr(wan, "peer0", "fd42:77::2/64")
	test6 := "64:ff9b::c000:211"
	x.addr(wan, "peer0", test6+"/128")
	x.in(r, "ip", "-6", "route", "add", test6+"/128", "via", "fd42:77::2")
	x.in(wifi, "ip", "-6", "route", "add", "default", "via", "fd42:43::1")
	x.in(usb, "ip", "-6", "route", "add", "default", "via", "fd42:44::1")
	x.in(wan, "ip", "-6", "route", "add", "fd42:43::/64", "via", "fd42:77::1")
	x.in(wan, "ip", "-6", "route", "add", "fd42:44::/64", "via", "fd42:77::1")
	x.in(r, "sysctl", "-qw", "net.ipv6.conf.all.forwarding=1")
	// Keep neighbour discovery/DAD timing out of the A/B. All six entries
	// are exact MACs from the owned test veth endpoints.
	neigh := func(ns, dev, addr, peer, peerDev string) {
		mac := strings.TrimSpace(x.in(peer, "cat", "/sys/class/net/"+peerDev+"/address"))
		x.in(ns, "ip", "-6", "neigh", "replace", addr, "lladdr", mac, "nud", "permanent", "dev", dev)
	}
	neigh(wifi, "host0", "fd42:43::1", r, "ap0")
	neigh(usb, "host0", "fd42:44::1", r, "usb0")
	neigh(r, "ap0", "fd42:43::2", wifi, "host0")
	neigh(r, "usb0", "fd42:44::2", usb, "host0")
	neigh(r, "wan0", "fd42:77::2", wan, "peer0")
	neigh(wan, "peer0", "fd42:77::1", r, "wan0")
	probe := func(ns, dst string, want bool) {
		t.Helper()
		out, err := x.runner(ns, "ping")("-6", "-c", "2", "-W", "2", dst)
		if (err == nil) != want {
			t.Fatalf("ICMPv6 expectation %s -> %s: want=%t err=%v output=%s\nrouter routes: %s\norigin routes: %s",
				ns, dst, want, err, out, x.in(r,"ip","-6","route","show"), x.in(ns,"ip","-6","route","show"))
		}
	}
	probe(wifi, test6, true)
	probe(usb, test6, true)
	probe(wan, "fd42:43::2", true)
	probe(wan, "fd42:44::2", true)
	ip := x.runner(r, "ip")
	fw := func(args ...string) (string, error) {
		if args[0] == DNS6Tool {
			return x.runner(r, "ip6tables")(args[1:]...)
		}
		return x.runner(r, "iptables")(args...)
	}
	own := func(slot int, iface, subnet string) *TetherOwner {
		o, err := NewTether(ip, fw, filepath.Join(t.TempDir(), "owner", tetherJournal), TetherPlan{
			Slot: slot, Tun: "wbdtun0", Downstream: iface, Subnet: subnet, Lease: "10.66.0.2/32",
		})
		if err != nil {
			t.Fatal(err)
		}
		t.Cleanup(func() { _ = o.Stop() })
		return o
	}
	ap := own(1, "ap0", "192.168.43.0/24")
	probe(wifi, test6, false)
	probe(wan, "fd42:43::2", false)
	probe(wifi, "fd42:43::1", true) // local IPv6 control remains local
	probe(usb, test6, true)         // unselected downstream remains independently usable
	counts := x.in(r, "ip6tables", "-w", "2", "-vxnL", "FORWARD")
	sees := regexp.MustCompile(`(?m)^\s*[1-9][0-9]*\s+[1-9][0-9]*\s+REJECT[^\n]*wbd-next-root-tether-v2-1`)
	if len(sees.FindAllString(counts, -1)) != 2 {
		t.Fatalf("expected both exact IPv6 forwarding guards to see actual packets: %s", counts)
	}
	other := own(2, "usb0", "192.168.44.0/24")
	probe(usb, test6, false)
	if err := ap.Stop(); err != nil {
		t.Fatal(err)
	}
	probe(wifi, test6, true)
	probe(usb, test6, false)
	if err := other.Stop(); err != nil {
		t.Fatal(err)
	}
	probe(usb, test6, true)
	for _, line := range strings.Split(x.in(r, "ip6tables", "-w", "2", "-S", "FORWARD"), "\n") {
		if strings.Contains(line, "wbd-next-root-tether-") {
			t.Fatalf("tether filter retained after Stop: %s", line)
		}
	}
	t.Log("H3096_ACTUAL_IPV6_TRANSMISSION_AND_REVERSE_REFUSED_BOTH_SCOPES_EXACT_RESTORE")
}
