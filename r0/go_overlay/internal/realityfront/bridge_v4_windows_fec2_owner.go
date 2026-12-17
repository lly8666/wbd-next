//go:build windows && wbd_v4_embedded_go
package realityfront

// PLAN024 original Go TLS credential-verified Windows Fixed/Auto feature7
// owner -> the SAME M1/M3 Rust AEAD/PN and RS16 first-delivery C ABI.
// These calls do NOT assert Go authenticated M2 applied-revision, kernel
// packet copy, native WFP or a public WinForms Applied/Disconnected state.
import (
 "context"
 "encoding/binary"
 "errors"
 "fmt"
 "runtime"
 "unsafe"
 "github.com/lly8666/wobuzhidao/internal/faketcp"
)
type V4WindowsFEC2Delivery struct{
 BlockID uint64
 SourceIndex uint32
 Recovered bool
 IPv4 []byte
}
type winFec2RawDelivery struct{
 BlockID uint64
 Index,Length,Recovered uint32
 Frame [2048]byte
}
func V4WindowsEstablishOriginalFEC2ClientOwner(
 ctx context.Context,library string,assoc *faketcp.ClientAssociation,
 cfg ClientAdmissionConfig,normalFixedProfilePlusOne uint8,startupPadding ...uint8,
)(*V4WindowsAuthenticatedClientOwner,*V4ClientSession,error){
 return V4WindowsEstablishOriginalFEC2ClientOwnerWithQoS(ctx,library,assoc,cfg,
  normalFixedProfilePlusOne,ClientQoS{},startupPadding...)
}
func V4WindowsEstablishOriginalFEC2ClientOwnerWithQoS(
 ctx context.Context,library string,assoc *faketcp.ClientAssociation,
 cfg ClientAdmissionConfig,normalFixedProfilePlusOne uint8,qos ClientQoS,startupPadding ...uint8,
)(*V4WindowsAuthenticatedClientOwner,*V4ClientSession,error){
 if len(startupPadding)>1{return nil,nil,ErrAdmissionUnsupported}
 mode:=uint8(0)
 if len(startupPadding)==1{mode=startupPadding[0]}
 if mode>2{return nil,nil,ErrAdmissionUnsupported}
 if ctx==nil||assoc==nil||assoc.BootstrapConn()==nil||
  cfg.Policy.Transport!=TransportNormal||
  cfg.Policy.FECMode==FECOff||
  (cfg.Policy.FECMode==FECFixed&&(normalFixedProfilePlusOne<1||normalFixedProfilePlusOne>7))||
  (cfg.Policy.FECMode==FECAuto&&normalFixedProfilePlusOne!=0)||
  cfg.Policy.DesiredLanes!=1||cfg.DesiredLanes!=1{
  return nil,nil,ErrAdmissionUnsupported
 }
 native,err:=newV4WindowsPrivateOwnerBridge(library)
 if err!=nil{return nil,nil,err}
 session,err:=EstablishClientV4(ctx,assoc.BootstrapConn(),cfg,
  V4ClientOptions{DataPlaneReady:true,fec2Product:true,NormalFec:normalFixedProfilePlusOne,StartupPadding:mode,QoS:qos})
 if err!=nil{return nil,nil,err}
 handoff,err:=assoc.Detach()
 if err!=nil{return nil,nil,err}
 for j:=0;j<2;j++{_,_=assoc.RepeatGameColdFinalACK(nil)}
 if err=native.prepareAuthenticatedClient(session,handoff,assoc.Flow());err!=nil{
  return nil,nil,errors.Join(errV4WindowsOwner,err)
 }
 state,err:=native.state()
 if err!=nil||state.phase!=2||state.applied!=0||state.generation==0||
  state.server!=0{return nil,nil,errV4WindowsOwner}
 return &V4WindowsAuthenticatedClientOwner{bridge:native},session,nil
}
func V4WindowsEstablishOriginalFEC2ServerOwner(
 ctx context.Context,library string,assoc *faketcp.ServerAssociation,
 cfg ServerAdmissionConfig,opts V4ServerOptions,
)(*V4WindowsAuthenticatedServerOwner,*V4ServerSession,error){
 if ctx==nil||assoc==nil||opts.ownerBridge!=nil{return nil,nil,ErrAdmissionParams}
 b,err:=newV4WindowsPrivateOwnerBridge(library)
 if err!=nil{return nil,nil,err}
 opts.DataPlaneReady=true
 opts.ownerBridge=b
 opts.fec2Product=true
 session,err:=EstablishServerV4(ctx,assoc,cfg,opts)
 if err!=nil{return nil,nil,err}
 state,err:=b.state()
 if err!=nil||state.phase!=2||state.server!=1||state.applied!=0||
  state.generation==0||!b.committed{return nil,nil,errV4WindowsOwner}
 return &V4WindowsAuthenticatedServerOwner{bridge:b},session,nil
}
func winFec2Source(blockID uint64,index uint8,ipv4 []byte,maxBudget int)([]byte,error){
 if blockID==0||index>=16||maxBudget<20||len(ipv4)<20||len(ipv4)>maxBudget||
  ipv4[0]>>4!=4||ipv4[0]&15<5{return nil,errV4WindowsOwner}
 out:=make([]byte,10+len(ipv4))
 binary.BigEndian.PutUint64(out[:8],blockID)
 out[8]=index
 copy(out[10:],ipv4)
 return out,nil
}
func winFec2Sealer(ctx context.Context,bridge *v4WindowsNativeOwnerBridge,
 device *v4WindowsRealDeviceLease,kind uint32,symbol []byte,
)([]byte,uint32,uint64,error){
 if ctx==nil||bridge==nil||device==nil||bridge.handle==0||
  (kind!=2&&kind!=3)||len(symbol)<10||len(symbol)>device.maxIPv4+14{
  return nil,0,0,errV4WindowsOwner
 }
 if err:=ctx.Err();err!=nil{return nil,0,0,err}
 borrowRelease,borrowErr:=device.borrowHot(ctx)
 if borrowErr!=nil{return nil,0,0,errors.Join(errV4WindowsOwner,borrowErr)}
 defer borrowRelease()
 proc,err:=bridge.dll.FindProc("wbd_m0_win_owner_v4_fec2_seal")
 if err!=nil{return nil,0,0,err}
 wire:=make([]byte,len(symbol)+31)
 var used uintptr
 var seq uint32
 var pn uint64
 err=winOwnerCall(proc,uintptr(bridge.handle),
  uintptr(unsafe.Pointer(&bridge.epoch[0])),16,
  uintptr(device.identity.LUID),uintptr(device.identity.InterfaceIndex),
  uintptr(kind),uintptr(unsafe.Pointer(&symbol[0])),uintptr(len(symbol)),
  uintptr(unsafe.Pointer(&wire[0])),uintptr(len(wire)),
  uintptr(unsafe.Pointer(&used)),
  uintptr(unsafe.Pointer(&seq)),uintptr(unsafe.Pointer(&pn)))
 runtime.KeepAlive(bridge.epoch);runtime.KeepAlive(symbol);runtime.KeepAlive(wire)
 if err!=nil||used!=uintptr(len(wire)){return nil,0,0,errors.Join(errV4WindowsOwner,err)}
 return wire,seq,pn,nil
}
// Preserve the exact Rust ABI status across the Go FEC2 RX boundary.
// INVALID(1) is a packet rejection in the existing transport contract;
// a missing DLL, unknown owner, capacity, phase or Stop fault remains fatal.
// A prior rc=%v wrapper erased the typed code and killed real Auto traffic.
func winFec2OpenCallStatus(count uint32, callErr error) error{
 if callErr!=nil{
  return fmt.Errorf("%w: FEC2 original native count=%d rc=%w",errV4WindowsOwner,count,callErr)
 }
 if count>16{
  return fmt.Errorf("%w: FEC2 original native delivery count=%d exceeds 16",errV4WindowsOwner,count)
 }
 return nil
}
func winFec2Opener(ctx context.Context,bridge *v4WindowsNativeOwnerBridge,
 device *v4WindowsRealDeviceLease,seq uint32,wire []byte,
)([]V4WindowsFEC2Delivery,error){
 if ctx==nil||bridge==nil||device==nil||bridge.handle==0||
  len(wire)<=31||len(wire)>device.maxIPv4+14+31{
  return nil,fmt.Errorf("%w: FEC2 opener preflight input=%d device=%t",errV4WindowsOwner,len(wire),device!=nil)
 }
 if err:=ctx.Err();err!=nil{return nil,err}
 borrowRelease,borrowErr:=device.borrowHot(ctx)
 if borrowErr!=nil{return nil,errors.Join(errV4WindowsOwner,borrowErr)}
 defer borrowRelease()
 proc,err:=bridge.dll.FindProc("wbd_m0_win_owner_v4_fec2_open")
 if err!=nil{return nil,fmt.Errorf("original Rust FEC2 open ABI missing: %w",err)}
 raw:=make([]winFec2RawDelivery,16)
 var count uint32
 err=winOwnerCall(proc,uintptr(bridge.handle),
  uintptr(unsafe.Pointer(&bridge.epoch[0])),16,
  uintptr(device.identity.LUID),uintptr(device.identity.InterfaceIndex),
  uintptr(seq),uintptr(unsafe.Pointer(&wire[0])),uintptr(len(wire)),
  uintptr(unsafe.Pointer(&raw[0])),uintptr(len(raw)),
  uintptr(unsafe.Pointer(&count)))
 runtime.KeepAlive(bridge.epoch);runtime.KeepAlive(wire);runtime.KeepAlive(raw)
 if statusErr:=winFec2OpenCallStatus(count,err);statusErr!=nil{
  return nil,statusErr
 }
 out:=make([]V4WindowsFEC2Delivery,0,count)
 for i:=uint32(0);i<count;i++{
  v:=raw[i]
  if v.BlockID==0||v.Index>=16||v.Length<20||v.Length>uint32(device.maxIPv4)||
   v.Frame[0]>>4!=4||v.Frame[0]&15<5{
   return nil,fmt.Errorf("%w: FEC2 first-delivery invalid block=%d index=%d len=%d max_ipv4=%d version=%d",
    errV4WindowsOwner,v.BlockID,v.Index,v.Length,device.maxIPv4,v.Frame[0]>>4)
  }
  out=append(out,V4WindowsFEC2Delivery{
   BlockID:v.BlockID,SourceIndex:v.Index,Recovered:v.Recovered==1,
   IPv4:append([]byte(nil),v.Frame[:v.Length]...),
  })
 }
 return out,nil
}
// EncodeBoundOriginalFEC2Repair uses ONLY shared Rust codec Rs16 on the
// current original credential-TLS Wintun generation, not a duplicate Go
// parity algorithm. Returns an UNSEALED canonical kind3 symbol. A valid
// authenticated feature7 M2 applied profile/revision is required by the
// public scheduler BEFORE it chooses profile and calls this helper.
func(s *V4WindowsAuthenticatedClientOwner) EncodeBoundOriginalFEC2Repair(
 ctx context.Context,blockID uint64,profile,row uint32,frames [][]byte,
)([]byte,error){
 if s==nil||s.bridge==nil||s.device==nil||ctx==nil||
  blockID==0||profile>6||row>=16||len(frames)<1||len(frames)>16{
  return nil,errV4WindowsOwner
 }
 if err:=ctx.Err();err!=nil{return nil,err}
 borrowRelease,borrowErr:=s.device.borrowHot(ctx)
 if borrowErr!=nil{return nil,errors.Join(errV4WindowsOwner,borrowErr)}
 defer borrowRelease()
 state,err:=s.OriginalOwnerReadback()
 if err!=nil||!state.OwnerActive||!state.DeviceBound||
  state.DeviceQuiesced||state.ServerSide{return nil,errV4WindowsOwner}
 proc,err:=s.bridge.dll.FindProc("wbd_m0_win_owner_v4_fec2_encode_repair")
 if err!=nil{return nil,fmt.Errorf("%w: original Rust RS16 writer ABI: %v",errV4WindowsOwner,err)}
 // Fixed 2048B ABI slots with strict lengths, bounded 16 sources. Large
 // buffers are ephemeral per block, not per packet or hidden Go keys.
 slots:=make([]byte,2048*len(frames))
 lengths:=make([]uint32,len(frames))
 for i,frame:=range frames{
  if len(frame)<20||len(frame)>s.device.maxIPv4||
   frame[0]>>4!=4||frame[0]&15<5{return nil,errV4WindowsOwner}
  copy(slots[i*2048:],frame)
  lengths[i]=uint32(len(frame))
 }
 buffer:=make([]byte,2048)
 var used uintptr
 err=winOwnerCall(proc,uintptr(s.bridge.handle),
  uintptr(unsafe.Pointer(&s.bridge.epoch[0])),16,
  uintptr(s.device.identity.LUID),uintptr(s.device.identity.InterfaceIndex),
  uintptr(blockID),uintptr(profile),uintptr(row),
  uintptr(unsafe.Pointer(&slots[0])),uintptr(unsafe.Pointer(&lengths[0])),
  uintptr(len(frames)),uintptr(unsafe.Pointer(&buffer[0])),
  uintptr(len(buffer)),uintptr(unsafe.Pointer(&used)))
 runtime.KeepAlive(s.bridge.epoch);runtime.KeepAlive(slots)
 runtime.KeepAlive(lengths);runtime.KeepAlive(buffer)
 if err!=nil||used<34||used>uintptr(s.device.maxIPv4+14){
  return nil,errors.Join(errV4WindowsOwner,err)
 }
 return buffer[:used],nil
}
// A parity packet MUST consume its own Rust AEAD packet number and its
// canonical original TCP sequence. The repair generator cannot assert
// an M2 Applied revision or mark a missing business frame received.
func(s *V4WindowsAuthenticatedClientOwner) SealBoundOriginalFEC2Repair(
 ctx context.Context,blockID uint64,profile,row uint32,frames [][]byte,
)([]byte,uint32,uint64,error){
 symbol,err:=s.EncodeBoundOriginalFEC2Repair(ctx,blockID,profile,row,frames)
 if err!=nil{return nil,0,0,err}
 return winFec2Sealer(ctx,s.bridge,s.device,3,symbol)
}

