//go:build linux && cgo && wbd_v4_embedded_go && wbd_v4_fec2_product

package realityfront

/*
#include <stdint.h>
#include <stddef.h>
extern int32_t wbd_m0_embedded_go_game_group_join(const uint64_t *,size_t,uint32_t,uint64_t *);
extern int32_t wbd_m0_embedded_go_game_group_shared_tun_bind(uint64_t,uint64_t);
extern int32_t wbd_m0_embedded_go_game_group_qos_set(uint64_t,uint32_t,uint32_t);
extern int32_t wbd_m0_embedded_go_game_group_shared_tun_promote_after_rx(uint64_t);
extern int32_t wbd_m0_embedded_go_game_group_server_promote_after_client_health(uint64_t);
extern int32_t wbd_m0_embedded_go_game_group_peer_authenticated_health(uint64_t,uint32_t *);
extern int32_t wbd_m0_embedded_go_game_group_state(uint64_t,uint32_t *,uint32_t *);
extern int32_t wbd_m0_embedded_go_game_group_m4_live(uint64_t,uint32_t *);
extern int32_t wbd_m0_embedded_go_game_group_terminal_status(uint64_t,uint32_t *);
extern int32_t wbd_m0_embedded_go_game_group_stale_lanes(uint64_t,uint32_t *);
extern int32_t wbd_m0_embedded_go_game_group_lane_replace(
    uint64_t,uint32_t,uint64_t,uint64_t);
extern int32_t wbd_fec_network_game_group_fixed_configure(uint64_t,uint32_t);
extern int32_t wbd_m0_embedded_go_game_group_startup_padding_set(uint64_t,uint32_t,uint32_t);
extern int32_t wbd_m0_embedded_go_game_group_startup_padding_counters(
    uint64_t,uint32_t *,uint64_t *,uint64_t *);
extern int32_t wbd_fec_network_game_group_outer_policy_set(uint64_t,uint32_t);
extern int32_t wbd_m0_embedded_go_game_group_health_range(uint64_t,uint32_t,uint32_t);
extern int32_t wbd_m0_embedded_go_game_group_peer_persona_set(uint64_t,uint32_t);
extern int32_t wbd_fec_network_game4_copy_schedule_set(uint64_t,uint32_t);
extern int32_t wbd_fec_network_game4_copy_schedule_read(uint64_t,uint64_t *,size_t);
extern int32_t wbd_fec_network_game_group_outer_policy_read(uint64_t,uint64_t *,size_t);
extern int32_t wbd_fec_network_game_group_counters(uint64_t,uint64_t *,size_t);
extern int32_t wbd_m0_embedded_go_game_group_stop(uint64_t);
extern int32_t wbd_m0_embedded_go_game_group_release(uint64_t);
extern int32_t wbd_m0_embedded_go_game_group_loop_start(uint64_t,
    const unsigned char *,size_t,uint32_t,int32_t,
    const unsigned char *,size_t);
extern int32_t wbd_m0_embedded_go_game_group_kernel_counters(
    uint64_t,uint64_t *,uint64_t *,uint64_t *);
extern int32_t wbd_m0_embedded_go_game_group_rx_diagnostics(
    uint64_t,uint64_t *,uint64_t *);
*/
import "C"
import (
    "errors"
    "fmt"
    "net"
    "os"
    "unsafe"
)

