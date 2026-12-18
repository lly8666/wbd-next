//go:build android && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"context"
	"crypto/rand"
	"encoding/binary"
	"errors"
	"fmt"
	"io"
	"net"
	"net/netip"
	"os"
	"os/exec"
	"strings"
	"sync/atomic"
	"syscall"
	"time"

	"github.com/lly8666/wobuzhidao/internal/v4productcli/dnsnative"
	"github.com/lly8666/wobuzhidao/internal/v4productcli/rootjournal"
	"golang.org/x/sys/unix"
)

var androidDNSGeneration atomic.Uint64

func androidOwnedDNSFirewall(args ...string) (string, error) {
	ctx, cancel := context.WithTimeout(context.Background(), 6*time.Second)
	defer cancel()
	cmd := exec.CommandContext(ctx, "iptables", args...)
	cmd.Env = append(os.Environ(), "LC_ALL=C")
	out, err := cmd.CombinedOutput()
	if err != nil {
		return string(out), fmt.Errorf("application DNS route: %w: %s", err, strings.TrimSpace(string(out)))
	}
	return string(out), nil
}

func androidManagedNetworkID(handle uint64) (uint16, error) {
	fd, err := unix.Socket(unix.AF_INET, unix.SOCK_DGRAM|unix.SOCK_CLOEXEC, 0)
	if err != nil {
		return 0, err
	}
	defer unix.Close(fd)
	if err = bindOriginalAndroidNetwork(fd, handle); err != nil {
		return 0, err
	}
	mark, err := unix.GetsockoptInt(fd, unix.SOL_SOCKET, unix.SO_MARK)
	if err != nil {
		return 0, err
	}
	if uint16(mark) == 0 {
		return 0, fmt.Errorf("selected Android network has no route identity")
	}
	return uint16(mark), nil
}

func loadAndroidManagedDNSRules(path string) (*dnsnative.CNRules, error) {
	f, err := os.Open(path)
	if err != nil {
		return nil, err
	}
	defer f.Close()
	info, err := f.Stat()
	if err != nil {
		return nil, err
	}
	if !info.Mode().IsRegular() || info.Size() < 1 || info.Size() > 6_000_000 {
		return nil, fmt.Errorf("invalid application DNS domain rules file")
	}
	data, err := io.ReadAll(io.LimitReader(f, 6_000_001))
	if err != nil {
		return nil, err
	}
	return dnsnative.LoadCN(data)
}

func androidBoundDNSDialer(c config, tun string, lease netip.Prefix,
	physical, tunnel netip.AddrPort) dnsnative.DialFunc {
	return func(ctx context.Context, path dnsnative.Path, network, expected string) (net.Conn, error) {
		d := net.Dialer{}
		if network != "tcp" && network != "udp" {
			return nil, dnsnative.ErrUnbound
		}
		switch path {
		case dnsnative.Physical:
			if !physical.IsValid() || expected != physical.String() {
				return nil, dnsnative.ErrUnbound
			}
			d.ControlContext = func(_ context.Context, _, _ string, raw syscall.RawConn) error {
				var bindErr error
				err := raw.Control(func(fd uintptr) { bindErr = bindOriginalAndroidNetwork(int(fd), c.androidRoot.handle) })
				return errors.Join(err, bindErr)
			}
		case dnsnative.Tunnel:
			if !tunnel.IsValid() || expected != tunnel.String() {
				return nil, dnsnative.ErrUnbound
			}
			// The route owner has already installed precisely this root/lease/
			// destination's port-53 rule for the current authenticated TUN.
			if network == "udp" {
				d.LocalAddr = &net.UDPAddr{IP: net.IP(lease.Addr().AsSlice())}
			}
			if network == "tcp" {
				d.LocalAddr = &net.TCPAddr{IP: net.IP(lease.Addr().AsSlice())}
			}
			d.ControlContext = func(_ context.Context, _, _ string, raw syscall.RawConn) error {
				var bindErr error
				err := raw.Control(func(fd uintptr) { bindErr = unix.SetsockoptString(int(fd), unix.SOL_SOCKET, unix.SO_BINDTODEVICE, tun) })
				return errors.Join(err, bindErr)
			}
		default:
			return nil, dnsnative.ErrUnbound
		}
		return d.DialContext(ctx, network+"4", expected)
	}
}

func startAndroidManagedDNS(c config, tun *ownedTun, lease netip.Prefix,
	scope rootjournal.ManagedDNSScope) (func() error, error) {
	cfg := c.androidRoot.managedDNS
	netID, err := androidManagedNetworkID(c.androidRoot.handle)
	if err != nil {
		return nil, err
	}
	options := dnsnative.Config{IPv4Only: true}
	if cfg.physical.IsValid() {
		options.Physical = netip.AddrPortFrom(cfg.physical, 53)
	}
	if cfg.tunnel.IsValid() {
		options.Tunnel = netip.AddrPortFrom(cfg.tunnel, 53)
		// The ordinary IPv4 UDP DNS answer must fit the authenticated TUN.
		// This is a DNS payload bound, not the configured outer IP MTU.
		options.TunnelUDPMax = tun.mtu - 20 - 8
	}
	options.Dial = androidBoundDNSDialer(c, tun.name, lease, options.Physical, options.Tunnel)
	switch cfg.mode {
	case "tunnel":
		options.Policy = dnsnative.PolicyTunnel
	case "physical":
		options.Policy = dnsnative.PolicyPhysical
	case "cn":
		options.Policy = dnsnative.PolicyCNSplit
		rules, e := loadAndroidManagedDNSRules(cfg.rulesPath)
		if e != nil {
			return nil, e
		}
		options.Match = rules.Match
	default:
		return nil, fmt.Errorf("application DNS policy is not selected")
	}
	resolver, err := dnsnative.New(options)
	if err != nil {
		return nil, err
	}
	generation := androidDNSGeneration.Add(1)
	var seed [2]byte
	if _, err = rand.Read(seed[:]); err != nil {
		return nil, err
	}
	port := uint16(49152) + binary.BigEndian.Uint16(seed[:])%16384
	owner, err := rootjournal.PrepareManagedDNS(androidOwnedIP, androidOwnedDNSFirewall, androidOwnedRouteJournal,
		scope, netID, int(port), cfg.tunnel)
	if err != nil {
		return nil, err
	}
	relay, err := dnsnative.Start(context.Background(), generation, resolver, port)
	if err != nil {
		return nil, errors.Join(err, owner.Stop())
	}
	if err = owner.Activate(); err != nil {
		return nil, errors.Join(err, relay.Close(), owner.Stop())
	}
	return func() error {
		if err := owner.Deactivate(); err != nil {
			return err
		}
		if err := relay.Close(); err != nil {
			return err
		}
		return owner.Stop()
	}, nil
}
