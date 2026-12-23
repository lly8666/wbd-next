//go:build windows && wbd_v4_embedded_go
package main

// PLAN029: original Go cold CN/LAN/direct4/DNS snapshot for Rust V3 trial.
// Never per-DATA Go dispatch or Windows route-per-CIDR installation.
import (
 "crypto/sha256"
 "errors"
 "net/netip"
 "os"
 "path/filepath"
 "github.com/lly8666/wobuzhidao/internal/realityfront"
 "github.com/lly8666/wobuzhidao/internal/splitroute"
)
var errM0Plan029Cold=errors.New("plan029: cold split source rejected")
const m0Plan029MaxPrefixRows=32768
func m0Plan029Rows(pp []netip.Prefix)([]realityfront.V4WindowsColdCIDR,error){
 if len(pp)>m0Plan029MaxPrefixRows{return nil,errM0Plan029Cold}
 out:=make([]realityfront.V4WindowsColdCIDR,0,len(pp))
 for _,p:=range pp{
  if !p.IsValid()||!p.Addr().Is4()||p.Bits()<0||p.Bits()>32{return nil,errM0Plan029Cold}
  out=append(out,realityfront.V4WindowsColdCIDR{
   Network:p.Masked().Addr().As4(),Bits:uint8(p.Bits())})
 }
 return out,nil
}
func m0Plan029ColdSource(o m0NativeV4Options,physical netip.Addr,
 physicalIndex uint32,lease netip.Addr,innerMTU uint32,domainRules []byte,
)(realityfront.V4WindowsColdSplitConfig,error){
 var empty realityfront.V4WindowsColdSplitConfig
 if os.Getenv("WBD_PRIVATE_PEER_TCP")=="1"&&!netip.MustParsePrefix("10.66.0.0/15").Contains(lease){
  return empty,errors.New("private peer TCP needs an authenticated address inside 10.66.0.0/15")
 }
 directDNS:=o.DirectDNS4
 if o.CNDomainDirect&&o.CNSystemDNS{directDNS=o.CNResolvedDNS4}
 // A native IPv6-only outlet has no IPv4 Direct source. Allow it only
 // when all business (including DNS) is routed over the tunnel.
 tunnelOnly6:=o.ServerIP.Is6()&&o.RouteMode=="all"
 if !physical.Is4()||physical.IsUnspecified()&&!tunnelOnly6||physical.IsLoopback()||
  physicalIndex==0||!lease.Is4()||lease.IsUnspecified()||
  innerMTU<576||innerMTU>1500||len(o.DNSServers4)!=1||
  !directDNS.Is4()||!o.DNSServers4[0].Is4()||
  directDNS.IsMulticast()||o.DNSServers4[0].IsMulticast()||
  directDNS.IsUnspecified()||o.DNSServers4[0].IsUnspecified()||
  directDNS==netip.AddrFrom4([4]byte{255,255,255,255})||
  o.DNSServers4[0]==netip.AddrFrom4([4]byte{255,255,255,255}){
  return empty,errM0Plan029Cold
 }
 var mode uint32
 switch o.RouteMode{
 case "all":mode=0
 case "bypass-lan":mode=1
 case "bypass-lan-cn":mode=2
 default:return empty,errM0Plan029Cold
 }
 // Disabled business resources must not reject a saved Direct-only cap.
 // Keep the original bounded DNS TCP listener, Tunnel and bootstrap.
 directHard:=o.DirectFlowHard
 if mode==0{
  directHard=16384
 }else{
  if directHard==0{directHard=16384}
  if directHard>16384{return empty,errM0Plan029Cold}
 }
 var lan,cn []netip.Prefix
 if mode!=0{
  p,e:=splitroute.Direct("bypass-lan","");if e!=nil{return empty,e}
  lan=p
  if mode==2{
   // H1946 signed P1 B1 proved compact OS Bypass4 has only 8 LAN
   // rows despite --china-ip-file's 4096 distinct /32 CN entries.
   // Rust's canonical cold CN snapshot must parse its own configured
   // source, not inherit the OS compact route/exclusion representation.
   // Single cold parse; an invalid custom source fails closed.
   cn,e=splitroute.Direct("bypass-lan-cn",o.ChinaIPFile)
   if e!=nil{return empty,e}
  }
 }
 cnRows,e:=m0Plan029Rows(cn);if e!=nil{return empty,e}
 lanRows,e:=m0Plan029Rows(lan);if e!=nil{return empty,e}
 var directRows []realityfront.V4WindowsColdCIDR
 if mode!=0 {
  directRows,e=m0Plan029Rows(o.Direct4);if e!=nil{return empty,e}
 } // All/split-off has no business Direct table, even the custom list.
 var domains []byte
 if mode==2&&o.CNDomainDirect{
  domains,e=m0Plan029CanonicalDomains(domainRules);if e!=nil{return empty,e}
 }
 return realityfront.V4WindowsColdSplitConfig{
  RouteMode:mode,PhysicalIfIndex:physicalIndex,
  PhysicalSource:physical.As4(),Lease4:lease.As4(),
  DirectDNS:directDNS.As4(),TunnelDNS:o.DNSServers4[0].As4(),
  InnerMTU:innerMTU,DirectHard:directHard,
  StartupPaddingMode:o.StartupPaddingMode,
  CN:cnRows,LAN:lanRows,Direct:directRows,Domains:domains,
 },nil
}

