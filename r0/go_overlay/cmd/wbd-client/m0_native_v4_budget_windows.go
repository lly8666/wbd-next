//go:build windows && wbd_v4_embedded_go
package main

import (
 "errors"
 "fmt"
 "path/filepath"
 "runtime"
 "syscall"
 "unsafe"
 "github.com/lly8666/wobuzhidao/internal/faketcp"
)

// Exactly matches Rust #[repr(C)] 36-byte v1 input, followed by one
// receive-inner field. Only complete outer IP MTU is operator-settable.
type m0RustColdBudgetInput struct {
 Version,Size,OuterIPMTU,PhysicalIPMTU,PeerRawMSS,RecordCap,IPHeader,TCPHeader,Mode uint32
}
type m0RustColdReceiveInput struct{
 Cold m0RustColdBudgetInput
 PlannedReceivingInnerMTU uint32
}
type m0RustColdBudgetOutput struct{
 Version,Size,EffectiveOuterIPMTU,AdvertisedSynMSS,RecordWire,
 RecordPayload,InnerIPCap,LinkFragmentCap uint32
}
// Cold-only address family dispatch. No independent inner-MTU formula.
func m0WindowsOuterBudgetLayout(ipv6 bool)(minOuter,ipHeader uint32,budget,receive string){
 if ipv6{return 1280,40,"wbd_m0_ipv6_mtu_budget_v1","wbd_m0_ipv6_mtu_budget_receive_v1"}
 return 576,20,"wbd_m0_v4_mtu_budget_v1","wbd_m0_v4_mtu_budget_receive_v1"
}
// Only an enum-to-Rust-ABI mapping, not a second MTU byte formula.
func m0WindowsV4BudgetMode(mode m0WindowsV4Mode,gameFEC bool)(uint32,error){
 switch mode{
 case m0WinModeNormal:
  if !gameFEC{return 0,nil}
 case m0WinModeFixed,m0WinModeAuto:
  if !gameFEC{return 1,nil}
 case m0WinModeGame2,m0WinModeGame4:
  if gameFEC{return 3,nil}
  return 2,nil
 }
 return 0,fmt.Errorf("Windows V4 cold MTU mode/GameFEC invalid")
}
func m0WindowsV4ColdRecordOffer(library string,outer,physical,plannedInner uint32,
 mode m0WindowsV4Mode,gameFEC bool)(uint16,error){
 return m0WindowsOuterColdRecordOffer(library,outer,physical,plannedInner,mode,gameFEC,false)
}
func m0WindowsOuterColdRecordOffer(library string,outer,physical,plannedInner uint32,
 mode m0WindowsV4Mode,gameFEC,ipv6 bool)(uint16,error){
 minOuter,ipHeader,_,symbol:=m0WindowsOuterBudgetLayout(ipv6)
 if !filepath.IsAbs(library)||filepath.Ext(library)!=".dll"||
  outer<minOuter||outer>1500||plannedInner<576||plannedInner>1500{
  return 0,fmt.Errorf("Windows V4 cold MTU outer/inner/dll invalid")
 }
 kind,err:=m0WindowsV4BudgetMode(mode,gameFEC)
 if err!=nil{return 0,err}
 dll,err:=syscall.LoadDLL(library)
 if err!=nil{return 0,err}
 defer dll.Release()
 proc,err:=dll.FindProc(symbol)
 if err!=nil{return 0,err}
 in:=m0RustColdReceiveInput{Cold:m0RustColdBudgetInput{
  Version:1,Size:uint32(unsafe.Sizeof(m0RustColdBudgetInput{})),
  OuterIPMTU:outer,
  // Unknown physical egress is zero, not the inner TUN. Linux + Rust
  // active TX route snapshots independently narrow actual local PMTU.
  PhysicalIPMTU:physical,
  PeerRawMSS:outer-ipHeader-20,IPHeader:ipHeader,TCPHeader:20,Mode:kind,
 },PlannedReceivingInnerMTU:plannedInner}
 var out m0RustColdBudgetOutput
 rc,_,callErr:=proc.Call(uintptr(unsafe.Pointer(&in)),
  uintptr(unsafe.Sizeof(in)),uintptr(unsafe.Pointer(&out)),
  uintptr(unsafe.Sizeof(out)))
 runtime.KeepAlive(in)
 runtime.KeepAlive(out)
 if rc!=0||out.Version!=1||
  out.Size!=uint32(unsafe.Sizeof(out))||
  out.RecordWire<51||out.RecordWire>1460||
  out.InnerIPCap>plannedInner||out.EffectiveOuterIPMTU>outer{
  return 0,errors.Join(fmt.Errorf("Windows V4 Rust cold MTU ABI refused rc=%d offer=%d",rc,out.RecordWire),callErr)
 }
 return uint16(out.RecordWire),nil
}

