//go:build windows

package windowsclient

// PLAN029 cold-only physical DNS bootstrap. The single configured direct
// resolver is also the physical route-selection target; no NIC DNS list,
// static probe IP, extra resolver or tunnel/system DNS fallback. Actual A/AAAA
// queries are bounded physical NPF packets, not Winsock/TUN.
import (
 "context"
 "errors"
 "fmt"
 "net"
 "net/netip"
 "os"
 "strconv"
 "strings"
 "time"
 "sync"
 "github.com/lly8666/wobuzhidao/internal/faketcp"
)

var ErrServerBootstrapDNS=errors.New("windowsclient: physical server DNS bootstrap unavailable")

type PhysicalServerResolution struct{
 Selected netip.Addr
 Candidates []netip.Addr
 Resolver4 netip.Addr
 PhysicalSource4 netip.Addr
 PhysicalIfIndex uint32
 QueriedAt time.Time
 ExpiresAt time.Time
}


// The original signed WSL2 source gave evidence that SendARP can resolve
// its GUEST IP to the WINDOWS vEthernet source MAC. Original Go FakeTCP
// already fixes that single observed self-next-hop case, using the actual
// Linux eth0 MAC + host NIC/source/guest/ifindex read back by the test owner.
// Physical bootstrap sends its UDP DNS BEFORE TLS and must apply the same
// exact physical L2 constraint. A missing/partial/foreign witness fails
// closed; no socket, route, WFP, global DNS or alternate resolver is used.
func physicalBootstrapExactGuestNextHop(c faketcp.PhysicalDNSConfig,
 osNextHop netip.Addr)(faketcp.PhysicalDNSConfig,error){
 guestMac:=strings.TrimSpace(os.Getenv("WBD_PLAN024_NATIVE_VERIFIED_GUEST_MAC"))
 guest4:=strings.TrimSpace(os.Getenv("WBD_PLAN024_NATIVE_VERIFIED_GUEST_IP4"))
 host4:=strings.TrimSpace(os.Getenv("WBD_PLAN024_NATIVE_VERIFIED_HOST_IP4"))
 idx:=strings.TrimSpace(os.Getenv("WBD_PLAN024_NATIVE_VERIFIED_IFINDEX"))
 if guestMac==""&&guest4==""&&host4==""&&idx==""{
  // Ordinary customer underlay never depends on the CI-specific evidence.
  return c,nil
 }
 if guestMac==""||guest4==""||host4==""||idx==""{
  return c,fmt.Errorf("%w: incomplete original physical guest evidence",ErrServerBootstrapDNS)
 }
 index,e:=strconv.ParseUint(idx,10,32)
 if e!=nil||index==0||uint32(index)!=c.InterfaceIndex{
  return c,fmt.Errorf("%w: original physical guest ifindex changed",ErrServerBootstrapDNS)
 }
 guest,e:=netip.ParseAddr(guest4)
 if e!=nil||!guest.Is4()||guest!=c.Resolver4{
  return c,fmt.Errorf("%w: original guest address != single dns.direct",ErrServerBootstrapDNS)
 }
 host,e:=netip.ParseAddr(host4)
 if e!=nil||!host.Is4()||host!=c.Source4{
  return c,fmt.Errorf("%w: original physical source moved",ErrServerBootstrapDNS)
 }
 mac,e:=net.ParseMAC(guestMac)
 if e!=nil||len(mac)!=6||mac[0]&1!=0{
  return c,fmt.Errorf("%w: invalid original Linux eth0 MAC",ErrServerBootstrapDNS)
 }
 var actual [6]byte
 copy(actual[:],mac)
 if actual==([6]byte{})||actual==c.SourceMAC||
    (osNextHop!=c.Resolver4 && !(osNextHop==c.Source4&&
     c.NextHopMAC==c.SourceMAC))||
    (c.NextHopMAC!=actual&&c.NextHopMAC!=c.SourceMAC){
  return c,fmt.Errorf("%w: unverified foreign physical next hop",ErrServerBootstrapDNS)
 }
 // Never blindly copy an environment MAC: all selected OS physical
 // identities above must match AND the original NPF L2 result must be
 // either that exact guest MAC or the already observed host-self MAC.
 c.NextHopMAC=actual
 return c,nil
}

