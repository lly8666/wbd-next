//go:build windows && wbd_v4_embedded_go
package main
import (
 "net/netip"
 "testing"
 "errors"
 "github.com/lly8666/wobuzhidao/internal/realityfront"
 "github.com/lly8666/wobuzhidao/internal/faketcp"
 "github.com/lly8666/wobuzhidao/internal/windowsclient"
)
// Cold buffer exhaustion is not a reason to kill a genuine TLS reader,
// or cause a permanent Game4-FEC startup loss before native Rust handoff.
func TestM0PLAN027GameColdBacklogDropsOnlyOptionalDetachedM3(t *testing.T){
 inbound:=make(chan m0GameInbound,2)
 if !offerGameColdInbound(inbound,m0GameInbound{lane:0})||!offerGameColdInbound(inbound,m0GameInbound{lane:1}){t.Fatal("early capacity")}
 if offerGameColdInbound(inbound,m0GameInbound{lane:1}){t.Fatal("full buffer must not grow")}
 if len(inbound)!=2{t.Fatal("earlier authentic ciphertext replaced")}
 if (<-inbound).lane!=0{t.Fatal("FIFO cold ciphertext reordering")}
 if !offerGameColdInbound(inbound,m0GameInbound{lane:0}){t.Fatal("reader must resume after overflow")}
 if (<-inbound).lane!=1||(<-inbound).lane!=0{t.Fatal("later authentic M3 no longer admitted")}
}

func TestM0PLAN028GameAllLanesSameServerPortDifferentSources(t *testing.T){
 for _,serverPort:=range []uint16{443,8443}{
  o:=m0NativeV4Options{ServerIP:netip.MustParseAddr("192.0.2.19"),ServerPort:serverPort,SourcePort:41031}
  seen:=map[uint16]bool{}
  for lane:=0;lane<4;lane++{
   flow,err:=m0WindowsGameOriginalClientFlow(o,netip.MustParseAddr("192.0.2.31"),lane)
   if err!=nil{t.Fatalf("lane %d: %v",lane,err)}
   if flow.PeerPort!=serverPort{t.Fatalf("Game lane %d sent to %d, only %d is served",lane,flow.PeerPort,serverPort)}
   if flow.LocalPort!=uint16(41031+lane)||seen[flow.LocalPort]{t.Fatalf("Game lane %d local source collision",lane)}
   if flow.PeerIP!=o.ServerIP.As4(){t.Fatal("changed server IPv4")}
   seen[flow.LocalPort]=true
  }
 }
}
func TestM0PLAN028GameRejectSourcePortOverflowBeforeAnySYN(t *testing.T){
 o:=m0NativeV4Options{ServerIP:netip.MustParseAddr("192.0.2.19"),ServerPort:443,SourcePort:65535}
 if _,err:=m0WindowsGameOriginalClientFlow(o,netip.MustParseAddr("192.0.2.31"),1);err==nil{
  t.Fatal("Game4 source port wrap must fail before emitting first SYN")
 }
 o.SourcePort=41031;o.ServerPort=0
 if _,err:=m0WindowsGameOriginalClientFlow(o,netip.MustParseAddr("192.0.2.31"),0);err==nil{
  t.Fatal("missing fixed service port")
 }
}

// H2139: original 2/4 authenticated lanes share the SAME source-frozen
// Rust V4 cold policy and one owned Wintun. Verify no business OS rows
// in all/off, including an explicit all with the split checkbox set.
func TestM0PLAN029BGame2Game4BusinessSplitAllOffNoOSRows(t *testing.T){
 for _,mode:=range []m0WindowsV4Mode{m0WinModeGame2,m0WinModeGame4}{
  for _,tc:=range []struct{route string;enabled,want bool}{
   {"all",false,false},{"all",true,false},
   {"bypass-lan-cn",false,false},{"bypass-lan",true,true},
   {"bypass-lan-cn",true,true},
  }{
   o:=m0NativeV4Options{Mode:mode,RouteMode:tc.route,SplitEnable:tc.enabled}
   if got:=m0GameBusinessSplit(o);got!=tc.want{
    t.Fatalf("Game %s route=%s split=%t: OS business Direct=%t, want=%t",
     mode,tc.route,tc.enabled,got,tc.want)
   }
  }
 }
}