// Non-public binding from a complete verified original-Go TLS 2/4 group
// into one single Rust GameAdapter with per-lane independent AEAD/PN owner.
// A positive return does NOT attest that raw/TUN drivers were installed.
type v4NativeGameJoined struct {
    handle uint64
    laneOwners []*v4EmbeddedNativeBridge
    verified *V4LinuxGameVerifiedGroup
    stopped bool
}
func (g *V4LinuxGameVerifiedGroup) joinAuthenticatedOriginalRust(
    owners ...*v4EmbeddedNativeBridge,
)(*v4NativeGameJoined,error){
    if g==nil||(len(owners)!=2&&len(owners)!=4){return nil,ErrAdmissionParams}
    var result *v4NativeGameJoined
    err:=g.withPrivateOriginalTLS(func(cold []V4ColdSessionSnapshot)error{
        if len(cold)!=len(owners){return ErrAdmissionParams}
        ids:=make([]C.uint64_t,len(cold))
        ordered:=make([]*v4EmbeddedNativeBridge,len(cold))
        for _,o:=range owners{
            if o==nil||o.handle==0||o.stopped||!o.committed||
               o.protectedLane==0||int(o.protectedLane)>len(cold){
                return ErrAdmissionUnsupported
            }
            index:=int(o.protectedLane)-1
            if ordered[index]!=nil{return ErrAdmissionParams}
            orig:=cold[index]
            if o.protectedEpoch!=orig.epoch||o.protectedFeatures!=orig.features||
               o.authenticatedPrincipal!=orig.principal||
               o.serverSide!=orig.server {
                return ErrAdmissionParams
            }
            phase,e:=o.state()
            if e!=nil||phase!=2{return ErrAdmissionUnsupported}
            ordered[index]=o
            ids[index]=C.uint64_t(o.handle)
        }
        var group C.uint64_t
        side:=C.uint32_t(0)
        if cold[0].server {side=1}
        rc:=C.wbd_m0_embedded_go_game_group_join(
            (*C.uint64_t)(unsafe.Pointer(&ids[0])),C.size_t(len(ids)),side,&group,
        )
        if rc!=0||group==0{
            return fmt.Errorf("%w: genuine Go TLS Rust Game group join=%d",errV4Embedded,int(rc))
        }
        result=&v4NativeGameJoined{
            handle:uint64(group),laneOwners:ordered,verified:g,
        }
        return nil
    })
    if err!=nil{return nil,err}
    return result,nil
}
// ONE protected same-epoch Game4 lane may replace one previously joined
// lane in the existing Rust group. Original Go and native Rust independently
// check the old owner, verified protected epoch/principal/lane and new M1
// commitment. No Go DATA, wire alteration or second lane scheduler.
func (g *v4NativeGameJoined) replaceAuthenticatedOriginalLane(
    lane uint8,next *v4EmbeddedNativeBridge,
)(*v4EmbeddedNativeBridge,error){
    if g==nil||g.handle==0||g.stopped||g.verified==nil||
        !matchesOriginalGameLaneCount(len(g.laneOwners))||lane<1||int(lane)>len(g.laneOwners)||next==nil||
        next.handle==0||!next.committed||next.stopped||
        next.protectedLane!=lane{return nil,ErrAdmissionUnsupported}
    slot:=int(lane)-1
    old:=g.laneOwners[slot]
    if old==nil||old.handle==0||old.stopped||
        old.protectedEpoch!=next.protectedEpoch||
        old.authenticatedPrincipal!=next.authenticatedPrincipal||
        old.protectedFeatures!=next.protectedFeatures||
        old.serverSide!=next.serverSide{return nil,ErrAdmissionParams}
    phase,e:=next.state()
    if e!=nil||phase!=2{return nil,ErrAdmissionUnsupported}
    rc:=C.wbd_m0_embedded_go_game_group_lane_replace(
        C.uint64_t(g.handle),C.uint32_t(lane),
        C.uint64_t(old.handle),C.uint64_t(next.handle),
    )
    if rc!=0{return nil,fmt.Errorf("%w: original TLS one Game lane native rekey=%d",errV4Embedded,int(rc))}
    // Rust's existing selected RX worker has acknowledged handoff and
    // drained the old socket; the other three workers never stop.
    g.laneOwners[slot]=next
    return old,nil
}
// This is intentionally a two-value state: native Game crypto installed
// is not equivalent to verified M4 drivers or kernel first packet.
func (g *v4NativeGameJoined) originalCryptoState()(lanes uint32,drivers bool,err error){
    if g==nil||g.handle==0||g.stopped{return 0,false,ErrAdmissionUnsupported}
    var n,ready C.uint32_t
    rc:=C.wbd_m0_embedded_go_game_group_state(C.uint64_t(g.handle),&n,&ready)
    if rc!=0{return 0,false,fmt.Errorf("%w: native Game state=%d",errV4Embedded,int(rc))}
    return uint32(n),ready!=0,nil
}
func (g *v4NativeGameJoined) originalStaleLanes()(uint32,error){
    if g==nil||g.handle==0||g.stopped||g.verified==nil{return 0,ErrAdmissionUnsupported}
    var mask C.uint32_t
    rc:=C.wbd_m0_embedded_go_game_group_stale_lanes(C.uint64_t(g.handle),&mask)
    if rc!=0{return 0,fmt.Errorf("%w: native Game stale lanes=%d",errV4Embedded,int(rc))}
    return uint32(mask),nil
}
func (g *v4NativeGameJoined) originalM4Alive()(bool,error){
    if g==nil||g.handle==0||g.stopped||g.verified==nil{
        return false,ErrAdmissionUnsupported
    }
    var alive C.uint32_t
    rc:=C.wbd_m0_embedded_go_game_group_m4_live(C.uint64_t(g.handle),&alive)
    if rc!=0{return false,fmt.Errorf("%w: native Game M4 Health90 state=%d",errV4Embedded,int(rc))}
    return alive!=0,nil
}
// Native game status is not inferred from packet/Health age in Go.
type V4GameM4Status uint32
const (
    V4GameM4Live V4GameM4Status=iota
    V4GameM4AuthenticatedPeerDead
    V4GameM4LocalStopped
)
func (g *v4NativeGameJoined) originalM4Status()(V4GameM4Status,error){
    if g==nil||g.handle==0||g.stopped||g.verified==nil{return V4GameM4Live,ErrAdmissionUnsupported}
    var status C.uint32_t
    rc:=C.wbd_m0_embedded_go_game_group_terminal_status(C.uint64_t(g.handle),&status)
    if rc!=0||status>2{return V4GameM4Live,fmt.Errorf("%w: native Game M4 terminal status=%d value=%d",errV4Embedded,int(rc),uint32(status))}
    return V4GameM4Status(status),nil
}
func (g *v4NativeGameJoined) configureKeepaliveRange(minimum,maximum uint32)error{
    if g==nil||g.handle==0||g.stopped||g.verified==nil||minimum==0||minimum>maximum||maximum>30{
        return ErrAdmissionParams
    }
    rc:=C.wbd_m0_embedded_go_game_group_health_range(C.uint64_t(g.handle),C.uint32_t(minimum),C.uint32_t(maximum))
    if rc!=0{return fmt.Errorf("%w: Game Health timer setup=%d",errV4Embedded,int(rc))}
    return nil
}
// Single explicit authorization boundary for fixed Game FEC. This is NOT
// exposed by the unauthenticated cold snapshot or by a direct Go key grant.
// The native original group still verifies all committed TLS lane identities.
func (g *v4NativeGameJoined) configureFixedFEC(profile uint8)error{
    if g==nil||g.handle==0||g.stopped||g.verified==nil||profile>6{
        return ErrAdmissionParams
    }
    rc:=C.wbd_fec_network_game_group_fixed_configure(
        C.uint64_t(g.handle),C.uint32_t(profile))
    if rc!=0{return fmt.Errorf("%w: Game fixed FEC setup=%d",errV4Embedded,int(rc))}
    return nil
}
// Linux original-Go authenticated Game group cold padding, not an
// unauthenticated FakeTCP hint or a second mutable record owner.
func (g *v4NativeGameJoined) configureStartupPadding(mode uint8,outerMTU int)error{
    if g==nil||g.handle==0||g.stopped||mode>2||
        outerMTU<576||outerMTU>1500{return ErrAdmissionParams}
    rc:=C.wbd_m0_embedded_go_game_group_startup_padding_set(
        C.uint64_t(g.handle),C.uint32_t(mode),C.uint32_t(outerMTU))
    if rc!=0{return fmt.Errorf("%w: original native Game padding cold set=%d",errV4Embedded,int(rc))}
    return nil
}
func (g *v4NativeGameJoined) originalStartupPaddingCounters()(string,uint64,uint64,error){
    if g==nil||g.handle==0||g.stopped{return "",0,0,ErrAdmissionUnsupported}
    var mode C.uint32_t
    var records,bytes C.uint64_t
    rc:=C.wbd_m0_embedded_go_game_group_startup_padding_counters(
        C.uint64_t(g.handle),&mode,&records,&bytes)
    if rc!=0{return "",0,0,fmt.Errorf("%w: native Game padding copy stats=%d",errV4Embedded,int(rc))}
    names:=[]string{"off","tls","flows"}
    if int(mode)>=len(names){return "",0,0,ErrAdmissionUnsupported}
    return names[mode],uint64(records),uint64(bytes),nil
}
func (g *v4NativeGameJoined) configureGame4CopyStagger(mode uint32)error{
    if g==nil||g.handle==0||g.stopped||g.verified==nil||
       len(g.laneOwners)!=4{return ErrAdmissionUnsupported}
    if mode!=1&&mode!=2{return ErrAdmissionParams}
    rc:=C.wbd_fec_network_game4_copy_schedule_set(C.uint64_t(g.handle),C.uint32_t(mode))
    if rc!=0{return fmt.Errorf("%w: Game4 stagger setup=%d",errV4Embedded,int(rc))}
    return nil
}
func (g *v4NativeGameJoined) copyScheduleRead()([21]uint64,error){
    var out [21]uint64
    if g==nil||g.handle==0||g.stopped{return out,ErrAdmissionUnsupported}
    var raw [21]C.uint64_t
    rc:=C.wbd_fec_network_game4_copy_schedule_read(
        C.uint64_t(g.handle),&raw[0],21)
    if rc!=0{return out,fmt.Errorf("%w: Game4 readback=%d",errV4Embedded,int(rc))}
    for i:=range out{out[i]=uint64(raw[i])}
    return out,nil
}
type V4GameOuterPolicy struct {
    RepairEnabled bool
    DataRetransmitted,BlockedDuplicate,FirstLaneCopied uint64
    FirstWireBytes,RepairWireBytes uint64
}
func (g *v4NativeGameJoined) configureOuterRepair(enabled bool)error{
    if g==nil||g.handle==0||g.stopped||g.verified==nil{return ErrAdmissionUnsupported}
    var value C.uint32_t
    if enabled {value=1}
    rc:=C.wbd_fec_network_game_group_outer_policy_set(C.uint64_t(g.handle),value)
    if rc!=0{return fmt.Errorf("%w: Game native outer policy=%d",errV4Embedded,int(rc))}
    return nil
}
func (g *v4NativeGameJoined) originalGameOuterPolicy()(V4GameOuterPolicy,error){
    if g==nil||g.handle==0||g.stopped{return V4GameOuterPolicy{},ErrAdmissionUnsupported}
    var data [6]C.uint64_t
    rc:=C.wbd_fec_network_game_group_outer_policy_read(C.uint64_t(g.handle),&data[0],6)
    if rc!=0{return V4GameOuterPolicy{},fmt.Errorf("%w: Game outer M4 readback=%d",errV4Embedded,int(rc))}
    return V4GameOuterPolicy{RepairEnabled:data[0]!=0,
        DataRetransmitted:uint64(data[1]),BlockedDuplicate:uint64(data[2]),
        FirstLaneCopied:uint64(data[3]),FirstWireBytes:uint64(data[4]),
        RepairWireBytes:uint64(data[5])},nil
}
// The already validated Linux original-Go peer persona is shared by
// all authenticated Game lanes; no new Game packet encoder is added.
func (g *v4NativeGameJoined) configurePeerPersona(persona V4PublicNativePeerPersona)error{
    if g==nil||g.handle==0||g.stopped||g.verified==nil{
        return ErrAdmissionUnsupported
    }
    var kind C.uint32_t
    switch persona{
    case V4PeerLegacy:kind=0
    case V4PeerWindows11:kind=1
    default:return ErrAdmissionParams
    }
    rc:=C.wbd_m0_embedded_go_game_group_peer_persona_set(
        C.uint64_t(g.handle),kind)
    if rc!=0{return fmt.Errorf("%w: Game native original-Go peer persona=%d",errV4Embedded,int(rc))}
    return nil
}
// Only a whole REAL original-TLS authenticated Game group may bind one
// protected server lease /32 to the process-shared Rust kernel TUN reader.
// Go never selects the route using SYN order/source port or untrusted bytes.
func (g *v4NativeGameJoined) bindAuthenticatedSharedTun(r *V4LinuxSharedTun)error{
    if g==nil||g.handle==0||g.stopped||g.verified==nil||r==nil{
        return ErrAdmissionParams
    }
    r.mu.Lock()
    defer r.mu.Unlock()
    if r.handle==0{return ErrAdmissionUnsupported}
    rc:=C.wbd_m0_embedded_go_game_group_shared_tun_bind(
        C.uint64_t(g.handle),C.uint64_t(r.handle))
    if rc!=0{return fmt.Errorf("%w: Game group shared TUN bind=%d",errV4Embedded,int(rc))}
    return nil
}
// Real original-Go M4 raw/TUN worker install. The actual Go owner
// supplies its nonzero current ifindex and a real /dev/net/tun FD; Rust
// verifies the device and retains a DUPLICATED fd until group Stop.
func (g *v4NativeGameJoined) startNativeM4(
    iface string,ifindex uint32,tun *os.File,tunName string,
)error{
    if g==nil||g.handle==0||g.stopped||tun==nil||
       iface==""||len(iface)>15||ifindex==0||
       tunName==""||len(tunName)>15{return ErrAdmissionParams}
    ni,e:=net.InterfaceByName(iface)
    if e!=nil||ni==nil||uint32(ni.Index)!=ifindex{return ErrAdmissionUnsupported}
    if _,e=tun.Stat();e!=nil{return errors.Join(ErrAdmissionParams,e)}
    rc:=C.wbd_m0_embedded_go_game_group_loop_start(
        C.uint64_t(g.handle),
        (*C.uchar)(unsafe.Pointer(unsafe.StringData(iface))),C.size_t(len(iface)),
        C.uint32_t(ifindex),C.int32_t(tun.Fd()),
        (*C.uchar)(unsafe.Pointer(unsafe.StringData(tunName))),C.size_t(len(tunName)),
    )
    if rc!=0{return fmt.Errorf("%w: original-Go Rust Game M4 start=%d",errV4Embedded,int(rc))}
    lanes,ready,e:=g.originalCryptoState()
    if e!=nil{return e}
    if !ready||int(lanes)!=len(g.laneOwners){return ErrAdmissionUnsupported}
    return nil
}
// The server commits a complete original Game2/4 group only after all
// independent TLS lanes. On actual M4 driver install, its *existing*
// encrypted Health kind0 carries a bounded cold Commit receipt. Either
// this candidate's AEAD-verified control or real TUN-delivered reverse
// IPv4 permits atomic default TUN generation promotion. No new wire kind,
// Go DATA forwarder or unauthenticated optimistic READY is allowed.
func (g *v4NativeGameJoined) promoteSharedTunAfterAuthenticatedRx()error{
    if g==nil||g.handle==0||g.stopped||len(g.laneOwners)==0||
        g.laneOwners[0]==nil||g.laneOwners[0].serverSide{
        return ErrAdmissionUnsupported
    }
    rc:=C.wbd_m0_embedded_go_game_group_shared_tun_promote_after_rx(C.uint64_t(g.handle))
    if rc!=0{
        return fmt.Errorf("%w: original Game authenticated RX TUN promotion=%d",
            &v4EmbeddedNativeStatus{Operation:"game_shared_tun_auth_rx_promote",Code:int(rc)},int(rc))
    }
    return nil
}
// Only the server may publish a deferred Game B after its own native
// M4 RX verifies client B's post-start AEAD Health. No Go DATA copies.
func (g *v4NativeGameJoined) promoteServerSharedTunAfterAuthenticatedClientHealth()error{
    if g==nil||g.handle==0||g.stopped||len(g.laneOwners)==0||
        g.laneOwners[0]==nil||!g.laneOwners[0].serverSide{
        return ErrAdmissionUnsupported
    }
    rc:=C.wbd_m0_embedded_go_game_group_server_promote_after_client_health(C.uint64_t(g.handle))
    if rc!=0{
        return fmt.Errorf("%w: original Game server B authenticated client Health promotion=%d",
            &v4EmbeddedNativeStatus{Operation:"game_server_auth_client_health_promote",Code:int(rc)},int(rc))
    }
    return nil
}
type V4GameKernelCounters struct {
    Copied,Delivered,Rejected uint64
    RawReceived,AuthenticatedRejected uint64
    AuthenticatedPeerControl bool
}
func (g *v4NativeGameJoined) originalM4Counters()(V4GameKernelCounters,error){
    if g==nil||g.handle==0||g.stopped{return V4GameKernelCounters{},ErrAdmissionUnsupported}
    var tx,rx,rejected C.uint64_t
    rc:=C.wbd_m0_embedded_go_game_group_kernel_counters(
        C.uint64_t(g.handle),&tx,&rx,&rejected,
    )
    if rc!=0{return V4GameKernelCounters{},fmt.Errorf("%w: native Game kernel counters=%d",errV4Embedded,int(rc))}
    var seen,bad C.uint64_t
    rc=C.wbd_m0_embedded_go_game_group_rx_diagnostics(
        C.uint64_t(g.handle),&seen,&bad,
    )
    if rc!=0{return V4GameKernelCounters{},fmt.Errorf("%w: native Game M4 receive=%d",errV4Embedded,int(rc))}
    var authenticatedControl C.uint32_t
    rc=C.wbd_m0_embedded_go_game_group_peer_authenticated_health(
        C.uint64_t(g.handle),&authenticatedControl)
    if rc!=0{return V4GameKernelCounters{},fmt.Errorf("%w: native Game authenticated peer control=%d",errV4Embedded,int(rc))}
    return V4GameKernelCounters{
        Copied:uint64(tx),Delivered:uint64(rx),Rejected:uint64(rejected),
        RawReceived:uint64(seen),AuthenticatedRejected:uint64(bad),
        AuthenticatedPeerControl:authenticatedControl==1,
    },nil
}