// Rust's one pre-TLS budget computes the local source's SYN MSS
// from REAL OS egress IP MTU, not from Wintun's derived inner MTU.
func m0WindowsV4LocalSYNBudget(library string,outer,physical uint32,
 mode m0WindowsV4Mode,gameFEC bool)(m0RustColdBudgetOutput,error){
 return m0WindowsOuterLocalSYNBudget(library,outer,physical,mode,gameFEC,false)
}
func m0WindowsOuterLocalSYNBudget(library string,outer,physical uint32,
 mode m0WindowsV4Mode,gameFEC,ipv6 bool)(m0RustColdBudgetOutput,error){
 minOuter,ipHeader,symbol,_:=m0WindowsOuterBudgetLayout(ipv6)
 if outer<minOuter||outer>1500||physical<minOuter||
  !filepath.IsAbs(library)||filepath.Ext(library)!=".dll"{
  return m0RustColdBudgetOutput{},fmt.Errorf("Rust Windows MSS local physical source invalid")
 }
 kind,err:=m0WindowsV4BudgetMode(mode,gameFEC)
 if err!=nil{return m0RustColdBudgetOutput{},err}
 dll,err:=syscall.LoadDLL(library)
 if err!=nil{return m0RustColdBudgetOutput{},err}
 defer dll.Release()
 proc,err:=dll.FindProc(symbol)
 if err!=nil{return m0RustColdBudgetOutput{},err}
 input:=m0RustColdBudgetInput{Version:1,Size:uint32(unsafe.Sizeof(m0RustColdBudgetInput{})),
  OuterIPMTU:outer,PhysicalIPMTU:physical,PeerRawMSS:outer-ipHeader-20,
  IPHeader:ipHeader,TCPHeader:20,Mode:kind}
 var result m0RustColdBudgetOutput
 rc,_,callErr:=proc.Call(uintptr(unsafe.Pointer(&input)),uintptr(unsafe.Sizeof(input)),
  uintptr(unsafe.Pointer(&result)),uintptr(unsafe.Sizeof(result)))
 runtime.KeepAlive(input);runtime.KeepAlive(result)
 if rc!=0||result.Version!=1||result.Size!=uint32(unsafe.Sizeof(result))||
  result.EffectiveOuterIPMTU>outer||result.EffectiveOuterIPMTU>physical||
  result.AdvertisedSynMSS<minOuter-ipHeader-20||result.AdvertisedSynMSS>1500-ipHeader-20||result.InnerIPCap<576{
  return m0RustColdBudgetOutput{},errors.Join(fmt.Errorf(
   "Rust original Windows SYN MSS refused rc=%d mss=%d effective_outer=%d",
   rc,result.AdvertisedSynMSS,result.EffectiveOuterIPMTU),callErr)
 }
 return result,nil
}

// Same Rust cold ABI as the original Windows SYN/data owner. Here the
// physical outlet is still unknown (0); each authenticated generation
// subsequently applies the REAL OS egress MTU as an additional ceiling.
// A user-supplied record-wire cap is never silently raised.
func m0WindowsV4StartupInnerMTU(library string,outer,recordCap uint32,
 mode m0WindowsV4Mode,gameFEC bool)(int,error){
 return m0WindowsOuterStartupInnerMTU(library,outer,recordCap,mode,gameFEC,false)
}
func m0WindowsOuterStartupInnerMTU(library string,outer,recordCap uint32,
 mode m0WindowsV4Mode,gameFEC,ipv6 bool)(int,error){
 _,ipHeader,_,_:=m0WindowsOuterBudgetLayout(ipv6)
 return m0WindowsOuterInnerMTU(library,outer,recordCap,outer-ipHeader-20,mode,gameFEC,ipv6)
}

