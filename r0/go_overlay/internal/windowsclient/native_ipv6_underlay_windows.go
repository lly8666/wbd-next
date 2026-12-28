//go:build windows

package windowsclient

// IPv6 is the physical transport only. GetBestRoute2 and address discovery
// are read-only, so the same existing watcher can recheck them without
// flushing the neighbor cache or issuing a solicitation on every sample.
import (
	"context"
	"fmt"
	"net"
	"net/netip"
	"strings"
	"syscall"
	"unsafe"

	"github.com/lly8666/wobuzhidao/internal/faketcp"
	"golang.org/x/sys/windows"
)

type IPv6PhysicalRoute struct {
	InterfaceIndex        uint32
	Source, NextHop, Peer netip.Addr
}

// netioapi.h MIB_IPNET_ROW2. Reuse the same 28-byte SOCKADDR_INET union
// and MIB_IPFORWARD_ROW2 as the original Win32 route backend.
type n4IPv6NeighborRow struct {
	Address                      n4SockaddrInet
	InterfaceIndex               uint32
	InterfaceLuid                uint64
	PhysicalAddress              [32]byte
	PhysicalAddressLength, State uint32
	Flags                        uint8
	ReachabilityTime             uint32
}

var (
	n4BestInterfaceEx  = n4Iphlpapi.NewProc("GetBestInterfaceEx")
	n4BestRoute2       = n4Iphlpapi.NewProc("GetBestRoute2")
	n4GetNeighbor2     = n4Iphlpapi.NewProc("GetIpNetEntry2")
	n4ResolveNeighbor2 = n4Iphlpapi.NewProc("ResolveIpNetEntry2")
)

func nativeIPv6Host(a netip.Addr) bool {
	return a.Is6() && !a.Is4In6() && a.IsGlobalUnicast() && a.Zone() == ""
}

func n4IPv6Sockaddr(ip netip.Addr, ifindex uint32) n4SockaddrInet {
	s := n4SockaddrInet{Family: windows.AF_INET6}
	// Data[0] is sin6_flowinfo, Data[1:5] is the network-order address.
	copy(unsafe.Slice((*byte)(unsafe.Pointer(&s.Data[1])), 16), ip.AsSlice())
	if ip.IsLinkLocalUnicast() {
		s.Data[5] = ifindex
	}
	return s
}
func n4IPv6Address(s n4SockaddrInet) netip.Addr {
	if s.Family != windows.AF_INET6 {
		return netip.Addr{}
	}
	var ip [16]byte
	copy(ip[:], unsafe.Slice((*byte)(unsafe.Pointer(&s.Data[1])), 16))
	return netip.AddrFrom16(ip)
}

func n4SelectedIPv6Route(peer netip.Addr, idx uint32, row n4ForwardRow, source n4SockaddrInet) (IPv6PhysicalRoute, error) {
	var zero IPv6PhysicalRoute
	local := n4IPv6Address(source)
	if idx == 0 || row.Index != idx || row.Loopback != 0 || !nativeIPv6Host(peer) ||
		!nativeIPv6Host(local) || local == peer {
		return zero, ErrPhysicalUnderlay
	}
	// IPv6 on-link routes use the unspecified next hop. A link-local gateway
	// is scoped to the chosen interface during neighbor discovery, not on wire.
	next := n4IPv6Address(row.NextHop)
	if next.IsUnspecified() {
		next = peer
	}
	if !nativeIPv6Host(next) && !next.IsLinkLocalUnicast() || next == local {
		return zero, ErrPhysicalUnderlay
	}
	return IPv6PhysicalRoute{InterfaceIndex: idx, Source: local, NextHop: next, Peer: peer}, nil
}

func SelectIPv6PhysicalRoute(peer netip.Addr) (IPv6PhysicalRoute, error) {
	var zero IPv6PhysicalRoute
	if !nativeIPv6Host(peer) {
		return zero, ErrPhysicalUnderlay
	}
	dest := n4IPv6Sockaddr(peer, 0)
	var idx uint32
	rc, _, _ := n4BestInterfaceEx.Call(uintptr(unsafe.Pointer(&dest)), uintptr(unsafe.Pointer(&idx)))
	if rc != 0 {
		return zero, fmt.Errorf("GetBestInterfaceEx IPv6 %s: %w", peer, syscall.Errno(rc))
	}
	route, _, _, err := IPv6PhysicalRouteOnInterface(peer, idx)
	return route, err
}

