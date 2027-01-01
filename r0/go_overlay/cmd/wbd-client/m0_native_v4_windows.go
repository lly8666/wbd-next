//go:build windows && wbd_v4_embedded_go
package main

// Real PUBLIC native Windows CLI protected FakeTCP/TLS original-Go Rust
// V4 admission. Explicit --native-v4-product opens a PLAN021 network
// test-channel trial after exact-source Actions validation, not automatic
// host activation or any fake Applied result.
import(
 "bufio"
 "context"
 "crypto/rand"
 mathrand "math/rand"
 "encoding/binary"
 "encoding/json"
 "errors"
 "fmt"
 "net"
 "net/netip"
 "strconv"
 "os"
 "os/signal"
 "path/filepath"
 "runtime"
 "sync"
 "sync/atomic"
 "strings"
 "syscall"
 "time"

 "unsafe"
 "github.com/lly8666/wobuzhidao/internal/faketcp"
 "github.com/lly8666/wobuzhidao/internal/realityfront"
 "github.com/lly8666/wobuzhidao/internal/reconnect"
 "github.com/lly8666/wobuzhidao/internal/windowsclient"
 "github.com/lly8666/wobuzhidao/internal/windowsownerlease"
 "golang.org/x/sys/windows"
)

// One GUI/CLI stdin protocol for live Auto config revision + native
// Disconnect. Only the already-authenticated Rust generation may
// accept the profile request after the real OS Applied readback.
func watchM0NativeV4AutoControl(
 ctx context.Context,in *os.File,cancel context.CancelFunc,
 requests chan<- realityfront.FecV2Profile,
){
 scanner:=bufio.NewScanner(in)
 for scanner.Scan(){
  line:=strings.TrimSpace(scanner.Text())
  if strings.EqualFold(line,"stop"){cancel();return}
  if !strings.HasPrefix(line,"fec.profile="){continue}
  profile,err:=m0WindowsV4Profile(strings.TrimSpace(strings.TrimPrefix(line,"fec.profile=")))
  if err!=nil{
   fmt.Printf("WBD_WINDOWS_AUTO_OPERATOR_REJECTED invalid_profile=%q\n",line)
   continue
  }
  select{case requests<-profile:case <-ctx.Done():return}
 }
 cancel() // Exactly the existing watchGUIControl EOF→owned Stop.
}
// One product interface for cold OS admission; only the legacy Fixed/Auto
// implementations still run the old Go packet loop until their Rust-native
// mode is installed. Normal/off uses exclusively Rust NPF/Wintun workers.
type m0NativeV4ProductPeer interface {
 windowsownerlease.N4NativeAuthenticatedPeerTraffic
 Errors()<-chan error
 RefreshEffective(context.Context)error
 Stats()m0NativeV4PacketStats
 RequestAutoStartProfile(realityfront.FecV2Profile)(realityfront.FecV2State,error)
}
var errM0NativeV4AuthenticatedPeerDead=errors.New("Rust verified authenticated peer dead; cold TLS reauthorization after native Stop")

// This predicate classifies only a transient cold transport failure.
// One shared budget owns every retry count; there is no nested attempt cap.
func m0WindowsOriginalColdRetryAllowed(authorized,applied bool,_ int,err error)bool{
 if !authorized||applied||err==nil||m0WindowsReconnectPermanent(err){return false}
 if errors.Is(err,context.DeadlineExceeded)||
  errors.Is(err,syscall.ETIMEDOUT)||
  errors.Is(err,faketcp.ErrBootstrapTimeout)||m0WindowsTransientNetworkErrno(err){return true}
 var ne net.Error
 return errors.As(err,&ne)&&ne.Timeout()
}

// All native modes share the original cold supervisor after exact Stop.
// NAT can invalidate remote mappings without a local NIC/IP event;
// Game's own Rust HealthClock now reports the same terminal-dead status.
func m0WindowsColdPathRetryAllowed(
 _ m0WindowsV4Mode,authenticatedDead,pathChanged,applied bool,
 retries int,err error,
)bool{
 return m0WindowsOriginalColdRetryAllowed(
  authenticatedDead||pathChanged,applied,retries,err)
}

// H2223: a first-time original FakeTCP/TLS transport timeout may retry
// without inventing a new handshake. Each attempt owns a fresh source-port
// ordinal and new original Go association. This tag is assigned ONLY inside
// the pre-M4 SYN/TLS phase, not for OS, route, driver or business failures.
var errM0OriginalColdTransportTimeout=errors.New("original FakeTCP/TLS cold transport timeout")
func m0WindowsTagOriginalColdTransport(err error)error{
 if err==nil||errors.Is(err,context.Canceled)||
  errors.Is(err,realityfront.ErrAdmissionAuth){return err}
 if m0WindowsOriginalColdRetryAllowed(true,false,0,err){
  return fmt.Errorf("%w: %w",errM0OriginalColdTransportTimeout,err)
 }
 return err
}
func m0WindowsInitialTransportRetryAllowed(
 mode m0WindowsV4Mode,applied bool,_ int,err error,
)bool{
 if applied||err==nil||m0WindowsReconnectPermanent(err)||
  !errors.Is(err,errM0OriginalColdTransportTimeout){return false}
 return mode==m0WinModeNormal||mode==m0WinModeFixed||mode==m0WinModeAuto||mode==m0WinModeGame2||mode==m0WinModeGame4
}
// Planned renewal DNS delay only. This does not consume owner-free recovery
// budget: its already-authenticated active owner remains untouched.
func m0WindowsReconnectDelay(o m0NativeV4Options,failures int)time.Duration{
 min,max:=o.ReconnectMin,o.ReconnectMax
 if min<=0{min=time.Second}
 if max<min{max=30*time.Second;if max<min{max=min}}
 d:=min
 for n:=1;n<failures&&d<max;n++{
  if d>max/2{return max};d*=2
 }
 if d>max{return max};return d
}
func m0WindowsWaitReconnect(ctx context.Context,delay time.Duration)bool{
 if ctx.Err()!=nil{return false}
 timer:=time.NewTimer(delay);defer timer.Stop()
 select{case <-ctx.Done():return false;case <-timer.C:return ctx.Err()==nil}
}
func m0WindowsRecoveryTransportRetryAllowed(authorized,applied bool,err error)bool{
 return authorized&&!errors.Is(err,context.Canceled)&&
  !errors.Is(err,errM0WindowsOwnedStopIncomplete)&&m0WindowsOriginalColdRetryAllowed(true,applied,0,err)
}
func m0WindowsBootstrapRetryAllowed(ctx context.Context,err error)bool{
 return ctx.Err()==nil&&errors.Is(err,windowsclient.ErrServerBootstrapDNS)&&!m0WindowsReconnectPermanent(err)
}
var errM0WindowsReconnectExhausted=errors.New("Windows reconnect attempts exhausted")
var errM0WindowsReconnectConfig=errors.New("Windows reconnect configuration invalid")
func m0WindowsReconnectPermanent(err error)bool{
 return errors.Is(err,context.Canceled)||errors.Is(err,realityfront.ErrAdmissionAuth)||
  errors.Is(err,realityfront.ErrAdmissionParams)||errors.Is(err,realityfront.ErrAdmissionUnsupported)||
  errors.Is(err,windowsclient.ErrN4NativeGuard)||errors.Is(err,errM0WindowsReconnectConfig)||
  errors.Is(err,os.ErrPermission)||errors.Is(err,errM0WindowsOwnedStopIncomplete)
}
func m0WindowsTransientNetworkErrno(err error)bool{
 // Documented Win32/WSA network-unavailable, host-unreachable and
 // address-unavailable statuses. No generic driver/config return is retried.
 for _,code:=range []syscall.Errno{10049,10050,10051,10064,10065,1231,1232}{
  if errors.Is(err,code){return true}
 }
 return false
}
func m0WindowsPhysicalRetryAllowed(err error)bool{
 return err!=nil&&!m0WindowsReconnectPermanent(err)&&
  (errors.Is(err,windowsclient.ErrPhysicalUnderlay)||m0WindowsTransientNetworkErrno(err))
}
func m0WindowsReconnectTermination(err error)string{
 switch{
 case errors.Is(err,errM0WindowsOwnedStopIncomplete):return "cleanup"
 case errors.Is(err,errM0WindowsReconnectExhausted):return "exhausted"
 case errors.Is(err,realityfront.ErrAdmissionAuth):return "auth"
 case errors.Is(err,errM0WindowsReconnectConfig)||errors.Is(err,realityfront.ErrAdmissionParams)||
  errors.Is(err,realityfront.ErrAdmissionUnsupported)||errors.Is(err,windowsclient.ErrN4NativeGuard):return "config"
 case err==nil||errors.Is(err,context.Canceled):return "stopped"
 default:return "nonretryable"
 }
}
type m0WindowsPreparedDNS struct{
 result windowsclient.PhysicalServerResolution
 preparedAt time.Time
}
func m0WindowsResolveConfiguredPeer(ctx context.Context,o m0NativeV4Options)(windowsclient.PhysicalServerResolution,error){
 uplink,e:=windowsclient.WindowsUplinkIndex(o.OuterUplinkGUID)
 if e!=nil{return windowsclient.PhysicalServerResolution{},fmt.Errorf("%w: physical DNS uplink: %v",windowsclient.ErrServerBootstrapDNS,e)}
 resolve:=windowsclient.ResolveServerFromPhysicalUplink
 if m0WindowsDivertSelected(){resolve=windowsclient.ResolveServerFromDivertUplink}
 return resolve(ctx,o.ServerHost,o.AdapterAlias,o.DirectDNS4,uplink)
}
// The single preflight result belongs to exactly one impending full-generation
// rotation, not a new TTL cache. On actual path change it is never handed off.
func m0WindowsPreparedPeer(o m0NativeV4Options,p m0WindowsPreparedDNS,now time.Time)(windowsclient.PhysicalServerResolution,bool){
 r:=p.result
 if !m0WindowsDivertSelected()||o.ServerHost==""||!r.Selected.IsValid()||
  r.Resolver4!=o.DirectDNS4||p.preparedAt.IsZero()||now.Before(p.preparedAt)||
  now.Sub(p.preparedAt)>90*time.Second{return windowsclient.PhysicalServerResolution{},false}
 uplink,e:=windowsclient.WindowsUplinkIndex(o.OuterUplinkGUID)
 if e!=nil{return windowsclient.PhysicalServerResolution{},false}
 route,e:=windowsclient.SelectDivertPhysicalRoute(o.DirectDNS4,o.AdapterAlias,uplink)
 if e!=nil||route.InterfaceIndex!=r.PhysicalIfIndex||route.Source!=r.PhysicalSource4{
  return windowsclient.PhysicalServerResolution{},false
 }
 return r,true
}
func m0WindowsPrepareScheduledDNS(ctx context.Context,o m0NativeV4Options,out *m0WindowsPreparedDNS,
 resolve func(context.Context,m0NativeV4Options)(windowsclient.PhysicalServerResolution,error))error{
 *out=m0WindowsPreparedDNS{}
 if o.ServerHost==""{return nil}
 r,e:=resolve(ctx,o);if e!=nil{return e}
 if ctx.Err()!=nil{return ctx.Err()}
 if !r.Selected.IsValid()||r.Resolver4!=o.DirectDNS4||r.PhysicalIfIndex==0||!r.PhysicalSource4.Is4(){
  return windowsclient.ErrServerBootstrapDNS
 }
 *out=m0WindowsPreparedDNS{result:r,preparedAt:time.Now()}
 return nil
}
// The timed cold-renewal decision does not touch the active Rust/WAL owner.
// On DNS failure, retry sooner within the same configured delay bounds.
func m0WindowsScheduledDNSRetry(o m0NativeV4Options,failures int,err error)(<-chan time.Time,func()){
 delay:=m0WindowsReconnectDelay(o,failures)
 fmt.Printf("WBD_WINDOWS_TIMER_ROTATION_DNS_DEFER attempt=%d retry_ms=%d old_owner_preserved=1 error=%v\n",failures,delay.Milliseconds(),err)
 timer:=time.NewTimer(delay)
 return timer.C,func(){timer.Stop()}
}

// Cold record offer is resolved by Rust's versioned full-IP budget ABI.
// No separate Windows 1400 cap or Go framing arithmetic is authoritative.

// PLAN028: the ONE existing cold Go generation supervisor receives actual
// Windows route/address notifications, with one 1Hz OS interface liveness
// sample in THIS cold watcher when virtual NICs omit MTU-only callbacks.
// No packet callback, second controller, TLS/wire or Rust owner change.
// An OS event or sample is not authentication:
// compare selected physical NIC, source, IPv6 next hop and real IP MTU after 200ms
// quiet / 500ms max; gateway noise and our Wintun's MTU do not rotate TLS.
var errM0WindowsPhysicalPathChanged=errors.New("original Windows physical path changed; exact owned Stop then new TLS")
// A concurrent path notification, peer death or timeout is NOT sufficient
// to retry over an incomplete prior OS/WAL, Rust or Wintun release.
var errM0WindowsOwnedStopIncomplete=errors.New("Windows original generation Stop incomplete")
func m0WindowsOwnedStopResult(err error)error{
 if err==nil{return nil}
 return fmt.Errorf("%w: %w",errM0WindowsOwnedStopIncomplete,err)
}

// The scheduling authority is separate from path notifications and
// authenticated health death. This is a cold generation renewal, NOT
// Linux's simultaneous A+B owner handover or Game4 one-slot hot rekey.
// One timer starts at actual M4/OS READY; no packet-plane work or goroutine.
var errM0WindowsTimedRotation=errors.New("scheduled native Windows generation renewal")

// Cold candidate budgets only. The old M4 owner remains live while the
// candidate uses its own original SYN/TLS and authenticated proof window.
const m0WindowsLaneTurnBudget=90*time.Second
const m0WindowsLaneTLSBudget=30*time.Second
const m0WindowsLaneProofBudget=30*time.Second
func m0WindowsRotationDelay(min,max time.Duration)time.Duration{
 if min==max{return min}
 return min+time.Duration(mathrand.Int63n(int64(max-min)+1))
}
func m0WindowsArmRotation(o m0NativeV4Options)(<-chan time.Time,func()){
 if o.RotateMin==0{return nil,func(){}}
 delay:=m0WindowsRotationDelay(o.RotateMin,o.RotateMax)
 scope:="full_generation"
 if o.Mode==m0WinModeNormal||o.Mode==m0WinModeFixed||o.Mode==m0WinModeAuto{scope="normal_mbb"}else if o.Mode==m0WinModeGame2||o.Mode==m0WinModeGame4{scope="game_slot"}
 fmt.Printf("WBD_WINDOWS_TIMER_ROTATION_ARMED min_ms=%d max_ms=%d actual_delay_ms=%d scope=%s unix_ms=%d\n",
  o.RotateMin.Milliseconds(),o.RotateMax.Milliseconds(),delay.Milliseconds(),scope,time.Now().UnixMilli())
 timer:=time.NewTimer(delay)
 return timer.C,func(){timer.Stop()}
}
func m0WindowsTimedRotationDue()error{
 fmt.Printf("WBD_WINDOWS_TIMER_ROTATION_DUE scope=full_generation unix_ms=%d\n",time.Now().UnixMilli())
 return errM0WindowsTimedRotation
}

