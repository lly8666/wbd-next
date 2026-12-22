//go:build linux

package faketcp

import (
	"errors"
	"net"
	"os"
	"os/exec"
	"syscall"
	"testing"
	"time"
)

func TestAndroidColdIPv6ObserveOwnedTCP(t *testing.T) {
	if os.Getenv("WBD_OWNED_NETNS_IPV6_COLD") != "1" {
		t.Skip("requires CI-owned empty network namespace")
	}
	if b, e := exec.Command("ip", "link", "set", "lo", "up").CombinedOutput(); e != nil {
		t.Fatalf("isolated loopback: %v %s", e, b)
	}
	ip := net.IPv6loopback
	iface, e := net.InterfaceByName("lo")
	if e != nil {
		t.Fatal(e)
	}
	listener := func() *net.TCPListener {
		l, e := net.ListenTCP("tcp6", &net.TCPAddr{IP: ip})
		if e != nil {
			t.Fatal(e)
		}
		return l
	}
	for _, mode := range []string{"open", "refused"} {
		t.Run(mode, func(t *testing.T) {
			server := listener()
			defer server.Close()
			dst := server.Addr().(*net.TCPAddr)
			srcLease := listener()
			src := srcLease.Addr().(*net.TCPAddr)
			_ = srcLease.Close()
			if mode == "refused" {
				_ = server.Close()
			}
			flow := ClientFlow{LocalPort: uint16(src.Port), PeerPort: uint16(dst.Port)}
			copy(flow.LocalIP6[:], ip)
			copy(flow.PeerIP6[:], ip)
			obs := StartIPv6ColdObservation(uint32(iface.Index), flow)
			defer obs.Close()
			if obs.tap != "ready" {
				t.Fatal(obs.tap)
			}
			// A real unrelated connection may not increment the observed tuple.
			other := listener()
			noise, e := net.DialTimeout("tcp6", other.Addr().String(), time.Second)
			if e != nil {
				t.Fatal(e)
			}
			_ = noise.Close()
			_ = other.Close()
			d := net.Dialer{Timeout: time.Second, LocalAddr: src}
			conn, e := d.Dial("tcp6", dst.String())
			if mode == "open" {
				if e != nil {
					t.Fatal(e)
				}
				defer conn.Close()
			} else if !errors.Is(e, syscall.ECONNREFUSED) {
				t.Fatal(e)
			}
			c := obs.collect()
			if c.tx != 1 || c.rx < 1 || c.dropped != 0 || obs.tap != "ready" ||
				mode == "open" && (c.synack != 1 || c.rst != 0) ||
				mode == "refused" && (c.synack != 0 || c.rst != 1) {
				t.Fatalf("tuple receipt %+v tap=%s", c, obs.tap)
			}
			t.Logf("exact header-only %s application flow: %+v", mode, c)
		})
	}
}
