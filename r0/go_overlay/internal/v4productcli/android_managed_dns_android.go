//go:build android && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"context"
	"crypto/rand"
	"encoding/binary"
	"errors"
	"fmt"
	"io"
	"log"
	"net"
	"net/netip"
	"strconv"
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
	tool := "iptables"
	if len(args) > 0 && args[0] == rootjournal.DNS6Tool {
		tool, args = "ip6tables", args[1:]
	}
	cmd := exec.CommandContext(ctx, tool, args...)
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

// Consult the selected Android network's IPv4 source before installing
// WBD's managed routes. UDP connect performs a route lookup and does not
// send a DNS query. This also works when the outer carrier is IPv6.
func androidManagedDNSPhysicalSource(handle uint64, resolver netip.Addr) netip.Addr {
	if !resolver.Is4() {
		return netip.Addr{}
	}
	fd, e := unix.Socket(unix.AF_INET, unix.SOCK_DGRAM|unix.SOCK_CLOEXEC, 0)
	if e != nil {
		return netip.Addr{}
	}
	defer unix.Close(fd)
	if e = bindOriginalAndroidNetwork(fd, handle); e != nil {
		return netip.Addr{}
	}
	if e = unix.Connect(fd, &unix.SockaddrInet4{Port: 53, Addr: resolver.As4()}); e != nil {
		return netip.Addr{}
	}
	a, e := unix.Getsockname(fd)
	if e != nil {
		return netip.Addr{}
	}
	local, ok := a.(*unix.SockaddrInet4)
	if !ok {
		return netip.Addr{}
	}
	source := netip.AddrFrom4(local.Addr)
	if !source.IsGlobalUnicast() || source.IsLoopback() {
		return netip.Addr{}
	}
	return source
}


// Qualify the stock DNS reply path only on the verified Android Network.
func androidStockDNS4(c config, tun string, lease netip.Addr, id uint16) []rootjournal.SystemDNSStockReverse {
	iface, err := net.InterfaceByName(c.rawInterface)
	if err != nil || iface.Index <= 0 { return nil }
	fd, err := unix.Socket(unix.AF_INET, unix.SOCK_DGRAM|unix.SOCK_CLOEXEC, 0)
	if err != nil { return nil }
	defer unix.Close(fd)
	if bindOriginalAndroidNetwork(fd,c.androidRoot.handle)!=nil { return nil }
	mark, err := unix.GetsockoptInt(fd,unix.SOL_SOCKET,unix.SO_MARK)
	if err != nil || id==0 || uint16(mark)!=id { return nil }

	var candidates []netip.Addr
	ctx, cancel := context.WithTimeout(context.Background(),2*time.Second)
	dump, err := exec.CommandContext(ctx,"dumpsys","-t","2","netd").Output()
	cancel()
	if err==nil && len(dump)<=1<<20 {
		var list string
		rows, live := 0, false
		prefix := "DNS: netId "+strconv.Itoa(int(id))+" servers ["
		for _, row := range strings.Split(string(dump),"\n") {
			line := strings.TrimSpace(row)
			if txt, ok:=strings.CutPrefix(line,"dnsmasq PID: "); ok {
				pid,e:=strconv.Atoi(txt)
				live=live||(e==nil && pid>0)
			}
			if txt, ok:=strings.CutPrefix(line,prefix); ok && strings.HasSuffix(txt,"]") {
				rows++
				list=strings.TrimSuffix(txt,"]")
			}
		}
		if live && rows==1 {
			for _, raw := range strings.Split(list,",") {
				if a,e:=netip.ParseAddr(strings.TrimSpace(raw)); e==nil && a.Is4() && a.IsGlobalUnicast() {
					candidates=append(candidates,a)
				}
			}
		}
	}
	// Normal stock sharing started later uses the same LinkProperties DNS.
	candidates=append(candidates,c.androidRoot.stockDNS...)
	if len(candidates)==0 { return nil }
	// AOSP netd assigns the interface table by ifindex. Check the live
	// table and the marked route to each candidate on that device.
	table := 1000+iface.Index
	if table > 1<<30 { return nil }
	routes, err := androidOwnedIP("-4","route","show","table",strconv.Itoa(table))
	if err != nil || !strings.Contains(" "+strings.Join(strings.Fields(routes)," ")+" "," dev "+iface.Name+" ") {
		return nil
	}
	seen := map[netip.Addr]bool{}
	paths := make([]rootjournal.SystemDNSStockReverse,0, min(len(candidates),rootjournal.MaxSystemDNSStockReverse))
	for _, server := range candidates {
		if seen[server] { continue }
		seen[server]=true
		if len(seen)>rootjournal.MaxSystemDNSStockReverse { break }
		path,e:=readOriginalLinuxUnderlayScoped(server,tun,fmt.Sprintf("0x%x",uint32(mark)))
		if e==nil && path.iface==iface.Name && path.ifindex==uint32(iface.Index) && path.src.IsGlobalUnicast() &&
			path.src.Is4() && path.src!=server && path.src!=lease {
			paths=append(paths,rootjournal.SystemDNSStockReverse{Local:path.src,Upstream:server,Table:uint32(table)})
		}
	}
	return paths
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
	marked := c.androidRoot.managedDNS.system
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
				err := raw.Control(func(fd uintptr) {
					bindErr = bindOriginalAndroidNetwork(int(fd), c.androidRoot.handle)
					if bindErr == nil && marked {
						bindErr = androidMarkDNSUpstream(int(fd))
					}
				})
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
				err := raw.Control(func(fd uintptr) {
					bindErr = unix.SetsockoptString(int(fd), unix.SOL_SOCKET, unix.SO_BINDTODEVICE, tun)
					if bindErr == nil && marked {
						bindErr = androidMarkDNSUpstream(int(fd))
					}
				})
				return errors.Join(err, bindErr)
			}
		default:
			return nil, dnsnative.ErrUnbound
		}
		return d.DialContext(ctx, network+"4", expected)
	}
}