type m0WindowsPhysicalPath struct{
 ifindex uint32
 source4 netip.Addr
 nextHop4 netip.Addr // only L3 needs Windows next hop in selected path identity
 route6 windowsclient.IPv6PhysicalRoute
 physicalMTU uint32 // OS-selected underlay NIC, never inner Wintun
}
// The first signed WSL source is an initial trust receipt, not a permanent
// address pin when a later cold generation follows an actual OS IPv4 path
// change. Preserve the EXACT authenticated guest/ifindex/MAC conditions.
func m0WindowsVerifiedGuestSourceRebound(
 generation uint64,initial,current netip.Addr,ifindex uint32,selected m0WindowsPhysicalPath,
)bool{
 return generation>1&&initial.Is4()&&current.Is4()&&initial!=current&&
  selected.ifindex==ifindex&&selected.source4==current
}
// Only the explicitly owned CI Windows/WSL2 /24 can reconcile the
// stale GetIpForwardTable next hop with a real OS-selected direct guest.
// All normal native source/ifindex and MAC restrictions remain unchanged.
func m0WindowsVerifiedOwnedWSLRoute(owned bool,generation uint64,
 guest,peer,initial,current netip.Addr,ifindex uint32,selected m0WindowsPhysicalPath,
)bool{
 if !owned||guest.String()!="198.19.254.2"||peer!=guest||
  initial.String()!="198.19.254.1"||
  selected.ifindex!=ifindex||selected.source4!=current{return false}
 if generation==1{return current.String()=="198.19.254.1"}
 return current.String()=="198.19.254.9"
}
// The existing owned-WSL2 test may reauthenticate with exactly the same
// selected host IPv4 after a real interface MTU contraction. Keep this
// exception restricted to the GitHub-owned guest, unchanged NIC and actual
// 1280-byte OS MTU: no broad MAC/route override for unowned interfaces.
func m0WindowsVerifiedOwnedWSLMTUShrink(owned,mtuOnly bool,generation uint64,
 guest,peer,initial,current netip.Addr,ifindex uint32,selected m0WindowsPhysicalPath,
)bool{
 return owned&&mtuOnly&&generation==2&&
  guest.String()=="198.19.254.2"&&peer==guest&&
  initial.String()=="198.19.254.1"&&current==initial&&
  selected.ifindex==ifindex&&selected.source4==current&&
  selected.physicalMTU==1280
}
// Go 1.23's net.Interface.MTU reads GetAdaptersAddresses adapter MTU.
// It is NOT the IPv4 IP-interface NlMtu changed by Set-NetIPInterface.
// Original Go pins golang.org/x/sys/windows v0.33.0, which predates its
// GetIpInterfaceEntry wrapper; retain the documented x64 Win32 row layout
// locally only for this COLD OS readback. No new packet / polling loop.
type m0WindowsIPInterfaceRow struct{
 Family uint16
 InterfaceLuid uint64
 InterfaceIndex uint32
 MaxReassemblySize uint32
 InterfaceIdentifier uint64
 MinRouterAdvertisementInterval uint32
 MaxRouterAdvertisementInterval uint32
 AdvertisingEnabled uint8
 ForwardingEnabled uint8
 WeakHostSend uint8
 WeakHostReceive uint8
 UseAutomaticMetric uint8
 UseNeighborUnreachabilityDetection uint8
 ManagedAddressConfigurationSupported uint8
 OtherStatefulConfigurationSupported uint8
 AdvertiseDefaultRoute uint8
 RouterDiscoveryBehavior uint32
 DadTransmits uint32
 BaseReachableTime uint32
 RetransmitTime uint32
 PathMtuDiscoveryTimeout uint32
 LinkLocalAddressBehavior uint32
 LinkLocalAddressTimeout uint32
 ZoneIndices [16]uint32
 SitePrefixLength uint32
 Metric uint32
 NlMtu uint32
 Connected uint8
 SupportsWakeUpPatterns uint8
 SupportsNeighborDiscovery uint8
 SupportsRouterDiscovery uint8
 ReachableTime uint32
 TransmitOffload uint32
 ReceiveOffload uint32
 DisableDefaultRoutes uint8
}
func m0WindowsPhysicalIPv4NLMTU(ifindex uint32)(uint32,error){
 return m0WindowsPhysicalNLMTU(ifindex,false)
}
func m0WindowsPhysicalNLMTU(ifindex uint32,ipv6 bool)(uint32,error){
 row,err:=m0WindowsPhysicalIPInterface(ifindex,ipv6)
 return row.NlMtu,err
}
func m0WindowsPhysicalIPInterface(ifindex uint32,ipv6 bool)(m0WindowsIPInterfaceRow,error){
 family:=uint16(syscall.AF_INET)
 if ipv6{family=syscall.AF_INET6}
 minOuter,_,_,_:=m0WindowsOuterBudgetLayout(ipv6)
 row:=m0WindowsIPInterfaceRow{Family:family,InterfaceIndex:ifindex}
 if ifindex==0||unsafe.Sizeof(row)!=176||
  unsafe.Offsetof(row.InterfaceIndex)!=16||
  unsafe.Offsetof(row.NlMtu)!=152{
  return m0WindowsIPInterfaceRow{},windowsclient.ErrN4NativeGuard
 }
 proc:=windows.NewLazySystemDLL("iphlpapi.dll").NewProc("GetIpInterfaceEntry")
 if err:=proc.Find();err!=nil{return m0WindowsIPInterfaceRow{},err}
 status,_,_:=proc.Call(uintptr(unsafe.Pointer(&row)))
 if status!=0{return m0WindowsIPInterfaceRow{},syscall.Errno(status)}
 if row.Family!=family||
  row.InterfaceIndex!=ifindex||row.NlMtu<minOuter||row.NlMtu>65535{
  return m0WindowsIPInterfaceRow{},windowsclient.ErrN4NativeGuard
 }
 return row,nil
}
// Ignore only the Wintun owned by this product. When its IPv6 routes
// win the ordinary destination lookup, find the best real physical route
// by longest prefix and the actual route + interface metrics.
func m0WindowsPhysicalIPv6WithoutWintun(peer netip.Addr,tunAlias string)(m0WindowsPhysicalPath,error){
 var best m0WindowsPhysicalPath
 var bestPrefix uint8
 var bestCost uint64
 interfaces,err:=net.Interfaces()
 if err!=nil{return best,err}
 for _,iface:=range interfaces{
  if iface.Index<=0||strings.EqualFold(iface.Name,tunAlias)||iface.Flags&net.FlagUp==0||
   iface.Flags&net.FlagLoopback!=0||len(iface.HardwareAddr)!=6{continue}
  idx:=uint32(iface.Index)
  route,prefix,metric,err:=windowsclient.IPv6PhysicalRouteOnInterface(peer,idx)
  if err!=nil{continue}
  row,err:=m0WindowsPhysicalIPInterface(idx,true)
  if err!=nil{continue}
  cost:=uint64(metric)+uint64(row.Metric)
  if best.ifindex!=0&&(prefix<bestPrefix||prefix==bestPrefix&&(cost>bestCost||cost==bestCost&&idx>=best.ifindex)){continue}
  best=m0WindowsPhysicalPath{ifindex:idx,route6:route,physicalMTU:row.NlMtu}
  bestPrefix,bestCost=prefix,cost
 }
 if best.ifindex==0{return best,windowsclient.ErrPhysicalUnderlay}
 return best,nil
}

func m0WindowsDivertSelected()bool{return os.Getenv("WBD_WINDOWS_CARRIER")=="divert"}
func m0WindowsSelectedPhysicalPath(peer netip.Addr,tunAlias,uplinkGUID string)(m0WindowsPhysicalPath,error){
 var zero m0WindowsPhysicalPath
 uplink,err:=windowsclient.WindowsUplinkIndex(uplinkGUID)
 if err!=nil{
  if windowsclient.ValidateWindowsUplinkGUID(uplinkGUID)!=nil{return zero,errors.Join(errM0WindowsReconnectConfig,err)}
  // A syntactically valid chosen physical NIC can disappear; do not
  // switch to another adapter or treat its absence as invalid config.
  return zero,errors.Join(windowsclient.ErrPhysicalUnderlay,err)
 }
 if m0WindowsDivertSelected(){
  route,e:=windowsclient.SelectDivertPhysicalRoute(peer,tunAlias,uplink)
  if e!=nil{return zero,e}
  mtu,e:=m0WindowsPhysicalNLMTU(route.InterfaceIndex,peer.Is6())
  if e!=nil{return zero,e}
  p:=m0WindowsPhysicalPath{ifindex:route.InterfaceIndex,physicalMTU:mtu}
  if peer.Is6(){p.route6=windowsclient.IPv6PhysicalRoute{InterfaceIndex:route.InterfaceIndex,Source:route.Source,NextHop:route.NextHop,Peer:peer}
  }else{p.source4=route.Source;p.nextHop4=route.NextHop}
  return p,nil
 }
 if peer.Is6(){
  var route windowsclient.IPv6PhysicalRoute
  if uplink!=0{
   route,_,_,err=windowsclient.IPv6PhysicalRouteOnInterface(peer,uplink)
   if err!=nil{return zero,fmt.Errorf("selected Windows uplink has no usable IPv6 route: %w",err)}
  }else{
   route,err=windowsclient.SelectIPv6PhysicalRoute(peer)
  }
  if err!=nil{
   // With only our capture route preferred, source selection may
   // reject the Wintun before returning its interface index.
   return m0WindowsPhysicalIPv6WithoutWintun(peer,tunAlias)
  }
  iface,err:=net.InterfaceByIndex(int(route.InterfaceIndex))
  if err!=nil{return zero,err}
  if strings.EqualFold(iface.Name,tunAlias){
   if uplink!=0{return zero,windowsclient.ErrPhysicalUnderlay}
   return m0WindowsPhysicalIPv6WithoutWintun(peer,tunAlias)
  }
  if iface.Flags&net.FlagUp==0||len(iface.HardwareAddr)!=6{return zero,windowsclient.ErrN4NativeGuard}
  mtu,err:=m0WindowsPhysicalNLMTU(route.InterfaceIndex,true)
  if err!=nil{return zero,err}
  return m0WindowsPhysicalPath{ifindex:route.InterfaceIndex,route6:route,physicalMTU:mtu},nil
 }
 underlay,err:=windowsclient.DiscoverPhysicalUnderlayOnInterface(peer,0,uplink)
 if err!=nil{return zero,err}
 iface,err:=net.InterfaceByIndex(int(underlay.InterfaceIndex))
 if err!=nil{return zero,err}
 if iface.MTU<576||!underlay.Source4.Is4()||
  strings.EqualFold(iface.Name,tunAlias){
  return zero,windowsclient.ErrN4NativeGuard
 }
 ipv4NLMTU,err:=m0WindowsPhysicalIPv4NLMTU(underlay.InterfaceIndex)
 if err!=nil{return zero,err}
 return m0WindowsPhysicalPath{ifindex:underlay.InterfaceIndex,source4:underlay.Source4,physicalMTU:ipv4NLMTU},nil
}
type m0WindowsPathCoalescer struct{first,last time.Time}
func(c *m0WindowsPathCoalescer) push(now time.Time){
 if c.first.IsZero(){c.first=now}
 c.last=now
}
func(c m0WindowsPathCoalescer) remaining(now time.Time)time.Duration{
 if c.first.IsZero(){return -1}
 quiet:=c.last.Add(200*time.Millisecond).Sub(now)
 hard:=c.first.Add(500*time.Millisecond).Sub(now)
 if quiet>hard{quiet=hard}
 if quiet<0{return 0}
 return quiet
}
func(c *m0WindowsPathCoalescer) clear(){*c=m0WindowsPathCoalescer{}}

// Some Windows WSL2 IPv4 IP-interface NlMtu writes do not emit a native
// NotifyIpInterfaceChange after the caller receives successful OS readback.
// Only the already selected physical NIC/IP+MTU is eligible. The cold
// controller must still coalesce and verify a second OS read before Stop;
// errors, missing source or our own Wintun never authorize new TLS.
// Original NPF/TLS server owns a raw 4-tuple through detached Rust M4
// cleanup, potentially beyond the client's exact owned Stop. A new
// credential-TLS generation on the SAME physical IP must NOT reuse its
// old TCP client tuple. Preserve user-configured source port on generation1;
// only cold successor Normal/FEC starts on a new local port. No wire/ABI
// change, server still listens on the ONE original port443.
//
// Wrap into the dynamic/private range rather than ever generating port0.
// The collision/multi-client boundary remains subject to L0 coverage;
// this helper is not a platform-wide reservation service.
func m0WindowsOriginalColdClientPort(configured uint16,generation uint64)(uint16,error){
 if configured==0||generation==0{return 0,windowsclient.ErrN4NativeGuard}
 if generation==1{return configured,nil}
 step:=(generation-1)%65535
 candidate:=uint64(configured)+step
 if candidate>65535{candidate=49152+(candidate-65536)%16384}
 if candidate==uint64(configured){return 0,windowsclient.ErrN4NativeGuard}
 return uint16(candidate),nil
}
// PLAN029 H2065: A normal WinForms Disconnect destroys the original Go
// process after owned WAL Stop. The original Linux FakeTCP server may still
// retain its old 4-tuple. The next process must use a NEW cold source port.
// Persist a bounded non-secret ordinal in this portable client's data
// directory; it is cold configuration metadata, not a live OS resource.
// Sync it BEFORE sending SYN so an abort skips rather than reuses a tuple.
type m0WindowsColdTupleOrdinal struct{
 Schema uint32 `json:"schema"`
 Next uint64 `json:"next"`
}
func m0WindowsReserveColdTupleOrdinal(statePath string)(uint64,error){
 return m0WindowsReserveColdTupleOrdinals(statePath,1)
}
// Reserve the entire cold Game tuple group in one existing state update.
func m0WindowsReserveColdTupleOrdinals(statePath string,count uint64)(uint64,error){
 if statePath==""{return 0,windowsclient.ErrN4NativeGuard}
 dir:=filepath.Dir(filepath.Clean(statePath))
 name:=filepath.Join(dir,".wbd-next-cold-tuple-ordinal.json")
 current:=uint64(1)
 raw,err:=os.ReadFile(name)
 if err==nil{
  if len(raw)>128{return 0,errors.New("cold tuple state exceeds bound")}
  var state m0WindowsColdTupleOrdinal
  if json.Unmarshal(raw,&state)!=nil||state.Schema!=1||
   state.Next==0||state.Next>65535{
   return 0,errors.New("invalid cold tuple state; refusing source port reuse")
  }
  current=state.Next
 }else if !errors.Is(err,os.ErrNotExist){return 0,err}
 next:=(current-1+count)%65535+1
 payload,err:=json.Marshal(m0WindowsColdTupleOrdinal{Schema:1,Next:next})
 if err!=nil{return 0,err}
 tmp,err:=os.CreateTemp(dir,".wbd-next-cold-tuple-*.tmp")
 if err!=nil{return 0,err}
 defer os.Remove(tmp.Name())
 if _,err=tmp.Write(payload);err!=nil{tmp.Close();return 0,err}
 if err=tmp.Sync();err!=nil{tmp.Close();return 0,err}
 if err=tmp.Close();err!=nil{return 0,err}
 if err=os.Rename(tmp.Name(),name);err!=nil{return 0,err}
 return current,nil
}
func m0WindowsPhysicalPathLivenessChanged(current,next m0WindowsPhysicalPath,err error)bool{
 if current.route6.Peer.Is6(){
  return err==nil&&next.ifindex!=0&&next.route6.Peer==current.route6.Peer&&
   next.route6.Source.Is6()&&next.physicalMTU>=1280&&next!=current
 }
 return err==nil&&next.ifindex!=0&&next.source4.Is4()&&
  next.physicalMTU>=576&&next!=current
}