// The original WinXDP owner transmits on the physical link, independently
// of the connected application's Wintun IPv6 catch route. Query a real
// interface explicitly when the best *ordinary* OS route is our Wintun.
func IPv6PhysicalRouteOnInterface(peer netip.Addr, idx uint32) (IPv6PhysicalRoute, uint8, uint32, error) {
	var zero IPv6PhysicalRoute
	if !nativeIPv6Host(peer) || idx == 0 {
		return zero, 0, 0, ErrPhysicalUnderlay
	}
	dest := n4IPv6Sockaddr(peer, 0)
	var row n4ForwardRow
	var source n4SockaddrInet
	rc, _, _ := n4BestRoute2.Call(0, uintptr(idx), 0, uintptr(unsafe.Pointer(&dest)), 0,
		uintptr(unsafe.Pointer(&row)), uintptr(unsafe.Pointer(&source)))
	if rc != 0 {
		return zero, 0, 0, fmt.Errorf("GetBestRoute2 IPv6 %s on %d: %w", peer, idx, syscall.Errno(rc))
	}
	route, err := n4SelectedIPv6Route(peer, idx, row, source)
	return route, row.Destination.Bits, row.Metric, err
}

func (r IPv6PhysicalRoute) neighborMAC() ([6]byte, error) {
	var mac [6]byte
	query := n4IPv6NeighborRow{Address: n4IPv6Sockaddr(r.NextHop, r.InterfaceIndex), InterfaceIndex: r.InterfaceIndex}
	row := query
	rc, _, _ := n4GetNeighbor2.Call(uintptr(unsafe.Pointer(&row)))
	// ResolveIpNetEntry2 flushes the entry. Do not replace a reachable or
	// administrator-pinned neighbor; ask Windows NDP only when necessary.
	const reachable, permanent = 5, 6
	if rc != 0 || row.State != reachable && row.State != permanent {
		row = query
		src := n4IPv6Sockaddr(r.Source, r.InterfaceIndex)
		rc, _, _ = n4ResolveNeighbor2.Call(uintptr(unsafe.Pointer(&row)), uintptr(unsafe.Pointer(&src)))
		if rc != 0 {
			return mac, fmt.Errorf("ResolveIpNetEntry2 IPv6 %s on %d: %w", r.NextHop, r.InterfaceIndex, syscall.Errno(rc))
		}
	}
	if row.InterfaceIndex != r.InterfaceIndex || n4IPv6Address(row.Address) != r.NextHop ||
		row.PhysicalAddressLength != 6 || row.Flags&2 != 0 || row.State < 2 || row.State > permanent {
		return mac, ErrPhysicalUnderlay
	}
	copy(mac[:], row.PhysicalAddress[:6])
	if mac == ([6]byte{}) || mac[0]&1 != 0 {
		return mac, ErrPhysicalUnderlay
	}
	return mac, nil
}

// Resolve just once per physical generation, never per Game lane/rotation.
func (r IPv6PhysicalRoute) NpcapConfig(local, remote uint16) (faketcp.NpcapConfig, error) {
	var cfg faketcp.NpcapConfig
	iface, err := net.InterfaceByIndex(int(r.InterfaceIndex))
	if err != nil {
		return cfg, err
	}
	if len(iface.HardwareAddr) != 6 || iface.Flags&net.FlagUp == 0 || iface.Flags&net.FlagLoopback != 0 {
		return cfg, ErrPhysicalUnderlay
	}
	guid, err := n4NativeInterfaceGUID(r.InterfaceIndex)
	if err != nil {
		return cfg, err
	}
	cfg.Device, err = npcapDeviceForAdapter(guid.String())
	if err != nil {
		return cfg, err
	}
	copy(cfg.SourceMAC[:], iface.HardwareAddr)
	cfg.NextHopMAC, err = r.neighborMAC()
	if err != nil {
		return cfg, err
	}
	if cfg.NextHopMAC == cfg.SourceMAC {
		return cfg, fmt.Errorf("%w: IPv6 next hop resolved to local Ethernet address", ErrPhysicalUnderlay)
	}
	cfg.Flow = faketcp.NpcapFlow{LocalIP6: r.Source.As16(), PeerIP6: r.Peer.As16(), LocalPort: local, PeerPort: remote}
	cfg.Persona = faketcp.PacketPersonaWindows11
	cfg.Generation = 1
	return cfg, cfg.Validate()
}