// The common 029B cold Rust constructor is mode-agnostic after the real
// TLS group epoch. This checks BOTH Game sizes, off/all/LAN/CN ordinary
// and advanced CN, including source-owned journal only for advanced.
func TestM0PLAN029BGame2Game4ThreeRouteModesColdV4(t *testing.T){
 physical:=netip.MustParseAddr("10.1.0.7")
 lease:=netip.MustParseAddr("10.234.12.34")
 for _,mode:=range []m0WindowsV4Mode{m0WinModeGame2,m0WinModeGame4}{
  for _,tc:=range []struct{route string;split bool;wantRoute uint32}{
   {"all",false,0},{"all",true,0},
   {"bypass-lan-cn",false,0},
   {"bypass-lan",true,1},
   {"bypass-lan-cn",true,2},
  }{
   o:=plan029Options(tc.route);o.Mode=mode
   o.SplitEnable=tc.split
   t.Setenv("GITHUB_ACTIONS","false")
   t.Setenv("WBD_PLAN029_NATIVE_V3_TRIAL","")
   cold,err:=m0Plan029RealIPCold(o,physical,14,lease,1389,[16]byte{2})
   if err!=nil||cold==nil||cold.RouteMode!=tc.wantRoute||
     cold.TCPSynthetic4==[4]byte{}{
    t.Fatalf("Game %s route=%s split=%t got=%+v err=%v",
     mode,tc.route,tc.split,cold,err)
   }
   if tc.wantRoute==0&&(len(cold.Direct)>0||len(cold.CN)>0||
      len(cold.Domains)>0){
    t.Fatalf("Game %s all/off allocated business resources",mode)
   }
   if len(cold.Domains)!=0{t.Fatal("inactive domain state allocated")}

  }
 }
}

// H2223 Windows parity: Game2/4 shares the same authenticated Rust
// activation contract as Normal. No user application packet is necessary
// before OS/WAL Applied and the independent product readiness receipt.
// The subsequent real UDP/TCP E2E scenarios still measure business delivery.
func TestH2223Game2Game4IdleNativeStartupDoesNotRequireApplicationReply(t *testing.T){
 for _,lanes:=range []int{2,4}{
  for _,row:=range []struct{tx,rx,after uint64}{
   {0,0,0},       // Completely idle genuine TLS/NPF/Wintun startup
   {27,0,0},      // Historical physical 27/0/0 startup failure
   {1,0,0},       // First packet copied, no peer response
   {12,8,4},      // Bidirectional business remains separate evidence
  }{
   v:=realityfront.V4WindowsNativeWorkerStatsV1{
    Version:1,Workers:2,TXCopied:row.tx,RXDelivered:row.rx,TXAfterRX:row.after,
   }
   if err:=m0WindowsRustNativeStartupVerdict(v);err!=nil{
    t.Fatalf("Game%d idle native activation %+v: %v",lanes,row,err)
   }
  }
 }
 for _,code:=range []int32{1,2,3,4,5,6,7}{
  v:=realityfront.V4WindowsNativeWorkerStatsV1{Version:1,Workers:2,WorkerError:code}
  if err:=m0WindowsRustNativeStartupVerdict(v);err==nil{
   t.Fatalf("Game native worker error %d must not become Ready",code)
  } else if code==6 && !errors.Is(err,errM0NativeV4AuthenticatedPeerDead){
   t.Fatalf("Game authenticated dead90 must retain reauth contract: %v",err)
  }
 }
}

