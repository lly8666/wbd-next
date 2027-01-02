//go:build linux && cgo && wbd_v4_embedded_go && wbd_virtual_lan_m4_experiment

package faketcp

/*
#include <stdint.h>
#include <stddef.h>
typedef struct {
 uint32_t version,size;
 uint8_t guest[4],gateway[4],mask[4],server[4];
 uint32_t lease_seconds,host_ifindex,host_mtu,consumer_cap;
 uint64_t carrier_id;
} WbdVirtualColdInfoV1;
typedef struct {
 uint8_t src[4],dst[4];
 uint16_t src_port,dst_port;
 uint32_t seq32,ack32;
} WbdVirtualLateScopeV1;
extern int32_t wbd_m0_android_virtual_cold_register_fd_v1(int32_t,const uint8_t*,size_t,uint32_t,uint64_t*);
extern int32_t wbd_m0_android_virtual_cold_establish_v1(uint64_t,const uint8_t*,const uint8_t*,WbdVirtualColdInfoV1*,size_t);
extern int32_t wbd_m0_android_virtual_cold_poll_read_v1(uint64_t,uint16_t);
extern int32_t wbd_m0_android_virtual_cold_read_v1(uint64_t,uint8_t*,size_t,size_t*);
extern int32_t wbd_m0_android_virtual_cold_submit_ipv4_v1(uint64_t,const uint8_t*,size_t);
extern int32_t wbd_m0_android_virtual_cold_wait_write_v1(uint64_t,uint16_t);
extern int32_t wbd_m0_android_virtual_cold_quiesce_rx_v1(uint64_t);
extern int32_t wbd_m0_android_virtual_cold_consume_entry_v1(uint64_t,uint64_t,const WbdVirtualLateScopeV1*,size_t);
extern int32_t wbd_m0_android_virtual_cold_start_entry_v1(uint64_t,uint64_t);
extern int32_t wbd_m0_android_virtual_cold_late_ack_v1(uint64_t,const uint8_t*,size_t);
extern int32_t wbd_m0_android_virtual_cold_revoke_late_v1(uint64_t);
extern int32_t wbd_m0_android_virtual_cold_stop_v1(uint64_t);
*/
import "C"

import (
    "context"
    "errors"
    "fmt"
    "net"
    "sync"
    "sync/atomic"
    "unsafe"

    "golang.org/x/sys/unix"
)

type VirtualColdInfo struct{
    Guest,Gateway,Mask,Server [4]byte
    LeaseSeconds,HostIfIndex,HostMTU,ConsumerCap uint32
    CarrierID uint64
}
var ErrVirtualNoPhysicalFilter=errors.New("virtual TAP ownership is not a physical raw socket filter")
var ErrVirtualReaderClaimed=errors.New("virtual carrier already has a sole cold reader")