// Direct IPv4 business is independent of the outer IPv6 route. Select a
// real physical IPv4 interface for the configured resolver only when
// such business is enabled; neither ARP nor a second WinXDP owner is needed.
func SelectDirectIPv4Source(resolver netip.Addr, alias string) (netip.Addr, uint32, error) {
	return SelectDirectIPv4SourceOnInterface(resolver, alias, 0)
}

func SelectDirectIPv4SourceOnInterface(resolver netip.Addr, alias string, uplink uint32) (netip.Addr, uint32, error) {
	var excluded uint32
	if iface, err := net.InterfaceByName(alias); err == nil {
		excluded = uint32(iface.Index)
	}
	adapters, err := nativeIPv4Adapters()
	if err != nil {
		return netip.Addr{}, 0, err
	}
	routes, err := nativeIPv4Routes(scopeWindowsIPv4Adapters(adapters, uplink), resolver, excluded)
	if err != nil {
		return netip.Addr{}, 0, err
	}
	route, err := selectPhysicalRoute(routes)
	if err != nil {
		return netip.Addr{}, 0, fmt.Errorf("IPv4 Direct requires an IPv4 physical path to dns.direct %s: %w", resolver, err)
	}
	return route.source4, route.interfaceIndex, nil
}

// The legacy route writer is intentionally IPv4-only; extend only the no-WFP
// transaction with AF_INET6 keys already validated against the Wintun owner.
type n4NoWFPNativeRouteBackend struct{ N4WindowsRouteBackend }

func n4NoWFPIPv6RouteRow(key NativeRouteKey) (n4ForwardRow, error) {
	var row n4ForwardRow
	capture:=key.NextHop==netip.IPv6Unspecified()&&key.Metric==5&&
		(key.Prefix==n4IPv6CaptureHalves[0]||key.Prefix==n4IPv6CaptureHalves[1])
	if key.Interface==0||(!capture&&!n4DivertIPv6EscapeKey(key)){
		return row,ErrNetworkPlan
	}
	if err:=n4RouteInitialize.Find();err!=nil{return row,err}
	n4RouteInitialize.Call(uintptr(unsafe.Pointer(&row)))
	row.Index=key.Interface
	row.Destination=n4RoutePrefix{Address:n4IPv6Sockaddr(key.Prefix.Addr(),key.Interface),Bits:uint8(key.Prefix.Bits())}
	row.NextHop=n4IPv6Sockaddr(key.NextHop,key.Interface)
	row.SitePrefixLength=row.Destination.Bits
	row.Metric=key.Metric
	row.Protocol=3 // NETMGMT
	row.Loopback,row.AutoconfigureAddress,row.Publish,row.Immortal=0,0,0,1
	return row,nil
}

func (b n4NoWFPNativeRouteBackend) Lookup(ctx context.Context,key NativeRouteKey)(bool,bool,error){
	if !key.Prefix.Addr().Is6(){return b.N4WindowsRouteBackend.Lookup(ctx,key)}
	if err:=ctx.Err();err!=nil{return false,false,err}
	row,err:=n4NoWFPIPv6RouteRow(key)
	if err!=nil{return false,false,err}
	if err=n4RouteGet.Find();err!=nil{return false,false,err}
	rc,_,_:=n4RouteGet.Call(uintptr(unsafe.Pointer(&row)))
	switch syscall.Errno(rc){
	case 0:
		exact:=row.Index==key.Interface&&int(row.Destination.Bits)==key.Prefix.Bits()&&
			n4IPv6Address(row.Destination.Address)==key.Prefix.Addr()&&n4IPv6Address(row.NextHop)==key.NextHop&&
			row.Metric==key.Metric&&row.SitePrefixLength<=row.Destination.Bits&&row.Protocol==3&&
			row.Loopback==0&&row.AutoconfigureAddress==0&&row.Publish==0
		return true,exact,nil
	case n4ErrorNotFound:
		return false,false,nil
	default:
		return false,false,fmt.Errorf("GetIpForwardEntry2 IPv6: %w",syscall.Errno(rc))
	}
}

func(b n4NoWFPNativeRouteBackend) CreateIfAbsent(ctx context.Context,key NativeRouteKey)error{
	if !key.Prefix.Addr().Is6(){return b.N4WindowsRouteBackend.CreateIfAbsent(ctx,key)}
	if err:=ctx.Err();err!=nil{return err}
	row,err:=n4NoWFPIPv6RouteRow(key)
	if err!=nil{return err}
	_,err=(N4NativeRouteAPI{}).Create(&row)
	return err
}