// The authenticated original association contains the peer's real raw
// SYN/SYNACK MSS. Keep that separate from the TLS record agreement and
// local physical ceiling; do not derive the receiving OS MTU from a
// configured local outer MTU alone. A Game group shares one Wintun, so
// even its smallest authenticated lane must fit.
func m0WindowsAuthenticatedMTULimits(ipv6 bool,cold m0RustColdBudgetOutput,
 recordCap uint16,profiles ...faketcp.PeerTCPProfile)(peer,cap uint32,err error){
 minMSS,maxMSS:=uint32(536),uint32(1460)
 if ipv6{minMSS,maxMSS=1220,1440}
 if len(profiles)==0{return 0,0,fmt.Errorf("authenticated Windows peer MSS missing")}
 peer=maxMSS
 for _,profile:=range profiles{
  n:=uint32(profile.MSS)
  if !profile.AdvertisedMSS||n<minMSS||n>maxMSS{
   return 0,0,fmt.Errorf("authenticated Windows peer MSS invalid family_ipv6=%t mss=%d advertised=%t",ipv6,n,profile.AdvertisedMSS)
  }
  peer=min(peer,n)
 }
 cap=min(uint32(recordCap),cold.AdvertisedSynMSS)
 if cap<51{return 0,0,fmt.Errorf("authenticated Windows record cap invalid: %d",cap)}
 return peer,cap,nil
}
func m0WindowsAuthenticatedInnerMTU(o m0NativeV4Options,cold m0RustColdBudgetOutput,
 recordCap uint16,assocs ...*faketcp.ClientAssociation)(uint32,error){
 ipv6:=o.ServerIP.Is6()
 profiles:=make([]faketcp.PeerTCPProfile,0,len(assocs))
 for _,a:=range assocs{
  if a==nil{return 0,fmt.Errorf("authenticated Windows association missing")}
  profiles=append(profiles,a.PeerTCPProfile())
 }
 peer,cap,err:=m0WindowsAuthenticatedMTULimits(ipv6,cold,recordCap,profiles...)
 if err!=nil{return 0,err}
 gameFEC:=(o.Mode==m0WinModeGame2||o.Mode==m0WinModeGame4)&&o.FEC2Mode=="fixed"
 inner,err:=m0WindowsOuterInnerMTU(filepath.Join(windowsExecutableDir(),"wbd_engine.dll"),
  cold.EffectiveOuterIPMTU,cap,peer,o.Mode,gameFEC,ipv6)
 if err!=nil{return 0,fmt.Errorf("authenticated Windows inner MTU rejected peer_mss=%d record_cap=%d: %w",peer,cap,err)}
 planned:=min(o.TunnelMTU,uint32(inner))
 family:="ipv4"
 if ipv6{family="ipv6"}
 fmt.Printf("WBD_WINDOWS_AUTHENTICATED_INNER_MTU_V1 family=%s mode=%v lanes=%d effective_outer_mtu=%d peer_mss_min=%d record_cap=%d cold_inner=%d planned=%d\n",
  family,o.Mode,len(assocs),cold.EffectiveOuterIPMTU,peer,cap,o.TunnelMTU,planned)
 return planned,nil
}

func m0WindowsOuterInnerMTU(library string,outer,recordCap,peerMSS uint32,
 mode m0WindowsV4Mode,gameFEC,ipv6 bool)(int,error){
 minOuter,ipHeader,symbol,_:=m0WindowsOuterBudgetLayout(ipv6)
 if outer<minOuter||outer>1500||recordCap<51||recordCap>outer-ipHeader-20||
  !filepath.IsAbs(library)||filepath.Ext(library)!=".dll"{
  return 0,fmt.Errorf("native V4 Rust startup MTU/cap/DLL invalid")
 }
 kind,err:=m0WindowsV4BudgetMode(mode,gameFEC)
 if err!=nil{return 0,err}
 dll,err:=syscall.LoadDLL(library)
 if err!=nil{return 0,err}
 defer dll.Release()
 proc,err:=dll.FindProc(symbol)
 if err!=nil{return 0,err}
 in:=m0RustColdBudgetInput{
  Version:1,Size:uint32(unsafe.Sizeof(m0RustColdBudgetInput{})),
  OuterIPMTU:outer,PhysicalIPMTU:0,PeerRawMSS:peerMSS,
  RecordCap:recordCap,IPHeader:ipHeader,TCPHeader:20,Mode:kind,
 }
 var out m0RustColdBudgetOutput
 rc,_,callErr:=proc.Call(uintptr(unsafe.Pointer(&in)),uintptr(unsafe.Sizeof(in)),
  uintptr(unsafe.Pointer(&out)),uintptr(unsafe.Sizeof(out)))
 runtime.KeepAlive(in);runtime.KeepAlive(out)
 if rc!=0||out.Version!=1||out.Size!=uint32(unsafe.Sizeof(out))||
  out.EffectiveOuterIPMTU!=outer||out.AdvertisedSynMSS!=outer-ipHeader-20||
  out.RecordWire>recordCap||out.RecordWire+ipHeader+20>outer||
  out.InnerIPCap<576||out.InnerIPCap>out.RecordPayload{
  return 0,errors.Join(fmt.Errorf(
   "native V4 Rust startup mismatch mode=%s outer=%d record=%d inner=%d rc=%d",
   mode,outer,out.RecordWire,out.InnerIPCap,rc),callErr)
 }
 return int(out.InnerIPCap),nil
}