func(s *V4WindowsAuthenticatedClientOwner) SealBoundOriginalFEC2Source(
 ctx context.Context,blockID uint64,index uint8,ipv4 []byte,
)([]byte,uint32,uint64,error){
 if s==nil||s.bridge==nil||s.device==nil{return nil,0,0,errV4WindowsOwner}
 // winFec2Sealer borrows the genuine M4 lease. Rust checks PH_ACTIVE,
 // epoch/generation/LUID/index on the same FFI, so pre-readback is redundant.
  symbol,err:=winFec2Source(blockID,index,ipv4,s.device.maxIPv4)
 if err!=nil{return nil,0,0,err}
 return winFec2Sealer(ctx,s.bridge,s.device,2,symbol)
}
func(s *V4WindowsAuthenticatedClientOwner) OpenBoundOriginalFEC2(
 ctx context.Context,seq uint32,wire []byte,
)([]V4WindowsFEC2Delivery,error){
 if s==nil||s.bridge==nil||s.device==nil{return nil,errV4WindowsOwner}
 // winFec2Opener borrows authentic session lease and Rust repeats
 // v3_ready plus M3 crypto/replay. No status-snapshot FFI per RX record.
  return winFec2Opener(ctx,s.bridge,s.device,seq,wire)
}
func(s *V4WindowsAuthenticatedServerOwner) SealBoundOriginalFEC2Source(
 ctx context.Context,blockID uint64,index uint8,ipv4 []byte,
)([]byte,uint32,uint64,error){
 if s==nil||s.bridge==nil||s.device==nil{return nil,0,0,errV4WindowsOwner}
 if err:=s.checkedBound(ctx);err!=nil{return nil,0,0,err}
 symbol,err:=winFec2Source(blockID,index,ipv4,s.device.maxIPv4)
 if err!=nil{return nil,0,0,err}
 return winFec2Sealer(ctx,s.bridge,s.device,2,symbol)
}
func(s *V4WindowsAuthenticatedServerOwner) OpenBoundOriginalFEC2(
 ctx context.Context,seq uint32,wire []byte,
)([]V4WindowsFEC2Delivery,error){
 if s==nil||s.bridge==nil||s.device==nil{return nil,errV4WindowsOwner}
 if err:=s.checkedBound(ctx);err!=nil{return nil,err}
 return winFec2Opener(ctx,s.bridge,s.device,seq,wire)
}