// Native route, unicast-address, and IP-interface (including NlMtu) change
// notifications are asynchronous IP Helper subscriptions. Their WinAPI callbacks only wake one buffered
// channel; actual OS readback, TLS, WFP and Stop remain on ordinary Go threads.
func watchM0WindowsOriginalPhysicalPath(
 parent context.Context,peer netip.Addr,tunAlias,uplinkGUID string,
)(<-chan struct{},func(),error){
 baseline,err:=m0WindowsSelectedPhysicalPath(peer,tunAlias,uplinkGUID)
 if err!=nil{return nil,nil,err}
 dll:=windows.NewLazySystemDLL("iphlpapi.dll")
 routeProc:=dll.NewProc("NotifyRouteChange2")
 addressProc:=dll.NewProc("NotifyUnicastIpAddressChange")
 interfaceProc:=dll.NewProc("NotifyIpInterfaceChange")
 cancelProc:=dll.NewProc("CancelMibChangeNotify2")
 for _,p:=range []*windows.LazyProc{routeProc,addressProc,interfaceProc,cancelProc}{
  if err=p.Find();err!=nil{return nil,nil,err}
 }
 raw:=make(chan struct{},1)
 cb:=syscall.NewCallback(func(_,_,_ uintptr)uintptr{
  select{case raw<-struct{}{}:default:}
  return 0
 })
 var routeHandle,addressHandle,interfaceHandle uintptr
 // Subscribe to exactly the transport family; FALSE means no initial event.
 family:=uintptr(syscall.AF_INET)
 if peer.Is6(){family=syscall.AF_INET6}
 ipVersion:=4
 if peer.Is6(){ipVersion=6}
 if status,_,_:=routeProc.Call(family,cb,0,0,
  uintptr(unsafe.Pointer(&routeHandle)));status!=0{
  return nil,nil,syscall.Errno(status)
 }
 if status,_,_:=addressProc.Call(family,cb,0,0,
  uintptr(unsafe.Pointer(&addressHandle)));status!=0{
  cancelProc.Call(routeHandle)
  return nil,nil,syscall.Errno(status)
 }
 if status,_,_:=interfaceProc.Call(family,cb,0,0,
  uintptr(unsafe.Pointer(&interfaceHandle)));status!=0{
  cancelProc.Call(addressHandle)
  cancelProc.Call(routeHandle)
  return nil,nil,syscall.Errno(status)
 }
 // Cover NIC/source/MTU transition between baseline and native subscription setup.
 if latest,e:=m0WindowsSelectedPhysicalPath(peer,tunAlias,uplinkGUID);e==nil&&latest!=baseline{
  select{case raw<-struct{}{}:default:}
 }
 ctx,cancel:=context.WithCancel(parent)
 done:=make(chan struct{})
 changed:=make(chan struct{},1)
 go func(){
  defer close(done)
  defer cancelProc.Call(routeHandle)
  defer cancelProc.Call(addressHandle)
  defer cancelProc.Call(interfaceHandle)
  current:=baseline
  var pending m0WindowsPathCoalescer
  liveness:=time.NewTicker(time.Second)
  defer liveness.Stop()
  for{
   var timer *time.Timer
   var fire <-chan time.Time
   if delay:=pending.remaining(time.Now());delay>=0{
    timer=time.NewTimer(delay)
    fire=timer.C
   }
   var fired bool
   select{
   case <-ctx.Done():
    if timer!=nil{timer.Stop()}
    return
   case <-raw:
    pending.push(time.Now())
   case <-liveness.C:
    // Same goroutine, cold path only: no second watcher or new callback.
    next,e:=m0WindowsSelectedPhysicalPath(peer,tunAlias,uplinkGUID)
    if peer.Is4()&&os.Getenv("WBD_PLAN028_WSL_OWNED_MTU_ONLY")=="1"&&
     os.Getenv("GITHUB_ACTIONS")=="true"{
     fmt.Printf("WBD_WINDOWS_NATIVE_IPV4_NLMTU_LIVENESS_SAMPLE ifindex=%d current_mtu=%d observed_mtu=%d observed_source4=%s error=%t source=GetIpInterfaceEntry_1Hz\n",
      current.ifindex,current.physicalMTU,next.physicalMTU,next.source4,e!=nil)
    }
    if (m0WindowsDivertSelected()&&e!=nil)||m0WindowsPhysicalPathLivenessChanged(current,next,e){
     // A sampled MTU delta does not authorize a path: arm the SAME
     // bounded coalescer and re-read the complete selected OS path.
     pending.push(time.Now())
     fmt.Printf("WBD_WINDOWS_NATIVE_IPV%d_NLMTU_LIVENESS_CHANGED ifindex=%d old_mtu=%d observed_mtu=%d source=one_existing_cold_watcher\n",
      ipVersion,current.ifindex,current.physicalMTU,next.physicalMTU)
    }
   case <-fire:
    fired=true
   }
   if timer!=nil{timer.Stop()}
   if !fired{continue}
   pending.clear()
   next,e:=m0WindowsSelectedPhysicalPath(peer,tunAlias,uplinkGUID)
   if peer.Is4()&&os.Getenv("WBD_PLAN028_WSL_OWNED_MTU_ONLY")=="1"&&
    os.Getenv("GITHUB_ACTIONS")=="true"{
    fmt.Printf("WBD_WINDOWS_NATIVE_IPV4_NLMTU_EVENT_RECHECK ifindex=%d old_mtu=%d new_mtu=%d error=%t source=GetIpInterfaceEntry\n",
     current.ifindex,current.physicalMTU,next.physicalMTU,e!=nil)
   }
   if m0WindowsDivertSelected()&&e!=nil{
    // L3 cannot ignore an unavailable/mismatched best route: drain the
    // authenticated generation; do not let injection follow Wintun.
    fmt.Printf("WBD_DIVERT_PHYSICAL_PATH_LOST error=%v\n",e)
    select{case changed<-struct{}{}:default:}
    return
   }
   if e!=nil||next==current{continue}
   current=next
   select{case changed<-struct{}{}:default:}
   source:=next.source4
   if peer.Is6(){source=next.route6.Source}
   fmt.Printf("WBD_WINDOWS_NATIVE_PATH_EFFECTIVE_CHANGED ifindex=%d source%d=%s physical_mtu=%d source=os_native_ipv%d_notification_or_cold_liveness coalesce_quiet_ms=200 max_ms=500 observed_unix_ns=%d\n",
    next.ifindex,ipVersion,source,next.physicalMTU,ipVersion,time.Now().UnixNano())
  }
 }()
 stop:=func(){cancel();<-done}
 return changed,stop,nil
}

// An actual OS path change can arrive BEFORE FakeTCP/TLS reaches READY.
// Cancel that cold TLS, but join this exact Rust/WAL Stop before starting
// the next original TLS generation (never the per-packet data path).
func m0WindowsRunPathScopedGeneration(
 parent context.Context,physicalChanged <-chan struct{},
 run func(context.Context,<-chan struct{})error,
)error{
 genCtx,cancel:=context.WithCancel(parent)
 generationChanged:=make(chan struct{},1)
 done:=make(chan struct{})
 go func(){
  defer close(done)
  select{
  case <-physicalChanged:
   select{case generationChanged<-struct{}{}:default:}
   cancel()
  case <-genCtx.Done():
  }
 }()
 err:=run(genCtx,generationChanged) // exact owned Stop is synchronous
 cancel()
 <-done
 if parent.Err()!=nil{return err} // user Stop/sleep cannot reauthorize
 if errors.Is(err,realityfront.ErrAdmissionAuth)||errors.Is(err,errM0WindowsOwnedStopIncomplete)||
  errors.Is(err,errM0WindowsReconnectConfig)||errors.Is(err,realityfront.ErrAdmissionParams)||
  errors.Is(err,realityfront.ErrAdmissionUnsupported)||errors.Is(err,os.ErrPermission){return err}
 // A concurrent path notification can explain a stale generic path guard,
 // but must never promote explicitly permanent auth/config/Stop failures.
 select{
 case <-generationChanged:return errors.Join(errM0WindowsPhysicalPathChanged,err)
 default:
 }
 select{
 case <-physicalChanged:return errors.Join(errM0WindowsPhysicalPathChanged,err)
 default:
 }
 return err
}