// Cold-only per-original-generation synthetic /32, disjoint from
// selective FakeIP 198.18/16. No fixed test address.
func m0Plan029SyntheticForGeneration(install,epoch [16]byte)([4]byte,error){
 if install==[16]byte{}||epoch==[16]byte{}{
  return [4]byte{},errM0Plan029Cold
 }
 var input [32]byte
 copy(input[:16],install[:])
 copy(input[16:],epoch[:])
 h:=sha256.Sum256(input[:])
 return [4]byte{198,19,h[0],1+h[1]%254},nil
}

// All Windows modes use one real-IP cold policy. Domain selection is DNS-only; no synthesis or journal.
func m0Plan029RealIPCold(o m0NativeV4Options,physical netip.Addr,
 ifindex uint32,lease netip.Addr,innerMTU uint32,epoch [16]byte,
)(*realityfront.V4WindowsColdSplitConfig,error){
 effective:=o
 effective.RouteMode=m0WindowsEffectiveRouteMode(o)
 var domains []byte
 if effective.CNDomainDirect{
  file:=effective.CNRulesFile
  if file==""{
   var e error
   domains,e=m0Plan029BuiltinDomains();if e!=nil{return nil,e}
  }else{
   if file==""||!filepath.IsAbs(file){return nil,errM0Plan029Cold}
   info,e:=os.Lstat(file)
   if e!=nil||info.Mode()&os.ModeSymlink!=0||
    !info.Mode().IsRegular()||info.Size()==0||info.Size()>m0CNMaxRuleBytes{
    return nil,errM0Plan029Cold
   }
   domains,e=os.ReadFile(file);if e!=nil{return nil,e}
  }
 }
 c,e:=m0Plan029ColdSource(effective,physical,ifindex,lease,innerMTU,domains)
 if e!=nil{return nil,e}
 c.TCPSynthetic4,e=m0Plan029SyntheticForGeneration(o.Installation,epoch)
 if e!=nil{return nil,e}
 return &c,nil
}

func m0WindowsEffectiveRouteMode(o m0NativeV4Options)string{
 if o.CNDomainDirect{return "bypass-lan-cn"}
 if !o.SplitEnable&&!(os.Getenv("GITHUB_ACTIONS")=="true"&&os.Getenv("WBD_PLAN029_NATIVE_V3_TRIAL")=="1"){return "all"}
 return o.RouteMode
}
