//go:build windows && wbd_v4_embedded_go
package main

// PLAN026: Normal/off product peer. Original Go stays in TLS and OS setup;
// Rust native owners handle every steady Wintun/NPF read, seal, open and send.
import (
 "context"
 "errors"
 "fmt"
 "sync"
 "time"
 "github.com/lly8666/wobuzhidao/internal/faketcp"
 "github.com/lly8666/wobuzhidao/internal/realityfront"
 "github.com/lly8666/wobuzhidao/internal/windowsclient"
)
type m0WinRustNativePeer struct{
 owner *realityfront.V4WindowsAuthenticatedClientOwner
 // Original owner remains the product OS/WAL anchor. Native MBB can
 // advance only the physical transport owner and its TLS session.
 rotationCurrent,rotationRetiring,rotationStaged *realityfront.V4WindowsAuthenticatedClientOwner
 rotationSession *realityfront.V4ClientSession
 rotationGeneration uint64
 endpoint *faketcp.XdpEndpoint
 cfg faketcp.NpcapConfig
 flow faketcp.ClientFlow
 early <-chan faketcp.Segment
 handoff chan struct{}
 readers *sync.WaitGroup
 wintun *windowsclient.N4RustWintunLoan
 xdp *faketcp.XdpEndpoint
 active bool
 last realityfront.V4WindowsNativeWorkerStatsV1
 effective realityfront.V4WindowsM2Effective
 fail chan error
 mode m0WindowsV4Mode
 initialProfile realityfront.FecV2Profile
 autoStartProfile realityfront.FecV2Profile
 autoPolicy realityfront.FecV2AutoPolicy
 healthInterval,healthDead,healthDormant uint32
 disableOuterRepair bool
 plan029Cold *realityfront.V4WindowsColdSplitConfig
 effectiveHealth realityfront.V4WindowsNativeHealthPolicyV1
 fixedMatureReported bool
 fixedInstalledReported bool
 autoController *realityfront.V4WindowsOriginalFEC2AutoController
 // The existing Auto low-frequency Quality snapshots are read at the
 // original 2s GUI status cadence, not from a data/packet callback.
 lowRatePrev realityfront.V4WindowsAutoQuality
 lowRateHavePrev bool
 lowRateLastGood time.Time
 lowRateApproxRTTMS uint32
 lowRateLossUpperTenthsPct uint32
}
func newM0WinRustNativePeer(owner *realityfront.V4WindowsAuthenticatedClientOwner,
 endpoint *faketcp.XdpEndpoint,cfg faketcp.NpcapConfig,flow faketcp.ClientFlow,
 early <-chan faketcp.Segment,handoff chan struct{},readers *sync.WaitGroup,
 mode m0WindowsV4Mode,initialProfile,autoStartProfile realityfront.FecV2Profile,
 autoPolicy realityfront.FecV2AutoPolicy,
)*m0WinRustNativePeer{
 return &m0WinRustNativePeer{owner:owner,endpoint:endpoint,cfg:cfg,
  flow:flow,early:early,handoff:handoff,readers:readers,fail:make(chan error,1),
  mode:mode,initialProfile:initialProfile,autoStartProfile:autoStartProfile,
  autoPolicy:autoPolicy}
}
func(p *m0WinRustNativePeer) BindNativeRing(ctx context.Context,
 ring *windowsclient.N4OriginalKernelPacketLease,id windowsclient.N4UnifiedIdentity)(err error){
 if p.active{return windowsclient.ErrN4NativeGuard}
 // On any partial attach failure, finish Rust (if started) before releasing
 // the exact pcap/Wintun ownership. This is a cold failure path, not a
 // defensive per-packet abstraction or a legacy data-plane fallback.
 defer func(){
  if err==nil{return}
  stopped,cancel:=context.WithTimeout(context.Background(),15*time.Second)
  defer cancel()
  err=errors.Join(err,p.DrainPeerAndKernelLoans(stopped,p.owner,nil,id))
 }()
 if err=p.owner.ArmBoundOriginalM2(ctx);err!=nil{return err}
 effectiveRepair,e:=p.owner.SetBoundOriginalOuterRepair(ctx,!p.disableOuterRepair)
 if e!=nil{return fmt.Errorf("original Rust outer repair readback: %w",e)}
 fmt.Printf("WBD_WINDOWS_OUTER_REPAIR_EFFECTIVE enabled=%d shadow_limit=%d source=original_rust_owner\n",
  effectiveRepair.V3Enabled,effectiveRepair.RepairShadowLimit)
 interval,dead:=p.healthInterval,p.healthDead
 if interval==0{interval=15}
 if dead==0{dead=90}
 p.effectiveHealth,err=p.owner.SetBoundNativeHealthPolicy(
  ctx,interval,dead,p.healthDormant)
 if err!=nil{return fmt.Errorf("original signed Rust Health 15s/90s cold policy: %w",err)}
 fmt.Printf("WBD_WINDOWS_NATIVE_HEALTH_EFFECTIVE keepalive_seconds=%d dead_after_seconds=%d idle_dormant_seconds=%d source=original_rust_authenticated_m2\\n",
  p.effectiveHealth.IntervalSeconds,p.effectiveHealth.DeadSeconds,
  p.effectiveHealth.DormantSeconds)
 if p.mode==m0WinModeFixed||p.mode==m0WinModeAuto{
  // This can only happen after real original-TLS feature7 and OS device
  // proof. The same Rust FixedStream owns revision1 and all parity.
  if err=p.owner.SelectBoundOriginalFEC2Initial(ctx,p.initialProfile);err!=nil{
   return err
  }
 }
 sendSeq,recvSeq,err:=p.owner.OriginalVerifiedTCPBoundaries()
 if err!=nil{return err}
 maxIPv4,err:=p.owner.BoundOriginalIPv4Budget(ctx)
 if err!=nil||maxIPv4<20{return windowsclient.ErrN4NativeGuard}
 p.effective,err=p.owner.ReadBoundOriginalM2Effective(ctx)
 if err!=nil||p.effective.BusinessIPv4MTU!=uint32(maxIPv4)||
  (p.effective.V3Enabled==0)!=p.disableOuterRepair{return windowsclient.ErrN4NativeGuard}
 // Reader sees the expected transfer close and exits without fatal error.
 close(p.handoff)
 handles,e:=p.endpoint.TakeNative(p.cfg.Generation);if e!=nil{return e}
 p.xdp=p.endpoint
 p.readers.Wait()
 rxHandle,txHandle:=handles[0],handles[1]
 p.wintun,err=ring.BorrowRustNativeRing(ctx);if err!=nil{return err}
 native,err:=p.wintun.Native();if err!=nil{return err}
 if native.WintunLUID!=id.WintunLUID||native.WintunIndex!=id.WintunIndex{
  return windowsclient.ErrN4NativeGuard
 }
 cfg:=realityfront.V4WindowsNativeIOV1{
  PathMTU:p.effective.PathMTU,
  InitialTXSeq:sendSeq,InitialRXSeq:recvSeq,
  LocalIP:p.flow.LocalIP,PeerIP:p.flow.PeerIP,
  LocalPort:p.flow.LocalPort,PeerPort:p.flow.PeerPort,
  SourceMAC:p.cfg.SourceMAC,NextHopMAC:p.cfg.NextHopMAC,
  CarrierKind:p.endpoint.CarrierKind(),
  RXCapture:rxHandle,TXCapture:txHandle,
  WintunSession:native.Session,WintunReadEvent:native.ReadEvent,
  Wintun:realityfront.V4WindowsWintunNativeFnsV1{
   Receive:native.Fns.Receive,Release:native.Fns.Release,
   Allocate:native.Fns.Allocate,Send:native.Fns.Send,
  },
 }
 mode:=uint32(0)
 switch p.mode {
 case m0WinModeNormal:
 case m0WinModeFixed:mode=1
 case m0WinModeAuto:mode=2
 default:return windowsclient.ErrN4NativeGuard
 }
 // Only explicit GitHub trial opens the private V3 symbol on the SAME
 // original credential owner, Npcap TX/RX and one signed Wintun session.
 // This V3 trial must not be called on an ordinary public DLL.
 aggressive:=p.mode==m0WinModeAuto&&p.autoPolicy==realityfront.FecV2Aggressive
 if p.plan029Cold!=nil{
  err=p.owner.StartNativeIOWithColdSplitProbe(ctx,cfg,mode,aggressive,*p.plan029Cold)
 }else{
  err=p.owner.StartNativeIOForModePolicy(ctx,cfg,mode,aggressive)
 }
 if err!=nil{return err}
 p.active=true
 // Auto M2 grading now lives on the same Rust TX worker (2s).
 // No second Go FecV2ControlRuntime goroutine in native hotpath.
 // At most the original Go 64-slot early buffer; Rust unique M3 opener
 // authenticates those bytes inside its RX worker before kernel delivery.
 for{
  select{
  case seg,ok:=<-p.early:
   if !ok{return nil}
   if len(seg.Payload)<51{continue}
   if err=p.owner.OfferNativeEarly(ctx,seg.Seq,seg.Payload);err!=nil{return err}
  default:return nil
  }
 }
}
// H2223: READY is a *local activation* result. Original credential
// TLS/M3 and the exact Wintun/NPF loans were verified in BindNativeRing;
// Connect performs the four real OS/WAL stages before calling here and
// reads back the OS configuration after. Real reverse application DATA is
// useful data-plane evidence, never a cold-start admission prerequisite.
// Retain the pre-existing interface name for the legacy Go steady A/B
// implementation, whose packet-level verifier is unchanged.
func(p *m0WinRustNativePeer) VerifyPeerFirstAndReverse(ctx context.Context,
 owner *realityfront.V4WindowsAuthenticatedClientOwner,
 tun *windowsclient.TUN,id windowsclient.N4UnifiedIdentity)error{
 if ctx==nil||p.owner!=owner||!p.active||tun==nil||
  p.wintun==nil||p.xdp==nil{return windowsclient.ErrN4NativeGuard}
 if err:=ctx.Err();err!=nil{return err}
 state,err:=owner.NativeIOStats(ctx)
 if err!=nil{return err}
 p.last=state
 if err=m0WindowsRustNativeStartupVerdict(state);err!=nil{return err}
 // Snapshot reports precisely the two Rust native worker owners, not
 // real kernel traffic, and the readback validates its C ABI separately.
 fmt.Printf("WBD_WINDOWS_NATIVE_STARTUP_READY source=original_go_tls_rust_native workers=%d tx_copied=%d rx_delivered=%d tx_after_rx=%d application_reverse_required=0\n",
  state.Workers,state.TXCopied,state.RXDelivered,state.TXAfterRX)
 return nil
}
func(p *m0WinRustNativePeer) DrainPeerAndKernelLoans(ctx context.Context,
 owner *realityfront.V4WindowsAuthenticatedClientOwner,
 tun *windowsclient.TUN,id windowsclient.N4UnifiedIdentity)error{
 if p.owner!=owner{return windowsclient.ErrN4NativeGuard}
 if p.autoController!=nil{
  p.autoController.Stop()
  p.autoController=nil
 }
 if p.active{
  // A failed join is not a stop receipt. Never free native handles that a
  // Rust worker might still own.
  if err:=p.owner.JoinNativeIO(ctx);err!=nil{return err}
  p.active=false
 }
 var err error
 // Both original workers have joined; no candidate or retiring RX can
 // still borrow its authenticated physical owner. OS anchor is stopped
 // later by the unchanged original product WAL transaction.
 seen:=map[*realityfront.V4WindowsAuthenticatedClientOwner]bool{p.owner:true}
 for _,member:=range []*realityfront.V4WindowsAuthenticatedClientOwner{p.rotationStaged,p.rotationRetiring,p.rotationCurrent}{
  if member==nil||seen[member]{continue};seen[member]=true
  if e:=member.StopScopedOwner(ctx);e!=nil{err=errors.Join(err,e)}
 }
 if err!=nil{return err}
 p.rotationStaged=nil;p.rotationRetiring=nil;p.rotationCurrent=nil
 if p.wintun!=nil{err=errors.Join(err,p.wintun.ReleaseAfterRustJoin());p.wintun=nil}
 if p.xdp!=nil{err=errors.Join(err,p.xdp.CloseAfterRustJoin());p.xdp=nil}
 return err
}
// Distinct from application success: RXDelivered and TXAfterRX are
// real Wintun business counters and are deliberately NOT READY gates.
func m0WindowsRustNativeStartupVerdict(
 state realityfront.V4WindowsNativeWorkerStatsV1,
)error{
 if state.WorkerError!=0{return m0WindowsRustNativeWorkerError(state.WorkerError)}
 return nil
}
// Only the native Rust HealthClock's authenticated 90s verdict may
// reauthorize. All ordinary kernel/crypto/driver errors remain fatal.
func m0WindowsRustNativeWorkerError(code int32)error{
 if code==6{return errM0NativeV4AuthenticatedPeerDead}
 return fmt.Errorf("Rust native worker rc=%d",code)
}
func(p *m0WinRustNativePeer) RefreshEffective(ctx context.Context)error{
 s,err:=p.owner.NativeIOStats(ctx);if err!=nil{return err}
 if s.WorkerError!=0{return m0WindowsRustNativeWorkerError(s.WorkerError)}
 p.last=s
 effectiveOwner:=p.owner
 if p.rotationCurrent!=nil{effectiveOwner=p.rotationCurrent}
 p.effective,err=effectiveOwner.ReadBoundOriginalM2Effective(ctx)
 if err!=nil{return err}
 if (p.effective.V3Enabled==0)!=p.disableOuterRepair{return fmt.Errorf("original Rust outer repair mode drift")}
 if p.mode==m0WinModeFixed&&(!p.fixedInstalledReported||!p.fixedMatureReported){
  // One existing 1Hz native readback. Fixed installed configuration is
  // independent of optional mature Quality; no extra network round.
  m,mErr:=effectiveOwner.ReadBoundOriginalFixedMature(ctx)
  if mErr!=nil{return fmt.Errorf("original Rust Fixed owner readback: %w",mErr)}
  if !p.fixedInstalledReported {
   if !m0WindowsFixedInstalledVerified(m,p.initialProfile){
    return fmt.Errorf("original Rust Fixed selected revision/profile not installed")
   }
   fmt.Printf("WBD_WINDOWS_FEC2_INSTALLED mode=fec-fixed profile=%d revision=%d applied=1 source=original_rust_owner\n",
    m.Profile,m.Revision)
   p.fixedInstalledReported=true
  }
  if !p.fixedMatureReported&&m0WindowsFixedMatureVerified(m){
   fmt.Printf("WBD_WINDOWS_FEC2_M2_MATURE_SCOPED mode=fec-fixed source=original_rust_authenticated_m2 copied_source=%d copied_parity=%d reverse_reports=%d positive_2s=%d covered_2s=%d censored=%d\n",
    m.CopiedSource,m.CopiedParity,m.ReverseReports,m.Positive2s,m.Covered2s,m.Censored)
   p.fixedMatureReported=true
  }
 }
 return nil
}
// Installation is real FixedStream selected profile/revision, not M2 quality.
func m0WindowsFixedInstalledVerified(m realityfront.V4WindowsFixedMatureReadback,
 selected realityfront.FecV2Profile)bool{
 return m.Version==1&&m.Size==72&&m.Applied==1&&
  m.Profile==uint32(selected)&&m.Revision>0&&m.Reserved==0
}
// Mature Quality remains a separate optional diagnostic, never Applied.
func m0WindowsFixedMatureVerified(m realityfront.V4WindowsFixedMatureReadback)bool{
 return m.Version==1&&m.Size==72&&m.Applied==1&&m.Censored==0&&
  m.CopiedSource>0&&m.CopiedParity>0&&m.ReverseReports>0&&
  m.Positive2s>0&&m.Covered2s>0
}
// H2226: coarse GUI-only estimate from the EXISTING low-frequency
// authenticated Quality close + mature report; no per-record M2 bitmap,
// new wire packet, QoS controller or Rust hot-path read.
// The mature receiver deliberately waits three seconds after CLOSE;
// subtract that fixed wait before exposing a rough round-trip feedback
// excess, which still INCLUDES native scheduling/queuing. GUI labels it
// as an estimate, never a latency SLA or precise TCP-style RTT.
func m0WindowsLowRateGuiEstimate(
 before,after realityfront.V4WindowsAutoQuality,
)(rttMS,lossUpperTenthsPct uint32,valid bool){
 if before.Revision==0||after.Revision!=before.Revision||
  before.Version!=1||after.Version!=1||before.Size!=after.Size{
  return 0,0,false
 }
 var d [14]uint64
 for i:=range d{
  if after.Counters[i]<before.Counters[i]{return 0,0,false}
  d[i]=after.Counters[i]-before.Counters[i]
 }
 first,positive,missing,ambiguous,censored:=d[0],d[1],d[2],d[3],d[4]
 if first<64||first!=positive+missing+ambiguous+censored||
  d[11]!=0||d[10]==0||d[13]==0||d[12]/d[13]>30_000_000_000{
  return 0,0,false
 }
 ageNS:=d[12]/d[13]
 if ageNS<3_000_000_000{return 0,0,false}
 upper:=missing+ambiguous+censored
 if upper>first{return 0,0,false}
 approx:=(ageNS-3_000_000_000+999_999)/1_000_000
 if approx<1{approx=1}
 if approx>60_000{return 0,0,false}
 // Ceil only: GUI upper bound must not round DOWN and claim better loss.
 upperTenths:=(upper*1000+first-1)/first
 if upperTenths>1000{return 0,0,false}
 return uint32(approx),uint32(upperTenths),true
}
func(p *m0WinRustNativePeer) Stats()m0NativeV4PacketStats{
 result:=m0NativeV4PacketStats{Mode:p.mode,TxPackets:p.last.TXCopied,
  RxFirstDelivered:p.last.RXDelivered,RejectedAuth:p.last.Rejected,
  EffectiveM2:p.effective}
 if p.mode==m0WinModeAuto&&p.active{
  ctx,cancel:=context.WithTimeout(context.Background(),2*time.Second)
  effectiveOwner:=p.owner
  if p.rotationCurrent!=nil{effectiveOwner=p.rotationCurrent}
  state,err:=effectiveOwner.ReadBoundRustAutoState(ctx)
  cancel()
  if err==nil{
   result.AutoRequestedRevision=state.RequestedRevision
   result.AutoAppliedRevision=state.AppliedRevision
   result.AutoDesiredProfile=realityfront.FecV2Profile(state.Profile)
   result.AutoPending=state.RequestedRevision!=state.AppliedRevision
  }else{result.AutoPolicyError=err.Error()}
  // Rust native Auto owns policy decisions on TX; this is only an
  // already-produced bounded Quality readback at the Go GUI 2s cadence.
  ctxQuality,cancelQuality:=context.WithTimeout(context.Background(),2*time.Second)
  q,qErr:=effectiveOwner.ReadBoundOriginalAutoQuality(ctxQuality)
  cancelQuality()
  if qErr==nil{
   if p.lowRateHavePrev{
    if q.Revision!=p.lowRatePrev.Revision{
     p.lowRateLastGood=time.Time{} // no cross-revision cached reading
    }else if ms,loss,ok:=m0WindowsLowRateGuiEstimate(p.lowRatePrev,q);ok{
     p.lowRateApproxRTTMS=ms
     p.lowRateLossUpperTenthsPct=loss
     p.lowRateLastGood=time.Now()
    }
   }
   p.lowRatePrev=q;p.lowRateHavePrev=true
  }
  if !p.lowRateLastGood.IsZero() &&
   time.Since(p.lowRateLastGood)<=20*time.Second{
   result.LowRateQualityValid=true
   result.LowRateApproxRTTMS=p.lowRateApproxRTTMS
   result.LowRateLossUpperTenthsPct=p.lowRateLossUpperTenthsPct
  }
 }
 return result
}
func(p *m0WinRustNativePeer) Errors()<-chan error{return p.fail}
func(p *m0WinRustNativePeer) RequestAutoStartProfile(
 profile realityfront.FecV2Profile,
)(realityfront.FecV2State,error){
 var result realityfront.FecV2State
 if p.mode!=m0WinModeAuto||!p.active||!profile.Valid(){
  return result,windowsclient.ErrN4NativeGuard
 }
 ctx,cancel:=context.WithTimeout(context.Background(),8*time.Second)
 defer cancel()
 effectiveOwner:=p.owner
 if p.rotationCurrent!=nil{effectiveOwner=p.rotationCurrent}
 current,err:=effectiveOwner.ReadBoundRustAutoState(ctx)
 if err!=nil||current.RequestedRevision==^uint64(0){
  return result,windowsclient.ErrN4NativeGuard
 }
 next:=current.RequestedRevision+1
 if err=effectiveOwner.RequestBoundOriginalFEC2Revision(ctx,profile,next);err!=nil{
  return result,err
 }
 // A config write is only requested. The Rust native M2 and actual
 // copied firstsend/parity give Applied separately on later readback.
 p.initialProfile=profile // same operator-selected start on the next TLS incarnation
 result.Initialized=true
 result.Mode=realityfront.FecV2Auto
 result.Desired=profile
 result.RequestedRevision=next
 result.AppliedRevision=current.AppliedRevision
 result.AppliedProfile=realityfront.FecV2Profile(current.Profile)
 return result,nil
}
