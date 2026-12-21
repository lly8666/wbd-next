//go:build android && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"encoding/binary"
	"errors"
	"net"
	"net/netip"
	"os"
	"path/filepath"
	"slices"
	"strconv"
	"strings"
	"sync"
	"syscall"

	"github.com/lly8666/wobuzhidao/internal/v4productcli/rootjournal"
	"golang.org/x/sys/unix"
)

type androidTetherWake struct {
	index    int
	neighbor bool
}

// Rtnetlink is a wake hint, not permission to capture. Do not inspect or
// retain peer MAC, neighbor IP, payload, transport or DHCP data.
func watchAndroidTetherTopology(out chan<- androidTetherWake, underlayIndex, tunIndex int) (func(), error) {
	const linkGroup, neighborGroup, ipv4AddrGroup = 1, 4, 16
	fd, e := unix.Socket(unix.AF_NETLINK, unix.SOCK_RAW|unix.SOCK_CLOEXEC|unix.SOCK_NONBLOCK, unix.NETLINK_ROUTE)
	if e != nil {
		return nil, e
	}
	if e = unix.Bind(fd, &unix.SockaddrNetlink{Family: unix.AF_NETLINK, Groups: linkGroup | neighborGroup | ipv4AddrGroup}); e != nil {
		unix.Close(fd)
		return nil, e
	}
	f := os.NewFile(uintptr(fd), "wbd-tether-topology")
	done := make(chan struct{})
	notify := func(w androidTetherWake) {
		select {
		case out <- w:
		default:
		}
	}
	go func() {
		defer close(done)
		b := make([]byte, 65536)
		for {
			n, e := f.Read(b)
			if errors.Is(e, unix.ENOBUFS) {
				notify(androidTetherWake{})
				continue
			}
			if e != nil {
				return
			}
			msgs, e := syscall.ParseNetlinkMessage(b[:n])
			if e != nil {
				notify(androidTetherWake{})
				continue
			}
			for _, m := range msgs {
				d := m.Data
				if len(d) < 8 {
					continue
				}
				w := androidTetherWake{index: int(binary.NativeEndian.Uint32(d[4:8]))}
				switch m.Header.Type {
				case unix.RTM_NEWLINK, unix.RTM_DELLINK:
					if len(d) < 16 || binary.NativeEndian.Uint32(d[8:12])&unix.IFF_LOOPBACK != 0 {
						continue
					}
				case unix.RTM_NEWADDR, unix.RTM_DELADDR:
					if d[0] != unix.AF_INET {
						continue
					}
				case unix.RTM_NEWNEIGH:
					if len(d) < 12 || d[0] != unix.AF_INET {
						continue
					}
					// Only an observed/usable IPv4 neighbour, not incomplete/failed retry churn.
					if binary.NativeEndian.Uint16(d[8:10])&(unix.NUD_REACHABLE|unix.NUD_STALE|unix.NUD_PERMANENT) == 0 {
						continue
					}
					w.neighbor = true
				default:
					continue
				}
				if w.index > 0 && w.index != underlayIndex && w.index != tunIndex {
					notify(w)
				}
			}
		}
	}()
	var once sync.Once
	return func() { once.Do(func() { _ = f.Close(); <-done }) }, nil
}

func androidScopeLive(s androidLiveTetherScope) bool {
	nic, e := net.InterfaceByIndex(s.index)
	if e != nil || nic.Name != s.name || nic.Flags&net.FlagUp == 0 {
		return false
	}
	ip, e := nic.Addrs()
	if e != nil {
		return false
	}
	for _, a := range ip {
		p, e := netip.ParsePrefix(a.String())
		if e == nil && p.Masked() == s.prefix && p.Addr() != s.prefix.Addr() {
			return true
		}
	}
	return false
}

func androidAddReportedTetherScopes(dump, underlay, tun string, snapshot []androidLiveTetherScope) ([]androidLiveTetherScope, bool) {
	out := append([]androidLiveTetherScope(nil), snapshot...)
	rows, e := rootjournal.AndroidTetherLinks(dump)
	if e != nil {
		return out, false
	}
	fromRoot := false
	for _, row := range rows {
		if row.Name == underlay || row.Name == tun || len(out) >= 4 {
			continue
		}
		nic, e := net.InterfaceByName(row.Name)
		if e != nil || nic.Flags&net.FlagUp == 0 || nic.Flags&net.FlagLoopback != 0 {
			continue
		}
		dup := false
		for _, s := range out {
			dup = dup || s.index == nic.Index || s.name == nic.Name
		}
		if dup {
			continue
		}
		addresses, e := nic.Addrs()
		if e != nil {
			continue
		}
		var found netip.Prefix
		for _, a := range addresses {
			p, e := netip.ParsePrefix(a.String())
			if e != nil || !p.Addr().Is4() || !p.Addr().IsPrivate() || p.Bits() < 8 || p.Bits() > 30 || p.Addr() == p.Masked().Addr() {
				continue
			}
			if found.IsValid() {
				found = netip.Prefix{}
				break
			}
			found = p.Masked()
		}
		if found.IsValid() {
			out = append(out, androidLiveTetherScope{nic.Name, nic.Index, row.Kind, found})
			fromRoot = true
		}
	}
	return out, fromRoot
}

// A private L3 downstream can be a Wi-Fi bridge. Observe only its real
// kernel-owned members. The carrier and WBD TUN can never join this scope.
func androidNamedTetherBridgeMembers(s androidLiveTetherScope, physical, tun string) []string {
	out := []string{}
	members, e := os.ReadDir(filepath.Join("/sys/class/net", s.name, "brif"))
	if e != nil {
		return out
	}
	for _, row := range members {
		name := row.Name()
		if !androidTetherInterfaceName.MatchString(name) || name == physical || name == tun || len(out) >= 6 {
			continue
		}
		if _, e := net.InterfaceByName(name); e != nil {
			continue
		}
		m, e := os.ReadFile(filepath.Join("/sys/class/net", name, "master/ifindex"))
		if e == nil && strings.TrimSpace(string(m)) == strconv.Itoa(s.index) {
			out = append(out, name)
		}
	}
	slices.Sort(out)
	return out
}