// The only stable token is a native same-engine registry handle. Go never
// owns a Rust pointer or duplicates a TAP fd. TX mutex is cold-only (plus
// the six limited late control sends); actual M4 DATA never traverses Go.
type VirtualColdEndpoint struct{
    token atomic.Uint64
    readerMode atomic.Uint32
    txMu sync.Mutex
    info VirtualColdInfo
    id uint16
    transferred bool
    lateRevoked bool
}
func OpenVirtualColdEndpoint(ctx context.Context,ownedFD int,name string,maxL3 uint32,mac [6]byte,xid [4]byte)(*VirtualColdEndpoint,error){
    // Ownership is transferred on entry, including early Go argument error.
    if ownedFD<3{return nil,fmt.Errorf("virtual carrier invalid owned fd")}
    if ctx==nil||len(name)==0||len(name)>15||ctx.Err()!=nil{
        _=unix.Close(ownedFD);return nil,fmt.Errorf("virtual carrier invalid/canceled open")
    }
    b:=[]byte(name);var h C.uint64_t
    rc:=C.wbd_m0_android_virtual_cold_register_fd_v1(C.int32_t(ownedFD),(*C.uint8_t)(unsafe.Pointer(&b[0])),C.size_t(len(b)),C.uint32_t(maxL3),&h)
    if rc!=0||h==0{return nil,fmt.Errorf("virtual register/link readback=%d",int(rc))}
    ep:=&VirtualColdEndpoint{id:1};ep.token.Store(uint64(h))
    // Native Stop has real setup cancel/wait. Keep it independent of the
    // synchronous establish C call and join that watcher before returning.
    done:=make(chan struct{});watch:=make(chan struct{})
    var stopped atomic.Bool
    var stopErr error
    go func(){defer close(watch)
        select{case <-done:return;case <-ctx.Done():stopped.Store(true);stopErr=ep.Close()}
    }()
    var info C.WbdVirtualColdInfoV1
    rc=C.wbd_m0_android_virtual_cold_establish_v1(h,(*C.uint8_t)(unsafe.Pointer(&mac[0])),(*C.uint8_t)(unsafe.Pointer(&xid[0])),&info,C.size_t(unsafe.Sizeof(info)))
    close(done);<-watch
    if rc!=0||ctx.Err()!=nil||stopped.Load(){
        if !stopped.Load(){stopErr=ep.Close()}
        result:=errors.Join(fmt.Errorf("virtual DORA/ARP establish=%d",int(rc)),ctx.Err(),stopErr)
        if stopErr!=nil{return ep,result} // actual token still owned; caller must retry Stop
        return nil,result
    }
    if info.version!=1||info.size!=C.uint32_t(unsafe.Sizeof(info)){
        closeErr:=ep.Close();result:=errors.Join(fmt.Errorf("virtual info ABI mismatch"),closeErr)
        if closeErr!=nil{return ep,result};return nil,result
    }
    for i:=0;i<4;i++{ep.info.Guest[i]=byte(info.guest[i]);ep.info.Gateway[i]=byte(info.gateway[i]);ep.info.Mask[i]=byte(info.mask[i]);ep.info.Server[i]=byte(info.server[i])}
    ep.info.LeaseSeconds=uint32(info.lease_seconds);ep.info.HostIfIndex=uint32(info.host_ifindex);ep.info.HostMTU=uint32(info.host_mtu)
    ep.info.ConsumerCap=uint32(info.consumer_cap);ep.info.CarrierID=uint64(info.carrier_id)
    return ep,nil
}
func(e *VirtualColdEndpoint) Info()VirtualColdInfo{return e.info}
func(e *VirtualColdEndpoint) handle()C.uint64_t{return C.uint64_t(e.token.Load())}
func(e *VirtualColdEndpoint) readOne()(Segment,[]byte,bool,error){
    var z Segment
    h:=e.handle();if h==0{return z,nil,false,net.ErrClosed}
    rc:=C.wbd_m0_android_virtual_cold_poll_read_v1(h,5)
    if rc==0{return z,nil,false,nil};if rc!=1{return z,nil,false,fmt.Errorf("virtual cold poll=%d",int(rc))}
    owned:=make([]byte,int(e.info.ConsumerCap));var n C.size_t
    rc=C.wbd_m0_android_virtual_cold_read_v1(h,(*C.uint8_t)(unsafe.Pointer(&owned[0])),C.size_t(len(owned)),&n)
    if rc==0||rc==2{return z,nil,false,nil}
    if rc!=1||n==0||int(n)>len(owned){return z,nil,false,fmt.Errorf("virtual cold RX=%d len=%d",int(rc),uint64(n))}
    owned=owned[:int(n)]
    seg,err:=ParseOuterTCP(owned)
    if err!=nil||seg.IsIPv6()||seg.DstIP!=e.info.Guest{return z,nil,false,nil}
    return seg,owned,true,nil
}
// Structural physical interface compatibility for callers that require it.
// The actual virtual association claims Gate and never invokes this legacy
// blocking reader concurrently; concurrent direct reads are rejected.
func(e *VirtualColdEndpoint) ReadSegment()(Segment,[]byte,error){
    if !e.readerMode.CompareAndSwap(0,2){return Segment{},nil,ErrVirtualReaderClaimed}
    defer e.readerMode.CompareAndSwap(2,0)
    for{s,p,ok,err:=e.readOne();if err!=nil{return Segment{},nil,err};if ok{return s,p,nil}}
}
func(e *VirtualColdEndpoint) ExcludeDetachedDataSet([]DetachedPeer)error{return ErrVirtualNoPhysicalFilter}
func(e *VirtualColdEndpoint) RestoreOriginalBootstrapPortFilter()error{return ErrVirtualNoPhysicalFilter}
func(e *VirtualColdEndpoint) WriteSegment(s Segment)([]byte,error){
    e.txMu.Lock();defer e.txMu.Unlock()
    h:=e.handle();if h==0{return nil,net.ErrClosed}
    if s.IsIPv6()||s.SrcIP!=e.info.Guest{return nil,fmt.Errorf("virtual IPv4 guest source mismatch")}
    // Retain original raw packet IP-ID advancement and legacy marshal.
    // No replay of a single frozen IP datagram for late controls.
    if e.transferred&&(e.lateRevoked||s.Flags!=FlagACK||s.Window!=0||s.SACKN!=0||len(s.Payload)!=0){return nil,fmt.Errorf("virtual DATA/reader authority transferred")}
    packet:=MarshalSegment(s,e.id,PacketPersonaLegacy);e.id++
    p:=(*C.uint8_t)(unsafe.Pointer(&packet[0]))
    var rc C.int32_t
    if e.transferred{
        // One invocation consumes one of the six actual original timers;
        // never retry an uncertain/failed late cap as an extra invocation.
        rc=C.wbd_m0_android_virtual_cold_late_ack_v1(h,p,C.size_t(len(packet)))
    }else{
        for i:=0;i<40;i++{
            rc=C.wbd_m0_android_virtual_cold_submit_ipv4_v1(h,p,C.size_t(len(packet)))
            if rc!=2{break} // only definite EAGAIN: actual writable wait
            if r:=C.wbd_m0_android_virtual_cold_wait_write_v1(h,5);r<0{return nil,fmt.Errorf("virtual cold writable=%d",int(r))}
        }
    }
    if rc!=0{return nil,fmt.Errorf("virtual original packet submit=%d",int(rc))}
    return packet,nil
}
// Gate.QuiesceRX owns the required join prior to the native state flip.
func(e *VirtualColdEndpoint) quiesceRX()error{
    if rc:=C.wbd_m0_android_virtual_cold_quiesce_rx_v1(e.handle());rc!=0{return fmt.Errorf("virtual quiesce=%d",int(rc))}
    return nil
}
func(e *VirtualColdEndpoint) AttachAuthenticatedEntry(entry uint64,flow ClientFlow,handoff ClientHandoff)error{
    e.txMu.Lock();defer e.txMu.Unlock()
    if e.handle()==0||entry==0||e.transferred||flow.IsIPv6(){return fmt.Errorf("virtual authenticated consume invalid state")}
    var scope C.WbdVirtualLateScopeV1
    for i:=0;i<4;i++{scope.src[i]=C.uint8_t(flow.LocalIP[i]);scope.dst[i]=C.uint8_t(flow.PeerIP[i])}
    scope.src_port=C.uint16_t(flow.LocalPort);scope.dst_port=C.uint16_t(flow.PeerPort)
    scope.seq32=C.uint32_t(handoff.SendNext);scope.ack32=C.uint32_t(handoff.ReceiveNext)
    rc:=C.wbd_m0_android_virtual_cold_consume_entry_v1(e.handle(),C.uint64_t(entry),&scope,C.size_t(unsafe.Sizeof(scope)))
    if rc!=0{return fmt.Errorf("virtual original authenticated Entry consume=%d",int(rc))}
    e.transferred=true;return nil
}
func(e *VirtualColdEndpoint) StartAuthenticatedEntry(entry uint64)error{
    e.txMu.Lock();defer e.txMu.Unlock()
    if !e.transferred||e.lateRevoked||e.handle()==0{return fmt.Errorf("virtual original entry not consumed")}
    if rc:=C.wbd_m0_android_virtual_cold_start_entry_v1(e.handle(),C.uint64_t(entry));rc!=0{return fmt.Errorf("virtual original authenticated start=%d",int(rc))}
    return nil
}
func(e *VirtualColdEndpoint) RevokeLateGuard()error{
    e.txMu.Lock();defer e.txMu.Unlock()
    if !e.transferred||e.lateRevoked{return nil}
    rc:=C.wbd_m0_android_virtual_cold_revoke_late_v1(e.handle())
    if rc!=0{return fmt.Errorf("virtual late guard revoke=%d",int(rc))}
    e.lateRevoked=true;return nil
}
func(e *VirtualColdEndpoint) Close()error{
    e.txMu.Lock();defer e.txMu.Unlock()
    h:=e.handle();if h==0{return nil}
    rc:=C.wbd_m0_android_virtual_cold_stop_v1(h)
    expected:=C.int32_t(0);if e.transferred{expected=3}
    if rc!=expected{return fmt.Errorf("virtual registry close receipt=%d expected=%d",int(rc),int(expected))}
    e.lateRevoked=true;e.token.Store(0);return nil
}
