//go:build linux && cgo && wbd_v4_embedded_go

package realityfront

// Original-Go protected V4 CLIENT -> actual Rust role-bound generation with
// real M4 raw/TUN and joined continuous worker. The published legacy V3
// DialTunnelClient is deliberately untouched: it must never process V4
// ciphertext under a V3 owner. New FEC2/Game capability promotion requires
// separate actual native client parity/independent-lane owner integrations.
import (
    "context"
    "errors"
    "fmt"
    "net"
    "os"
    "sync"
    "time"

    "github.com/lly8666/wobuzhidao/internal/faketcp"
)
// V4ClientPostAuthTrace carries fixed client-only diagnostic stages. No
// protocol bytes, addresses, identities, OS errors, or payloads are passed.
type V4ClientPostAuthTrace func(phase, outcome string, elapsed time.Duration)

func (trace V4ClientPostAuthTrace) Begin(phase string) func(error) {
    if trace==nil{return func(error){}}
    start:=time.Now()
    trace(phase,"begin",0)
    return func(err error){
        if err!=nil{trace(phase,"fail",time.Since(start));return}
        trace(phase,"ok",time.Since(start))
    }
}
func (trace V4ClientPostAuthTrace) Run(phase string,work func()error)error {
    if trace==nil{return work()}
    end:=trace.Begin(phase)
    err:=work()
    end(err)
    return err
}

