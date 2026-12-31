//go:build windows && wbd_v4_embedded_go
package main

// Genuine per-lane original-Go FakeTCP credential/TLS bootstrap, then
// the proven Linux shared Rust GameAdapter and one native OS/WAL owner.
// PLAN029B Game2/Game4 share the original cold V4 Rust split owner,
// without adding a packet pump or modifying game FEC/AEAD/wire.
import(
 "context"
 "crypto/rand"
 "encoding/binary"
 "encoding/json"
 "errors"
 "fmt"
 "net/netip"
 "os"
 "path/filepath"
 "sync"
 "time"
 "github.com/lly8666/wobuzhidao/internal/faketcp"
 "github.com/lly8666/wobuzhidao/internal/realityfront"
 "github.com/lly8666/wobuzhidao/internal/windowsclient"
 "github.com/lly8666/wobuzhidao/internal/windowsownerlease"
)
// A user/parent Stop (or old generation canceled for a path change) can
// race the same second as the 1Hz M4 MTU/Health ticker. A canceled OS
// LiveReceipt returns (0,context.Canceled), not a real native MTU drift.
// Keep the original 1Hz fail-closed check when the owner remains live.

func m0WindowsGameQualitySnapshot(grade uint8,data string){
 var snapshot struct{
  Tx uint64 `json:"tx_records"`
  Rx uint64 `json:"rx_first_delivered_ipv4"`
 }
 if json.Unmarshal([]byte(data),&snapshot)!=nil{return}
 if grade==0{
  m0WindowsPrintQualityV2("off","off",snapshot.Tx,snapshot.Rx)
 }else if grade<=7{
  profile:=m0WindowsQualityProfileName(int(grade)-1)
  m0WindowsPrintQualityV2("applied-"+profile,"negotiated-"+profile,
   snapshot.Tx,snapshot.Rx)
 }
}

func m0WindowsRuntimeMTUDrift(ctx context.Context,expected,actual uint32,readErr error)error{
 if ctx.Err()!=nil{return nil}
 if readErr==nil&&actual==expected{return nil}
 return fmt.Errorf("original M4 OS interface MTU drift/invalid WAL expected=%d actual=%d: %w",
  expected,actual,errors.Join(windowsclient.ErrN4NativeGuard,readErr))
}
// Already-detached Game M3 ciphertext is an optional finite cold backlog.
// Its overflow must NEVER kill a Go reader still needed by other genuine
// per-lane TLS handshakes. Drop just this early record and keep servicing
// the original NPF socket until Rust owns it; no hot Go pump is introduced.
func offerGameColdInbound(inbound chan<- m0GameInbound,record m0GameInbound)bool{
 select{
 case inbound<-record:return true
 default:return false
 }
}

// All Game lanes retain one authenticated server listener port.
// Source ports distinguish exact original FakeTCP 5-tuples; incrementing the
// destination (443+i) breaks the single-port server before any real TLS.
// "all" and split-off do not allocate business Direct or Bypass OS
// destinations. DNS-only V4 remains active and owned even in these modes.
func m0GameBusinessSplit(o m0NativeV4Options) bool {
 return o.SplitEnable && o.RouteMode!="all"
}
func m0WindowsGameOriginalClientFlow(
 o m0NativeV4Options,localIP netip.Addr,lane int,
)(faketcp.ClientFlow,error){
 src:=int(o.SourcePort)+lane
 if lane<0||lane>=4||o.ServerPort==0||src<=0||src>65535{
  return faketcp.ClientFlow{},windowsclient.ErrN4NativeGuard
 }
 flow:=faketcp.ClientFlow{LocalPort:uint16(src),PeerPort:o.ServerPort}
 switch{
 case localIP.Is4()&&o.ServerIP.Is4():
  flow.LocalIP,flow.PeerIP=localIP.As4(),o.ServerIP.As4()
 case localIP.Is6()&&o.ServerIP.Is6():
  flow.LocalIP6,flow.PeerIP6=localIP.As16(),o.ServerIP.As16()
 default:return faketcp.ClientFlow{},windowsclient.ErrN4NativeGuard
 }
 return flow,flow.Validate()
}