// Production GUI remains one machine-wide original native owner. The prior
// H1381 two-Wintun witness and H1515 five-Wintun witness are disjoint,
// GitHub-Actions-only named OS event scopes. An account, independent /32,
// exact adapter alias and owned WAL filename must ALL agree before TLS.
// There is no CLI/config or remote-peer bypass of the production singleton.
func m0Plan028WindowsNativeClientSlot(o m0NativeV4Options)(windows.Handle,error){
 ci:=os.Getenv("GITHUB_ACTIONS")=="true"
 two:=ci&&os.Getenv("WBD_PLAN028_TWO_REAL_CLIENTS")=="1"
 five:=ci&&!two&&os.Getenv("WBD_PLAN028_FIVE_REAL_CLIENTS")=="1"
 if !two&&!five{return acquireGUIClientSlot()}
 expectedUser:=""
 expectedLease:=""
 if two{
  switch o.AdapterAlias{
  case "WBDWLCLIENTA":expectedUser="alice";expectedLease="10.66.0.2/32"
  case "WBDWLCLIENTB":expectedUser="bob";expectedLease="10.66.0.3/32"
  default:return 0,windowsclient.ErrN4NativeGuard
  }
 }else{
  switch o.AdapterAlias{
  case "WBDWL5A0":expectedUser="alice";expectedLease="10.66.0.2/32"
  case "WBDWL5B1":expectedUser="bob";expectedLease="10.66.0.3/32"
  case "WBDWL5C2":expectedUser="carol";expectedLease="10.66.0.4/32"
  case "WBDWL5D3":expectedUser="dave";expectedLease="10.66.0.5/32"
  case "WBDWL5E4":expectedUser="erin";expectedLease="10.66.0.6/32"
  default:return 0,windowsclient.ErrN4NativeGuard
  }
 }
 state:=strings.ToLower(o.StatePath)
 if o.Username!=expectedUser||!o.Lease4.IsValid()||
    !(o.Lease4.String()==expectedLease||
      (o.AutoLease&&o.Lease4.String()=="0.0.0.0/32"))||len(o.StatePath)<12||
    !strings.HasSuffix(state,".json")||
    (two&&!strings.Contains(state,strings.ToLower(o.AdapterAlias)))||
    (five&&!strings.EqualFold(filepath.Base(state),"h1506-owned-"+expectedUser+".json")){
    return 0,windowsclient.ErrN4NativeGuard
 }
 name,e:=windows.UTF16PtrFromString("Local\\WBD-NEXT-PLAN028-ORIGINAL-V4-"+o.AdapterAlias)
 if e!=nil{return 0,e}
 h,e:=windows.CreateEvent(nil,1,0,name)
 if e!=nil{
  if h!=0{_ = windows.CloseHandle(h)}
  return 0,errors.New("original Windows product device already owned or cleaning up")
 }
 fmt.Printf("WBD_PLAN028_CI_NATIVE_DEVICE_SLOT_OWNED adapter=%s lease=%s owner=one_alias_only\n",o.AdapterAlias,o.Lease4)
 return h,nil
}
func m0WindowsPrivatePeerMode(o m0NativeV4Options, explicitEnv bool)(string,error){
 if o.PrivatePeerTCPExplicit&&!o.PrivatePeerTCP{return "0",nil}
 required:=o.PrivatePeerTCPExplicit||explicitEnv
 if !required&&!o.PrivatePeerTCP{return "0",nil}
 if !o.AutoLease||!o.TLSVerifyServer||m0WindowsEffectiveRouteMode(o)!="all"{
  if required{return "",errors.New("private peer TCP requires server-authorized automatic lease, TLS verification and full tunnel routing")}
  return "0",nil
 }
 if required{return "1",nil}
 return "auto",nil
}
func runM0NativeV4Windows(o m0NativeV4Options)(result error){
 defer func(){fmt.Printf("WBD_RECONNECT_TERMINAL reason=%s\n",m0WindowsReconnectTermination(result))}()
 if o.ReconnectMaxAttempts<0||o.ReconnectAttemptsUsed<0||
  (o.ReconnectMaxAttempts>0&&o.ReconnectAttemptsUsed>o.ReconnectMaxAttempts){
  return errM0WindowsReconnectConfig
 }
 if err:=windowsclient.ValidateWindowsUplinkGUID(o.OuterUplinkGUID);err!=nil{
  return errors.Join(errM0WindowsReconnectConfig,err)
 }
 if o.ServerHost!=""&&!o.DirectDNS4.Is4(){return errM0WindowsReconnectConfig}
 carrier:=os.Getenv("WBD_WINDOWS_CARRIER")
 if carrier!=""&&carrier!="xdp"&&carrier!="divert"{return fmt.Errorf("unknown WBD_WINDOWS_CARRIER %q; use xdp or divert",carrier)}
 if carrier=="divert"{fmt.Println("WBD_WINDOWS_CARRIER_SELECTED carrier=divert explicit=1 layer3=1")}else{fmt.Println("WBD_WINDOWS_CARRIER_SELECTED carrier=xdp layer2=1")}
 peerTCP,err:=m0WindowsPrivatePeerMode(o,os.Getenv("WBD_PRIVATE_PEER_TCP")=="1");if err!=nil{return err}
 if err:=os.Setenv("WBD_PRIVATE_PEER_TCP",peerTCP);err!=nil{return err}
 if err:=m0WindowsValidateRotation(o.RotateMin,o.RotateMax);err!=nil{return err}
 // 029B Game2 and Game4 share one cold Rust NativeSplitWorker, and
 // each keeps its original 2/4 independent authenticated TLS lanes.
 // No silent Normal fallback or pre-OS "not wired" rejection.
 // The per-Game policy is prepared once after real TLS authentication,
 // before the one owned Wintun/OS Apply.
 // Mode-specific original Rust capability is queried before WinXDP,
 // FakeTCP, signed Wintun or host-global mutations. Game MUST have its
 // own 2/4-lane original TLS socket group; do not run Normal by mistake.
 if o.RecordCipher==realityfront.CipherXorObfs&&(o.Mode==m0WinModeGame2||o.Mode==m0WinModeGame4){
  return fmt.Errorf("%w: xor-obfs supports Normal/Fixed/Auto only; Game2/Game4 requires an AEAD record cipher",windowsclient.ErrN4NativeGuard)
 }
 if err:=m0CheckWindowsV4NativeMode(o.Mode,filepath.Join(windowsExecutableDir(),"wbd_engine.dll"));err!=nil{return err}
 if (o.ServerHost==""&&!o.ServerIP.IsValid())||o.ServerPort==0||o.SourcePort==0||
  o.ServerName==""||len(o.RouteKey)!=32||o.Username==""||o.Password==""||
  o.TunnelID==([16]byte{})||o.Installation==([16]byte{})||
  !o.Lease4.IsValid()||!o.Lease4.Addr().Is4()||o.Lease4.Bits()!=32||
  (o.AutoLease!=o.Lease4.Addr().IsUnspecified())||
  (o.RecordCipher!=realityfront.CipherChaCha&&o.RecordCipher!=realityfront.CipherAES128&&o.RecordCipher!=realityfront.CipherAES256&&o.RecordCipher!=realityfront.CipherXorObfs)||
  o.TunnelMTU<576||o.TunnelMTU>1500||
  o.ConnectionMTU<576||o.ConnectionMTU>1500||o.TunnelMTU>o.ConnectionMTU{
  return windowsclient.ErrN4NativeGuard
 }
 ctx,cancel:=signal.NotifyContext(context.Background(),os.Interrupt,syscall.SIGTERM)
 defer cancel()
 var autoOperatorRequests chan realityfront.FecV2Profile
 if o.ControlStdin{
  if o.Mode==m0WinModeAuto{
   autoOperatorRequests=make(chan realityfront.FecV2Profile,2)
   go watchM0NativeV4AutoControl(ctx,os.Stdin,cancel,autoOperatorRequests)
  }else{go watchGUIControl(os.Stdin,cancel)}
 }
 slot,err:=m0Plan028WindowsNativeClientSlot(o)
 if err!=nil{return err}
 defer windows.CloseHandle(slot)
 if strings.TrimSpace(o.StatePath)==""{return windowsclient.ErrNetworkPlan}
 o.StatePath,err=filepath.Abs(o.StatePath)
 if err!=nil{return err}
 recoverCtx,recoverCancel:=context.WithTimeout(ctx,45*time.Second)
 err=windowsclient.N4NativeRecoverState(recoverCtx,o.StatePath)
 recoverCancel()
 if err!=nil{return fmt.Errorf("restore previous Windows network session: %w",err)}
 // A numeric peer keeps its original watcher. A hostname re-resolves
 // after the previous WAL Stop has joined, before each NEW cold TLS epoch.
 var pathChanged <-chan struct{}
 var stopPathWatch func()
 joinPathWatch:=func(){
  if stopPathWatch!=nil{stopPathWatch();stopPathWatch=nil}
  pathChanged=nil
 }
 defer joinPathWatch()
 reauthAuthorized:=false
 pathRecoveryAuthorized:=false
 rotationAuthorized:=false
 budget:=reconnect.New(o.ReconnectMaxAttempts,o.ReconnectMin,o.ReconnectMax)
 budget.Resume(o.ReconnectAttemptsUsed)
 attemptsUsed:=o.ReconnectAttemptsUsed
 // Called only by the real Normal or Game OS/M4 READY publication.
 o.reconnectReady=func(){budget.Reset();attemptsUsed=0;fmt.Println("WBD_RECONNECT_READY")}
 reserve:=func(cause error)(attempt int,delay time.Duration,terminal error){
  if ctx.Err()!=nil{return 0,0,ctx.Err()}
  var ok bool
  attempt,delay,ok=budget.Next()
  if !ok{
   fmt.Printf("WBD_RECONNECT_EXHAUSTED limit=%d attempts=%d\n",o.ReconnectMaxAttempts,attemptsUsed)
   return 0,0,errors.Join(errM0WindowsReconnectExhausted,cause)
  }
  attemptsUsed=attempt
  // The old generation is completely stopped. Discard its watcher and
  // any queued obsolete path notice before owner-free backoff. The next
  // attempt will subscribe from its freshly selected current OS path,
  // rather than spending a retry on a notification predating that owner.
  joinPathWatch()
  fmt.Printf("WBD_RECONNECT_RETRY attempt=%d limit=%d delay_ms=%d\n",attempt,o.ReconnectMaxAttempts,delay.Milliseconds())
  return attempt,delay,nil
 }
 var preparedDNS m0WindowsPreparedDNS
 for generation:=uint64(1);;{
  if ctx.Err()!=nil{return nil}
  if stopPathWatch==nil||o.ServerHost!=""||m0WindowsDivertSelected(){
   joinPathWatch()
   if o.ServerHost!=""{
    resolved,prepared:=m0WindowsPreparedPeer(o,preparedDNS,time.Now())
    preparedDNS=m0WindowsPreparedDNS{} // one attempted cold generation only
    var e error
    if !prepared{resolved,e=m0WindowsResolveConfiguredPeer(ctx,o)}
    if e!=nil{
     if ctx.Err()!=nil{return nil}
     if !m0WindowsBootstrapRetryAllowed(ctx,e){return e}
     attempt,delay,terminal:=reserve(e);if terminal!=nil{return terminal}
     fmt.Printf("WBD_WINDOWS_BOOTSTRAP_DNS_RETRY generation=%d attempt=%d retry_ms=%d previous_owner_drained=1 error=%v\n",generation,attempt,delay.Milliseconds(),e)
     if !m0WindowsWaitReconnect(ctx,delay){return nil}
     continue
    }
    o.ServerIP=resolved.Selected
    version,qtype:=4,"A"
    if o.ServerIP.Is6(){version,qtype=6,"AAAA"}
    dnsSource:="physical_WinXDP_dns"
    if m0WindowsDivertSelected(){dnsSource="physical_bound_socket_dns"}
    fmt.Printf("WBD_PLAN029_BOOTSTRAP_DNS_SELECTED generation=%d host=%s selected%d=%s physical_source4=%s physical_ifindex=%d resolver4=%s candidates=%d source=%s_%s prepared=%t\n",
     generation,o.ServerHost,version,o.ServerIP,resolved.PhysicalSource4,resolved.PhysicalIfIndex,resolved.Resolver4,len(resolved.Candidates),dnsSource,qtype,prepared)
   }
   var e error
   pathChanged,stopPathWatch,e=watchM0WindowsOriginalPhysicalPath(ctx,o.ServerIP,o.AdapterAlias,o.OuterUplinkGUID)
   if e!=nil{
    if ctx.Err()!=nil{return nil}
    if !m0WindowsPhysicalRetryAllowed(e)&&!(errors.Is(e,syscall.Errno(1168))&&!m0WindowsReconnectPermanent(e)){
     return fmt.Errorf("original Windows route/address subscription: %w",e)
    }
    attempt,delay,terminal:=reserve(e);if terminal!=nil{return terminal}
    fmt.Printf("WBD_WINDOWS_PHYSICAL_BOOTSTRAP_RETRY generation=%d attempt=%d retry_ms=%d previous_owner_drained=1\n",generation,attempt,delay.Milliseconds())
    if !m0WindowsWaitReconnect(ctx,delay){return nil}
    continue
   }
  }
  if err:=windowsclient.ValidateDedicatedDNSCapture4(ctx,o.DedicatedDNSCapture4,o.ServerIP);err!=nil{return err}
  applied:=false
  var nextDNS m0WindowsPreparedDNS
  err:=m0WindowsRunPathScopedGeneration(ctx,pathChanged,
   func(genCtx context.Context,generationChanged <-chan struct{})error{
    return runM0NativeV4WindowsGeneration(
     genCtx,o,generation,autoOperatorRequests,&applied,generationChanged,&nextDNS)
   })
  // Stop errors can already be joined with an earlier path change or
  // timeout. Give them precedence before ANY authorization check.
  if errors.Is(err,errM0WindowsOwnedStopIncomplete){return err}
  if ctx.Err()!=nil{return nil}
  // Only the successful exact Stop returns this sentinel directly.
  // A failed Stop never authorizes a new generation.
  if ctx.Err()==nil&&applied&&err==errM0WindowsTimedRotation{
   reauthAuthorized=false
   pathRecoveryAuthorized=false
   rotationAuthorized=true
   preparedDNS=nextDNS
   // Full-generation renewal already joined the old native owner. A
   // fresh watcher must baseline the newly selected physical path.
   joinPathWatch()
   generation++
   fmt.Printf("WBD_WINDOWS_TIMER_ROTATION_REAUTHORIZE generation=%d previous_native_joined=1 scope=full_generation unix_ms=%d\n",generation,time.Now().UnixMilli())
   continue
  }
  // Only after exact native OS/WAL Stop may the existing Go cold owner
  // establish the next generation on a DIFFERENT physical kernel route.
  if ctx.Err()==nil&&errors.Is(err,errM0WindowsPhysicalPathChanged){
   reauthAuthorized=false
   pathRecoveryAuthorized=true // filtered actual native OS event
   rotationAuthorized=false
   _,delay,terminal:=reserve(err);if terminal!=nil{return terminal}
   if !m0WindowsWaitReconnect(ctx,delay){return nil}
   generation++
   version:=4;if o.ServerIP.Is6(){version=6}
   fmt.Printf("WBD_WINDOWS_NATIVE_PATH_REAUTHORIZE generation=%d previous_native_joined=1 source=native_ipv%d_notification_200_500\n",generation,version)
   continue
  }
  // After genuine dead90, a new FakeTCP SYN can precede recovery of a
  // 105s one-way outage. Keep GUI alive and retry only cold timeouts,
  // never bypass TLS authentication or reuse the old Rust generation.
  initialRetry:=m0WindowsInitialTransportRetryAllowed(
   o.Mode,applied,0,err)
  recoveryRetry:=m0WindowsRecoveryTransportRetryAllowed(
   reauthAuthorized||rotationAuthorized||pathRecoveryAuthorized,applied,err)
  if ctx.Err()==nil&&(initialRetry||recoveryRetry||(!applied&&m0WindowsPhysicalRetryAllowed(err))){
   attempt,delay,terminal:=reserve(err);if terminal!=nil{return terminal}
   authority:="authenticated_health90"
   if pathRecoveryAuthorized{authority="native_physical_ipv4_path";if o.ServerIP.Is6(){authority="native_physical_ipv6_path"}}
   if rotationAuthorized{authority="scheduled_generation_renewal"}
   if initialRetry&&!reauthAuthorized&&!pathRecoveryAuthorized&&!rotationAuthorized{
    authority="initial_original_tls_transport_only"
   }
   if !initialRetry&&!recoveryRetry{authority="actual_physical_path_unavailable"}
   fmt.Printf("WBD_WINDOWS_ORIGINAL_GO_TLS_COLD_RETRY generation=%d attempt=%d class=timeout authority=%s previous_owner_drained=1\n",generation,attempt,authority)
   if !m0WindowsWaitReconnect(ctx,delay){return nil}
   continue
  }
  if !errors.Is(err,errM0NativeV4AuthenticatedPeerDead)||ctx.Err()!=nil{return err}
  reauthAuthorized=true
  pathRecoveryAuthorized=false
  rotationAuthorized=false
  _,delay,terminal:=reserve(err);if terminal!=nil{return terminal}
  fmt.Printf("WBD_WINDOWS_NATIVE_DEAD_RECONNECT_ARMED generation=%d old_owner_drained=1\n",generation)
  if !m0WindowsWaitReconnect(ctx,delay){return nil}
  generation++
  fmt.Printf("WBD_WINDOWS_ORIGINAL_GO_TLS_REAUTHORIZE generation=%d\n",generation)
 }
}