type V4GameFecCounters struct{
    SourceOffered,ParityOffered,ParityKernelCopied uint64
    SourceCandidate,RecoveredCandidate,Expired,Failed uint64
    Planned,Sent,RetainedBytes uint64
    RxInvalid,RxConflict,RxCapacity,RxCodec,RxState,RxFrame uint64
}
func (g *v4NativeGameJoined) originalGameFecCounters()(V4GameFecCounters,error){
    if g==nil||g.handle==0||g.stopped{return V4GameFecCounters{},ErrAdmissionUnsupported}
    var values [16]C.uint64_t
    rc:=C.wbd_fec_network_game_group_counters(
        C.uint64_t(g.handle),&values[0],16)
    if rc!=0{return V4GameFecCounters{},fmt.Errorf("%w: native Game FEC counters=%d",errV4Embedded,int(rc))}
    return V4GameFecCounters{
        SourceOffered:uint64(values[0]),ParityOffered:uint64(values[1]),
        ParityKernelCopied:uint64(values[2]),SourceCandidate:uint64(values[3]),
        RecoveredCandidate:uint64(values[4]),Expired:uint64(values[5]),
        Failed:uint64(values[6]),Planned:uint64(values[7]),
        Sent:uint64(values[8]),RetainedBytes:uint64(values[9]),
        RxInvalid:uint64(values[10]),RxConflict:uint64(values[11]),
        RxCapacity:uint64(values[12]),RxCodec:uint64(values[13]),
        RxState:uint64(values[14]),RxFrame:uint64(values[15]),
    },nil
}
// A joined crypto-only group must Stop BEFORE per-lane original Go owner
// release. Callers must separately prove original M4 drivers and then
// clean owned Go kernel state; this method itself NEVER claims product ON.
func (g *v4NativeGameJoined) stopOriginalOwners()error{
    if g==nil||g.handle==0{return ErrAdmissionUnsupported}
    if g.stopped{return nil}
    rc:=C.wbd_m0_embedded_go_game_group_stop(C.uint64_t(g.handle))
    if rc!=0{return fmt.Errorf("%w: Game group Stop=%d",errV4Embedded,int(rc))}
    var all error
    for _,o:=range g.laneOwners{
        _,err:=o.StopAndReleaseOriginalOwner()
        if err!=nil{all=errors.Join(all,err)}
    }
    if all!=nil{return all}
    rc=C.wbd_m0_embedded_go_game_group_release(C.uint64_t(g.handle))
    if rc!=0{return fmt.Errorf("%w: Game group Release=%d",errV4Embedded,int(rc))}
    if err:=g.verified.revoke();err!=nil{return err}
    g.stopped=true
    return nil
}

func (g *v4NativeGameJoined) configureClientQoS(q ClientQoS)error{
    if g==nil||g.stopped||g.handle==0||!q.valid(){return ErrAdmissionParams}
    rc:=C.wbd_m0_embedded_go_game_group_qos_set(C.uint64_t(g.handle),C.uint32_t(q.Priority),C.uint32_t(q.Scheduler))
    if rc!=0{return fmt.Errorf("Game client QoS setup: %d",int(rc))}
    return nil
}