func startAndroidManagedDNS(c config, tun *ownedTun, lease netip.Prefix,
	scope rootjournal.ManagedDNSScope, physicalSource netip.Addr, share **dnsnative.Resolver) (func() error, error) {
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
	if share!=nil { *share=resolver }
	generation := androidDNSGeneration.Add(1)
	if cfg.system {
		plan := rootjournal.SystemDNSPlan{Tun: tun.name, Lease: lease.Addr(), Physical: cfg.physical,
			Tunnel: cfg.tunnel, PhysicalSource: physicalSource,
			StockIPv4Reverse: androidStockDNS4(c,tun.name,lease.Addr(),netID)}
		if c.peerPort == 53 {
			plan.CarrierLocal, plan.CarrierPeer = c.localIP, c.peerIP
		}
		return startAndroidSystemDNS(plan, netID, generation, resolver)
	}
	var seed [2]byte
	if _, err = rand.Read(seed[:]); err != nil {
		return nil, err
	}
	port := uint16(49152) + binary.BigEndian.Uint16(seed[:])%16384
	// Keep the working IPv4 owner available on kernels lacking IPv6 NAT.
	// Only retry after the journal has verified removal of our own rules.
	if len(cfg.dns6) != 0 {
		scope.Resolvers6 = cfg.dns6
		stop, e := activateDNSListeners(scope, netID, port, cfg.tunnel, generation, resolver)
		if e == nil {
			log.Print("V4_PUBLIC_ANDROID_DNS6_READY")
			return stop, nil
		}
		if recovery := rootjournal.RecoverManagedDNS(androidOwnedIP, androidOwnedDNSFirewall, androidOwnedRouteJournal); recovery != nil {
			return nil, errors.Join(e, recovery)
		}
		log.Print("V4_PUBLIC_ANDROID_DNS6_UNAVAILABLE")
		scope.Resolvers6 = nil
	}
	return activateDNSListeners(scope, netID, port, cfg.tunnel, generation, resolver)
}

func activateDNSListeners(scope rootjournal.ManagedDNSScope, netID, port uint16, upstream netip.Addr,
	generation uint64, resolver *dnsnative.Resolver) (func() error, error) {
	owner, err := rootjournal.PrepareManagedDNS(androidOwnedIP, androidOwnedDNSFirewall, androidOwnedRouteJournal,
		scope, netID, int(port), upstream)
	if err != nil {
		return nil, err
	}
	v4, err := dnsnative.Start(context.Background(), generation, resolver, port)
	if err != nil {
		return nil, errors.Join(err, owner.Stop())
	}
	var v6 *dnsnative.Relay
	if len(scope.Resolvers6) != 0 {
		v6, err = dnsnative.StartIPv6(context.Background(), generation, resolver, port)
		if err != nil {
			return nil, errors.Join(err, v4.Close(), owner.Stop())
		}
	}
	if err = owner.Activate(); err != nil {
		return nil, errors.Join(err, v6.Close(), v4.Close(), owner.Stop())
	}
	return func() error {
		withdraw := owner.Deactivate()
		return errors.Join(withdraw, v6.Close(), v4.Close(), owner.Stop())
	}, nil
}