// One original-Go credential TLS + Rust NativeOwner generation. The caller
// owns GUI/stop and starts the next epoch only after this one's WAL Stop.
func runM0NativeV4WindowsGeneration(ctx context.Context,o m0NativeV4Options,
 generation uint64,autoOperatorRequests <-chan realityfront.FecV2Profile,applied *bool,
 pathChanged <-chan struct{},nextDNS *m0WindowsPreparedDNS,
)(result error){
 // The selected outer family is fixed for this generation, including
 // same-interface lane renewal. Only exact Stop allows DNS to reselect.
 ipv6:=o.ServerIP.Is6()
 divert:=m0WindowsDivertSelected()
 selected,err:=m0WindowsSelectedPhysicalPath(o.ServerIP,o.AdapterAlias,o.OuterUplinkGUID)
 if err!=nil{return err}
 physical:=selected.physicalMTU
 var uplink uint32
 if o.OuterUplinkGUID!=""{
  uplink=selected.ifindex
  fmt.Printf("WBD_WINDOWS_SELECTED_UPLINK ifindex=%d address_bits=%d\n",uplink,o.ServerIP.BitLen())
 }
 var underlay windowsclient.PhysicalUnderlay
 directSource,directIndex:=selected.source4,selected.ifindex
 useSystemSplitDNS:=o.CNDomainDirect&&o.CNSystemDNS
 if ipv6{
  fmt.Printf("WBD_WINDOWS_COLD_PHYSICAL_IPV6_NLMTU_READBACK generation=%d ifindex=%d source6=%s physical_mtu=%d next_hop6=%s source=Win32_GetIpInterfaceEntry\n",
   generation,selected.ifindex,selected.route6.Source,physical,selected.route6.NextHop)
  // No made-up IPv4 peer, route or Direct source on IPv6-only networks.
  directSource=netip.IPv4Unspecified()
  if m0WindowsEffectiveRouteMode(o)!="all"&&!useSystemSplitDNS{
   if divert{
    route,e:=windowsclient.SelectDivertPhysicalRoute(o.DirectDNS4,o.AdapterAlias,uplink);if e!=nil{return e}
    directSource,directIndex=route.Source,route.InterfaceIndex
   }else{
    directSource,directIndex,err=windowsclient.SelectDirectIPv4SourceOnInterface(o.DirectDNS4,o.AdapterAlias,uplink)
    if err!=nil{return err}
   }
  }
 }else{
  if !divert{
   underlay,err=windowsclient.DiscoverPhysicalUnderlayOnInterface(o.ServerIP,0,uplink)
   if err!=nil{return err}
   if selected.ifindex!=underlay.InterfaceIndex||selected.source4!=underlay.Source4{
    return windowsclient.ErrN4NativeGuard
   }
  }
  fmt.Printf("WBD_WINDOWS_COLD_PHYSICAL_IPV4_NLMTU_READBACK generation=%d ifindex=%d source4=%s physical_mtu=%d source=Win32_GetIpInterfaceEntry\n",
   generation,selected.ifindex,selected.source4,physical)
 }
 if useSystemSplitDNS{
  resolver,src,index,e:=windowsclient.PhysicalSystemSplitDNS4(selected.ifindex,ipv6,o.AdapterAlias)
  if e!=nil{return fmt.Errorf("分流域名无法使用系统 DNS：为当前网卡配置普通 IPv4 DNS，或关闭此选项使用手填直连 DNS：%w",e)}
  if ipv6{directSource,directIndex=src,index}
  o.CNResolvedDNS4=resolver
  fmt.Printf("WBD_WINDOWS_DOMAIN_DNS_SYSTEM generation=%d ifindex=%d upstream4=%s source=PRE_TUN_ADAPTER\n",generation,index,resolver)
 }
 gameFEC:=(o.Mode==m0WinModeGame2||o.Mode==m0WinModeGame4)&&o.FEC2Mode=="fixed"
 cold,err:=m0WindowsOuterLocalSYNBudget(
  filepath.Join(windowsExecutableDir(),"wbd_engine.dll"),
  o.ConnectionMTU,physical,o.Mode,gameFEC,ipv6)
 if err!=nil{return err}
 setMSS:=faketcp.SetPublicV4AdvertisedMSS
 if ipv6{setMSS=faketcp.SetPublicIPv6AdvertisedMSS}
 if err=setMSS(uint16(cold.AdvertisedSynMSS));err!=nil{return err}
 if cold.InnerIPCap<o.TunnelMTU{o.TunnelMTU=cold.InnerIPCap}
 reason:=m0WindowsBudgetReason(o,physical)
 fmt.Printf("WBD_WINDOWS_COLD_MSS_BUDGET_V1 side=client generation=%d mode=%v configured_outer_mtu=%d physical_outer_mtu=%d effective_outer_mtu=%d local_advertised_mss=%d inner_mtu_planned=%d limiting_reason=%s source=RUST_V1_REAL_OS\n",
  generation,o.Mode,o.ConnectionMTU,physical,cold.EffectiveOuterIPMTU,
  cold.AdvertisedSynMSS,o.TunnelMTU,reason)
 // Every cold attempt consumes fresh tuples, including Game across GUI
 // processes. Reserve a complete contiguous group; leave wrap headroom.
 gameLanes:=1
 if o.Mode==m0WinModeGame2{gameLanes=2}else if o.Mode==m0WinModeGame4{gameLanes=4}
 slots:=uint64(1)
 if gameLanes>1{slots=uint64(gameLanes+4)}
 ordinal,portErr:=m0WindowsReserveColdTupleOrdinals(o.StatePath,slots)
 if portErr!=nil{return fmt.Errorf("PLAN029 cold tuple ordinal: %w",portErr)}
 coldSourcePort,err:=m0WindowsOriginalColdClientPort(o.SourcePort,ordinal)
 if err!=nil{return err}
 if int(coldSourcePort)+gameLanes-1>65535{coldSourcePort=49152}
 fmt.Printf("WBD_PLAN029_COLD_TLS_PROCESS_PORT_ORDINAL ordinal=%d configured_port=%d source=portable_cold_state\n",
  ordinal,o.SourcePort)
 fmt.Printf("WBD_WINDOWS_COLD_TLS_CLIENT_PORT generation=%d configured_port=%d source_port=%d original_peer_port=%d same_ip_reauth_safe_tuple=%t lanes=%d\n",
  generation,o.SourcePort,coldSourcePort,o.ServerPort,coldSourcePort!=o.SourcePort,gameLanes)
 var ncfg faketcp.NpcapConfig
 var divertIPv6Escape netip.Addr
 if divert{
  route,e:=windowsclient.SelectDivertPhysicalRoute(o.ServerIP,o.AdapterAlias,selected.ifindex)
  if e!=nil{return e}
  if ipv6{
   if route.Source!=selected.route6.Source||route.NextHop!=selected.route6.NextHop{return windowsclient.ErrN4NativeGuard}
   if !route.HostRoute{divertIPv6Escape=route.NextHop}
  }else if route.Source!=selected.source4||route.NextHop!=selected.nextHop4{return windowsclient.ErrN4NativeGuard}
  ncfg=route.ColdConfig(coldSourcePort,o.ServerPort)
 }else if ipv6{
  ncfg,err=selected.route6.NpcapConfig(coldSourcePort,o.ServerPort)
 }else{
  ncfg,err=underlay.NpcapConfig(coldSourcePort,o.ServerPort,1,faketcp.PacketPersonaWindows11)
 }
 if err!=nil{return err}
 // PLAN024 original public Windows↔WSL2 real-NPF correction. Genuine
 // SendARP returned the WINDOWS vEthernet source MAC for a real WSL2
 // guest destination. This would send a SYN to ourselves, not the server.
 // Only the single CI-owned, OS-readback-verified guest MAC may override
 // that self resolution, and only when peer/interface/source all match.
 // Original production discovery remains the default outside that scope.
 guestMAC:=""
 if !ipv6&&!divert{guestMAC=os.Getenv("WBD_PLAN024_NATIVE_VERIFIED_GUEST_MAC")}
 ownedGuestOnLink:=false
 if guestMAC!=""{
  idx,parseErr:=strconv.ParseUint(os.Getenv("WBD_PLAN024_NATIVE_VERIFIED_IFINDEX"),10,32)
  parsedMAC,macErr:=net.ParseMAC(guestMAC)
  guestIP,ipErr:=netip.ParseAddr(os.Getenv("WBD_PLAN024_NATIVE_VERIFIED_GUEST_IP4"))
  sourceIP,srcErr:=netip.ParseAddr(os.Getenv("WBD_PLAN024_NATIVE_VERIFIED_HOST_IP4"))
  // Runtime identities are only diagnostic here; the same exact guard
  // remains fail-closed. This is the real public product run, not a unit
  // fixture; a mismatched original route must never be silently replaced.
  // Genuine Windows2025+WSL2 full product SOURCE e75c37d proved that
  // GetIpForwardTable may return the Windows vEthernet OWN IPv4 as the
  // original underlay next hop for the Linux guest. Only treat that as
  // an on-link WSL guest route when SendARP also resolved the next hop
  // to the ORIGINAL Windows source MAC. The caller already verified
  // actual Linux eth0 IP/MAC and exact Windows ifindex/source via OS
  // readback; third-party proxy/gateway MACs MUST continue to fail.
  onLinkGuest:=guestIP==underlay.NextHop4
  verifiedHostSelfNextHop:=underlay.NextHop4==underlay.Source4&&
   ncfg.NextHopMAC==ncfg.SourceMAC
  source4Verified:=srcErr==nil&&sourceIP==underlay.Source4
  if !source4Verified&&srcErr==nil&&generation>1{
   // Reauthorize only on the actual selected OS source4 of this same
   // physical ifindex and already verified WSL guest. No cached source
   // or raw TLS packet can authorize a new route.
   if selected,liveErr:=m0WindowsSelectedPhysicalPath(o.ServerIP,o.AdapterAlias,o.OuterUplinkGUID);liveErr==nil&&
    m0WindowsVerifiedGuestSourceRebound(generation,sourceIP,underlay.Source4,underlay.InterfaceIndex,selected){
    source4Verified=true
    fmt.Printf("WBD_PLAN028_WINDOWS_VERIFIED_NATIVE_SOURCE4_REBOUND generation=%d ifindex=%d source4=%s source=os_selected_egress_only\n",
     generation,underlay.InterfaceIndex,underlay.Source4)
   }
  }
  // The CI fixture already OS-verified guest IP/MAC, selected host
  // source and same ifindex; third-party routes stay fail-closed.
  if os.Getenv("GITHUB_ACTIONS")=="true"&&
   os.Getenv("WBD_PLAN028_WSL_OWNED_SWITCH")=="1"&&
   parseErr==nil&&ipErr==nil&&srcErr==nil{
   if selected,e:=m0WindowsSelectedPhysicalPath(o.ServerIP,o.AdapterAlias,o.OuterUplinkGUID);e==nil{
    ownedGuestOnLink=m0WindowsVerifiedOwnedWSLRoute(true,generation,
     guestIP,o.ServerIP,sourceIP,underlay.Source4,underlay.InterfaceIndex,selected)||
     m0WindowsVerifiedOwnedWSLMTUShrink(true,
      os.Getenv("WBD_PLAN028_WSL_OWNED_MTU_ONLY")=="1",generation,
      guestIP,o.ServerIP,sourceIP,underlay.Source4,underlay.InterfaceIndex,selected)
   }
  }
  if parseErr!=nil||macErr!=nil||ipErr!=nil||srcErr!=nil||
   len(parsedMAC)!=6||uint32(idx)!=underlay.InterfaceIndex||
   guestIP!=o.ServerIP||(!onLinkGuest&&!verifiedHostSelfNextHop&&!ownedGuestOnLink)||
   !source4Verified{
    return fmt.Errorf("%w: refused unscoped Windows original physical guest MAC override verified_ifindex=%d original_ifindex=%d verified_guest=%s original_peer=%s original_next_hop=%s verified_source=%s original_source=%s verified_mac=%s parse_if=%v parse_mac=%v parse_guest=%v parse_source=%v",
     windowsclient.ErrN4NativeGuard,idx,underlay.InterfaceIndex,
     guestIP,o.ServerIP,underlay.NextHop4,sourceIP,underlay.Source4,
     guestMAC,parseErr,macErr,ipErr,srcErr)
  }
  var actual [6]byte
  copy(actual[:],parsedMAC)
  if actual==([6]byte{})||actual==ncfg.SourceMAC||actual[0]&1!=0{
   return fmt.Errorf("%w: real WSL guest unicast MAC invalid",windowsclient.ErrN4NativeGuard)
  }
  // Genuine SendARP may already return the correct Linux MAC after
  // Windows neighbor ownership changed. Both the previously proven
  // host-self defect and an already correct same-guest resolution are
  // acceptable. Any third, unverified Ethernet next hop remains denied.
  if ncfg.NextHopMAC!=ncfg.SourceMAC&&ncfg.NextHopMAC!=actual&&!ownedGuestOnLink{
   return fmt.Errorf("%w: original physical next-hop differs from verified WSL guest",windowsclient.ErrN4NativeGuard)
  }
  if verifiedHostSelfNextHop&&!onLinkGuest{
   fmt.Printf("WBD_PLAN024_NATIVE_WSL_GUEST_MAC_OVER_HOST_SELF_NEXTHOP_VERIFIED ifindex=%d guest=%s host_gateway=%s original_self_mac=%x\\n",idx,guestIP,underlay.NextHop4,ncfg.SourceMAC)
  }
  ncfg.NextHopMAC=actual
  fmt.Printf("WBD_PLAN024_NATIVE_ORIGINAL_NPCAP_NEXT_HOP_BOUND ifindex=%d guest_ip=%s mac=%s source=verified_WSL2_eth0\\n",idx,guestIP,guestMAC)
 }
 physicalPath:=windowsclient.PhysicalPath{InterfaceIndex:selected.ifindex}
 if !ipv6&&divert{physicalPath.NextHop4=selected.nextHop4
 }else if !ipv6{
  physicalPath,err=underlay.PhysicalPath()
  if err!=nil{return err}
  // Only a verified guest can correct the host-self next hop for /32.
  if guestMAC!=""&&(physicalPath.NextHop4==underlay.Source4||ownedGuestOnLink){
   physicalPath.NextHop4=o.ServerIP
   fmt.Printf("WBD_PLAN024_NATIVE_WSL_PUBLIC_OS_ROUTE_GUEST_NEXT_HOP scope=verified_guest_ethernet guest=%s ifindex=%d\n",o.ServerIP,physicalPath.InterfaceIndex)
  }
 }
 buildPlan:=func(cfg windowsclient.Config,peer netip.Addr,extra ...netip.Addr)(windowsclient.NetworkPlan,error){
  if divert{return windowsclient.BuildNativeDivertNetworkPlan(cfg,peer,divertIPv6Escape,extra...)}
  return windowsclient.BuildNativeOuterNetworkPlan(cfg,peer,extra...)
 }
 if o.Mode==m0WinModeGame2||o.Mode==m0WinModeGame4{
  planForGame:=func(verifiedLease netip.Prefix,inner uint32)(windowsclient.NetworkPlan,error){
   // H2139: ALL and disabled business split carry no Direct/Bypass
   // business destinations into the real Windows owned OS plan.
   // Protected TLS underlay, the one Tunnel DNS and WAL remain.
   var businessDirect,businessBypass []netip.Prefix
   if m0GameBusinessSplit(o){
    businessDirect=append([]netip.Prefix(nil),o.Direct4...)
    businessBypass=append([]netip.Prefix(nil),o.Bypass4...)
   }
   return buildPlan(windowsclient.Config{
    AdapterAlias:o.AdapterAlias,TunnelMTU:inner,
    Lease4:verifiedLease,Physical:physicalPath,
    DNSServers4:append([]netip.Addr(nil),o.DNSServers4...),
    Direct4:businessDirect,
    Bypass4:businessBypass,
    StatePath:o.StatePath,
   },o.ServerIP,o.DedicatedDNSCapture4...)
  }
  o.SourcePort=coldSourcePort
  return runM0NativeV4WindowsGame(ctx,o,ncfg,cold,physical,selected.ifindex,directSource,directIndex,planForGame,pathChanged,applied,nextDNS)
 }
 // Both explicit WinDivert and rotatable XDP keep the original logical
 // owner/Wintun across scheduled same-peer lane changes.
 normalMBB:=o.RotateMin>0
 openEndpoint:=faketcp.OpenXdpEndpoint
 if normalMBB{openEndpoint=faketcp.OpenXdpRotatableEndpoint}
 if divert{openEndpoint=faketcp.OpenDivertEndpoint}
 endpoint,available,err:=openEndpoint(filepath.Join(windowsExecutableDir(),"wbd_engine.dll"),selected.ifindex,ncfg)
 if err!=nil{return err}
 if !available{return fmt.Errorf("selected Windows carrier runtime entry missing from wbd_engine.dll: divert=%t",divert)}
 defer func(){if e:=endpoint.Close();e!=nil{result=errors.Join(result,m0WindowsOwnedStopResult(e))}}()
 flow:=faketcp.ClientFlow(ncfg.Flow)
 var seed [4]byte
 if _,err=rand.Read(seed[:]);err!=nil{return err}
 assoc,err:=faketcp.NewClientAssociation(flow,binary.BigEndian.Uint32(seed[:]),time.Second,
  func(seg faketcp.Segment)error{
   if seg.Flags&faketcp.FlagSYN!=0{
    if e:=m0WindowsVerifyColdSYN(seg,cold,generation,0);e!=nil{return e}
   }
   _,e:=endpoint.WriteSegment(1,seg)
   return e
  })
 if err!=nil{return err}
 defer assoc.Close()
 failure:=make(chan error,2)
 nativeFrames:=make(chan faketcp.Segment,64)
 // Closed exactly at the Go→Rust capture handoff; suppress expected Go
 // ErrNpcapClosed from the departing cold bootstrap reader.
 rustHandoff:=make(chan struct{})
 // Explicit local pre-auth carrier pressure, not WAN loss or authenticated success.
 var ingressLocalDrops atomic.Uint64
 var readers sync.WaitGroup
 readers.Add(1)
 go func(){
  defer readers.Done()
  for{
   seg,_,e:=endpoint.ReadSegment(1)
   if e!=nil{
    select{case <-rustHandoff:return;default:}
    select{case failure<-fmt.Errorf("native NPF ReadSegment failed: %w",e):default:}
    if assoc.State()!=faketcp.ClientAssociationDetached{assoc.Close()}
    return
   }
   if assoc.State()!=faketcp.ClientAssociationDetached{
    if seg.Flags&(faketcp.FlagSYN|faketcp.FlagACK)==(faketcp.FlagSYN|faketcp.FlagACK){
     if !m0WindowsPeerMSSValid(seg){
      select{case failure<-windowsclient.ErrN4NativeGuard:default:}
      assoc.Close()
      return
     }
     fmt.Printf("WBD_WINDOWS_PEER_SYNACK_MSS_V1 side=client generation=%d peer_advertised_mss=%d local_advertised_mss=%d\n",
      generation,seg.MSS,cold.AdvertisedSynMSS)
    }
    e=assoc.HandleSegment(seg,time.Now())
    if !errors.Is(e,faketcp.ErrClientDetached){
     if e==nil||errors.Is(e,faketcp.ErrClientHandshake)&&assoc.State()==faketcp.ClientAssociationSYNSent{continue}
     select{case failure<-e:default:}
     assoc.Close()
     return
    }
   }
   // Same detached cold handoff as Game: old TLS bytes only recover
   // their cumulative ACK, pure late TCP control is not a native failure.
   if handled,_:=assoc.RepeatGameColdFinalACK(&seg);handled{continue}
   if len(seg.Payload)==0{continue}
   select{case nativeFrames<-seg:default:ingressLocalDrops.Add(1)}

  }
 }()
 defer func(){
  if e:=endpoint.Close();e!=nil{result=errors.Join(result,m0WindowsOwnedStopResult(e))}
  readers.Wait()
 }()
 if err=assoc.Start(time.Now());err!=nil{return m0WindowsTagOriginalColdTransport(err)}
 ticker:=time.NewTicker(100*time.Millisecond)
 defer ticker.Stop()
 handshaked:=make(chan error,1)
 go func(){handshaked<-assoc.WaitEstablished(ctx)}()
 waitHandshake:
 for{
  select{
  case <-ctx.Done():return ctx.Err()
  case e:=<-failure:return fmt.Errorf("original V4 TCP bootstrap failed: %w",m0WindowsTagOriginalColdTransport(e))
  case e:=<-handshaked:
   if e!=nil{return m0WindowsTagOriginalColdTransport(e)}
   break waitHandshake
  case <-ticker.C:
   if _,e:=assoc.EmitRetransmitDue(time.Now());e!=nil{return m0WindowsTagOriginalColdTransport(e)}
  }
 }
 // Original pinned TLS handshake, protected credentials, exact
 // FakeTCP Detach and native Rust M1/M3 Commit: no synthetic cold key.
 var policy realityfront.AdmissionPolicy
 switch o.Mode{
 case m0WinModeNormal:
  policy,err=realityfront.PolicyForClientWithInitialAndCipher(
   1,"off",0,4,20,o.RecordCipher)
 case m0WinModeFixed:
  policy,err=realityfront.PolicyForClientWithInitialAndCipher(
   // Frozen Linux original-Go V3 carrier envelope uses fixed parity 4;
   // this is NOT W168 FEC2 Maximum profile 6. Native Rust FixedStream
   // independently selects profile6 under authenticated feature7.
   1,"fixed",4,4,20,o.RecordCipher)
 case m0WinModeAuto:
  policy,err=realityfront.PolicyForClientWithInitialAndCipher(
   1,"auto",0,4,20,o.RecordCipher)
 default:
  return windowsclient.ErrN4NativeGuard
 }
 if err!=nil{return err}
 // This same DLL has already passed the mode-capability gate. No TLS or
 // WFP mutation occurs until this pure cold result is accepted.
 recordOffer,err:=m0WindowsOuterColdRecordOffer(
  filepath.Join(windowsExecutableDir(),"wbd_engine.dll"),
  o.ConnectionMTU,physical,o.TunnelMTU,o.Mode,false,ipv6,
 )
 if err!=nil{return err}
 auth:=realityfront.ClientAdmissionConfig{
  TLS:realityfront.ClientConfig{ServerName:o.ServerName,
    RouteKey:append([]byte(nil),o.RouteKey...),VerifyServer:o.TLSVerifyServer,RootCAs:o.TrustedServerRoots,Timeout:15*time.Second},
  AutoLease:o.AutoLease,DesiredLanes:1,InstallationID:o.Installation[:],RequestedLease4:o.RequestedLease4,
  Username:o.Username,Password:o.Password,
  TunnelID:o.TunnelID[:],ClientLimit:recordOffer,
  LaneID:1,Policy:policy,
 }
 dll:=filepath.Join(windowsExecutableDir(),"wbd_engine.dll")
 if !filepath.IsAbs(dll){return windowsclient.ErrN4NativeGuard}
 // The SYN retransmission tick above used to STOP being consumed when
 // WaitEstablished succeeded. During original credential TLS the FakeTCP
 // sender can still have unacknowledged real ClientHello/admission bytes.
 // On a physically lossy 200ms path, a lost bootstrap payload otherwise
 // never gets RetransmitDue and the old 15s candidate deadline expires.
 // Drive the SAME original association/Sender, not another TCP stack,
 // while protected TLS runs. Stop/join before Rust Detach/native M3 takes
 // over the encrypted data path. Default TLS deadline stays 15s.
 coldPumpStop:=make(chan struct{})
 coldPumpDone:=make(chan struct{})
 coldPumpError:=make(chan error,1)
 var coldRetransmits uint32
 go func(){
  defer close(coldPumpDone)
  for{
   select{
   case <-ctx.Done():return
   case <-coldPumpStop:return
   case <-ticker.C:
    if assoc.State()!=faketcp.ClientAssociationEstablished{return}
    resent,e:=assoc.EmitRetransmitDue(time.Now())
    if e!=nil{
     select{case coldPumpError<-e:default:}
     assoc.Close() // Fail closed and unblock genuine TLS on kernel TX failure.
     return
    }
    if resent{coldRetransmits++}
   }
  }
 }()
 coldPumpStopped:=false
 stopColdPump:=func(){
  if !coldPumpStopped{
   close(coldPumpStop)
   <-coldPumpDone
   coldPumpStopped=true
  }
 }
 defer stopColdPump()
 // Validate Fixed profile BEFORE entering the protected TLS call; no
 // early-return path may leave the original cold retransmit pump alive.
 fixedProfilePlusOne:=uint8(0)
 if o.Mode==m0WinModeFixed{
  selected,profileErr:=m0WindowsV4Profile(o.FEC2Profile)
  if profileErr!=nil{return profileErr}
  fixedProfilePlusOne=uint8(selected)+1
 }
 paddingMode,paddingErr:=m0WindowsProtectedStartupPaddingValue(o.StartupPaddingMode)
 if paddingErr!=nil{return paddingErr}
 var owner *realityfront.V4WindowsAuthenticatedClientOwner
 var session *realityfront.V4ClientSession
 if o.Mode==m0WinModeNormal{
  owner,session,err=realityfront.V4WindowsEstablishOriginalClientOwnerWithQoS(ctx,dll,assoc,auth,o.QoS,paddingMode)
 }else{
  // Protected feature7 and the server's exact authenticated profile are
  // unchanged; this worker only retransmits original Go bootstrap segments.
  owner,session,err=realityfront.V4WindowsEstablishOriginalFEC2ClientOwnerWithQoS(ctx,dll,assoc,auth,fixedProfilePlusOne,o.QoS,paddingMode)
 }
 stopColdPump()
 fmt.Printf("WBD_WINDOWS_ORIGINAL_TLS_COLD_FAKETCP_RETRANSMIT copied=%d joined_before_Rust_M3=1 source=original_Go_Sender_RTO\n",coldRetransmits)
 select{
 case retryErr:=<-coldPumpError:
  var stopErr error
  if owner!=nil{
   stop,c:=context.WithTimeout(context.Background(),15*time.Second)
   stopErr=m0WindowsOwnedStopResult(owner.StopScopedOwner(stop))
   c()
  }
  return errors.Join(err,fmt.Errorf("original Windows cold TLS FakeTCP retransmit kernel failure: %w",retryErr),stopErr)
 default:
 }
 if err!=nil{return fmt.Errorf("original credential TLS→mode-specific native Rust V4 owner rejected: %w",
  m0WindowsTagOriginalColdTransport(err))}
 fmt.Printf("WBD_WINDOWS_ORIGINAL_GO_TLS_RECORD_CAP_AUTHENTICATED mode=%v requested_tun_mtu=%d client_record_offer=%d original_tls=1\n",o.Mode,o.TunnelMTU,auth.ClientLimit)
 // After TLS+Rust, either the same native product service assumes
 // full ownership or we retire Rust FIRST; never return GUI Applied
 // because the Wintun alias/process exists.
 var tun *windowsclient.TUN
 var nativePeer *m0WinRustNativePeer
 adopted:=false
 defer func(){
  if adopted{return} // Only product.Stop may release a live OS generation.
  if nativePeer!=nil&&(nativePeer.active||nativePeer.wintun!=nil){
   result=errors.Join(result,errM0WindowsOwnedStopIncomplete)
   return
  }
  stop,c:=context.WithTimeout(context.Background(),15*time.Second)
  defer c()
  e:=owner.StopScopedOwner(stop)
  if e==nil&&tun!=nil{e=tun.Close()}
  if e!=nil{result=errors.Join(result,m0WindowsOwnedStopResult(e))}
 }()
 if session==nil||session.Epoch==[16]byte{}{
  return windowsclient.ErrN4NativeGuard
 }
 // A protected server reply is the ONLY source of an automatic /32.
 // The manual path still pins the explicit OS lease. No unverified local
 // lease may ever reach the owned Wintun/WFP/route transaction.
 trustedLease,e:=session.AuthenticatedLeaseIPv4()
 if e!=nil{return fmt.Errorf("protected Windows lease readback: %w",e)}
 snapshot,e:=session.ColdSnapshot()
 if e!=nil||snapshot.Cipher()!=o.RecordCipher{
  return fmt.Errorf("%w: protected Windows per-client record cipher mismatch: %v",windowsclient.ErrN4NativeGuard,e)
 }
 // Both outer families use the authenticated peer's actual MSS and
 // negotiated record ceiling BEFORE creating/applying the owned Wintun.
 clientCap,serverCap:=snapshot.RecordLimits()
 o.TunnelMTU,e=m0WindowsAuthenticatedInnerMTU(o,cold,min(clientCap,serverCap),assoc)
 if e!=nil{return e}
 if o.AutoLease{
  assigned,parseErr:=netip.ParsePrefix(trustedLease)
  if parseErr!=nil||!assigned.IsValid()||!assigned.Addr().Is4()||
   assigned.Bits()!=32||assigned.Addr().IsUnspecified()||
   assigned.Addr().IsMulticast(){
   return fmt.Errorf("%w: server did not authenticate a usable auto IPv4 /32: %v",windowsclient.ErrN4NativeGuard,parseErr)
  }
  o.Lease4=assigned
 }else if trustedLease!=""&&trustedLease!=o.Lease4.String(){
  return fmt.Errorf("%w: server protected lease conflicts with configured manual Wintun /32",windowsclient.ErrN4NativeGuard)
 }
 fmt.Printf("WBD_WINDOWS_AUTHENTICATED_NETWORK_SELECTION mode=%v auto_lease=%t lease=%s cipher=%d source=original_TLS_Rust_snapshot\n",
  o.Mode,o.AutoLease,o.Lease4,snapshot.Cipher())
 tun,e=windowsclient.OpenTUN(o.AdapterAlias)
 if e!=nil{return e}
 // The sole typed product owns the exact Rust↔Wintun native hold,
 // instead of a separate pre-binding that could outlive OS WAL.
 // 029B business split-off owns no new Direct/bypass destinations.
 // Keep only protected underlay/TLS and the original Tunnel/DNS/WAL.
 // Old source-pinned 029 trial remains explicitly enabled in its scenario.
 businessSplit:=o.SplitEnable||
  (os.Getenv("GITHUB_ACTIONS")=="true"&&os.Getenv("WBD_PLAN029_NATIVE_V3_TRIAL")=="1")
 var businessDirect,businessBypass []netip.Prefix
 if businessSplit{
  businessDirect=append([]netip.Prefix(nil),o.Direct4...)
  businessBypass=append([]netip.Prefix(nil),o.Bypass4...)
 }
 plan,e:=buildPlan(windowsclient.Config{
  AdapterAlias:o.AdapterAlias,TunnelMTU:o.TunnelMTU,
  Lease4:o.Lease4,Physical:physicalPath,
  DNSServers4:append([]netip.Addr(nil),o.DNSServers4...),
  Direct4:businessDirect,Bypass4:businessBypass,
  StatePath:o.StatePath,
 },o.ServerIP,o.DedicatedDNSCapture4...)
 if e!=nil{return e}
 if plan.StatePath==""{return windowsclient.ErrN4NativeGuard}
 var transport m0NativeV4ProductPeer
 var tcpSynthetic netip.Addr
 var tcpDNSOnly bool
 {
  initial:=realityfront.FecV2Maximum
  autoStart:=realityfront.FecV2Strong
  autoPolicy:=realityfront.FecV2Conservative
  switch o.Mode{
  case m0WinModeNormal:
  case m0WinModeFixed:
   initial,e=m0WindowsV4Profile(o.FEC2Profile)
  case m0WinModeAuto:
   autoStart,e=m0WindowsV4Profile(o.FEC2AutoStartProfile)
   initial=autoStart
   if o.FEC2AutoPolicy=="aggressive"{
    autoPolicy=realityfront.FecV2Aggressive
    if initial<realityfront.FecV2Maximum{initial++}
   }
  default:return windowsclient.ErrN4NativeGuard
  }
  if e!=nil{return e}
  nativePeer=newM0WinRustNativePeer(owner,endpoint,ncfg,flow,
   nativeFrames,rustHandoff,&readers,o.Mode,initial,autoStart,autoPolicy)
  if normalMBB{nativePeer.rotationCurrent=owner;nativePeer.rotationSession=session;nativePeer.rotationGeneration=generation}
  nativePeer.healthInterval=o.HealthIntervalSeconds
  nativePeer.healthDead=o.HealthDeadSeconds
  nativePeer.healthDormant=o.HealthDormantSeconds
  nativePeer.disableOuterRepair=o.DisableOuterRepair
  // PLAN029 cold source: explicit saved opt-in OR source-locked CI trial.
  // Actual signed driver/OS/owner receipt below determines Applied/Ready.
  trial,e:=m0Plan029RealIPCold(o,directSource,
   directIndex,o.Lease4.Addr(),o.TunnelMTU,session.Epoch)
  if e!=nil{return fmt.Errorf("PLAN029 original Go cold V3 rejected: %w",e)}
  if trial!=nil{
   nativePeer.plan029Cold=trial
   tcpDNSOnly=true
   if trial.TCPSynthetic4!=[4]byte{}{tcpSynthetic=netip.AddrFrom4(trial.TCPSynthetic4)}
   fmt.Printf("WBD_PLAN029B_V3_COLD_EFFECTIVE route_mode=%d requested_route_mode=%s business_split=%t cn_domain_fakeip=%t direct_dns=%v tunnel_dns=%v cn_rows=%d domain_bytes=%d inner_mtu=%d single_original_owner=1 readiness=AWAIT_REAL_OS_RUST_RECEIPT\\n",
    trial.RouteMode,o.RouteMode,trial.RouteMode!=0,false,
    trial.DirectDNS,trial.TunnelDNS,len(trial.CN),len(trial.Domains),trial.InnerMTU)
  }
  transport=nativePeer
 }
 var product *windowsownerlease.OriginalTLSNativeProductSession
 if tcpSynthetic.IsValid(){
  product,e=windowsownerlease.PrepareOriginalTLSNativeProductWithSyntheticTCP(
   ctx,owner,tun,plan,o.Installation,session.Epoch,transport,
   tcpSynthetic,cold.EffectiveOuterIPMTU,o.TunnelMTU)
 }else{
  product,e=windowsownerlease.PrepareOriginalTLSNativeProduct(
   ctx,owner,tun,plan,o.Installation,session.Epoch,transport,
   cold.EffectiveOuterIPMTU,o.TunnelMTU)
 }
 if e!=nil{return e}
 adopted=true
 cleanup:=func()error{
  stop,c:=context.WithTimeout(context.Background(),60*time.Second)
  defer c()
  if err:=product.Stop(stop);err!=nil{return m0WindowsOwnedStopResult(err)}
  return m0WindowsOwnedStopResult(tun.Close())
 }
 // PLAN021 explicit user authorization: exact-source GitHub Actions
 // functional PASS admits opt-in --native-v4-product NETWORK TRIALS.
 // The old frozen N4NativeNetworkReady is an unconditional V3 product
 // barrier and cannot decide whether this V4 product's real per-session
 // original TLS/Rust/Wintun/WFP/route WAL owner is valid. Do not call it.
 // This is NOT an Applied grant: Apply/LiveReceipt/Stop remain the sole
 // native generation/OS/crypto authorities, and an unsupported WFP, /1
 // route, bad owner or failed packet remains a real error and retained WAL.
 receipt,e:=product.Apply(ctx)
 if e!=nil{return errors.Join(e,cleanup())}
 if !receipt.AllNativeOSApplied{return errors.Join(windowsclient.ErrN4NativeGuard,cleanup())}
 if divert{
  latest,e:=m0WindowsSelectedPhysicalPath(o.ServerIP,o.AdapterAlias,o.OuterUplinkGUID)
  if e!=nil||latest!=selected{return errors.Join(fmt.Errorf("WinDivert physical route changed after owned Apply: %v",e),windowsclient.ErrN4NativeGuard,cleanup())}
 }
 observed,e:=product.LiveReceipt(ctx)
 if e!=nil||!observed.AllNativeOSApplied{
  return errors.Join(e,windowsclient.ErrN4NativeGuard,cleanup())
 }
 // The five-stage OS/WAL receipt alone has no numeric inner MTU. Before
 // publishing READY, run the existing current-generation native MTU CAS
 // inspection and demand equality to the Rust-derived Wintun plan.
 // This read occurs only on cold activation (and existing low-frequency
 // drift checks), never on the packet/FFI hot path.
 actualInner,e:=product.RuntimeMTU(ctx)
 if e!=nil||actualInner!=o.TunnelMTU{
  return errors.Join(fmt.Errorf("Windows owned Wintun OS MTU not applied planned=%d inspected=%d: %w",
   o.TunnelMTU,actualInner,windowsclient.ErrN4NativeGuard),e,cleanup())
 }
 fmt.Printf("WBD_WINDOWS_INNER_OS_MTU_APPLIED_V1 planned=%d applied=%d outer_config=%d\n",
  o.TunnelMTU,actualInner,o.ConnectionMTU)
 // If the OS path changed during cold TLS/WFP Apply, do not announce a
 // stale generation as Ready; Stop it before this caller re-authenticates.
 select{
 case <-pathChanged:return errors.Join(errM0WindowsPhysicalPathChanged,cleanup())
 default:
 }
 if tcpSynthetic.IsValid(){
  // A cold-only, authenticated same-Rust-owner transition after actual
  // four-stage Win32 Applied. Do not publish TCP Ready from source proof.
  port,tcpErr:=owner.Plan029PrepareNativeTCPAfterOSApply(ctx)
  if tcpErr!=nil{return errors.Join(fmt.Errorf("PLAN029 post-Apply TCP PREPARE: %w",tcpErr),cleanup())}
  if tcpErr=product.Plan029ArmOwnedDirectTCP(ctx,port);tcpErr!=nil{
   return errors.Join(fmt.Errorf("PLAN029 exact owned Defender Allow: %w",tcpErr),cleanup())
  }
  if tcpErr=owner.Plan029EnableNativeTCPAfterDefender(ctx,port);tcpErr!=nil{
   return errors.Join(fmt.Errorf("PLAN029 Rust TCP ENABLE: %w",tcpErr),cleanup())
  }
  if tcpDNSOnly{
   fmt.Printf("WBD_PLAN029B_PUBLIC_DNS_TCP_ONLY_ENABLED_COLD port=%d synthetic=%s direct_business_nat=0 exact_owned_allow=1 product_e2e=NOT_RUN\n",port,tcpSynthetic)
  }else{
   fmt.Printf("WBD_PLAN029_NATIVE_DIRECT_TCP_ENABLED_COLD port=%d synthetic=%s exact_owned_allow=1 product_e2e=NOT_RUN\n",port,tcpSynthetic)
  }
  select{
  case <-pathChanged:return errors.Join(errM0WindowsPhysicalPathChanged,cleanup())
  default:
  }
 }
 fmt.Println("WBD_WINDOWS_NATIVE_APPLIED_V1 original_tls=1 rust_m3=1 signed_wintun=1 os_wal=1")
 // Native OS readback and original Rust M3 peer first+reverse proved.
 fmt.Println("WBD_WINDOWS_OS_APPLIED")
 fmt.Println("WBD_WINDOWS_CLIENT_READY")
 if applied!=nil{*applied=true}
 if o.reconnectReady!=nil{o.reconnectReady()}
 // Read-only producer counters are emitted at 1 Hz (never per packet)
 // for isolated Windows sustained harness accounting. They do not grant
 // application goodput, CPU/RSS, WFP or product OS receipt.
 // The expensive Go heap/GC JSON telemetry is a test diagnostic, not a
 // production steady heartbeat. A quiet product only checks OS MTU/owner
 // effective state at a coarse cold-control interval.
 diagnostic:=os.Getenv("GITHUB_ACTIONS")=="true"||
  os.Getenv("WBD_NATIVE_TELEMETRY")=="1"
 interval:=30*time.Second
 if diagnostic{interval=time.Second}
 metricsTicker:=time.NewTicker(interval)
 defer metricsTicker.Stop()
 // Low-frequency live GUI status, independent of optional heavy debug JSON.
 // This invokes the existing Rust readback (not a DATA packet callback).
 qualityTicker:=time.NewTicker(2*time.Second)
 defer qualityTicker.Stop()
 rotation,stopRotation:=m0WindowsArmRotation(o)
 defer func(){stopRotation()}()
 var retireTimer *time.Timer
 var retireCh <-chan time.Time
 defer func(){if retireTimer!=nil{retireTimer.Stop()}}()
 var retireUntil time.Time
 var mbb *m0WinRustNativePeer
 if normalMBB{mbb=transport.(*m0WinRustNativePeer)}
 var runtimeErr error
 scheduledDNSFailures:=0
waitNative:
 for{
  select{
  case <-ctx.Done():break waitNative
  case <-rotation:
   if ctx.Err()!=nil{break waitNative}
   if mbb!=nil{
    fmt.Printf("WBD_WINDOWS_TIMER_ROTATION_DUE scope=normal_mbb unix_ms=%d\n",time.Now().UnixMilli())
    if mbb.rotationRetiring!=nil{
     // Never launch a third incarnation before exact old RX retirement.
     rotation=nil;continue
    }
    // WinDivert hostname preflight runs before B is opened; a transient
    // DNS failure must keep the original A owner and native/WAL state.
    // A genuinely different peer cannot satisfy same-path MBB authority.
    if divert&&o.ServerHost!=""{
     if e:=m0WindowsPrepareScheduledDNS(ctx,o,nextDNS,m0WindowsResolveConfiguredPeer);e!=nil{
      if ctx.Err()!=nil{break waitNative}
      scheduledDNSFailures++
      stopRotation();rotation,stopRotation=m0WindowsScheduledDNSRetry(o,scheduledDNSFailures,e)
      continue
     }
     scheduledDNSFailures=0
     if nextDNS.result.Selected!=o.ServerIP{
      fmt.Printf("WBD_WINDOWS_TIMER_ROTATION_PEER_CHANGE scope=full_generation old=%s selected=%s prepared=1 unix_ms=%d\n",o.ServerIP,nextDNS.result.Selected,time.Now().UnixMilli())
      runtimeErr=m0WindowsTimedRotationDue()
      break waitNative
     }
     // The result was used only to validate the current same-peer path.
     // Never hand an old DNS preflight to a later unrelated generation.
     *nextDNS=m0WindowsPreparedDNS{}
    }
    grace,fatal,turnErr:=mbb.rotateNormal(ctx,o,auth,paddingMode,physical,cold)
    if turnErr!=nil{
     fmt.Printf("WBD_WINDOWS_NORMAL_MBB_CANDIDATE_FAILED fatal=%t error=%v\n",fatal,turnErr)
     if fatal{runtimeErr=turnErr;break waitNative}
    }else{
     retireTimer=time.NewTimer(grace);retireCh=retireTimer.C
     // An idle B may not have an application packet during grace. Wait
     // for genuine authenticated B RX after a positive B TX; existing
     // health failure remains the upper bound, never claim retirement early.
     proofWait:=5*time.Second
     if divert{
      proofWait=time.Duration(mbb.effectiveHealth.DeadSeconds)*time.Second
      if proofWait<5*time.Second{proofWait=5*time.Second}
     }
     retireUntil=time.Now().Add(grace+proofWait)
    }
    stopRotation();rotation,stopRotation=m0WindowsArmRotation(o)
    continue
   }
   // Only the destructive planned full-generation renewal needs DNS
   // preflight; the existing XDP same-peer hot turn does not acquire DNS/XDP.
   if e:=m0WindowsPrepareScheduledDNS(ctx,o,nextDNS,m0WindowsResolveConfiguredPeer);e!=nil{
    if ctx.Err()!=nil{break waitNative}
    scheduledDNSFailures++
    stopRotation();rotation,stopRotation=m0WindowsScheduledDNSRetry(o,scheduledDNSFailures,e)
    continue
   }
   runtimeErr=m0WindowsTimedRotationDue()
   break waitNative
  case <-retireCh:
   if ctx.Err()!=nil{break waitNative}
   done,retireErr:=mbb.retireNormal(ctx)
   if retireErr!=nil||(!done&&time.Now().After(retireUntil)){
    runtimeErr=errors.Join(retireErr,fmt.Errorf("Normal old RX retirement incomplete"));break waitNative
   }
   if !done{retireTimer.Reset(100*time.Millisecond);continue}
   retireCh=nil
   if rotation==nil{rotation,stopRotation=m0WindowsArmRotation(o)}
  case <-pathChanged:
   runtimeErr=errM0WindowsPhysicalPathChanged
   break waitNative
  case runtimeErr=<-failure:runtimeErr=fmt.Errorf("native NPF reader: %w",runtimeErr);break waitNative
  case runtimeErr=<-transport.Errors():runtimeErr=fmt.Errorf("native original Rust peer worker: %w",runtimeErr);break waitNative
  case requested:=<-autoOperatorRequests:
   state,changeErr:=transport.RequestAutoStartProfile(requested)
   if changeErr!=nil{
    fmt.Printf("WBD_WINDOWS_AUTO_REVISION_REJECTED profile=%d reason=%v\n",requested,changeErr)
   }else{
    fmt.Printf("WBD_WINDOWS_AUTO_REVISION_REQUESTED_NOT_APPLIED revision=%d profile=%d\n",
     state.RequestedRevision,state.Desired)
   }
  case <-qualityTicker.C:
   if ctx.Err()!=nil{break waitNative}
   e:=transport.RefreshEffective(ctx)
   if ctx.Err()!=nil{break waitNative}
   if e!=nil{
    runtimeErr=fmt.Errorf("native GUI quality owner readback: %w",e)
    break waitNative
   }
   sample:=transport.Stats()
   installed:=false
   if p,ok:=transport.(*m0WinRustNativePeer);ok{installed=p.fixedInstalledReported}
   tx,rx:=m0WindowsQualityStatuses(o.Mode,o.FEC2Profile,installed,sample)
   m0WindowsPrintQualityNativeV2(tx,rx,sample)
  case <-metricsTicker.C:
   if ctx.Err()!=nil{break waitNative}
   actualMTU,mtuErr:=product.RuntimeMTU(ctx)
   if ctx.Err()!=nil{break waitNative}
   if drift:=m0WindowsRuntimeMTUDrift(ctx,o.TunnelMTU,actualMTU,mtuErr);drift!=nil{
    runtimeErr=drift
    break waitNative
   }
   readErr:=transport.RefreshEffective(ctx)
   if ctx.Err()!=nil{break waitNative}
   if readErr!=nil{
    runtimeErr=fmt.Errorf("original Rust M2 effective readback: %w",readErr)
    break waitNative
   }
   if !diagnostic{continue}
   metrics:=transport.Stats()
   // Precisely one Go runtime heap/GC snapshot per second only when
   // opt-in telemetry is enabled. These
   // counters DO NOT represent Rust DLL or kernel allocator activity:
   // the same original Windows EXE process CPU/RSS is sampled separately.
   var goHeap runtime.MemStats
   runtime.ReadMemStats(&goHeap)
   metrics.GoHeapAllocBytes=goHeap.HeapAlloc
   metrics.GoHeapObjects=goHeap.HeapObjects
   metrics.GoMallocsTotal=goHeap.Mallocs
   metrics.GoNumGC=goHeap.NumGC
   metrics.NPFIngressLocalDrops=ingressLocalDrops.Load()
   if line,mErr:=json.Marshal(metrics);mErr==nil{
    fmt.Println("WBD_WINDOWS_NATIVE_PACKET_TELEMETRY "+string(line))
   }
  }
 }
 if runtimeErr!=nil&&runtimeErr!=errM0WindowsTimedRotation{
  metrics:=transport.Stats()
  metrics.NPFIngressLocalDrops=ingressLocalDrops.Load()
  if snapshot,marshalErr:=json.Marshal(metrics);marshalErr==nil{
   fmt.Println("WBD_WINDOWS_NATIVE_FAILURE_SOURCE "+runtimeErr.Error()+" stats="+string(snapshot))
  }else{fmt.Println("WBD_WINDOWS_NATIVE_FAILURE_SOURCE "+runtimeErr.Error())}
 }
 stopErr:=cleanup()
 if stopErr!=nil{
  return fmt.Errorf("native owned Stop failed after %v: %w",runtimeErr,stopErr)
 }
 fmt.Println("WBD_WINDOWS_NATIVE_DISCONNECTED_V1 wal_restored=1 rust_stopped=1")
 return runtimeErr
}