func TestIPv6WindowsGameLanesAndColdSYNKeepFullAddresses(t *testing.T){
 local:=netip.MustParseAddr("fd42:11::abcd:1234")
 o:=m0NativeV4Options{ServerIP:netip.MustParseAddr("fd42:22::abcd:1234"),ServerPort:443,SourcePort:41031}
 cold:=m0RustColdBudgetOutput{AdvertisedSynMSS:1400}
 for lane:=0;lane<4;lane++{
  f,err:=m0WindowsGameOriginalClientFlow(o,local,lane)
  if err!=nil||!f.IsIPv6()||f.LocalIP!=[4]byte{}||f.PeerIP!=[4]byte{}||
   f.LocalIP6!=local.As16()||f.PeerIP6!=o.ServerIP.As16()||f.PeerPort!=443||f.LocalPort!=uint16(41031+lane){
   t.Fatalf("IPv6 lane %d: %+v %v",lane,f,err)
  }
  cfg:=faketcp.NpcapFlow(f);cfg.LocalPort+=16
  successor:=faketcp.ClientFlow(cfg)
  if successor.PeerIP6!=f.PeerIP6||successor.LocalIP6!=f.LocalIP6||successor.Validate()!=nil{t.Fatal("rotation lost IPv6")}
  syn:=faketcp.Segment{SrcIP6:f.LocalIP6,DstIP6:f.PeerIP6,SrcPort:f.LocalPort,DstPort:f.PeerPort,
   Flags:faketcp.FlagSYN,Window:65535,MSSSet:true,MSS:1400,SACKPermitted:true,WindowScaleSet:true,WindowScale:faketcp.DefaultWindowScale}
  if e:=m0WindowsVerifyColdSYN(syn,cold,1,lane);e!=nil{t.Fatal(e)}
  syn.MSS=1420
  if m0WindowsVerifyColdSYN(syn,cold,1,lane)==nil{t.Fatal("wrong family budget")}
  syn.MSS=1460
  if m0WindowsPeerMSSValid(syn){t.Fatal("IPv4-only peer MSS admitted")}
 }
 if _,err:=m0WindowsGameOriginalClientFlow(o,netip.MustParseAddr("192.0.2.2"),0);err==nil{t.Fatal("mixed outer families")}
}

func TestIPv6WindowsPhysicalWatcherAndNoDirectIPv4(t *testing.T){
 peer:=netip.MustParseAddr("fd42::2")
 path:=m0WindowsPhysicalPath{ifindex:17,physicalMTU:1460,route6:windowsclient.IPv6PhysicalRoute{
  InterfaceIndex:17,Source:netip.MustParseAddr("fd42::1"),NextHop:peer,Peer:peer}}
 next:=path;next.physicalMTU=1280
 if !m0WindowsPhysicalPathLivenessChanged(path,next,nil){t.Fatal("real IPv6 NlMtu contraction lost")}
 next.physicalMTU=1279
 if m0WindowsPhysicalPathLivenessChanged(path,next,nil){t.Fatal("invalid IPv6 NlMtu")}
 next=path;next.route6.NextHop=netip.MustParseAddr("fe80::1")
 if !m0WindowsPhysicalPathLivenessChanged(path,next,nil){t.Fatal("IPv6 gateway change lost")}
 t.Setenv("WBD_PLAN029_NATIVE_V3_TRIAL","")
 o:=plan029Options("bypass-lan");o.ServerIP=peer
 lease:=netip.MustParseAddr("10.66.0.2")
 c,e:=m0Plan029RealIPCold(o,netip.IPv4Unspecified(),17,lease,1369,[16]byte{2})
 if e!=nil||c==nil||c.RouteMode!=0||c.PhysicalSource!=[4]byte{}||c.PhysicalIfIndex!=17{
  t.Fatalf("numeric IPv6 all-mode requires fake IPv4 source: %+v %v",c,e)
 }
 o.SplitEnable=true
 if _,e=m0Plan029RealIPCold(o,netip.IPv4Unspecified(),17,lease,1369,[16]byte{2});e==nil{
  t.Fatal("IPv4 Direct must require a real IPv4 outlet")
 }
}