func runM0NativeV4WindowsGame(
 ctx context.Context,o m0NativeV4Options,baseCfg faketcp.NpcapConfig,cold m0RustColdBudgetOutput,
 physicalMTU uint32,physicalIfIndex uint32,directSource netip.Addr,directIndex uint32,
 makePlan func(netip.Prefix,uint32)(windowsclient.NetworkPlan,error),
 pathChanged <-chan struct{},applied *bool,nextDNS *m0WindowsPreparedDNS,
)(result error){
 count:=2;if o.Mode==m0WinModeGame4{count=4}
 assocs:=make([]*faketcp.ClientAssociation,0,count)
 flows:=make([]faketcp.ClientFlow,0,count)
 cfgs:=make([]faketcp.NpcapConfig,0,count)
 var shared *faketcp.XdpEndpoint
 // Native M3 authenticates the finite real pre-handoff NPF backlog.
 inbound:=make(chan m0GameInbound,256)
 handoff:=make(chan struct{})
 // On failed TLS/Apply, close the cold read signal before joining NPF
 // readers. Successful Rust handoff shares the same idempotent close.
 stopColdReaders:=sync.OnceFunc(func(){close(handoff)})
 failed:=make(chan error,count+1)
 var readers sync.WaitGroup
 defer func(){
  fmt.Println("M0_GAME_COLD_STAGE DEFER_NPF_JOIN_ENTER")
  stopColdReaders()
  readers.Wait()
  fmt.Println("M0_GAME_COLD_STAGE DEFER_NPF_JOIN_DONE")
  if shared!=nil{if e:=shared.Close();e!=nil{result=errors.Join(result,m0WindowsOwnedStopResult(e))}}
  for _,assoc:=range assocs{assoc.Close()}
 }()
 localIP:=netip.AddrFrom4(baseCfg.Flow.LocalIP)
 if baseCfg.Flow.IsIPv6(){localIP=netip.AddrFrom16(baseCfg.Flow.LocalIP6)}
 for i:=0;i<count;i++{
  flow,err:=m0WindowsGameOriginalClientFlow(o,localIP,i)
  if err!=nil{return err}
  cfg:=baseCfg
  cfg.Flow=faketcp.NpcapFlow(flow)
  flows=append(flows,flow);cfgs=append(cfgs,cfg)
 }
 divert:=m0WindowsDivertSelected()
 openGame:=faketcp.OpenXdpRotatableGameEndpoint
 if divert{openGame=faketcp.OpenDivertGameEndpoint}
 xdp,available,err:=openGame(filepath.Join(windowsExecutableDir(),"wbd_engine.dll"),physicalIfIndex,cfgs)
 if err!=nil{return err}
 if !available{return fmt.Errorf("selected Windows Game carrier entry missing from wbd_engine.dll: divert=%t",divert)}
 shared=xdp
 for i,flow:=range flows{
  var seed [4]byte
  if _,err=rand.Read(seed[:]);err!=nil{return err}
  assoc,err:=faketcp.NewClientAssociation(flow,binary.BigEndian.Uint32(seed[:]),
   time.Second,func(seg faketcp.Segment)error{
    if seg.Flags&faketcp.FlagSYN!=0{
     if e:=m0WindowsVerifyColdSYN(seg,cold,0,i+1);e!=nil{return e}
    }
    _,e:=shared.WriteGameSegment(i,seg);return e
   })
  if err!=nil{return err}
  assocs=append(assocs,assoc)
 }
 // One handling function keeps original TLS detach/early semantics for both
 // cold carriers. Shared XDP dispatches directly; no lane mailbox or copy.
 handle:=func(index int,seg faketcp.Segment)error{
  a:=assocs[index]
  if a.State()==faketcp.ClientAssociationDetached{
   if handled,_:=a.RepeatGameColdFinalACK(&seg);handled{return nil}
   if len(seg.Payload)==0||seg.Flags&(faketcp.FlagFIN|faketcp.FlagRST)!=0{return nil}
   _=offerGameColdInbound(inbound,m0GameInbound{lane:index,segment:seg})
   return nil
  }
  if seg.IsIPv6()&&seg.Flags&(faketcp.FlagSYN|faketcp.FlagACK)==(faketcp.FlagSYN|faketcp.FlagACK)&&!m0WindowsPeerMSSValid(seg){
   return windowsclient.ErrN4NativeGuard
  }
  err:=a.HandleSegment(seg,time.Now())
  if errors.Is(err,faketcp.ErrClientDetached){
   if handled,_:=a.RepeatGameColdFinalACK(&seg);handled{return nil}
   if len(seg.Payload)==0||seg.Flags&(faketcp.FlagFIN|faketcp.FlagRST)!=0{return nil}
   _=offerGameColdInbound(inbound,m0GameInbound{lane:index,segment:seg});return nil
  }
  if errors.Is(err,faketcp.ErrClientHandshake)&&a.State()==faketcp.ClientAssociationSYNSent{return nil}
  if err!=nil{a.Close()}
  return err
 }
 report:=func(err error){
  select{case <-handoff:return;default:}
  if ctx.Err()==nil{select{case failed<-err:default:}}
 }
 {
  readers.Add(1)
  go func(){
   defer readers.Done()
   for{
    index,seg,err:=shared.ReadGameSegmentUntil(handoff)
    if err!=nil{report(err);return}
    if err=handle(index,seg);err!=nil{report(err);return}
   }
  }()
 }
 for _,assoc:=range assocs{if err=assoc.Start(time.Now());err!=nil{return m0WindowsTagOriginalColdTransport(err)}}
 // Start all independent original FakeTCP SYNs before waiting for any
 // particular lane. Under real 15–30% loss, serial 20s lane waits could
 // burn the entire Windows public Ready deadline without ever attempting
 // later Game4 TLS lanes; no new protocol, OS worker or hot Go pump.
 established,cancel:=context.WithTimeout(ctx,20*time.Second)
 defer cancel()
 type laneReady struct{index int;err error}
 handshaked:=make(chan laneReady,count)
 for i,a:=range assocs{
  go func(i int,a *faketcp.ClientAssociation){
   handshaked<-laneReady{index:i,err:a.WaitEstablished(established)}
  }(i,a)
 }
 tick:=time.NewTicker(100*time.Millisecond)
 defer tick.Stop()
 for remaining:=count;remaining>0;{
  select{
  case <-established.Done():
   return fmt.Errorf("original Game%d lanes TCP: %w",count,m0WindowsTagOriginalColdTransport(established.Err()))
  case res:=<-handshaked:
   if res.err!=nil{return fmt.Errorf("original Game%d lane%d TCP: %w",count,res.index+1,m0WindowsTagOriginalColdTransport(res.err))}
   remaining--
  case readErr:=<-failed:
   return fmt.Errorf("original Game%d NPF prehandoff: %w",count,m0WindowsTagOriginalColdTransport(readErr))
  case <-tick.C:
   now:=time.Now()
   for i,a:=range assocs{
    if _,err:=a.EmitRetransmitDue(now);err!=nil{
     return fmt.Errorf("original Game%d lane%d TCP retransmit: %w",count,i+1,m0WindowsTagOriginalColdTransport(err))
    }
   }
  }
 }
 policy,err:=realityfront.PolicyForClientWithInitialAndCipher(count,"fixed",4,4,20,o.RecordCipher)
 if err!=nil{return err}
 recordOffer,err:=m0WindowsOuterColdRecordOffer(
  filepath.Join(windowsExecutableDir(),"wbd_engine.dll"),
  o.ConnectionMTU,physicalMTU,o.TunnelMTU,o.Mode,o.FEC2Mode=="fixed",o.ServerIP.Is6(),
 )
 if err!=nil{return err}
 cfg:=realityfront.ClientAdmissionConfig{
  TLS:realityfront.ClientConfig{
   ServerName:o.ServerName,RouteKey:append([]byte(nil),o.RouteKey...),VerifyServer:o.TLSVerifyServer,RootCAs:o.TrustedServerRoots,Timeout:15*time.Second,
  },
  AutoLease:o.AutoLease,DesiredLanes:uint8(count),RequestedLease4:o.RequestedLease4,
  InstallationID:o.Installation[:],Username:o.Username,Password:o.Password,
  TunnelID:o.TunnelID[:],ClientLimit:recordOffer,Policy:policy,
 }
 fecMode:=uint8(0)
 if o.FEC2Mode=="fixed"{
  profile,e:=m0WindowsV4Profile(o.FEC2Profile)
  if e!=nil{return e}
  fecMode=uint8(profile)+1 // Linux GameFec=profile+1, TLS protected
 }
 paddingMode,paddingErr:=m0WindowsProtectedStartupPaddingValue(o.StartupPaddingMode)
 if paddingErr!=nil{return paddingErr}
 group,err:=realityfront.V4WindowsEstablishOriginalGameClientGroupWithQoS(
  ctx,filepath.Join(windowsExecutableDir(),"wbd_engine.dll"),assocs,cfg,o.QoS,fecMode,paddingMode)
 if err!=nil{return m0WindowsTagOriginalColdTransport(err)}
 // Before the OS product adopts this group, a cap/lease/plan rejection
 // must retire every authenticated lane, including on an IPv6 path change.
 var tun *windowsclient.TUN
 adopted:=false
 defer func(){
  if !adopted{
   stop,cancel:=context.WithTimeout(context.Background(),15*time.Second)
   defer cancel()
   // AbortUnjoined refuses a joined group. Do not wait in Close on a
   // Wintun that could still be held by Rust or another authenticated lane.
   e:=group.AbortUnjoined(stop)
   if e==nil&&tun!=nil{e=tun.Close()}
   if e!=nil{result=errors.Join(result,m0WindowsOwnedStopResult(e))}
  }
 }()
 // The same Wintun must fit every authenticated lane on either
 // outer family. Derive before any owned OS mutation or native Join.
 cap,e:=group.AuthenticatedRecordCap()
 if e!=nil{return e}
 o.TunnelMTU,e=m0WindowsAuthenticatedInnerMTU(o,cold,cap,assocs...)
 if e!=nil{return e}
 trustedLease,appliedCipher,selectionErr:=group.AuthenticatedNetworkSelection()
 if selectionErr!=nil||appliedCipher!=o.RecordCipher{
  return fmt.Errorf("%w: Game protected group network selection invalid: %v",windowsclient.ErrN4NativeGuard,selectionErr)
 }
 if o.AutoLease{
  assigned,parseErr:=netip.ParsePrefix(trustedLease)
  if parseErr!=nil||!assigned.IsValid()||!assigned.Addr().Is4()||
   assigned.Bits()!=32||assigned.Addr().IsUnspecified()||assigned.Addr().IsMulticast(){
   return fmt.Errorf("%w: Game server did not authenticate a usable auto IPv4 /32: %v",windowsclient.ErrN4NativeGuard,parseErr)
  }
  o.Lease4=assigned
 }else if trustedLease!=""&&trustedLease!=o.Lease4.String(){
  return fmt.Errorf("%w: Game protected manual /32 conflicts with configured Wintun",windowsclient.ErrN4NativeGuard)
 }
 fmt.Printf("WBD_WINDOWS_AUTHENTICATED_NETWORK_SELECTION mode=%v auto_lease=%t lease=%s cipher=%d source=original_TLS_Rust_snapshot\n",
  o.Mode,o.AutoLease,o.Lease4,appliedCipher)
 fmt.Printf("WBD_WINDOWS_GAME_COLD_TLS_JOINED lanes=%d fec=%d client_record_offer=%d requested_tun_mtu=%d\n",count,fecMode,cfg.ClientLimit,o.TunnelMTU)
 // Game2 and Game4 both use the SAME original cold CN/IP/DNS
 // snapshot as Normal. Even split-off/all retains one original Rust V4
 // DNS owner, with NO business Direct table/FakeIP writer.
 // No Go packet hot pump, separate Wintun, DNS fallback or Game FEC rewrite.
 // Game2/Game4 padding now uses the V5 authenticated cold selector and
 // original per-lane M1 AEAD, with the same bounded source flow policy.
 gameSplit,err:=m0Plan029RealIPCold(o,directSource,
   directIndex,o.Lease4.Addr(),o.TunnelMTU,group.Epoch())
 if err!=nil||gameSplit==nil{
  return fmt.Errorf("PLAN029B original Game%d V3 cold split: %w",
   count,errors.Join(err,windowsclient.ErrN4NativeGuard))
 }
 if gameSplit.TCPSynthetic4==[4]byte{}{
  return windowsclient.ErrN4NativeGuard
 }
 // All three route modes are admitted for Game2 and Game4.
 // In all/off synthetic is ONLY an owned DNS-TCP return listener;
 // CN domain DNS returns real A.
 synthetic:=netip.AddrFrom4(gameSplit.TCPSynthetic4)
 if gameSplit.RouteMode==0&&(len(gameSplit.Direct)!=0||
   len(gameSplit.CN)!=0||len(gameSplit.Domains)!=0){
  return fmt.Errorf("PLAN029B Game%d all/off allocated business Direct",count)
 }
 fmt.Printf("WBD_PLAN029B_GAME_V3_COLD_EFFECTIVE lanes=%d requested_route_mode=%s route_mode=%d requested_split=%t business_split=%t cn_domain_fakeip=%t direct_dns=%v tunnel_dns=%v cn_rows=%d domain_bytes=%d single_original_owner=1\n",
  count,o.RouteMode,gameSplit.RouteMode,o.SplitEnable,gameSplit.RouteMode!=0,
  false,gameSplit.DirectDNS,gameSplit.TunnelDNS,
  len(gameSplit.CN),len(gameSplit.Domains))
 fmt.Println("M0_GAME_COLD_STAGE PLAN_MAKE_ENTER")
 plan,err:=makePlan(o.Lease4,o.TunnelMTU)
 if err!=nil{return err}
 fmt.Println("M0_GAME_COLD_STAGE PLAN_MAKE_DONE")
 mode,err:=m0WindowsV4BudgetMode(o.Mode,o.FEC2Mode=="fixed")
 if err!=nil{return err}
 fmt.Println("M0_GAME_COLD_STAGE WINTUN_OPEN_ENTER")
 tun,err=windowsclient.OpenTUN(o.AdapterAlias)
 if err!=nil{return err}
 fmt.Println("M0_GAME_COLD_STAGE WINTUN_OPEN_DONE")
 // Never close the real Wintun underneath a Rust loan on a failed Join.
 packet:=&m0WinRustGamePeer{
  group:group,first:group.FirstOriginalOwner(),tun:tun,
  xdp:shared,cfgs:cfgs,flows:flows,inbound:inbound,handoff:handoff,
  stopColdReaders:stopColdReaders,readers:&readers,errorSource:failed,
  pathMTU:cold.EffectiveOuterIPMTU, // complete outer IP, never inner Wintun
  disableOuterRepair:o.DisableOuterRepair,
  plan029Cold:gameSplit,
  errors:make(chan error,1),
 }
 fmt.Println("M0_GAME_COLD_STAGE PRODUCT_PREPARE_ENTER")
 var product *windowsownerlease.OriginalTLSNativeProductSession
 if synthetic.Is4(){
  product,err=windowsownerlease.PrepareOriginalTLSNativeGameProductWithSyntheticTCP(
   ctx,group,tun,plan,o.Installation,group.Epoch(),packet,synthetic,cold.EffectiveOuterIPMTU,o.TunnelMTU,mode)
 }else{
  product,err=windowsownerlease.PrepareOriginalTLSNativeGameProduct(
   ctx,group,tun,plan,o.Installation,group.Epoch(),packet,cold.EffectiveOuterIPMTU,o.TunnelMTU,mode)
 }
 if err!=nil{return err}
 adopted=true
 fmt.Println("M0_GAME_COLD_STAGE PRODUCT_PREPARE_DONE")
 stop:=func()error{
  done,cancel:=context.WithTimeout(context.Background(),60*time.Second)
  defer cancel()
  e:=product.Stop(done)
  if e!=nil{
   fmt.Printf("M0_PLAN027_GAME_STOP_RESULT stage=product_stop result=FAIL error=%v native_joined=%t wintun_close=RETAINED\n",e,!packet.live)
   return m0WindowsOwnedStopResult(e)
  }
  // Full owned Rust Join, WFP/routes/MTU/DNS WAL recovery and kernel
  // lease release are positively verified BEFORE Wintun Close.
  if e=tun.Close();e!=nil{
   fmt.Printf("M0_PLAN027_GAME_STOP_RESULT stage=wintun_close result=FAIL error=%v\n",e)
   return m0WindowsOwnedStopResult(e)
  }
  fmt.Println("M0_PLAN027_GAME_STOP_RESULT stage=product_stop result=PASS wintun_closed=1")
  return nil
 }
 fmt.Println("M0_GAME_COLD_STAGE OS_APPLY_ENTER")
 receipt,err:=product.Apply(ctx)
 if err!=nil{return errors.Join(err,stop())}
 fmt.Println("M0_GAME_COLD_STAGE OS_APPLY_DONE")
 if !receipt.AllNativeOSApplied{return errors.Join(windowsclient.ErrN4NativeGuard,stop())}
 if divert{
  route,e:=windowsclient.SelectDivertPhysicalRoute(o.ServerIP,o.AdapterAlias,physicalIfIndex)
  if e!=nil||route.Source!=localIP{return errors.Join(fmt.Errorf("WinDivert Game physical route changed after owned Apply: %v",e),windowsclient.ErrN4NativeGuard,stop())}
 }
 fmt.Println("M0_GAME_COLD_STAGE LIVE_RECEIPT_ENTER")
 live,err:=product.LiveReceipt(ctx)
 if err==nil{fmt.Println("M0_GAME_COLD_STAGE LIVE_RECEIPT_DONE")}
 if err!=nil||!live.AllNativeOSApplied{
  return errors.Join(err,windowsclient.ErrN4NativeGuard,stop())
 }
 // Distinct Game cold path: generation-scoped numeric Wintun MTU CAS
 // MUST pass before READY. No extra OS writes or hot-packet calculation.
 actualInner,err:=product.RuntimeMTU(ctx)
 if err!=nil||actualInner!=o.TunnelMTU{
  return errors.Join(fmt.Errorf("Game owned Wintun OS MTU not applied planned=%d inspected=%d: %w",
   o.TunnelMTU,actualInner,windowsclient.ErrN4NativeGuard),err,stop())
 }
 fmt.Printf("WBD_WINDOWS_INNER_OS_MTU_APPLIED_V1 planned=%d applied=%d outer_config=%d\n",
  o.TunnelMTU,actualInner,o.ConnectionMTU)
 select{
 case <-pathChanged:return errors.Join(errM0WindowsPhysicalPathChanged,stop())
 default:
 }
 if synthetic.Is4(){
  // Exactly one original Game2/4 Rust owner prepares its generation's
  // synthetic TCP listener AFTER OS Applied+MTU CAS and arms an exact
  // WAL-owned Defender Allow (DNS-only when all/off).
  port,tcpErr:=group.Plan029GamePrepareNativeTCPAfterOSApply(ctx)
  if tcpErr!=nil{return errors.Join(fmt.Errorf("Game%d DNS/Direct TCP PREPARE: %w",count,tcpErr),stop())}
  if tcpErr=product.Plan029ArmOwnedDirectTCP(ctx,port);tcpErr!=nil{
   return errors.Join(fmt.Errorf("Game%d DNS/Direct exact Defender Allow: %w",count,tcpErr),stop())
  }
  if tcpErr=group.Plan029GameEnableNativeTCPAfterDefender(ctx,port);tcpErr!=nil{
   return errors.Join(fmt.Errorf("Game%d DNS/Direct TCP ENABLE: %w",count,tcpErr),stop())
  }
  fmt.Printf("WBD_PLAN029B_GAME_NATIVE_DNS_TCP_ENABLED lanes=%d business_split=%t port=%d synthetic=%s owned_allow=1 direct_business_nat=0\n",count,gameSplit.RouteMode!=0,port,synthetic)
 }
 fmt.Printf("WBD_WINDOWS_GAME_NATIVE_APPLIED lanes=%d fec=%d tls=1 rust=1 native_os_wal=1\n",count,fecMode)
 fmt.Println("WBD_WINDOWS_OS_APPLIED")
 fmt.Println("WBD_WINDOWS_CLIENT_READY")
 if applied!=nil{*applied=true}
 if o.reconnectReady!=nil{o.reconnectReady()}
 // Same diagnostic policy as Normal. Keep the GUI's light status
 // stream, but only emit heavy packet telemetry when explicitly requested.
 diagnostic:=os.Getenv("GITHUB_ACTIONS")=="true"||os.Getenv("WBD_NATIVE_TELEMETRY")=="1"
 interval:=2*time.Second
 if diagnostic{interval=time.Second}
 ticker:=time.NewTicker(interval);defer ticker.Stop()
 rotation,stopRotation:=m0WindowsArmRotation(o)
 defer func(){stopRotation()}()
 var retireTimer *time.Timer
 var retireCh <-chan time.Time
 defer func(){if retireTimer!=nil{retireTimer.Stop()}}()
 var retireUntil time.Time
 slot,cycle:=0,0
 var retiredLane,retiredPort int
 var runtimeErr error
 scheduledDNSFailures:=0
 var repairAfter [4]time.Time
 rotateSelected:=func(selected int)error{
   oldPort:=packet.flows[selected].LocalPort
   grace,fatal,turnErr:=packet.rotateGameLane(ctx,o,cfg,selected)
   if turnErr!=nil{
    if fatal{return turnErr}
    fmt.Printf("WBD_WINDOWS_GAME_SINGLE_LANE_RETRY lane=%d error=%v\n",selected+1,turnErr)
    stopRotation();rotation,stopRotation=m0WindowsArmRotation(o);return nil
   }
   cycle++;retiredLane=selected+1;retiredPort=int(oldPort)
   fmt.Printf("WBD_WINDOWS_GAME_SINGLE_LANE_READY lane=%d cycle=%d old_port=%d new_port=%d unchanged_siblings=%d grace_ms=%d same_game_adapter=1 unix_ms=%d\n",selected+1,cycle,oldPort,packet.flows[selected].LocalPort,count-1,grace.Milliseconds(),time.Now().UnixMilli())
   slot=(selected+1)%count
   retireTimer=time.NewTimer(grace);retireCh=retireTimer.C;retireUntil=time.Now().Add(grace+5*time.Second)
   stopRotation();rotation,stopRotation=m0WindowsArmRotation(o)
   return nil
 }
outer:
 for{
  select{
  case <-ctx.Done():break outer
  case <-rotation:
   if ctx.Err()!=nil{break outer}
   if divert{
    if e:=m0WindowsPrepareScheduledDNS(ctx,o,nextDNS,m0WindowsResolveConfiguredPeer);e!=nil{
     if ctx.Err()!=nil{break outer}
     scheduledDNSFailures++
     stopRotation();rotation,stopRotation=m0WindowsScheduledDNSRetry(o,scheduledDNSFailures,e)
     continue
    }
    if nextDNS.result.Selected.IsValid()&&nextDNS.result.Selected!=o.ServerIP{
     runtimeErr=m0WindowsTimedRotationDue();break outer
    }
    // Same authenticated peer: keep the group and rotate only this lane.
    *nextDNS=m0WindowsPreparedDNS{}
    scheduledDNSFailures=0
   }
   fmt.Printf("WBD_WINDOWS_TIMER_ROTATION_DUE scope=game_slot unix_ms=%d\n",time.Now().UnixMilli())
   if retireCh!=nil{rotation=nil;continue}
   if e:=rotateSelected(slot);e!=nil{runtimeErr=e;break outer}
  case <-retireCh:
   if ctx.Err()!=nil{break outer}
   done,e:=group.RetireNativeGameLane(ctx)
   if e!=nil||(!done&&!divert&&time.Now().After(retireUntil)){runtimeErr=errors.Join(e,fmt.Errorf("Game old RX retirement incomplete"));break outer}
   if !done{retireTimer.Reset(100*time.Millisecond);continue}
   fmt.Printf("WBD_WINDOWS_GAME_SINGLE_LANE_OLD_STOP lane=%d old_port=%d unix_ms=%d\n",retiredLane,retiredPort,time.Now().UnixMilli())
   retireCh=nil
   if rotation==nil{rotation,stopRotation=m0WindowsArmRotation(o)}
  case <-pathChanged:
   runtimeErr=errM0WindowsPhysicalPathChanged
   break outer
  case runtimeErr=<-packet.Errors():break outer
  case runtimeErr=<-failed:break outer
  case <-ticker.C:
   if ctx.Err()!=nil{break outer}
   if stateErr:=packet.HealthError(ctx);stateErr!=nil{
    if ctx.Err()!=nil{break outer}
    runtimeErr=fmt.Errorf("real Game Rust native driver/MTU failure: %w",stateErr)
    break outer
   }
   currentMTU,mtuErr:=product.RuntimeMTU(ctx)
   if ctx.Err()!=nil{break outer}
   if drift:=m0WindowsRuntimeMTUDrift(ctx,o.TunnelMTU,currentMTU,mtuErr);drift!=nil{
    runtimeErr=drift
    break outer
   }
   if retireCh==nil{
    mask,e:=group.NativeGameStaleLanes(ctx)
    if e!=nil{runtimeErr=e;break outer}
    now:=time.Now()
    for i:=0;i<count;i++{
     if mask&(1<<i)==0||now.Before(repairAfter[i]){continue}
     fmt.Printf("WBD_WINDOWS_GAME_LANE_REBUILD_DUE lane=%d authenticated_stale=1\n",i+1)
     e=rotateSelected(i)
     repairAfter[i]=time.Now().Add(30*time.Second)
     if e!=nil{runtimeErr=e;break outer}
     break
    }
   }
   snapshot:=packet.Stats()
   m0WindowsGameQualitySnapshot(fecMode,snapshot)
   if diagnostic{fmt.Println("WBD_WINDOWS_NATIVE_PACKET_TELEMETRY "+snapshot)}
  }
 }
 stopErr:=stop()
 // A true dead verdict may authorize a new generation only after owned Stop.
 if stopErr!=nil{return fmt.Errorf("Game native owned Stop failed after %v: %w",runtimeErr,stopErr)}
 fmt.Printf("WBD_WINDOWS_GAME_NATIVE_DISCONNECTED lanes=%d wal_restored=1 rust_stopped=1\n",count)
 return runtimeErr
}