// H2224: the GUI receives a bounded read-only STATUS from the SAME Rust owner.
// It never infers S2C adaptive FEC from C2S, or absence of a sample as zero loss.
func m0WindowsQualityProfileName(n int)string{
 switch n{
 case 0:return "light"
 case 1:return "mild"
 case 2:return "medium"
 case 3:return "balanced"
 case 4:return "high"
 case 5:return "strong"
 case 6:return "maximum"
 }
 return "unknown"
}
func m0WindowsQualityStatuses(mode m0WindowsV4Mode,
 selected string,installed bool,s m0NativeV4PacketStats)(tx,rx string){
 switch mode {
 case m0WinModeNormal:
  return "off","off"
 case m0WinModeFixed:
  switch selected {
  case "light","mild","medium","balanced","high","strong","maximum":
   if installed{return "applied-"+selected,"negotiated-"+selected}
   return "pending","negotiated-"+selected
  }
  return "unknown","unknown"
 case m0WinModeAuto:
  if s.AutoPending{return "pending","unknown"}
  if s.AutoAppliedRevision==0||s.AutoPolicyError!=""{
   return "unknown","unknown"
  }
  return "applied-"+m0WindowsQualityProfileName(int(s.AutoDesiredProfile)),"unknown"
 default:
  return "unknown","unknown"
 }
}
// Preserve the existing Game and legacy call contract. Game never adopts
// Normal/Auto's low-frequency Quality sampler or M2-derived liveness.
func m0WindowsPrintQualityV2(tx,rx string,txCopied,rxDelivered uint64){
 m0WindowsPrintQualityNativeV2(tx,rx,m0NativeV4PacketStats{
  TxPackets:txCopied,RxFirstDelivered:rxDelivered,
 })
}
func m0WindowsPrintQualityNativeV2(tx,rx string,s m0NativeV4PacketStats){
 rtt,loss,source:="unknown","unknown","none"
 if s.Mode==m0WinModeAuto&&s.LowRateQualityValid{
  rtt=fmt.Sprintf("%d",s.LowRateApproxRTTMS)
  loss=fmt.Sprintf("%d.%d",
   s.LowRateLossUpperTenthsPct/10,s.LowRateLossUpperTenthsPct%10)
  source="authenticated-lowrate-quality"
 }
 fmt.Printf("WBD_CLIENT_QUALITY_V2 rtt_ms=%s loss_pct=%s tx_ipv4=%d rx_ipv4=%d fec_c2s=%s fec_s2c=%s quality_source=%s\n",
  rtt,loss,s.TxPackets,s.RxFirstDelivered,tx,rx,source)
}