// Query only the configured SERVER address, using exactly its direct DNS
// endpoint to discover the original physical interface and next-hop. It never
// queries the system/NIC DNS list or another route-probe address.
func ResolveServerFromOriginalPhysical(ctx context.Context,host,alias string,
 resolver netip.Addr)(PhysicalServerResolution,error){
 return ResolveServerFromPhysicalUplink(ctx,host,alias,resolver,0)
}

// ResolveServerFromPhysicalUplink applies the same single-resolver policy
// on the explicitly chosen host adapter, if any.
func ResolveServerFromPhysicalUplink(ctx context.Context,host,alias string,
 resolver netip.Addr,uplink uint32)(PhysicalServerResolution,error){
 if ctx==nil||ctx.Err()!=nil||host==""||alias==""||
  !resolver.Is4()||!resolver.IsGlobalUnicast()||
  resolver.IsLoopback()||resolver.IsMulticast()||resolver.IsLinkLocalUnicast(){
  return PhysicalServerResolution{},ErrServerBootstrapDNS
 }
 var excluded uint32
 if itf,e:=net.InterfaceByName(alias);e==nil&&itf.Index>0{excluded=uint32(itf.Index)}
 // Exclude the owned Wintun from actual selected routes even after /1
 // capture; the underlay owns this source IP and packet device.
 physical,e:=DiscoverPhysicalUnderlayOnInterface(resolver,excluded,uplink)
 if e!=nil{return PhysicalServerResolution{},fmt.Errorf("%w: original physical route for dns.direct %s: %v",ErrServerBootstrapDNS,resolver,e)}
 if physical.InterfaceIndex==0||physical.InterfaceIndex==excluded||
  !physical.Source4.Is4()||physical.PacketDevice==""{
  return PhysicalServerResolution{},ErrServerBootstrapDNS
 }
 itf,e:=net.InterfaceByIndex(int(physical.InterfaceIndex))
 if e!=nil||itf==nil||itf.Name==alias{return PhysicalServerResolution{},ErrServerBootstrapDNS}
 if e:=ctx.Err();e!=nil{return PhysicalServerResolution{},e}
 cfg:=faketcp.PhysicalDNSConfig{
  Device:physical.PacketDevice,SourceMAC:physical.SourceMAC,
  NextHopMAC:physical.NextHopMAC,Source4:physical.Source4,
  Resolver4:resolver,InterfaceIndex:physical.InterfaceIndex}
 cfg,e=physicalBootstrapExactGuestNextHop(cfg,physical.NextHop4)
 if e!=nil{return PhysicalServerResolution{},e}
 return resolvePhysicalServerCached(ctx,cfg,host)
}

type physicalServerLookup func(context.Context,faketcp.PhysicalDNSConfig,string)([]netip.Addr,error)

func physicalServerCandidates(ctx context.Context,cfg faketcp.PhysicalDNSConfig,host string,
 a,aaaa physicalServerLookup)([]netip.Addr,error){
 ips,err4:=a(ctx,cfg,host)
 if err4==nil&&len(ips)>0{return ips,nil}
 if err:=ctx.Err();err!=nil{return nil,err}
 ips,err6:=aaaa(ctx,cfg,host)
 if err6==nil&&len(ips)>0{return ips,nil}
 return nil,errors.Join(ErrServerBootstrapDNS,err4,err6)
}

// Authentication hostname resolution for the explicit L3 transport uses
// the same DNS policy and answer parser without acquiring WinXDP or MAC.
func ResolveServerFromDivertUplink(ctx context.Context,host,alias string,resolver netip.Addr,uplink uint32)(PhysicalServerResolution,error){
 if ctx==nil||ctx.Err()!=nil||host==""||alias==""||!resolver.Is4()||
  !resolver.IsGlobalUnicast()||resolver.IsLoopback()||resolver.IsLinkLocalUnicast(){
  return PhysicalServerResolution{},ErrServerBootstrapDNS
 }
 route,err:=SelectDivertPhysicalRoute(resolver,alias,uplink)
 if err!=nil{return PhysicalServerResolution{},fmt.Errorf("%w: dns.direct %s: %v",ErrServerBootstrapDNS,resolver,err)}
 cfg:=faketcp.PhysicalDNSConfig{Layer3:true,Source4:route.Source,Resolver4:resolver,InterfaceIndex:route.InterfaceIndex}
 return resolvePhysicalServerCached(ctx,cfg,host)
}

