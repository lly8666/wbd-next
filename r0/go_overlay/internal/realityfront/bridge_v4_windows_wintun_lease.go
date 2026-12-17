//go:build windows && wbd_v4_embedded_go
package realityfront

// Shared M0 original Go credential-TLS Rust-owner / M4 native OS Wintun
// boundary. The M4 Windows device implementation MUST live in a one-way
// adapter package to avoid realityfront -> windowsclient -> datapath ->
// realityfront's forbidden Go import cycle.
import (
    "context"
    "errors"
    "net"
    "fmt"
    "runtime"
    "sync"
    "sync/atomic"
    "time"
    "unsafe"
)

// V4WindowsNativeDeviceIdentity is the precise same-process M4-created
// Wintun identity, NEVER operator config or a Rust-issued OS credential.
// Product Applied is always false until a separate OS/WFP/route transaction.
type V4WindowsNativeDeviceIdentity struct {
    Installation [16]byte
    Generation [16]byte
    LUID uint64
    InterfaceIndex uint32
    GUID string
    Alias string
}
type V4WindowsCurrentNativeDevice interface{
    // HoldCurrentNative must lock the original created-by-process Wintun
    // while independently reading its Win32 LUID/index/GUID and rejecting
    // mismatched identity before it returns the release closure.
    HoldCurrentNative(context.Context,V4WindowsNativeDeviceIdentity)(func(),error)
    VerifyCurrentNative(context.Context,V4WindowsNativeDeviceIdentity)error
}
// An M4-facing wrapper can only be instantiated through genuine original
// Go credential TLS; it does NOT implement a full Windows product owner.
type v4WindowsRealDeviceLease struct{
    // Initial OS-verified M4 Hold pins the genuine Wintun handle for the
    // entire epoch. Hot callers borrow this session under RLock; owned Stop
    // revokes it under Lock and waits for every in-flight FFI/packet call.
    mu sync.RWMutex
    invalid atomic.Bool
    lastAuditNS atomic.Int64
    bridge *v4WindowsNativeOwnerBridge
    device V4WindowsCurrentNativeDevice
    identity V4WindowsNativeDeviceIdentity
    release func()
    stopped bool
    maxIPv4 int
    // Immutable authenticated owner budget inputs, retained for a hot
    // replacement bound to the SAME device. No steady packet use.
    originalPathMTU uint32
    originalGeometry []uint32
}
type v4WindowsDeviceFenceV2 struct{
    Version,StructSize,Generation,Bound,Quiesced,Applied,IfIndex,Reserved uint32
    LUID uint64
}
func (b *v4WindowsNativeOwnerBridge) realNativeDeviceState()(v4WindowsDeviceFenceV2,error){
    var v v4WindowsDeviceFenceV2
    if b==nil||b.handle==0||b.deviceStateProc==nil{return v,errV4WindowsOwner}
    if err:=winOwnerCall(b.deviceStateProc,uintptr(b.handle),
        uintptr(unsafe.Pointer(&v)),uintptr(unsafe.Sizeof(v)));err!=nil{return v,err}
    if v.Version!=2||v.StructSize!=uint32(unsafe.Sizeof(v))||
        v.Generation!=uint32(b.handle>>32)||v.Reserved!=0||v.Applied!=0{
        return v,errV4WindowsOwner
    }
    return v,nil
}
func (b *v4WindowsNativeOwnerBridge) holdOriginalCreatedWintun(
    ctx context.Context,device V4WindowsCurrentNativeDevice,
    id V4WindowsNativeDeviceIdentity,geometry ...uint32,
)(*v4WindowsRealDeviceLease,error){
    return b.holdOriginalCreatedWintunBudget(ctx,device,id,0,geometry...)
}
func (b *v4WindowsNativeOwnerBridge) holdOriginalCreatedWintunBudget(
    ctx context.Context,device V4WindowsCurrentNativeDevice,
    id V4WindowsNativeDeviceIdentity,priorPathMTU uint32,geometry ...uint32,
)(*v4WindowsRealDeviceLease,error){
    if b==nil||device==nil||ctx==nil||b.dll==nil||b.handle==0||
        !b.committed||b.stopped||b.epoch==[16]byte{}||
        id.Generation!=b.epoch||id.Installation==[16]byte{}||
        id.InterfaceIndex==0||id.LUID==0||id.GUID==""||id.Alias==""||
        len(id.GUID)>64||len(id.Alias)>128{
        return nil,errV4WindowsOwner
    }
    if len(geometry)!=0&&len(geometry)!=2&&len(geometry)!=3{return nil,errV4WindowsOwner}
    if len(geometry)==3&&geometry[2]!=2&&geometry[2]!=3{return nil,errV4WindowsOwner}
    if len(geometry)>=2&&(geometry[0]<576||geometry[0]>1500||
        geometry[1]<576||geometry[1]>geometry[0]){return nil,errV4WindowsOwner}
    if err:=ctx.Err();err!=nil{return nil,err}
    state,err:=b.state()
    if err!=nil||state.phase!=2||state.applied!=0{return nil,errV4WindowsOwner}
    bound,err:=b.realNativeDeviceState()
    if err!=nil||bound.Bound!=0{return nil,errV4WindowsOwner}
    release,err:=device.HoldCurrentNative(ctx,id)
    if err!=nil{return nil,errors.Join(errV4WindowsOwner,err)}
    if release==nil{return nil,errV4WindowsOwner}
    if err:=ctx.Err();err!=nil{release();return nil,err}
    // A Go outer package MUST implement device using M4's exact original
    // real Wintun NativeIdentity/Reservation Hold. This inner call only
    // fences the Rust crypto generation; it cannot grant OS/WFP Apply.
    err=winOwnerCall(b.bindWintunProc,uintptr(b.handle),
        uintptr(unsafe.Pointer(&b.epoch[0])),16,
        uintptr(id.LUID),uintptr(id.InterfaceIndex))
    runtime.KeepAlive(b.epoch)
    if err!=nil{release();return nil,err}
    // Bind the actual Win32 adapter MTU ONCE per protected owner, while
    // the M4 created-by-process Wintun handle remains held. The original
    // FakeTCP SYN peer MSS and TLS record limit remain independent Rust caps.
    live,lookupErr:=net.InterfaceByIndex(int(id.InterfaceIndex))
    if lookupErr!=nil||live==nil||live.MTU<576{
        release()
        return nil,fmt.Errorf("%w: live native Wintun MTU cannot establish FrameBudget: %v",errV4WindowsOwner,lookupErr)
    }
    // The observed Win32 MTU can exceed this Rust arena's 2048B finite
    // frame ceiling; use the smaller bound, never claim the OS MTU is 2048.
    effectiveMTU:=live.MTU
    if effectiveMTU>2048{effectiveMTU=2048}
    if priorPathMTU!=0{
        // The original owner may have bound before the product applied
        // the planned inner MTU. Reuse that authenticated cold budget;
        // do not confuse the new current Wintun inner MTU with outer.
        if len(geometry)!=0||priorPathMTU<576||priorPathMTU>2048{
            release();return nil,errV4WindowsOwner
        }
        effectiveMTU=int(priorPathMTU)
    }
    procName:="wbd_m0_win_owner_v4_bind_real_path_mtu"
    if len(geometry)==2{procName="wbd_m0_win_owner_v5_bind_outer_inner_budget"}
    if len(geometry)==3{procName="wbd_m0_win_owner_v5_bind_game_outer_inner_budget"}
    proc,findErr:=b.dll.FindProc(procName)
    if findErr!=nil{
        release()
        return nil,fmt.Errorf("%w: native Rust FrameBudget ABI: %v",errV4WindowsOwner,findErr)
    }
    var maxIPv4 uint32
    args:=[]uintptr{uintptr(b.handle),uintptr(unsafe.Pointer(&b.epoch[0])),
        16,uintptr(id.LUID),uintptr(id.InterfaceIndex)}
    if len(geometry)>=2{
        // Outer user IP setting and planned INNER receiving Wintun MTU are
        // different units. The pre-Apply live Wintun number is not Applied.
        for _,value:=range geometry{args=append(args,uintptr(value))}
    }else{args=append(args,uintptr(effectiveMTU))}
    args=append(args,uintptr(unsafe.Pointer(&maxIPv4)))
    bindErr:=winOwnerCall(proc,args...)
    runtime.KeepAlive(b.epoch)
    if bindErr!=nil||maxIPv4<20||maxIPv4>2048{
        release()
        return nil,fmt.Errorf("%w: native FrameBudget original MTU/peer MSS: %v",errV4WindowsOwner,bindErr)
    }
    lease:=&v4WindowsRealDeviceLease{bridge:b,device:device,identity:id,release:release,maxIPv4:int(maxIPv4)}
    if len(geometry)!=0{lease.originalGeometry=append([]uint32(nil),geometry...)}else{lease.originalPathMTU=uint32(effectiveMTU)}
    lease.lastAuditNS.Store(time.Now().UnixNano())
    bound,err=b.realNativeDeviceState()
    if err!=nil||bound.Bound!=1||bound.Quiesced!=0||
        bound.LUID!=id.LUID||bound.IfIndex!=id.InterfaceIndex{
        // Preserve original live device hold on ambiguous Rust state.
        return lease,errV4WindowsOwner
    }
    return lease,nil
}
// borrowHot never upgrades authority: the original native M4
// HoldCurrentNative validated Win32 LUID/index/GUID and pinned the actual
// created handle at setup. Recheck generation every call; periodic OS
// identity audit detects external adapter invalidation without per-packet
// IP Helper/kernel queries. A real kernel I/O failure still stops the owner.
func (lease *v4WindowsRealDeviceLease) borrowHot(ctx context.Context)(func(),error){
    if lease==nil||ctx==nil{return nil,errV4WindowsOwner}
    if err:=ctx.Err();err!=nil{return nil,err}
    lease.mu.RLock()
    b:=lease.bridge
    if lease.stopped||lease.release==nil||lease.device==nil||b==nil||
       b.handle==0||!b.committed||b.stopped||
       b.epoch!=lease.identity.Generation||lease.invalid.Load(){
        lease.mu.RUnlock()
        return nil,errV4WindowsOwner
    }
    now:=time.Now().UnixNano()
    previous:=lease.lastAuditNS.Load()
    if now-previous>=int64(time.Second) && lease.lastAuditNS.CompareAndSwap(previous,now) {
        if err:=lease.device.VerifyCurrentNative(ctx,lease.identity);err!=nil{
            lease.invalid.Store(true)
            lease.mu.RUnlock()
            return nil,errors.Join(errV4WindowsOwner,err)
        }
    }
    return lease.mu.RUnlock,nil
}
func (lease *v4WindowsRealDeviceLease) quiesceAndStopRustOnly(ctx context.Context)error{
    if lease==nil||lease.bridge==nil||ctx==nil{return errV4WindowsOwner}
    if err:=ctx.Err();err!=nil{return err}
    lease.mu.Lock()
    defer lease.mu.Unlock()
    if lease.stopped{return nil}
    b:=lease.bridge
    if b.handle==0||!b.committed||lease.release==nil{return errV4WindowsOwner}
    if err:=lease.device.VerifyCurrentNative(ctx,lease.identity);err!=nil{
        return errors.Join(errV4WindowsOwner,err)
    }
    if err:=winOwnerCall(b.quiesceWintunProc,uintptr(b.handle),
        uintptr(unsafe.Pointer(&b.epoch[0])),16,
        uintptr(lease.identity.LUID),uintptr(lease.identity.InterfaceIndex));err!=nil{return err}
    state,err:=b.realNativeDeviceState()
    if err!=nil||state.Bound!=1||state.Quiesced!=1||
        state.Applied!=0||state.LUID!=lease.identity.LUID||
        state.IfIndex!=lease.identity.InterfaceIndex{return errV4WindowsOwner}
    if err:=b.stopRustOwnerOnly();err!=nil{return err}
    lease.invalid.Store(true)
    lease.release()
    lease.release=nil
    lease.stopped=true
    return nil
}