func m0WindowsV4Profile(name string)(realityfront.FecV2Profile,error){
 switch name{
 case "light":return realityfront.FecV2Light,nil
 case "mild":return realityfront.FecV2Mild,nil
 case "medium":return realityfront.FecV2Medium,nil
 case "balanced":return realityfront.FecV2Balanced,nil
 case "high":return realityfront.FecV2High,nil
 case "strong":return realityfront.FecV2Strong,nil
 case "maximum":return realityfront.FecV2Maximum,nil
 default:return 0,fmt.Errorf("unsupported original Linux FEC2 profile %q",name)
 }
}

// One cold Normal candidate on the original live native workers. This is
// the original SYN/RTO/TLS machinery, not another data-plane implementation.
// A true OS path event cancels ctx via the existing generation supervisor.
func(p *m0WinRustNativePeer) rotateNormal(ctx context.Context,o m0NativeV4Options,
 auth realityfront.ClientAdmissionConfig,padding uint8,physical uint32,cold m0RustColdBudgetOutput,
)(grace time.Duration,fatal bool,err error){
 if p.rotationCurrent==nil||p.rotationSession==nil||p.rotationRetiring!=nil||p.rotationStaged!=nil{
  return 0,true,windowsclient.ErrN4NativeGuard
 }
 turn,cancel:=context.WithTimeout(ctx,m0WindowsLaneTurnBudget);defer cancel()
 ordinal,e:=m0WindowsReserveColdTupleOrdinal(o.StatePath);if e!=nil{return 0,false,e}
 port,e:=m0WindowsOriginalColdClientPort(o.SourcePort,ordinal);if e!=nil{return 0,false,e}
 cfg:=p.cfg;cfg.Flow.LocalPort=port
 gen:=p.rotationGeneration+1
 reason:=m0WindowsBudgetReason(o,physical)
 fmt.Printf("WBD_WINDOWS_COLD_MSS_BUDGET_V1 side=client generation=%d mode=%v configured_outer_mtu=%d physical_outer_mtu=%d effective_outer_mtu=%d local_advertised_mss=%d inner_mtu_planned=%d limiting_reason=%s source=RUST_V1_REAL_OS\n",
  gen,o.Mode,o.ConnectionMTU,physical,cold.EffectiveOuterIPMTU,cold.AdvertisedSynMSS,o.TunnelMTU,reason)
 fmt.Printf("WBD_WINDOWS_COLD_TLS_CLIENT_PORT generation=%d configured_port=%d source_port=%d original_peer_port=%d same_ip_reauth_safe_tuple=true lanes=1\n",
  gen,o.SourcePort,port,o.ServerPort)
 transport,e:=p.owner.BeginNativeNormalCandidate(turn,cfg,m0WindowsDivertSelected());if e!=nil{return 0,false,e}
 // Close a pre-stage candidate before stopping its owner. An ambiguous
 // post-stage promotion retains both owners until the exact product Stop.
 var readers sync.WaitGroup
 var handoffClosed bool
 handoff:=make(chan struct{})
 closeHandoff:=func(){if !handoffClosed{close(handoff);handoffClosed=true}}
 var transferred bool
 defer func(){
  closeHandoff()
  if !transferred&&!fatal{
   if e:=transport.Close();e!=nil{fatal=true;err=errors.Join(err,e)}
  }
  readers.Wait()
  if !transferred&&!fatal&&p.rotationStaged!=nil{
   stop,c:=context.WithTimeout(context.Background(),15*time.Second)
   e:=p.rotationStaged.StopScopedOwner(stop);c()
   if e!=nil{fatal=true;err=errors.Join(err,e)}else{p.rotationStaged=nil}
  }
 }()
 var seed [4]byte
 if _,e=rand.Read(seed[:]);e!=nil{return 0,false,e}
 flow:=faketcp.ClientFlow(cfg.Flow)
 assoc,e:=faketcp.NewClientAssociation(flow,binary.BigEndian.Uint32(seed[:]),time.Second,
  func(seg faketcp.Segment)error{
   if seg.Flags&faketcp.FlagSYN!=0{
    if e:=m0WindowsVerifyColdSYN(seg,cold,gen,0);e!=nil{return e}
   }
   return transport.WriteSegment(seg)
  })
 if e!=nil{return 0,false,e}
 defer assoc.Close()
 failure:=make(chan error,1);early:=make(chan faketcp.Segment,64)
 readers.Add(1)
 go func(){
  defer readers.Done()
  fail:=func(e error){select{case failure<-e:default:};assoc.Close()}
  for{
   if assoc.State()==faketcp.ClientAssociationDetached{return}
   seg,e:=transport.ReadSegment()
   if e!=nil{select{case <-handoff:return;default:};fail(e);return}
   if assoc.State()!=faketcp.ClientAssociationDetached{
    if seg.Flags&(faketcp.FlagSYN|faketcp.FlagACK)==(faketcp.FlagSYN|faketcp.FlagACK){
     if !m0WindowsPeerMSSValid(seg){fail(windowsclient.ErrN4NativeGuard);return}
     fmt.Printf("WBD_WINDOWS_PEER_SYNACK_MSS_V1 side=client generation=%d peer_advertised_mss=%d local_advertised_mss=%d\n",gen,seg.MSS,cold.AdvertisedSynMSS)
    }
    e=assoc.HandleSegment(seg,time.Now())
    if !errors.Is(e,faketcp.ErrClientDetached){
     if e==nil||errors.Is(e,faketcp.ErrClientHandshake)&&assoc.State()==faketcp.ClientAssociationSYNSent{continue}
     fail(e);return
    }
   }
   if handled,_:=assoc.RepeatGameColdFinalACK(&seg);handled{return}
   if len(seg.Payload)>0{select{case early<-seg:default:fail(fmt.Errorf("Normal cold early queue full"))}}
   return
  }
 }()
 if e=assoc.Start(time.Now());e!=nil{return 0,false,e}
 tick:=time.NewTicker(100*time.Millisecond);defer tick.Stop()
 established:=make(chan error,1);go func(){established<-assoc.WaitEstablished(turn)}()
 waitSyn:
 for{select{
  case <-turn.Done():return 0,false,turn.Err()
  case e:=<-failure:return 0,false,e
  case e:=<-established:if e!=nil{return 0,false,e};break waitSyn
  case <-tick.C:if _,e:=assoc.EmitRetransmitDue(time.Now());e!=nil{return 0,false,e}
 }}
 pumpStop,pumpDone:=make(chan struct{}),make(chan struct{})
 go func(){
  defer close(pumpDone)
  for{select{
   case <-turn.Done():return
   case <-pumpStop:return
   case <-tick.C:
    if assoc.State()!=faketcp.ClientAssociationEstablished{return}
    if _,e:=assoc.EmitRetransmitDue(time.Now());e!=nil{
     select{case failure<-e:default:};assoc.Close();return
    }
  }}
 }()
 auth.TLS.Timeout=m0WindowsLaneTLSBudget
 next,session,e:=p.rotationCurrent.PrepareOriginalNormalSuccessor(turn,assoc,auth,p.rotationSession,padding)
 close(pumpStop);<-pumpDone
 if e!=nil{return 0,false,e}
 p.rotationStaged=next
 select{case e:=<-failure:return 0,false,e;default:}
 if e=next.ArmBoundOriginalM2(turn);e!=nil{return 0,false,e}
 if _,e=next.SetBoundOriginalOuterRepair(turn,!p.disableOuterRepair);e!=nil{return 0,false,e}
 if _,e=next.SetBoundNativeHealthPolicy(turn,p.effectiveHealth.IntervalSeconds,p.effectiveHealth.DeadSeconds,p.effectiveHealth.DormantSeconds);e!=nil{return 0,false,e}
 if p.mode==m0WinModeFixed||p.mode==m0WinModeAuto{
  // Same original FEC2 cold installation as the first lane. A new
  // incarnation owns new PN/RS blocks and new path quality observations.
  initial:=p.initialProfile
  if e=next.SelectBoundOriginalFEC2Initial(turn,initial);e!=nil{return 0,false,e}
 }
 effective,e:=next.ReadBoundOriginalM2Effective(turn)
 if e!=nil||effective.PathMTU!=p.effective.PathMTU||effective.BusinessIPv4MTU!=p.effective.BusinessIPv4MTU{
  return 0,false,errors.Join(e,windowsclient.ErrN4NativeGuard)
 }
 closeHandoff()
 if e=transport.TakeNative();e!=nil{return 0,false,e}
 readers.Wait()
 // Stage installs B RX while A continues TX. The original server cold
 // Commit proves B; client B Health is emitted only at native TX handoff.
 if e=p.owner.StageNativeNormalCandidate(turn,next,transport);e!=nil{return 0,false,e}
 for len(early)>0{
  seg:=<-early
  if e=p.owner.NativeNormalCandidateEarly(turn,port,seg.Seq,seg.Payload);e!=nil{return 0,false,e}
 }
 proof,stopProof:=context.WithTimeout(turn,m0WindowsLaneProofBudget);defer stopProof()
 check:=time.NewTicker(25*time.Millisecond);defer check.Stop()
 for{
  ready,e:=p.owner.NativeNormalCandidateReady(proof,port)
  if e!=nil{return 0,false,e}
  if ready{break}
  select{case <-proof.Done():return 0,false,proof.Err();case <-check.C:}
 }
 grace=m0WindowsRotationDelay(10*time.Second,20*time.Second)
 // From TX publication B can authorize remote retirement of A.
 fatal=true
 if e=p.owner.PromoteNativeNormalCandidate(turn,port,grace);e!=nil{return 0,true,e}
 transferred=true
 p.rotationRetiring=p.rotationCurrent;p.rotationCurrent=next
 p.rotationSession=session;p.rotationStaged=nil;p.rotationGeneration=gen
 p.effective=effective
 p.lowRateHavePrev=false;p.lowRateLastGood=time.Time{}
 p.fixedInstalledReported=false;p.fixedMatureReported=false
 fmt.Printf("WBD_WINDOWS_NORMAL_MBB_GENERATION_READY generation=%d local_port=%d grace_ms=%d unix_ms=%d original_tls=1 authenticated_candidate_rx=1 same_wintun=1\n",gen,port,grace.Milliseconds(),time.Now().UnixMilli())
 return grace,false,nil
}
func(p *m0WinRustNativePeer) retireNormal(ctx context.Context)(bool,error){
 old:=p.rotationRetiring
 if old==nil{return true,nil}
 done,e:=p.owner.NativeNormalRetired(ctx,old)
 if e!=nil||!done{return done,e}
 if old!=p.owner{
  stop,cancel:=context.WithTimeout(context.Background(),15*time.Second);defer cancel()
  if e=old.StopScopedOwner(stop);e!=nil{return false,e}
 }
 p.rotationRetiring=nil
 fmt.Printf("WBD_WINDOWS_NORMAL_MBB_OLD_EXACT_STOP generation=%d os_anchor_retained=%t native_rx_joined=1 unix_ms=%d\n",
  p.rotationGeneration-1,old==p.owner,time.Now().UnixMilli())
 return true,nil
}