func(p *m0WinRustGamePeer) rotateGameLane(ctx context.Context,o m0NativeV4Options,base realityfront.ClientAdmissionConfig,slot int)(grace time.Duration,fatal bool,err error){
 turn,cancel:=context.WithTimeout(ctx,m0WindowsLaneTurnBudget);defer cancel()
 ordinal,e:=m0WindowsReserveColdTupleOrdinal(o.StatePath);if e!=nil{return 0,fatal,e}
 port,e:=m0WindowsOriginalColdClientPort(o.SourcePort,ordinal);if e!=nil{return 0,fatal,e}
 cfg:=p.cfgs[slot];cfg.Flow.LocalPort=port
 transport,e:=p.group.BeginNativeGameLaneCandidate(turn,cfg,m0WindowsDivertSelected());if e!=nil{return 0,fatal,e}
 handed:=false
 var candidate *realityfront.V4WindowsGameLaneCandidate
 var readers sync.WaitGroup
 defer func(){
  // Before promotion only the new port/owner may be discarded. Do not
  // free its crypto while the native candidate RX still owns it.
  if !handed{
   closeErr:=transport.Close()
   readers.Wait()
   if closeErr!=nil{fatal=true;err=errors.Join(err,closeErr);return}
   if candidate!=nil{
    cleanup,cancel:=context.WithTimeout(context.Background(),15*time.Second)
    abortErr:=p.group.AbortNativeGameLaneCandidate(cleanup,candidate)
    cancel()
    if abortErr!=nil{fatal=true;err=errors.Join(err,abortErr)}
   }
  }else{readers.Wait()}
 }()
 var seed [4]byte
 if _,e=rand.Read(seed[:]);e!=nil{return 0,fatal,e}
 flow:=p.flows[slot];flow.LocalPort=port
 assoc,e:=faketcp.NewClientAssociation(flow,binary.BigEndian.Uint32(seed[:]),time.Second,transport.WriteSegment)
 if e!=nil{return 0,fatal,e};defer assoc.Close()
 failed:=make(chan error,1);early:=make(chan faketcp.Segment,64)
 handoff:=make(chan struct{});closeHandoff:=sync.OnceFunc(func(){close(handoff)});defer closeHandoff()
 readers.Add(1)
 go func(){
  defer readers.Done()
  fail:=func(e error){select{case failed<-e:default:};assoc.Close()}
  for{
   if assoc.State()==faketcp.ClientAssociationDetached{return}
   seg,e:=transport.ReadSegment()
   if e!=nil{select{case <-handoff:return;default:};fail(e);return}
   if assoc.State()!=faketcp.ClientAssociationDetached{
    if seg.IsIPv6()&&seg.Flags&(faketcp.FlagSYN|faketcp.FlagACK)==(faketcp.FlagSYN|faketcp.FlagACK)&&!m0WindowsPeerMSSValid(seg){
     fail(windowsclient.ErrN4NativeGuard);return
    }
    e=assoc.HandleSegment(seg,time.Now())
    if !errors.Is(e,faketcp.ErrClientDetached){
     if e==nil||errors.Is(e,faketcp.ErrClientHandshake)&&assoc.State()==faketcp.ClientAssociationSYNSent{continue}
     fail(e);return
    }
   }
   if handled,_:=assoc.RepeatGameColdFinalACK(&seg);handled{return}
   if len(seg.Payload)>0{early<-seg};return
  }
 }()
 if e=assoc.Start(time.Now());e!=nil{return 0,fatal,e}
 tick:=time.NewTicker(100*time.Millisecond);defer tick.Stop()
 established:=make(chan error,1);go func(){established<-assoc.WaitEstablished(turn)}()
 waitSyn:
 for{select{
 case <-turn.Done():return 0,fatal,turn.Err()
 case e:=<-failed:return 0,fatal,e
 case e:=<-established:if e!=nil{return 0,fatal,e};break waitSyn
 case <-tick.C:if _,e:=assoc.EmitRetransmitDue(time.Now());e!=nil{return 0,fatal,e}
 }}
 base.TLS.Timeout=m0WindowsLaneTLSBudget
 candidate,e=p.group.PrepareOriginalGameLaneCandidate(turn,assoc,base,uint8(slot+1))
 if e!=nil{return 0,false,e}
 closeHandoff()
 // Stage takes only the cold candidate reader/writer. The local selected
 // slot remains unchanged until native promotion. Legacy remote servers
 // may have already switched; that uncertainty must not stop siblings.
 if e=p.group.StageNativeLaneCandidate(turn,candidate,transport,flow.PeerPort);e!=nil{return 0,fatal,e}
 readers.Wait()
 for len(early)>0{seg:=<-early;if e=p.group.OfferNativeGameCandidateEarly(candidate,port,seg.Seq,seg.Payload);e!=nil{return 0,fatal,e}}
 proof,stopProof:=context.WithTimeout(turn,m0WindowsLaneProofBudget);defer stopProof()
 check:=time.NewTicker(25*time.Millisecond);defer check.Stop()
 for{
  ready,e:=p.group.NativeLaneCandidateReady(proof,candidate,transport)
  if e!=nil{return 0,false,e}
  if ready{break}
  select{case <-proof.Done():
   fmt.Printf("WBD_WINDOWS_GAME_SINGLE_LANE_PROOF_TIMEOUT lane=%d local_old_slot_preserved=1 remote_slot_unconfirmed=1\n",slot+1)
   return 0,false,proof.Err();case <-check.C:}
 }
 grace=m0WindowsRotationDelay(10*time.Second,20*time.Second)
 // Only an actual promotion command can leave local ownership uncertain.
 fatal=true
 handed=true
 if e=p.group.PromoteNativeGameLane(turn,candidate,port,grace);e!=nil{return 0,fatal,e}
 p.flows[slot]=flow;p.cfgs[slot]=cfg
 return grace,false,nil
}