type physicalServerLookupTTL func(context.Context,faketcp.PhysicalDNSConfig,string)([]netip.Addr,time.Duration,error)
type physicalServerCacheKey struct{
 host string
 config faketcp.PhysicalDNSConfig
}
type physicalServerCache struct{
 mu sync.Mutex
 key physicalServerCacheKey
 value PhysicalServerResolution
}
var physicalBootstrapCache physicalServerCache

func clonePhysicalServerResolution(v PhysicalServerResolution)PhysicalServerResolution{
 v.Candidates=append([]netip.Addr(nil),v.Candidates...)
 return v
}
func(c *physicalServerCache) lookup(key physicalServerCacheKey,now time.Time)(PhysicalServerResolution,bool){
 c.mu.Lock();defer c.mu.Unlock()
 if c.key!=key{c.key=key;c.value=PhysicalServerResolution{};return PhysicalServerResolution{},false}
 if !now.Before(c.value.ExpiresAt)||!c.value.Selected.IsValid(){return PhysicalServerResolution{},false}
 return clonePhysicalServerResolution(c.value),true
}
func(c *physicalServerCache) store(key physicalServerCacheKey,v PhysicalServerResolution){
 c.mu.Lock();defer c.mu.Unlock()
 // One most recent success; TTL=0 does not permit another lookup to reuse it.
 if c.key==key{c.value=clonePhysicalServerResolution(v)}
}
func physicalServerCandidatesTTL(ctx context.Context,cfg faketcp.PhysicalDNSConfig,host string,
 a,aaaa physicalServerLookupTTL)([]netip.Addr,time.Duration,error){
 // Independent family budgets share the caller's absolute deadline.
 try:=func(f physicalServerLookupTTL)([]netip.Addr,time.Duration,error){
  q,cancel:=context.WithTimeout(ctx,4*time.Second);defer cancel()
  return f(q,cfg,host)
 }
 ips,ttl,err4:=try(a)
 if err4==nil&&len(ips)>0{return ips,ttl,nil}
 if err:=ctx.Err();err!=nil{return nil,0,err}
 ips,ttl,err6:=try(aaaa)
 if err6==nil&&len(ips)>0{return ips,ttl,nil}
 return nil,0,errors.Join(ErrServerBootstrapDNS,err4,err6)
}
func resolvePhysicalServerCached(ctx context.Context,cfg faketcp.PhysicalDNSConfig,host string)(PhysicalServerResolution,error){
 if ctx==nil||ctx.Err()!=nil||host==""||len(host)>253||strings.ContainsAny(host,"/\\:@ "){
  return PhysicalServerResolution{},ErrServerBootstrapDNS
 }
 key:=physicalServerCacheKey{host:strings.ToLower(strings.TrimSuffix(host,".")),config:cfg}
 if v,ok:=physicalBootstrapCache.lookup(key,time.Now());ok{return v,nil}
 lookup,cancel:=context.WithTimeout(ctx,8*time.Second);defer cancel()
 ips,ttl,e:=physicalServerCandidatesTTL(lookup,cfg,host,
  faketcp.LookupPhysicalServerAWithTTL,faketcp.LookupPhysicalServerAAAAWithTTL)
 if e!=nil{return PhysicalServerResolution{},fmt.Errorf("%w: %s via single dns.direct %s: %v",ErrServerBootstrapDNS,host,cfg.Resolver4,e)}
 now:=time.Now()
 v:=PhysicalServerResolution{Selected:ips[0],Candidates:ips,Resolver4:cfg.Resolver4,
  PhysicalSource4:cfg.Source4,PhysicalIfIndex:cfg.InterfaceIndex,QueriedAt:now,ExpiresAt:now.Add(ttl)}
 physicalBootstrapCache.store(key,v)
 return clonePhysicalServerResolution(v),nil
}