func m0WindowsBudgetReason(o m0NativeV4Options,physical uint32)string{
 family:="ipv4"
 if o.ServerIP.Is6(){family="ipv6"}
 if physical<o.ConnectionMTU{return "physical_interface_"+family}
 return "configured_outer_"+family
}
func m0WindowsPeerMSSValid(seg faketcp.Segment)bool{
 if seg.IsIPv6(){return seg.MSSSet&&seg.MSS>=1220&&seg.MSS<=1440}
 return seg.MSSSet&&seg.MSS>=536&&seg.MSS<=1460
}
// Validate the bytes actually emitted by the shared original handshake
// codec. The option starts after 40/60 bytes, not after the Ethernet header.
func m0WindowsVerifyColdSYN(seg faketcp.Segment,cold m0RustColdBudgetOutput,generation uint64,lane int)error{
 wire:=faketcp.MarshalSegment(seg,1,faketcp.PacketPersonaWindows11)
 decoded,err:=faketcp.ParseOuterTCP(wire)
 if err!=nil||!decoded.MSSSet||decoded.MSS!=uint16(cold.AdvertisedSynMSS){
  return windowsclient.ErrN4NativeGuard
 }
 at:=40;if seg.IsIPv6(){at=60}
 if lane==0{
  fmt.Printf("WBD_WINDOWS_ACTUAL_SYN_MSS_V1 side=client generation=%d local_advertised_mss=%d tcp_option_bytes=%x\n",generation,decoded.MSS,wire[at:at+4])
 }else{
  fmt.Printf("WBD_WINDOWS_GAME_ACTUAL_SYN_MSS_V1 side=client lane=%d local_advertised_mss=%d tcp_option_bytes=%x\n",lane-1,decoded.MSS,wire[at:at+4])
 }
 return nil
}