func(b n4NoWFPNativeRouteBackend) RemoveOwned(ctx context.Context,key NativeRouteKey)error{
	if !key.Prefix.Addr().Is6(){return b.N4WindowsRouteBackend.RemoveOwned(ctx,key)}
	present,exact,err:=b.Lookup(ctx,key)
	if err!=nil||!present{return err}
	if !exact{return ErrN4ForeignRoute}
	row,err:=n4NoWFPIPv6RouteRow(key)
	if err!=nil{return err}
	return (N4NativeRouteAPI{}).DeleteOwned(&row)
}

// Divert injects at L3. Unlike WinXDP, its outbound interface is chosen
// by Windows routing; an explicit selection MUST agree with actual OS
// best route and source. No Ethernet MAC, neighbor solicitation, adapter
// GUID conversion or second physical probe target is required.
type DivertPhysicalRoute struct {
 InterfaceIndex uint32
 Source,NextHop,Peer netip.Addr
 HostRoute bool
}
func SelectDivertPhysicalRoute(peer netip.Addr,alias string,uplink uint32)(DivertPhysicalRoute,error){
 var zero DivertPhysicalRoute
 if (!peer.Is4()&&!nativeIPv6Host(peer))||!peer.IsGlobalUnicast()||peer.IsLoopback()||peer.IsLinkLocalUnicast(){
  return zero,ErrPhysicalUnderlay
 }
 dest:=n4NativeRouteIPv4(peer)
 if peer.Is6(){dest=n4IPv6Sockaddr(peer,0)}
 var index uint32
 rc,_,_:=n4BestInterfaceEx.Call(uintptr(unsafe.Pointer(&dest)),uintptr(unsafe.Pointer(&index)))
 if rc!=0||index==0{return zero,fmt.Errorf("WinDivert GetBestInterfaceEx peer=%s status=%d",peer,rc)}
 var row n4ForwardRow
 var source n4SockaddrInet
 rc,_,_=n4BestRoute2.Call(0,uintptr(index),0,uintptr(unsafe.Pointer(&dest)),0,
  uintptr(unsafe.Pointer(&row)),uintptr(unsafe.Pointer(&source)))
 if rc!=0{return zero,fmt.Errorf("WinDivert GetBestRoute2 peer=%s: %w",peer,syscall.Errno(rc))}
 if row.Index!=index||row.Loopback!=0{return zero,ErrPhysicalUnderlay}
 if uplink!=0&&row.Index!=uplink{return zero,fmt.Errorf("WinDivert selected uplink ifindex=%d differs from Windows actual route ifindex=%d peer=%s; choose Windows automatic or correct the physical route",uplink,row.Index,peer)}
 iface,err:=net.InterfaceByIndex(int(row.Index))
 if err!=nil{return zero,err}
 if iface.Flags&net.FlagUp==0||iface.Flags&net.FlagLoopback!=0||strings.EqualFold(iface.Name,alias){
  return zero,fmt.Errorf("WinDivert peer=%s actual physical route unavailable ifindex=%d",peer,row.Index)
 }
 local,next:=n4ReadSockaddrIPv4(&source),n4ReadSockaddrIPv4(&row.NextHop)
 if peer.Is6(){local,next=n4IPv6Address(source),n4IPv6Address(row.NextHop)}
 if !local.IsValid()||!local.IsGlobalUnicast()||local.IsLoopback()||local.IsLinkLocalUnicast()||
  local==peer||!next.IsValid()||next==local{return zero,ErrPhysicalUnderlay}
 // The original IPv4 WAL uses the peer itself as the on-link next hop.
 // IPv6 exact host route can keep the real unspecified on-link marker.
 if peer.Is4()&&next.IsUnspecified(){next=peer}
 return DivertPhysicalRoute{InterfaceIndex:row.Index,Source:local,NextHop:next,Peer:peer,HostRoute:row.Destination.Bits==uint8(peer.BitLen())},nil
}
func(r DivertPhysicalRoute) ColdConfig(local,remote uint16)faketcp.NpcapConfig{
 cfg:=faketcp.NpcapConfig{
  Generation:1,Persona:faketcp.PacketPersonaWindows11,
  Flow:faketcp.NpcapFlow{LocalPort:local,PeerPort:remote}}
 if r.Peer.Is6(){cfg.Flow.LocalIP6=r.Source.As16();cfg.Flow.PeerIP6=r.Peer.As16()
 }else{cfg.Flow.LocalIP=r.Source.As4();cfg.Flow.PeerIP=r.Peer.As4()}
 return cfg
}