type V4LinuxClientProductConfig struct {
    PostAuthTrace V4ClientPostAuthTrace
    QoS ClientQoS
    NetworkInterface string
    NetworkIfIndex uint32
    // Explicit Android experimental virtual link; never substitute a fabricated raw ifindex.
    VirtualCarrier *V4VirtualClientCarrier
    VirtualStopColdRTO func()error
    Tun *os.File
    TunName string
    // Android OS-managed TUN may be established only after the peer lease and
    // both record limits are authenticated. It owns routing and TUN MTU; the
    // supplied cleanup must release any obtained descriptor on error or Stop.
    AcquireAuthenticatedTun func(context.Context, string, uint16, uint16, uint16)(*os.File,string,error)
    // Only original Go authenticated AUTO /32 client mode uses one shared
    // Rust physical TUN reader; future same-process generation A+B can't
    // race destructive kernel TUN reads. Normal manual mode unchanged.
    SharedTun *V4LinuxSharedTun
    CleanupOwnedNetwork func()error
    // Optional original OS owner callback, only after authentication and before TUN starts.
    ConfigureTunnelMTU func(peerMSS,clientLimit,serverLimit uint16)error
    ConfigureLeaseIPv4 func(lease string)error // protected reply, pre-native business
    FECMode FecV2Mode
    FECProfile FecV2Profile
    DisableOuterRepair bool
    StartupPaddingMode uint8 // client protected: Normal kind1 or FEC kind2 source off/tls/flows
    OuterIPMTU int // cold original Go complete IPv4 budget
    // Zero interval/dead keeps original product defaults 15s/90s.
    // Dormant 0 means no automatic sleep; nonzero policy must have real
    // authenticated FIN and independently proven peer idle before use.
    HealthKeepaliveMinSeconds, HealthKeepaliveMaxSeconds uint32
    HealthKeepaliveSeconds uint32
    HealthDeadAfterSeconds uint32
    HealthIdleDormantSeconds uint32
}
type V4LinuxClientProduct struct {
    mu sync.Mutex
    cfg V4LinuxClientProductConfig
    owner *v4EmbeddedNativeBridge
    session *V4ClientSession
    association *faketcp.ClientAssociation
    fec *v4ProductFecMonitor
    stopped bool
}
func NewV4LinuxClientProduct(cfg V4LinuxClientProductConfig)(*V4LinuxClientProduct,error){
    if !cfg.QoS.valid()||cfg.CleanupOwnedNetwork==nil{
        return nil,ErrAdmissionParams
    }
    if cfg.AcquireAuthenticatedTun==nil&&(cfg.Tun==nil||len(cfg.TunName)==0||len(cfg.TunName)>15)||
       cfg.AcquireAuthenticatedTun!=nil&&(cfg.Tun!=nil||cfg.TunName!=""||cfg.SharedTun!=nil||
           cfg.ConfigureTunnelMTU!=nil||cfg.ConfigureLeaseIPv4!=nil){
        return nil,ErrAdmissionParams
    }
    if cfg.VirtualCarrier!=nil {
        if !cfg.VirtualCarrier.valid()||cfg.NetworkIfIndex!=0||cfg.NetworkInterface!=""||cfg.AcquireAuthenticatedTun==nil||cfg.VirtualStopColdRTO==nil||
            (cfg.FECMode!=""&&cfg.FECMode!=FecV2Off)||cfg.OuterIPMTU<576||cfg.OuterIPMTU>1500{
            return nil,ErrAdmissionUnsupported
        }
    }else{
        if cfg.VirtualStopColdRTO!=nil||cfg.NetworkIfIndex==0||cfg.NetworkInterface==""{return nil,ErrAdmissionParams}
        iface,err:=net.InterfaceByName(cfg.NetworkInterface)
        if err!=nil||iface==nil||uint32(iface.Index)!=cfg.NetworkIfIndex{return nil,ErrAdmissionParams}
    }
    if cfg.Tun!=nil {
        if _,err:=cfg.Tun.Stat();err!=nil{return nil,errors.Join(ErrAdmissionParams,err)}
    }
    if cfg.FECMode!=""&&cfg.FECMode!=FecV2Off&&
        !v4ProductFecEnabled(cfg.FECMode){return nil,ErrAdmissionUnsupported}
    if cfg.FECMode==FecV2Fixed&&!cfg.FECProfile.Valid(){return nil,ErrAdmissionParams}
    if cfg.StartupPaddingMode>2||
       (cfg.StartupPaddingMode!=0&&(cfg.OuterIPMTU<576||cfg.OuterIPMTU>1500)){
        return nil,ErrAdmissionParams
    }
    return &V4LinuxClientProduct{cfg:cfg},nil
}
// ConnectAuthenticatedPeer is the real TLS client public product half:
// original Go FakeTCP SYN/SYNACK must be established and receive handling
// active; only the verified V4 protected reply can install native keys.
// Exact original Go Detach, not a guessed TCP seq, grants the Rust generation.
// No test-only sender, cold fixture, or legacy V3 data plane is involved.
func (p *V4LinuxClientProduct) ConnectAuthenticatedPeer(
    ctx context.Context,assoc *faketcp.ClientAssociation,cfg ClientAdmissionConfig,
)(*V4ClientSession,error){
    if p==nil||assoc==nil{return nil,ErrAdmissionParams}
    p.mu.Lock()
    defer p.mu.Unlock()
    if p.owner!=nil||p.session!=nil||p.stopped{return nil,ErrAdmissionUnsupported}
    bootstrap:=assoc.BootstrapConn()
    if bootstrap==nil{return nil,ErrAdmissionParams}
    var conn net.Conn=bootstrap
    if p.cfg.VirtualCarrier!=nil{conn=p.cfg.VirtualCarrier.bootstrapConn(conn)}
    // One TLS exporter binds the requested FEC mode to the same
    // original-Go V4 Rust owner, never a legacy V3 separate FEC stream.
    mode:=p.cfg.FECMode
    if mode==""{mode=FecV2Off}
    wireMode:=FECOff
    if mode==FecV2Fixed{wireMode=FECFixed}
    if mode==FecV2Auto{wireMode=FECAuto}
    if cfg.Policy.Transport!=TransportNormal||
       cfg.Policy.FECMode!=wireMode||cfg.DesiredLanes!=1||
       p.cfg.AcquireAuthenticatedTun!=nil&&!cfg.AutoLease{
        return nil,ErrAdmissionUnsupported
    }
    if p.cfg.VirtualCarrier!=nil&&(!cfg.TLS.VerifyServer||!cfg.AutoLease||cfg.Policy.Cipher!=CipherChaCha||assoc.Flow().IsIPv6()){
        return nil,ErrAdmissionUnsupported
    }
    normalProfile:=uint8(0)
    if mode==FecV2Fixed{normalProfile=uint8(p.cfg.FECProfile)+1}
    session,err:=EstablishClientV4(ctx,conn,cfg,V4ClientOptions{
        DataPlaneReady:true,fec2Product:v4ProductFecEnabled(mode),
        NormalFec:normalProfile,
        StartupPadding:p.cfg.StartupPaddingMode,QoS:p.cfg.QoS,
    })
    if err!=nil{return nil,err}
    cold,err:=session.ColdSnapshot()
    if err!=nil{return nil,err}
    if cold.ServerSide(){return nil,ErrAdmissionParams}
    if p.cfg.VirtualCarrier!=nil {
        // Only after the real protected reply; no further cold RTO or RX owner
        // may overlap the same virtual carrier with native M4.
        if err=p.cfg.VirtualStopColdRTO();err!=nil{return nil,err}
        if err=p.cfg.VirtualCarrier.quiesce(ctx);err!=nil{return nil,err}
    }
    handoff,err:=assoc.Detach()
    if err!=nil{return nil,err}
    for j:=0;j<2;j++{_,_=assoc.RepeatGameColdFinalACK(nil)}
    bridge:=&v4EmbeddedNativeBridge{}
    if err=bridge.prepareAuthenticatedClient(session,handoff,assoc.Flow());err!=nil{
        // A failed PREPARED abort must not masquerade as no ownership.
        if bridge.handle!=0{p.owner,p.session,p.association=bridge,session,assoc}
        return nil,fmt.Errorf("V4 genuine Go client TLS/native owner: %w",err)
    }
    p.owner=bridge
    p.session=session
    p.association=assoc
    // Never let Rust begin TUN business before the original authenticated
    // server-selected per-device IPv4 address has been installed/read back.
    if p.cfg.AcquireAuthenticatedTun!=nil {
        lease,leaseErr:=session.AuthenticatedLeaseIPv4()
        if leaseErr!=nil||lease=="" {
            return nil,errors.Join(ErrAdmissionParams,leaseErr,p.closeLocked())
        }
        clientLimit,serverLimit:=cold.RecordLimits()
        if err=p.cfg.PostAuthTrace.Run("NATIVE_SYSTEM_TUN",func()error{
            file,name,e:=p.cfg.AcquireAuthenticatedTun(ctx,lease,handoff.Peer.MSS,clientLimit,serverLimit)
            if e!=nil{return e}
            if file==nil||len(name)==0||len(name)>15{return ErrAdmissionParams}
            if _,e=file.Stat();e!=nil{return e}
            // Dual Rust TCP always consumes its authenticated shared TUN,
            // including Android's separate one-session system-owned device.
            shared,e:=NewV4LinuxSharedTun(file,name)
            if e!=nil{return e}
            p.cfg.Tun,p.cfg.TunName,p.cfg.SharedTun=file,name,shared
            cleanup:=p.cfg.CleanupOwnedNetwork
            if p.cfg.VirtualCarrier!=nil {
                // A virtual system VPN must retain the Go/PFD owner until
                // the real shared reader also returned its close receipt.
                p.cfg.CleanupOwnedNetwork=func()error{
                    if e:=shared.Close();e!=nil{return e}
                    return cleanup()
                }
            }else{
                p.cfg.CleanupOwnedNetwork=func()error{return errors.Join(shared.Close(),cleanup())}
            }
            if e=bridge.bindAuthenticatedClientIPv4(lease);e!=nil{return e}
            return bridge.bindAuthenticatedSharedTun(shared)
        });err!=nil{return nil,errors.Join(err,p.closeLocked())}
    }else if cfg.AutoLease {
        lease,leaseErr:=session.AuthenticatedLeaseIPv4()
        if leaseErr!=nil||lease==""||p.cfg.ConfigureLeaseIPv4==nil {
            return nil,errors.Join(ErrAdmissionParams,leaseErr,p.closeLocked())
        }
        if leaseErr=p.cfg.PostAuthTrace.Run("NATIVE_LEASE_BIND",func()error{
            if e:=p.cfg.ConfigureLeaseIPv4(lease);e!=nil{return e}
            if p.cfg.SharedTun!=nil {
                // Original protected lease is OS-verified before M1 binding.
                return bridge.bindAuthenticatedClientIPv4(lease)
            }
            return nil
        });leaseErr!=nil{return nil,errors.Join(leaseErr,p.closeLocked())}
        if p.cfg.SharedTun!=nil {
            if leaseErr=p.cfg.PostAuthTrace.Run("NATIVE_SHARED_TUN",func()error{
                return bridge.bindAuthenticatedSharedTun(p.cfg.SharedTun)
            });leaseErr!=nil{return nil,errors.Join(leaseErr,p.closeLocked())}
        }
    }else if p.cfg.SharedTun!=nil {
        return nil,errors.Join(ErrAdmissionParams,p.closeLocked())
    }
    if p.cfg.ConfigureTunnelMTU!=nil {
        clientLimit,serverLimit:=cold.RecordLimits()
        if err=p.cfg.PostAuthTrace.Run("NATIVE_MTU",func()error{
            return p.cfg.ConfigureTunnelMTU(handoff.Peer.MSS,clientLimit,serverLimit)
        });err!=nil{return nil,errors.Join(err,p.closeLocked())}
    }
    if p.cfg.VirtualCarrier!=nil {
        // The already authenticated lease, shared TUN and real kernel TUN
        // are bound before the single opaque virtual carrier is consumed.
        err=p.cfg.PostAuthTrace.Run("NATIVE_KERNEL_TUN",func()error{return bridge.attachKernelTun(p.cfg.Tun.Fd(),p.cfg.TunName)})
        if err==nil{err=p.cfg.PostAuthTrace.Run("NATIVE_VIRTUAL_CARRIER",func()error{return p.cfg.VirtualCarrier.attach(bridge.handle,assoc.Flow(),handoff)})}
    }else if err=p.cfg.PostAuthTrace.Run("NATIVE_RAW_RX",func()error{
        return bridge.attachRawRxOnInterface(p.cfg.NetworkInterface,p.cfg.NetworkIfIndex)
    });err==nil{
        err=p.cfg.PostAuthTrace.Run("NATIVE_KERNEL_TUN",func()error{
            return bridge.attachKernelTun(p.cfg.Tun.Fd(),p.cfg.TunName)
        })
    }
    if err==nil{
        err=p.cfg.PostAuthTrace.Run("NATIVE_OPTIONS",func()(e error){
            p.fec,e=v4ConfigureProductFec(bridge,mode,p.cfg.FECProfile,cold)
            if e==nil{e=bridge.configureOriginalOuterRepair(!p.cfg.DisableOuterRepair)}
            if e==nil{
                keepalive,dead:=p.cfg.HealthKeepaliveSeconds,p.cfg.HealthDeadAfterSeconds
                if keepalive==0{keepalive=15}
                if dead==0{dead=90}
                if p.cfg.HealthKeepaliveMaxSeconds!=0{
                    maximum:=p.cfg.HealthKeepaliveMaxSeconds
                    if dead<3*maximum{dead=3*maximum}
                    e=bridge.configureOriginalNativeHealthRange(p.cfg.HealthKeepaliveMinSeconds,maximum,dead,p.cfg.HealthIdleDormantSeconds)
                }else{e=bridge.configureOriginalNativeHealth(keepalive,dead,p.cfg.HealthIdleDormantSeconds)}
            }
            if e==nil&&mode==FecV2Auto{e=bridge.enableOriginalLowRateAuto()}
            if e==nil&&p.cfg.OuterIPMTU!=0{
                // The mode stays pinned to the protected TLS reply.
                e=bridge.configureNormalStartupPadding(cold.StartupPaddingMode(),p.cfg.OuterIPMTU)
            }
            if e==nil{e=bridge.armOriginalPublicM2Feedback(0)} // original Legacy peer
            if e==nil{e=bridge.configureClientQoS(cold.QoS())}
            return e
        })
    }
    if err==nil{err=p.cfg.PostAuthTrace.Run("NATIVE_LOOP",func()error{
        if p.cfg.VirtualCarrier!=nil{return p.cfg.VirtualCarrier.start(bridge.handle)}
        return bridge.startRustOwnerLoop(p.cfg.NetworkIfIndex)
    })}
    if err!=nil{
        shutdown:=p.closeLocked()
        return nil,errors.Join(
            fmt.Errorf("V4 original Go client M4 raw/TUN worker start: %w",err),
            shutdown,
        )
    }
    if p.fec!=nil{p.fec.start(bridge)}
    return session,nil
}
// Only numeric true original M2 counters, once before Stop; never changes
// TLS, ACK, FEC policy, mode revision or owner state.
func (p *V4LinuxClientProduct) OriginalNormalStartupPaddingCounters()(string,uint64,uint64,error){
    if p==nil{return "",0,0,ErrAdmissionParams}
    p.mu.Lock();defer p.mu.Unlock()
    if p.owner==nil||p.stopped{return "",0,0,ErrAdmissionUnsupported}
    return p.owner.normalStartupPaddingCounters()
}
func (p *V4LinuxClientProduct) OriginalFecM2Proof()(V4PublicFecM2Proof,error){
    if p==nil{return V4PublicFecM2Proof{},ErrAdmissionParams}
    p.mu.Lock()
    defer p.mu.Unlock()
    if p.fec==nil||p.owner==nil||p.stopped{return V4PublicFecM2Proof{},ErrAdmissionUnsupported}
    return v4ReadOriginalFecM2Proof(p.owner)
}
// Authentic original TUN intake counters only while this TLS FEC owner lives.
// Same product-native owner, solely numeric evidence before Stop.
func (p *V4LinuxClientProduct) OriginalFecM1Stage()(V4PublicFecM1Stage,error){
    if p==nil{return V4PublicFecM1Stage{},ErrAdmissionParams}
    p.mu.Lock()
    defer p.mu.Unlock()
    if p.fec==nil||p.owner==nil||p.stopped{return V4PublicFecM1Stage{},ErrAdmissionUnsupported}
    return v4ReadOriginalFecM1Stage(p.owner)
}
func (p *V4LinuxClientProduct) OriginalFecM1Ingress()(V4PublicFecM1Ingress,error){
    if p==nil{return V4PublicFecM1Ingress{},ErrAdmissionParams}
    p.mu.Lock()
    defer p.mu.Unlock()
    if p.fec==nil||p.owner==nil||p.stopped{return V4PublicFecM1Ingress{},ErrAdmissionUnsupported}
    return v4ReadOriginalFecM1Ingress(p.owner)
}
func (p *V4LinuxClientProduct) OriginalFecRxIpClass()(V4PublicFecRxIpClass,error){
    if p==nil{return V4PublicFecRxIpClass{},ErrAdmissionParams}
    p.mu.Lock()
    defer p.mu.Unlock()
    if p.fec==nil||p.owner==nil||p.stopped{return V4PublicFecRxIpClass{},ErrAdmissionUnsupported}
    return v4ReadOriginalFecRxIpClass(p.owner)
}
func (p *V4LinuxClientProduct) OriginalFecRxProof()(V4PublicFecRxProof,error){
    if p==nil{return V4PublicFecRxProof{},ErrAdmissionParams}
    p.mu.Lock()
    defer p.mu.Unlock()
    if p.fec==nil||p.owner==nil||p.stopped{return V4PublicFecRxProof{},ErrAdmissionUnsupported}
    return v4ReadOriginalFecRxProof(p.owner)
}
func (p *V4LinuxClientProduct) OriginalFECReadback()(V4PublicFecReadback,error){
    if p==nil{return V4PublicFecReadback{},ErrAdmissionParams}
    p.mu.Lock()
    defer p.mu.Unlock()
    if p.fec==nil||p.owner==nil||p.stopped{return V4PublicFecReadback{},ErrAdmissionUnsupported}
    return p.fec.readback(p.owner)
}
// Real original Go TLS owner M2 wire counters before Stop. No GUI/CLI
// operator can forge these numbers; every metric comes from original Rust.
func (p *V4LinuxClientProduct) OriginalFecTxFailures()(V4PublicFecTxFailures,error){
    if p==nil{return V4PublicFecTxFailures{},ErrAdmissionParams}
    p.mu.Lock()
    defer p.mu.Unlock()
    if p.owner==nil||p.stopped{return V4PublicFecTxFailures{},ErrAdmissionUnsupported}
    return p.owner.originalPublicFecTxFailures()
}
func (p *V4LinuxClientProduct) OriginalFecTxSnapshot()(V4PublicFecTxSnapshot,error){
    if p==nil{return V4PublicFecTxSnapshot{},ErrAdmissionParams}
    p.mu.Lock()
    defer p.mu.Unlock()
    if p.owner==nil||p.stopped{return V4PublicFecTxSnapshot{},ErrAdmissionUnsupported}
    return p.owner.originalPublicFecTxSnapshot()
}
// Only the original native RX owner's delivered/authenticated reverse
// packets can promote a replacement client generation's shared-TUN route.
// This is NOT local TLS Ready, packet TX, Go DATA or a synthetic receipt.
func (p *V4LinuxClientProduct) PromoteNormalAfterAuthenticatedPeerRx()error{
    if p==nil{return ErrAdmissionParams}
    p.mu.Lock()
    defer p.mu.Unlock()
    if p.owner==nil||p.stopped{return ErrAdmissionUnsupported}
    return p.owner.promoteNormalSharedTunAfterAuthenticatedRx()
}
func (p *V4LinuxClientProduct) OriginalLoopPulse()(V4PublicLoopPulse,error){
    if p==nil{return V4PublicLoopPulse{},ErrAdmissionParams}
    p.mu.Lock()
    defer p.mu.Unlock()
    if p.owner==nil||p.stopped{return V4PublicLoopPulse{},ErrAdmissionUnsupported}
    return p.owner.originalPublicLoopPulse()
}
func (p *V4LinuxClientProduct) OriginalWorkerCPU()(V4PublicWorkerCPU,error){
    if p==nil{return V4PublicWorkerCPU{},ErrAdmissionParams}
    p.mu.Lock()
    defer p.mu.Unlock()
    if p.owner==nil||p.stopped{return V4PublicWorkerCPU{},ErrAdmissionUnsupported}
    return p.owner.originalPublicWorkerCPU()
}
func (p *V4LinuxClientProduct) OriginalOuterCounters()(V4PublicOuterCounters,error){
    if p==nil{return V4PublicOuterCounters{},ErrAdmissionParams}
    p.mu.Lock()
    defer p.mu.Unlock()
    if p.owner==nil||p.stopped{return V4PublicOuterCounters{},ErrAdmissionUnsupported}
    return p.owner.originalPublicOuterCounters()
}
func (p *V4LinuxClientProduct) Close()error{
    if p==nil{return ErrAdmissionParams}
    p.mu.Lock()
    worker:=p.fec
    p.mu.Unlock()
    if worker!=nil{worker.stop()}
    p.mu.Lock()
    defer p.mu.Unlock()
    return p.closeLocked()
}
func (p *V4LinuxClientProduct) closeLocked()error{
    if p.stopped{return nil}
    // Before verified TLS/native Prepare there is no per-generation
    // owner to drain. Do not run any external/shared TUN cleanup on a
    // candidate whose admission never acquired resources.
    if p.owner==nil&&p.session==nil{p.stopped=true;return nil}
    if p.owner==nil||p.session==nil{return ErrAdmissionUnsupported}
    if p.cfg.VirtualCarrier!=nil {
        // Join/revoke only the actual bounded late ACK authority before
        // original M4 Stop; an incomplete join is not a close receipt.
        if err:=p.cfg.VirtualCarrier.stopLate();err!=nil{return err}
    }
    _,err:=V4StopThenCleanupNetwork(p.owner,p.cfg.CleanupOwnedNetwork)
    if err!=nil{return err}
    if p.association!=nil{p.association.Close()}
    p.stopped=true
    return nil
}
