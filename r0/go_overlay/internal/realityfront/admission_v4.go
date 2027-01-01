// Package realityfront: R0 V4 protected admission opt-in entrypoints.
//
// This production (non _test) overlay is copied into the exact pinned Go
// control module during R0 Actions. It reuses the mature TLS handshake and
// FakeTCP transition; it DOES NOT enable V4 in old V2/V3 callers, or claim
// that the Rust data-plane receipt/Game capabilities have shipped.
package realityfront

import (
    "bytes"
    "context"
    "crypto/rand"
    "crypto/sha256"
    "encoding/binary"
    "errors"
    "fmt"
    "io"
    "log"
    "runtime"
    "math/big"
    "net"
    "net/netip"
    "sync"
    "time"

    "github.com/lly8666/wobuzhidao/internal/faketcp"
    "github.com/lly8666/wobuzhidao/internal/logicaltunnel"
    "github.com/lly8666/wobuzhidao/internal/tlsrecord"
    "golang.org/x/crypto/hkdf"
)

const (
    V4RecordVersion uint16 = 4
    v4LeaseRequestVersion uint16 = 5 // protected request schema only, not the TLS or record version
    v4RequestedIPv4Len = 4
    v4AdmissionAddressInUse byte = 4
    v4AdmissionAddressChangeWhileActive byte = 5
    v4ExtensionLen = 26 // fixed prefix, followed by the length-delimited settings
    v4ClientQoSTLV = byte(1)
    v4SettingsLen = 4 // one mandatory ClientQoS TLV; no V2 or missing-settings fallback
    v4FeatureReceipt = uint16(1)
    v4FeatureSharedGame = uint16(2)
    v4FeatureFEC2 = uint16(4) // reserved: no production FEC2 yet
    v4RequiredFeatures = v4FeatureReceipt | v4FeatureSharedGame
    v4FeedbackPages = byte(8)
    // V3 is only TLS application data; no private pre-ClientHello bytes.
    // Single mandatory TLS-protected Admission extension wire grammar.
    v4ControlVersion uint16 = 3
    v4AdmissionPadMin = 32
    v4AdmissionPadMax = 500
)

// ClientQoS is a logical-session preference, not an outer wire field.
type ClientQoS struct {
    Priority uint8 // 0 normal, 1 low, 2 high
    Scheduler uint8 // 0 flow-fair, 1 small-strict (<=256 inner IPv4 bytes)
}
func (q ClientQoS) valid() bool { return q.Priority<=2 && q.Scheduler<=1 }

type V4Extension struct {
    QoS ClientQoS
    Features uint16
    Epoch [16]byte
    // Exact fixed Game FEC profile+1 (1..7), 0=off. Authenticated
    // inside the existing V4 TLS request/reply; no downgrade or Auto.
    GameFec uint8
    // Normal fixed profile+1; zero for off/auto/Game/legacy V4.
    // Reuses previously reserved byte 22 of the existing protected record.
    NormalFec uint8
    StartupPadding uint8 // protected V3 client-selected off/tls/flows
}
// Exactly 3(default) or 7(private test), rejecting all unknown/partial sets.
func v4KnownFeatureSet(f uint16)bool{return f==v4RequiredFeatures||f==(v4RequiredFeatures|v4FeatureFEC2)}

func v4Encode(e V4Extension) ([]byte, error) {
    buf:=make([]byte,v4ExtensionLen+v4SettingsLen)
    if !v4KnownFeatureSet(e.Features)||e.GameFec>7||e.NormalFec>7||
        e.StartupPadding>2||!e.QoS.valid()||
        (e.GameFec!=0&&e.NormalFec!=0)||
        ((e.GameFec!=0||e.NormalFec!=0)&&e.Features!=v4RequiredFeatures|v4FeatureFEC2){
        return buf,ErrAdmissionUnsupported
    }
    binary.BigEndian.PutUint16(buf[0:2], v4ControlVersion)
    binary.BigEndian.PutUint16(buf[2:4], e.Features)
    copy(buf[4:20], e.Epoch[:])
    buf[20] = v4FeedbackPages
    buf[21] = e.GameFec
    buf[22] = e.NormalFec
    buf[23]=e.StartupPadding
    binary.BigEndian.PutUint16(buf[24:26],v4SettingsLen)
    buf[26],buf[27],buf[28],buf[29]=v4ClientQoSTLV,2,e.QoS.Priority,e.QoS.Scheduler
    return buf, nil
}

func v4Decode(raw []byte) (V4Extension,error) {
    var e V4Extension
    if len(raw)!=v4ExtensionLen+v4SettingsLen||binary.BigEndian.Uint16(raw[24:26])!=v4SettingsLen{
        return e,ErrAdmissionParams
    }
    if binary.BigEndian.Uint16(raw[:2])!=v4ControlVersion ||
       raw[20]!=v4FeedbackPages || raw[22]>7 || raw[21]>7 ||
       raw[23]>2 {return e,ErrAdmissionParams}
    e.Features=binary.BigEndian.Uint16(raw[2:4])
    if !v4KnownFeatureSet(e.Features) ||
       (raw[21]!=0&&raw[22]!=0)||
       ((raw[21]!=0||raw[22]!=0)&&e.Features!=v4RequiredFeatures|v4FeatureFEC2){
        return V4Extension{},ErrAdmissionUnsupported
    }
    e.GameFec=raw[21]
    e.NormalFec=raw[22]
    e.StartupPadding=raw[23]
    copy(e.Epoch[:],raw[4:20])
    tlv:=raw[v4ExtensionLen:]
    if tlv[0]!=v4ClientQoSTLV{return V4Extension{},ErrAdmissionUnsupported}
    if tlv[1]!=2{return V4Extension{},ErrAdmissionParams}
    e.QoS=ClientQoS{Priority:tlv[2],Scheduler:tlv[3]}
    if !e.QoS.valid(){return V4Extension{},ErrAdmissionParams}
    return e,nil
}

// Callers must positively attest receipt/Game data-plane readiness before
// opt-in. The bridge MUST NOT set Ready until matching Rust capabilities exist.
type V4ClientOptions struct {
    QoS ClientQoS
    DataPlaneReady bool
    Epoch [16]byte // zero only for the first lane of a new logical tunnel
    fec2ProbeOnly bool // unexported and default false: no product authority
    fec2Product bool // original-Go TLS + true native Linux feature7 owner only
    GameFec uint8 // 0=off; 1..7 = fixed profile 0..6; TLS-protected
    NormalFec uint8 // 0=off/auto, 1..7=authenticated Normal fixed profile0..6
    StartupPadding uint8 // V3 client off/tls/flows
}
// The backend is deliberately package-private: a caller cannot provide an
// arbitrary 248-byte cold grammar and ask the engine to call it authenticated.
// Future native Go bridge files in this package may implement it. With no
// backend the legacy fail-closed, cold-only behavior is unchanged.
type v4PreparedOwner interface {
    commit(early []faketcp.TransitionPacket, exactTXBoundary uint32) error
    abort()
}
// Peer MSS is read from the actual FakeTCP SYN association AFTER credential
// verification. It is untrusted *transport input*, not another TLS identity,
// but can only constrain outgoing record size. It must not be supplied by a
// later driver caller, CLI override, or invented native cold bundle.
type v4PeerTransport struct {
    mss uint16
    advertised bool
    // Captured from THIS FakeTCP association, not CLI, cold248, or a
    // later unauthenticated driver packet. It is transport routing evidence,
    // NOT an independently authenticated TLS principal.
    flow faketcp.ServerFlow
}
func v4PeerTransportFromAssociation(a *faketcp.ServerAssociation)(v4PeerTransport,error){
    if a==nil{return v4PeerTransport{},ErrAdmissionParams}
    profile:=a.PeerTCPProfile()
    peer:=v4PeerTransport{mss:profile.MSS,advertised:profile.AdvertisedMSS,flow:a.Flow()}
    if !peer.valid(){return v4PeerTransport{},ErrAdmissionParams}
    return peer,nil
}
func (p v4PeerTransport) valid() bool {
    f:=p.flow
    endpoints:=faketcp.ClientFlow{LocalIP:f.ClientIP,PeerIP:f.ServerIP,
        LocalIP6:f.ClientIP6,PeerIP6:f.ServerIP6,LocalPort:f.ClientPort,PeerPort:f.ServerPort}
    fallback:=uint16(faketcp.DefaultIPv4PeerMSS)
    if endpoints.IsIPv6(){fallback=faketcp.DefaultIPv6PeerMSS}
    return endpoints.Validate()==nil && p.mss>=64 && (p.advertised || p.mss==fallback)
}

// Process-private transport metadata after the original TLS verification.
// IPv4 V1/2 keep their 32 bytes; IPv6 V3/4 widen each address to 16 bytes.
// Both families end in the same ports, RX sequence, MSS, presence and
// feature/reserved tail. No version or address is sent on the TLS wire.
const v4PrivateHandoffLen=32
func v4PrivateHandoffV1(rxBoundary uint32,peer v4PeerTransport)([]byte,error){
    if !peer.valid(){return nil,ErrAdmissionParams}
    flow:=peer.flow
    version,size:=uint16(1),v4PrivateHandoffLen
    if flow.ClientIP6!=([16]byte{}){version=3;size+=24}
    out:=make([]byte,size)
    copy(out[:4],"WBGH")
    binary.BigEndian.PutUint16(out[4:6],version)
    binary.BigEndian.PutUint16(out[6:8],uint16(size))
    if version==3{
        copy(out[8:24],flow.ClientIP6[:])
        copy(out[24:40],flow.ServerIP6[:])
    }else{
        copy(out[8:12],flow.ClientIP[:])
        copy(out[12:16],flow.ServerIP[:])
    }
    tail:=out[size-16:]
    binary.BigEndian.PutUint16(tail[0:2],flow.ClientPort)
    binary.BigEndian.PutUint16(tail[2:4],flow.ServerPort)
    binary.BigEndian.PutUint32(tail[4:8],rxBoundary)
    binary.BigEndian.PutUint16(tail[8:10],peer.mss)
    if peer.advertised{tail[10]=1}
    return out,nil
}

func privateVerifiedHandoff(boundary uint32,peer v4PeerTransport,s V4ColdSessionSnapshot,server bool)([]byte,error){
    if s.server!=server||s.principal==""||s.epoch==[16]byte{}||
        !v4KnownFeatureSet(s.features){return nil,ErrAdmissionParams}
    command,err:=v4PrivateHandoffV1(boundary,peer)
    if err!=nil{return nil,err}
    if s.features==(v4RequiredFeatures|v4FeatureFEC2){
        command[5]++ // V1->V2 or V3->V4, verified feature7 only
        binary.BigEndian.PutUint16(command[len(command)-5:],s.features)
    }
    return command,nil
}
func v4PrivateHandoffFromVerifiedSession(boundary uint32,peer v4PeerTransport,s V4ColdSessionSnapshot)([]byte,error){
    return privateVerifiedHandoff(boundary,peer,s,true)
}
func v4PrivateHandoffFromVerifiedClientSession(boundary uint32,peer v4PeerTransport,s V4ColdSessionSnapshot)([]byte,error){
    return privateVerifiedHandoff(boundary,peer,s,false)
}

type v4OwnerBridge interface {
    prepare(verified V4ColdSessionSnapshot, rxBoundary uint32, observedPeer v4PeerTransport) (v4PreparedOwner, error)
}

// M0↔M4 original-Go V4 lifecycle seam, not a cold/credential/ACK authority.
// M0 supplies the REAL backend; M4 Windows native cleanup must never run
// before an actual original Rust owner and its kernel borrows have completed
// Stop and generation release. This does not enable product FEC2.
type V4OwnerStopCompletion struct {
    Epoch [16]byte
    OwnerAndDriversDrained bool
    GenerationReleased bool
}
type V4OriginalOwnerStopper interface {
    StopAndReleaseOriginalOwner() (V4OwnerStopCompletion,error)
}
// V4StopThenCleanupNetwork enforces Stop→owned native Cleanup order.
// Any real Stop error retains network ownership for later recovery; never
// invoke cleanup, never fabricate a "disconnected" result. Cleanup failure
// propagates as partial network recovery AFTER verified owner shutdown.
func V4StopThenCleanupNetwork(
    owner V4OriginalOwnerStopper,cleanup func()error,
)(V4OwnerStopCompletion,error){
    var zero V4OwnerStopCompletion
    if owner==nil||cleanup==nil{return zero,ErrAdmissionParams}
    completed,err:=owner.StopAndReleaseOriginalOwner()
    if err!=nil{return zero,err}
    if completed.Epoch==[16]byte{} || !completed.OwnerAndDriversDrained ||
       !completed.GenerationReleased{return zero,ErrAdmissionParams}
    if err:=cleanup();err!=nil{return completed,err}
    return completed,nil
}
type V4ServerOptions struct {
    DataPlaneReady bool
    // Optional immutable server-side legacy decoy; nil preserves rejection.
    // Ordinary TLS never grants an epoch, lease or Rust native owner.
    Fallback *FallbackConfig
    // Shared decoy-only gate. Recognized WBD never takes these slots.
    FallbackSlots chan struct{}
    fec2ProbeOnly bool // package-private, no production caller switch
    fec2Product bool // package-private genuine Linux fixed/auto owner
    // Shared Normal server only: select EXISTING FEC2 capability per
    // authenticated TLS policy instead of its process-scoped CLI mode.
    // No new on-wire flag, no pre-TLS hint or unauthenticated admission.
    perClientNormalFEC bool
    // One shared listener accepts both original Normal single-owner and
    // Game2/Game4 cohorts; choose solely from credential-checked V3 policy.
    // No TLS prelude or unauthenticated mode routing.
    perClientMixedMode bool
    GameFec uint8 // 0=off; 1..7=Game fixed profiles 0..6, private TLS
    NormalFec uint8 // server-owned fixed Normal profile+1 in strict singleton mode
    Epochs *V4EpochStore // shared by all lanes of the same server instance
    // Explicit cold admission capability only. The native shared owner must
    // independently prove that two generations can coexist before enabling.
    // Default false preserves reject-duplicate semantics on old call sites.
    AllowLaneReplacement bool
    // A server-owned, explicit manual /32 used ONLY for protected new
    // generation replacement. Never obtained from client-supplied IP.
    ManualLease4 string
    ManualLeases4 map[string]string // server-owned, authenticated account -> /32, never wire-supplied
    // Cold V4 only: optional server account roster, checked AFTER real TLS
    // protected request and BEFORE any epoch/lease/native owner reservation.
    // Nil uses original exact ExpectedUsername/ExpectedPassword pair.
    Authenticate func(username,password string)bool
    ownerBridge v4OwnerBridge // unexported, no public arbitrary-bytes activation
}

// v4ServerCheckedManualLease4 accepts only an explicitly provisioned
// server-side /32. It is evaluated AFTER credential authentication in
// EstablishServerV4 and never grants authority based on a client packet.
func v4ServerCheckedManualLease4(s string,auto bool)(string,error){
    if s==""{return "",nil}
    if auto{return "",ErrAdmissionParams}
    p,e:=netip.ParsePrefix(s)
    if e!=nil||!p.Addr().Is4()||p.Bits()!=32||
       p.Addr().IsUnspecified()||p.Addr().IsMulticast()||
       p.Addr().IsLoopback()||p.Addr().IsLinkLocalUnicast(){
        return "",ErrAdmissionParams
    }
    return p.String(),nil
}
// The genuine protected username chooses this server-owned manual /32 only
// AFTER the existing credential check. No outer source tuple or unauthenticated
// packet may select a route, lease, or native owner.
// A real pool handles every automatic device, including a second device
// under an account with a static reservation for a manual sibling.
func v4ServerSelectedAdmissionLease4(single string,byAccount map[string]string,username string,auto,pool bool)(string,error){
 if auto&&pool{
  if single!=""{return "",ErrAdmissionParams}
  return "",nil
 }
 return v4ServerSelectedManualLease4(single,byAccount,username,auto)
}
func v4ServerSelectedManualLease4(single string,byAccount map[string]string,username string,auto bool)(string,error){
    if len(byAccount)==0{return v4ServerCheckedManualLease4(single,auto)}
    if single!=""{return "",ErrAdmissionParams}
    // An authenticated per-account server roster may provision the EXISTING
    // automatic protected reply lease field, even beside manual Windows
    // devices. Legacy singleton/manual-only /32 remains non-auto.
    requested,ok:=byAccount[username]
    if !ok||requested==""{return "",ErrAdmissionParams}
    return v4ServerCheckedManualLease4(requested,false)
}
type V4ClientSession struct {
    verifiedQoS ClientQoS
    *ClientAdmissionSession
    Epoch [16]byte
    // Freeze only the protected reply's validated IPv4 lease, never user
    // requested MTU or mutable Negotiated fields as OS network authority.
    verifiedLease4 string
    // Only EstablishClientV4 after verified protected reply and KDF may set this.
    coldAuthenticated bool
    authenticatedPrincipal string
    verifiedNormalFec uint8 // copied from authenticated reply; not user mutable
    verifiedStartupPadding uint8 // protected echo after real TLS and KDF
    // Freeze once, so caller-mutable Negotiated fields never mint new authority.
    verifiedCold V4ColdSessionSnapshot
    verifiedPolicy AdmissionPolicy // original verified TLS policy, not caller-mutable Negotiated
    negotiatedFeatures uint16
}
type V4ServerSession struct {
    verifiedQoS ClientQoS
    *ServerAdmissionSession
    Epoch [16]byte
    verifiedLease4 string
    // Server-local manual /32, assigned only after verified protected
    // credentials and exact tunnel scope; NOT serialized into the legacy
    // manual V4 TLS reply (which contains no auto-lease four-byte field).
    serverOwnedManualLease4 string
    // Only EstablishServerV4 after credentials, protected reply and Detach may set this.
    coldAuthenticated bool
    authenticatedPrincipal string
    verifiedNormalFec uint8 // original credential-checked protected request
    verifiedGameFec uint8 // independent protected Game profile byte21
    verifiedStartupPadding uint8 // credential-checked V2 request; immutable
    // AUTHENTICATED ORIGINAL REQUEST only. The server-selected Epoch
    // differs from the client's requested zero Epoch on fresh whole-group
    // admission; single-lane Game4 reauth explicitly offers its old Epoch.
    // Freeze this at successful protected TLS+M1 Commit for cohort routing.
    verifiedRequestedFreshEpoch bool
    verifiedGameAttempt [16]byte // server-local first-lane incarnation; never serialized
    verifiedCold V4ColdSessionSnapshot
    verifiedPolicy AdmissionPolicy // original verified TLS policy, not caller-mutable Negotiated
    negotiatedFeatures uint16
}

// Reuse the pinned original logicaltunnel allocator: 7-day memory lease,
 // account+installation-derived stable tunnel identity, active lease renewal.
// The allocator is called by EstablishServerV4 only AFTER credentials are
// checked. Never mint a tunnel ID merely from a source IP/NAT tuple.
func V4AllocateAutomaticLease(registry *logicaltunnel.LeaseRegistry,req AdmissionRequest)(string,error){
    if registry==nil||!req.AutoLease||len(req.InstallationID)!=16||
       len(req.TunnelID)!=16||req.Username==""{return "",ErrAdmissionParams}
    var install logicaltunnel.InstallationID
    copy(install[:],req.InstallationID)
    if install==[16]byte{} {return "",ErrAdmissionParams}
    id,err:=logicaltunnel.TunnelIDFromBytes(req.TunnelID)
    if err!=nil||id!=logicaltunnel.DerivedTunnelID(req.Username,install){
        return "",ErrAdmissionParams
    }
    lease,err:=registry.Acquire(req.Username,install,id)
    if err!=nil {return "",err}
    return lease.Config.Address4,nil
}

// AuthenticatedLeaseIPv4 exposes only a fully validated TLS reply's effective
// lease and rejects caller mutation of Negotiated, for OS installation BEFORE
// starting the Rust raw/TUN business loop. Empty means manual-IP admission.
func (s *V4ClientSession) AuthenticatedLeaseIPv4()(string,error){
    if s==nil||s.ClientAdmissionSession==nil{return "",ErrAdmissionUnsupported}
    if _,err:=s.ColdSnapshot();err!=nil{return "",err}
    if s.Negotiated.Lease4!=s.verifiedLease4{return "",ErrAdmissionParams}
    return s.verifiedLease4,nil
}

// Server-side effective client /32 is the original protected lease reply,
 // never an untrusted account, outer tuple, CLI string or mutable result.
func (s *V4ServerSession) AuthenticatedLeaseIPv4()(string,error){
    if s==nil||s.ServerAdmissionSession==nil{return "",ErrAdmissionUnsupported}
    if _,err:=s.ColdSnapshot();err!=nil{return "",err}
    if s.Negotiated.Lease4!=s.verifiedLease4{return "",ErrAdmissionParams}
    if s.serverOwnedManualLease4!=""{
        // No untrusted caller can mutate the old manual reply to invent a
        // sibling route; the /32 is server-provisioned before cold auth.
        if s.verifiedLease4!=""{return "",ErrAdmissionParams}
        return s.serverOwnedManualLease4,nil
    }
    return s.verifiedLease4,nil
}

// A typed tuple makes the authenticated account + fixed 16-byte tunnel scope
// explicit; no ambiguous textual identity keys or binary allocations.
type v4IdentityKey struct{
    username string
    tunnel [16]byte
}
type v4Entry struct {
    epoch [16]byte
    gameAttempt [16]byte // current cold Game group, from its fresh lane1 reservation
    active bool
    lanes uint8 // 1<<lane (IDs 1..4)
    pending uint8
    // One owner incarnation normally; at most old+new during explicit
    // make-before-break. Keys and nonce are unique even when epoch is shared.
    instances [5][][16]byte
    // Once a lane overlaps, epoch-only release can no longer identify an
    // owner. Keep it disabled after old A leaves, until tunnel retirement.
    fenced [5]bool
}

// Per-server explicit-lifecycle store. Session close must release its exact
// authenticated incarnation; do not infer an owner from username or epoch.
type V4EpochStore struct {
    mu sync.Mutex
    entries map[v4IdentityKey]*v4Entry
    max int
}
func NewV4EpochStore(max int) (*V4EpochStore,error) {
    if max<1 || max>4096 { return nil,ErrAdmissionParams }
    return &V4EpochStore{entries:make(map[v4IdentityKey]*v4Entry),max:max},nil
}
func v4Identity(username string,tunnelID []byte) v4IdentityKey {
    var tunnel [16]byte
    copy(tunnel[:],tunnelID)
    return v4IdentityKey{username:username,tunnel:tunnel}
}

// ReleaseLane keeps only the legacy non-overlapping lifecycle working.
// After overlap it refuses epoch-only release, including after one of the two
// generations has retired: a stale callback must not remove its successor.
func (s *V4EpochStore) ReleaseLane(username string,tunnelID []byte,lane uint8,epoch [16]byte) error {
    if s==nil || !validAdmissionLaneID(lane) || len(tunnelID)!=16 {return ErrAdmissionParams}
    key:=v4Identity(username,tunnelID)
    s.mu.Lock()
    defer s.mu.Unlock()
    e:=s.entries[key]
    if e==nil || e.epoch!=epoch || !e.active ||
       e.fenced[lane] || len(e.instances[lane])!=1 {return ErrAdmissionParams}
    e.instances[lane]=nil
    e.lanes &^= uint8(1<<lane)
    if e.lanes==0 && e.pending==0 {delete(s.entries,key)}
    return nil
}

// ReleaseLaneInstance is the only safe Stop/retire path for a replacement.
// The immutable nonce comes from the verified TLS snapshot, not user input.
func (s *V4EpochStore) ReleaseLaneInstance(
    username string,tunnelID []byte,lane uint8,epoch,incarnation [16]byte,
) error {
    if s==nil || !validAdmissionLaneID(lane) || len(tunnelID)!=16 ||
       incarnation==[16]byte{} {return ErrAdmissionParams}
    key:=v4Identity(username,tunnelID)
    s.mu.Lock()
    defer s.mu.Unlock()
    e:=s.entries[key]
    if e==nil || !e.active || e.epoch!=epoch {return ErrAdmissionParams}
    index:=-1
    for i,instance:=range e.instances[lane] {
        if instance==incarnation {index=i;break}
    }
    if index<0 {return ErrAdmissionParams}
    instances:=e.instances[lane]
    copy(instances[index:],instances[index+1:])
    instances=instances[:len(instances)-1]
    e.instances[lane]=instances
    if len(instances)==0 {e.lanes &^= uint8(1<<lane)}
    if e.lanes==0 && e.pending==0 {delete(s.entries,key)}
    return nil
}

// Lease expiry is a cold admission operation, not per-packet routing.
// A pending authenticated candidate must pin its address just like an
// active owner; otherwise another login could steal the same IPv4 while
// the original TLS/Detach is still completing.
func (s *V4EpochStore) HasLiveTunnel(id logicaltunnel.TunnelID)bool{
    if s==nil{return false}
    s.mu.Lock()
    defer s.mu.Unlock()
    for key,e:=range s.entries{
        if key.tunnel==[16]byte(id) && (e.lanes!=0||e.pending!=0){return true}
    }
    return false
}

// prepare runs only after TLS credential verification. The first attempt
// creates a new logical epoch; additional lanes join that epoch. Explicit
// replacement can reserve one additional instance of the SAME lane, but no
// third owner and never two simultaneously pending candidates. The per-lane
// random incarnation is drawn here, before the protected reply, and reused
// as the immutable generation-fencing token for its exact Stop callback.
func (s *V4EpochStore) prepare(
    username string,tunnelID []byte,lane uint8,want [16]byte,
    rng io.Reader,allowReplacement bool,gameAttempt ...*[16]byte,
)([16]byte,[16]byte,func(bool),error) {
    var zero [16]byte
    if s==nil || rng==nil || !validAdmissionLaneID(lane) ||
       len(tunnelID)!=16 {return zero,zero,nil,ErrAdmissionParams}
    key:=v4Identity(username,tunnelID)
    bit:=uint8(1<<lane)
    s.mu.Lock()
    defer s.mu.Unlock()
    e,found:=s.entries[key]
    var attemptOut *[16]byte
    if len(gameAttempt)!=0{attemptOut=gameAttempt[0]}
    // A fresh original-Go TLS request intentionally carries zero epoch.
    // Only the SERVER may authorize overlap for the exact authenticated
    // principal+derived installation/TunnelID+lane that is already active.
    // Reuse its logical epoch, but mint a NEW random incarnation and
    // exporter-derived keys. No client-provided IP/outer tuple decides this.
    newTunnel:=want==zero&&!found
    if newTunnel {
        if len(s.entries)>=s.max {return zero,zero,nil,ErrAdmissionParams}
        var epoch [16]byte
        if _,err:=io.ReadFull(rng,epoch[:]);err!=nil{return zero,zero,nil,err}
        if epoch==zero{return zero,zero,nil,ErrAdmissionParams}
        e=&v4Entry{epoch:epoch}
    } else {
        // Lane1's protected reply may reach the client before its final
        // outer ACK reaches this server. An explicit matching Game sibling
        // can reserve now; group activation still waits for every TLS owner.
        pendingFirst:=found&&attemptOut!=nil&&lane!=1&&want!=zero&&
            e.gameAttempt!=zero&&e.pending&(1<<1)!=0
        if !found || (!e.active&&!pendingFirst) || e.pending&bit!=0 ||
           (want!=zero && e.epoch!=want) {
            return zero,zero,nil,ErrAdmissionParams
        }
        n:=len(e.instances[lane])
        // Zero-epoch reconnect is ONLY an exact 1->2 same-lane handoff.
        // Explicit-epoch Game lane joins remain on their prior contract.
        if want==zero && (!allowReplacement || (n!=1&&!(attemptOut!=nil&&lane==1&&n==0))) {
            return zero,zero,nil,ErrAdmissionParams
        }
        if n>0 && (!allowReplacement || n>=2) {
            return zero,zero,nil,ErrAdmissionParams
        }
    }
    var nonce [16]byte
    if _,err:=io.ReadFull(rng,nonce[:]);err!=nil{return zero,zero,nil,err}
    if nonce==zero{return zero,zero,nil,ErrAdmissionParams}
    for _,old:=range e.instances[lane] {
        if old==nonce {return zero,zero,nil,ErrAdmissionParams}
    }
    previousAttempt:=e.gameAttempt
    startsGame:=attemptOut!=nil&&lane==1&&want==zero
    if startsGame{e.gameAttempt=nonce}
    if attemptOut!=nil{*attemptOut=e.gameAttempt}
    e.pending|=bit
    if newTunnel {s.entries[key]=e}
    actual:=e.epoch
    ended:=false
    finish:=func(commit bool) {
        s.mu.Lock()
        defer s.mu.Unlock()
        if ended{return}
        ended=true
        current:=s.entries[key]
        if current!=e{return}
        e.pending &^= bit
        if !commit&&startsGame&&e.gameAttempt==nonce{e.gameAttempt=previousAttempt}
        if commit {
            if len(e.instances[lane])!=0 {e.fenced[lane]=true}
            e.instances[lane]=append(e.instances[lane],nonce)
            e.lanes|=bit
            e.active=true
        } else if e.lanes==0 && e.pending==0 {
            delete(s.entries,key)
        }
    }
    return actual,nonce,finish,nil
}

// A single additional, strictly bounded random suffix inside each TLS
// application request/reply. Reading it completely before Detach is required;
// otherwise it could be misinterpreted as an early native Rust DATA record.
func v4AppendEncryptedAdmissionPad(wire []byte,rng io.Reader)([]byte,error){
    if rng==nil{return nil,ErrAdmissionParams}
    n,err:=rand.Int(rng,big.NewInt(v4AdmissionPadMax-v4AdmissionPadMin+1))
    if err!=nil{return nil,err}
    length:=int(n.Int64())+v4AdmissionPadMin
    var hdr [2]byte
    binary.BigEndian.PutUint16(hdr[:],uint16(length))
    wire=append(wire,hdr[:]...)
    begin:=len(wire)
    wire=append(wire,make([]byte,length)...)
    if _,err=io.ReadFull(rng,wire[begin:]);err!=nil{return nil,err}
    return wire,nil
}
func v4ConsumeEncryptedAdmissionPad(r io.Reader)error{
    var hdr [2]byte
    if _,err:=io.ReadFull(r,hdr[:]);err!=nil{return err}
    n:=int(binary.BigEndian.Uint16(hdr[:]))
    if n<v4AdmissionPadMin||n>v4AdmissionPadMax{return ErrAdmissionParams}
    var scratch [v4AdmissionPadMax]byte
    _,err:=io.ReadFull(r,scratch[:n])
    return err
}
func v4RequestWire(req AdmissionRequest,ext V4Extension)([]byte,error) {
    req.RecordVersion=RecordVersionV3
    raw,err:=marshalAdmissionRequest(req)
    if err!=nil{return nil,err}
    block,err:=v4Encode(ext)
    if err!=nil{return nil,err}
    var ip [v4RequestedIPv4Len]byte
    if req.RequestedLease4.IsValid(){
        if !req.AutoLease||!req.RequestedLease4.Is4()||req.RequestedLease4.IsUnspecified(){return nil,ErrAdmissionParams}
        ip=req.RequestedLease4.As4()
    }
    binary.BigEndian.PutUint16(raw[4:6],v4LeaseRequestVersion)
    // The address is a request-only application field. The reply and its
    // established exporter context continue to use the original extension.
    return v4AppendEncryptedAdmissionPad(append(append(raw,block[:]...),ip[:]...),rand.Reader)
}
func v4ReadExtension(r io.Reader,prefix []byte)(V4Extension,error){
    if len(prefix)!=v4ExtensionLen{return V4Extension{},ErrAdmissionParams}
    if binary.BigEndian.Uint16(prefix[:2])!=v4ControlVersion{return V4Extension{},ErrAdmissionVersion}
    if binary.BigEndian.Uint16(prefix[24:26])!=v4SettingsLen{return V4Extension{},ErrAdmissionParams}
    var raw [v4ExtensionLen+v4SettingsLen]byte
    copy(raw[:],prefix)
    if _,err:=io.ReadFull(r,raw[v4ExtensionLen:]);err!=nil{return V4Extension{},err}
    return v4Decode(raw[:])
}
func v4ReadRequest(r io.Reader)(AdmissionRequest,V4Extension,error) {
    var zero V4Extension
    var hdr [admissionRequestLen]byte
    if _,err:=io.ReadFull(r,hdr[:]);err!=nil{return AdmissionRequest{},zero,err}
    if binary.BigEndian.Uint16(hdr[4:6])!=v4LeaseRequestVersion {return AdmissionRequest{},zero,ErrAdmissionVersion}
    tunnelLen:=int(binary.BigEndian.Uint16(hdr[9:11]))
    userLen:=int(binary.BigEndian.Uint16(hdr[11:13]))
    passLen:=int(binary.BigEndian.Uint16(hdr[13:15]))
    if tunnelLen!=16 || userLen<1 || userLen>maxAdmissionUserLen || passLen<1 || passLen>maxAdmissionPassLen {
        return AdmissionRequest{},zero,ErrAdmissionParams
    }
    lease:=0
    switch string(hdr[:4]) {
    case admissionMagic:
    case leaseAdmissionMagic: lease=17
    default: return AdmissionRequest{},zero,ErrAdmissionParams
    }
    suffix:=make([]byte,tunnelLen+userLen+passLen+lease+policyV3Len+v4ExtensionLen)
    if _,err:=io.ReadFull(r,suffix);err!=nil{return AdmissionRequest{},zero,err}
    ext,err:=v4ReadExtension(r,suffix[len(suffix)-v4ExtensionLen:])
    if err!=nil{return AdmissionRequest{},zero,err}
    var ip [v4RequestedIPv4Len]byte
    if _,err=io.ReadFull(r,ip[:]);err!=nil{return AdmissionRequest{},zero,err}
    if err=v4ConsumeEncryptedAdmissionPad(r);err!=nil{return AdmissionRequest{},zero,err}
    base:=append(append([]byte{},hdr[:]...),suffix[:len(suffix)-v4ExtensionLen]...)
    binary.BigEndian.PutUint16(base[4:6],RecordVersionV3)
    req,err:=readAdmissionRequest(bytes.NewReader(base))
    if err!=nil{return AdmissionRequest{},zero,err}
    req.RecordVersion=V4RecordVersion
    if ip!=[v4RequestedIPv4Len]byte{}{
        if !req.AutoLease{return AdmissionRequest{},zero,ErrAdmissionParams}
        req.RequestedLease4=netip.AddrFrom4(ip)
    }
    return req,ext,nil
}

// V4 failures use the same bounded randomized TLS ApplicationData framing;
// no extra RTT, no recognizable fixed one-byte error response.
func v4WriteFailure(w io.Writer,status byte)error{
    if status==admissionOK{return ErrAdmissionParams}
    wire,err:=v4AppendEncryptedAdmissionPad([]byte{status},rand.Reader)
    if err!=nil{return err}
    return writeFull(w,wire)
}
func v4ReplyWire(result AdmissionResult,ext V4Extension)([]byte,error) {
    result.RecordVersion=RecordVersionV3
    raw,err:=marshalAdmissionReply(result)
    if err!=nil{return nil,err}
    block,err:=v4Encode(ext)
    if err!=nil{return nil,err}
    binary.BigEndian.PutUint16(raw[1:3],V4RecordVersion)
    return v4AppendEncryptedAdmissionPad(append(raw,block[:]...),rand.Reader)
}
func v4ReadReply(r io.Reader,req AdmissionRequest)(AdmissionResult,V4Extension,error) {
    var zero V4Extension
    var header [admissionReplyLen]byte
    if _,err:=io.ReadFull(r,header[:1]);err!=nil{return AdmissionResult{},zero,err}
    if header[0]!=admissionOK {
        // Rejections are encrypted and randomized too; reject short errors.
        if err:=v4ConsumeEncryptedAdmissionPad(r);err!=nil{return AdmissionResult{},zero,err}
        switch header[0] {
        case admissionAuthFail:return AdmissionResult{},zero,ErrAdmissionAuth
        case admissionVersionFail:return AdmissionResult{},zero,ErrAdmissionVersion
        case v4AdmissionAddressInUse:return AdmissionResult{},zero,logicaltunnel.ErrLeaseAddressInUse
        case v4AdmissionAddressChangeWhileActive:return AdmissionResult{},zero,logicaltunnel.ErrLeaseAddressChangeWhileActive
        default:return AdmissionResult{},zero,ErrAdmissionParams
        }
    }
    if _,err:=io.ReadFull(r,header[1:]);err!=nil{return AdmissionResult{},zero,err}
    if binary.BigEndian.Uint16(header[1:3])!=V4RecordVersion {return AdmissionResult{},zero,ErrAdmissionVersion}
    tunnelLen:=int(binary.BigEndian.Uint16(header[24:26]))
    if tunnelLen!=16 {return AdmissionResult{},zero,ErrAdmissionParams}
    extra:=policyV3Len+v4ExtensionLen
    if req.AutoLease {extra+=4}
    tail:=make([]byte,tunnelLen+extra)
    if _,err:=io.ReadFull(r,tail);err!=nil{return AdmissionResult{},zero,err}
    ext,err:=v4ReadExtension(r,tail[len(tail)-v4ExtensionLen:])
    if err!=nil{return AdmissionResult{},zero,err}
    if err=v4ConsumeEncryptedAdmissionPad(r);err!=nil{return AdmissionResult{},zero,err}
    original:=append(append([]byte{},header[:]...),tail[:len(tail)-v4ExtensionLen]...)
    binary.BigEndian.PutUint16(original[1:3],RecordVersionV3)
    expectedReq:=req
    expectedReq.RecordVersion=RecordVersionV3
    answer,err:=readAdmissionReply(bytes.NewReader(original),expectedReq)
    if err!=nil{return AdmissionResult{},zero,err}
    answer.RecordVersion=V4RecordVersion
    if req.RequestedLease4.IsValid()&&answer.Lease4!=netip.PrefixFrom(req.RequestedLease4,32).String(){
        return AdmissionResult{},zero,fmt.Errorf("%w: server did not assign the requested IPv4",ErrAdmissionParams)
    }
    return answer,ext,nil
}

func v4DeriveRecordKeys(exporter keyingMaterialExporter,result AdmissionResult,ext V4Extension)(tlsrecord.KeyPair,error) {
    var empty tlsrecord.KeyPair
    block,err:=v4Encode(ext)
    if err!=nil{return empty,err}
    policy,err:=result.Policy.Encode()
    if err!=nil{return empty,err}
    contextBytes:=make([]byte,0,2+16+2+16+2+2+10+len(block))
    var short [2]byte
    binary.BigEndian.PutUint16(short[:],V4RecordVersion)
    contextBytes=append(contextBytes,short[:]...)
    contextBytes=append(contextBytes,result.IncarnationNonce[:]...)
    binary.BigEndian.PutUint16(short[:],uint16(len(result.TunnelID)))
    contextBytes=append(contextBytes,short[:]...)
    contextBytes=append(contextBytes,result.TunnelID...)
    binary.BigEndian.PutUint16(short[:],result.ClientLimit)
    contextBytes=append(contextBytes,short[:]...)
    binary.BigEndian.PutUint16(short[:],result.ServerLimit)
    contextBytes=append(contextBytes,short[:]...)
    contextBytes=append(contextBytes,policy[:]...)
    contextBytes=append(contextBytes,block[:]...)
    hash:=sha256.Sum256(contextBytes)
    master,err:=exporter.ExportKeyingMaterial(tlsrecord.ExporterLabel,hash[:],32)
    if err!=nil{return empty,err}
    suite:=""
    switch result.Policy.Cipher {
    case CipherChaCha:suite="chacha20-poly1305"
    case CipherAES128:suite="aes-128-gcm"
    case CipherAES256:suite="aes-256-gcm"
    case CipherXorObfs:suite="xor-obfs"
    default:return empty,ErrAdmissionParams
    }
    derive:=func(dir string)(tlsrecord.Keys,error){
        var out tlsrecord.Keys
        var material [76]byte
        info:=[]byte("WBD-TLSLIKE-V4/"+suite+"/"+dir)
        if _,err:=io.ReadFull(hkdf.New(sha256.New,master,result.IncarnationNonce[:],info),material[:]);err!=nil {
            return out,err
        }
        copy(out.AEADKey[:],material[:32])
        copy(out.IV[:],material[32:44])
        copy(out.HPKey[:],material[44:])
        return out,nil
    }
    c2s,err:=derive("c2s");if err!=nil{return empty,err}
    s2c,err:=derive("s2c");if err!=nil{return empty,err}
    return tlsrecord.KeyPair{C2S:c2s,S2C:s2c},nil
}

// Fixed local stage names only. No certificate, peer, session or packet fields.
func androidAdmissionStage(name string,err error){
    if runtime.GOOS!="android"{return}
    if err==nil{log.Printf("V4_PUBLIC_ANDROID_%s role=client",name);return}
    class:="OTHER"
    var ne net.Error
    switch{
    case errors.Is(err,context.Canceled):class="CANCELLED"
    case errors.Is(err,context.DeadlineExceeded)||errors.As(err,&ne)&&ne.Timeout():class="TIMEOUT"
    case errors.Is(err,io.EOF)||errors.Is(err,io.ErrUnexpectedEOF):class="PEER_CLOSED"
    case errors.Is(err,ErrAdmissionAuth):class="AUTH_REJECTED"
    case errors.Is(err,logicaltunnel.ErrLeaseAddressInUse):class="LEASE4_ADDRESS_IN_USE"
    case errors.Is(err,logicaltunnel.ErrLeaseAddressChangeWhileActive):class="LEASE4_STOP_PREVIOUS"
    case errors.Is(err,ErrAdmissionVersion):class="VERSION_REJECTED"
    case errors.Is(err,ErrAdmissionUnsupported)||errors.Is(err,ErrAdmissionParams):class="POLICY_REJECTED"
    }
    log.Printf("V4_PUBLIC_ANDROID_%s role=client class=%s",name,class)
}

// EstablishClientV4 preserves exactly one protected request and reply; no
// additional RTT. This opt-in API is fail-closed until caller proves readiness.
func EstablishClientV4(ctx context.Context,conn net.Conn,cfg ClientAdmissionConfig,opt V4ClientOptions)(*V4ClientSession,error) {
    if !opt.DataPlaneReady||opt.GameFec>7||opt.NormalFec>7||
       opt.StartupPadding>2||!opt.QoS.valid()||
       (opt.GameFec!=0&&opt.NormalFec!=0)||
       (opt.GameFec!=0&&(!opt.fec2Product||cfg.Policy.Transport!=TransportGame))||
       (opt.NormalFec!=0&&(!opt.fec2Product||cfg.Policy.Transport!=TransportNormal||
         cfg.Policy.FECMode!=FECFixed)){
        return nil,ErrAdmissionUnsupported
    }
    lane:=cfg.LaneID
    if lane==0 {lane=1}
    req:=AdmissionRequest{
        AutoLease:cfg.AutoLease,DesiredLanes:cfg.DesiredLanes,RequestedLease4:cfg.RequestedLease4,
        InstallationID:append([]byte(nil),cfg.InstallationID...),
        RecordVersion:V4RecordVersion,Policy:cfg.Policy,LaneID:lane,
        TunnelID:append([]byte(nil),cfg.TunnelID...),ClientLimit:cfg.ClientLimit,
        Username:cfg.Username,Password:cfg.Password,
    }
    if cfg.Policy.Schema!=PolicySchemaV3 || cfg.Policy.SupportedNow()!=nil {return nil,ErrAdmissionUnsupported}
    offeredFeatures:=v4RequiredFeatures
    if opt.fec2ProbeOnly||opt.fec2Product {offeredFeatures |= v4FeatureFEC2}
    wire,err:=v4RequestWire(req,V4Extension{
        Features:offeredFeatures,Epoch:opt.Epoch,GameFec:opt.GameFec,
        NormalFec:opt.NormalFec,StartupPadding:opt.StartupPadding,QoS:opt.QoS,
    })
    if err!=nil{return nil,err}
    // The route classifier secret must be provisioned BEFORE opening
    // transport. A missing key is an ordinary local config failure: no
    // WB-R1/private challenge, no alternative first payload or downgrade.
    if len(cfg.TLS.RouteKey)!=32{return nil,ErrAdmissionParams}
    guard,err:=beginCandidateDeadline(ctx,conn,cfg.TLS.Timeout)
    if err!=nil{return nil,err}
    success:=false
    defer func(){ guard.Finish(success);if !success {_=conn.Close()} }()
    tlsCfg:=cfg.TLS
    // H2214/H2216: the client TLS verification policy is an explicit
    // per-connection choice at the product CLI / WinForms cold boundary.
    // Never silently force verification ON after the caller opted out.
    // This intentionally exposes an active-MITM impersonation risk when
    // VerifyServer=false; encrypted TLS is NOT server authentication.
    tlsCfg.Timeout=guard.Remaining()
    androidAdmissionStage("TLS_HANDSHAKE_ATTEMPTED",nil)
    client,err:=handshakeClientConn(ctx,conn,tlsCfg)
    if err!=nil{
        androidAdmissionStage("TLS_HANDSHAKE_FAILED",err)
        return nil,candidateError(ctx,err)
    }
    androidAdmissionStage("TLS_HANDSHAKE_VERIFIED",nil)
    if err:=guard.Rearm();err!=nil{return nil,err}
    if err:=writeFull(client,wire);err!=nil{
        androidAdmissionStage("PROTECTED_REQUEST_WRITE_FAILED",nil)
        return nil,candidateError(ctx,err)
    }
    androidAdmissionStage("PROTECTED_REQUEST_WRITE_OK",nil)
    result,extension,err:=v4ReadReply(client,req)
    if err!=nil{
        androidAdmissionStage("PROTECTED_REPLY_FAILED",err)
        return nil,candidateError(ctx,err)
    }
    androidAdmissionStage("PROTECTED_REPLY_PARSED",nil)
    // No protected reply feature downgrade/upgrade is admissible.
    if extension.Features!=offeredFeatures || extension.GameFec!=opt.GameFec ||
       extension.NormalFec!=opt.NormalFec ||
       extension.StartupPadding!=opt.StartupPadding || extension.QoS!=opt.QoS ||
       extension.Epoch==[16]byte{} ||
       (opt.Epoch!=[16]byte{} && opt.Epoch!=extension.Epoch) {
        return nil,ErrAdmissionParams
    }
    state:=client.ConnectionState()
    keys,err:=v4DeriveRecordKeys(&state,result,extension)
    if err!=nil{return nil,err}
    result.Keys=keys
    result.TLSCipherSuite=state.CipherSuite
    frozen,err:=v4ColdSnapshot(result,extension.Epoch,cfg.Username,false,extension.Features,extension.StartupPadding,extension.QoS)
    if err!=nil{return nil,err}
    success=true
    androidAdmissionStage("ADMISSION_VERIFIED",nil)
    return &V4ClientSession{
        verifiedQoS:extension.QoS,
        ClientAdmissionSession:&ClientAdmissionSession{TLS:&ClientSession{Keys:keys},Negotiated:result},
        Epoch:extension.Epoch,verifiedLease4:result.Lease4,
        coldAuthenticated:true, authenticatedPrincipal:cfg.Username,
        verifiedNormalFec:extension.NormalFec,verifiedStartupPadding:extension.StartupPadding,
        verifiedCold:frozen,verifiedPolicy:result.Policy,negotiatedFeatures:extension.Features,
    },nil
}

// A shared Normal server can accept Off, Fixed or Auto per independently
// authenticated device using the original, immutable 10-byte V3 policy.
// It does NOT interpret an unauthenticated SYN, packet or route-key as mode.
// The exact original feature3/feature7 extension and TLS record remain.
func v4ProtectedNormalFECFeatures(p AdmissionPolicy)(uint16,error){
    if p.Schema!=PolicySchemaV3||p.Transport!=TransportNormal||
       p.DesiredLanes!=1||p.SupportedNow()!=nil{
        return 0,ErrAdmissionUnsupported
    }
    switch p.FECMode{
    case FECOff:
        return v4RequiredFeatures,nil
    case FECFixed,FECAuto:
        return v4RequiredFeatures|v4FeatureFEC2,nil
    default:
        return 0,ErrAdmissionUnsupported
    }
}

// Strict shared Normal fixed profile selection from an EXISTING protected
// 24-byte V4 extension. A new shared server does not silently guess a
// device's fixed strength from its own process-level --fec-profile.
func v4ProtectedNormalFECProfile(p AdmissionPolicy,profile uint8,shared bool)(uint8,error){
    if _,err:=v4ProtectedNormalFECFeatures(p);err!=nil{return 0,err}
    if p.FECMode!=FECFixed {
        if profile!=0{return 0,ErrAdmissionUnsupported}
        return 0,nil
    }
    if profile==0 {
        if shared{return 0,ErrAdmissionUnsupported}
        return 0,nil // old strict single-session admission
    }
    if profile>7{return 0,ErrAdmissionUnsupported}
    return profile-1,nil
}

// ErrV4ProtectedReplyAckWait is emitted only when the original authenticated
// TLS reply could not be ACKed by the peer before its cold deadline.
// No additional wire field, private prelude, or peer-supplied authority.
var ErrV4ProtectedReplyAckWait=errors.New("original protected TLS reply ACK wait")
// These cold lifecycle stages contain no secret values. Distinguishing
// post-reply native rejection from pre-credential TLS preserves truth when
// one Game4 client thinks a new lane is already READY.
var ErrV4ServerEpochReserve=errors.New("original protected epoch reserve")
var ErrV4ServerOwnerPrepare=errors.New("original native M4 owner prepare")
var ErrV4ServerDetachTransition=errors.New("original protected FakeTCP detach")
var ErrV4ServerNativeCommit=errors.New("original native M4 owner commit")

// EstablishServerV4 uses original recognized TLS and Prepare/Detach handoff.
// Epoch becomes active only after successful authenticated reply and detach.
// Caller must ReleaseLane on tunnel teardown. Legacy EstablishServer is intact.
var ErrV4FallbackHandled=errors.New("realityfront: ordinary TLS decoy branch handled")

// Only the unrecognized ordinary TLS branch gets this randomly bounded
// lifetime. No WBD epoch/lease/handshake and no Rust owner is affected.
const (
    v4DecoyMinSeconds int64=15
    v4DecoyRandomRangeSeconds int64=31 // inclusive 15..45 seconds
)
func v4DecoyDurationFromOffset(offset int64)time.Duration{
    return time.Duration(v4DecoyMinSeconds+offset)*time.Second
}
func v4RandomDecoyLifetime()time.Duration{
    draw,err:=rand.Int(rand.Reader,big.NewInt(v4DecoyRandomRangeSeconds))
    if err!=nil{return v4DecoyDurationFromOffset(0)} // fail closed: shortest bound
    return v4DecoyDurationFromOffset(draw.Int64())
}

func EstablishServerV4(ctx context.Context,assoc *faketcp.ServerAssociation,cfg ServerAdmissionConfig,opt V4ServerOptions)(*V4ServerSession,error) {
    if ctx==nil{ctx=context.Background()}
    if !opt.DataPlaneReady||opt.Epochs==nil||opt.GameFec>7||
       (opt.GameFec!=0&&!opt.fec2Product){return nil,ErrAdmissionUnsupported}
    if assoc==nil || (opt.Authenticate==nil&&(cfg.ExpectedUsername==""||cfg.ExpectedPassword=="")) ||
       !validRecordLimit(cfg.ServerLimit) {
        return nil,ErrAdmissionParams
    }
    if len(cfg.TLS.RouteKey)!=32{return nil,ErrAdmissionParams}
    conn:=assoc.BootstrapConn()
    guard,err:=beginCandidateDeadline(ctx,conn,cfg.TLS.Timeout)
    if err!=nil{return nil,err}
    success:=false
    defer func(){guard.Finish(success);if !success {assoc.Close()} }()
    tlsCfg:=cfg.TLS
    // Only a valid TLS ClientHello with its existing compatible HMAC
    // SessionID reaches the actual crypto/tls server; no earlier payload.
    hello,err:=ReadHello(conn,tlsCfg.ServerName,tlsCfg.RouteKey,guard.Remaining())
    if err!=nil{return nil,candidateError(ctx,err)}
    if err:=guard.Rearm();err!=nil{return nil,err}
    if !hello.Recognized {
        if opt.Fallback==nil{return nil,ErrMarker}
        if opt.FallbackSlots!=nil {
            select{
            case opt.FallbackSlots<-struct{}{}:
                defer func(){<-opt.FallbackSlots}()
            default:
                return nil,fmt.Errorf("%w: ordinary TLS decoy busy",ErrV4FallbackHandled)
            }
        }
        // The old P2 fallback owns this SAME pre-auth FakeTCP association.
        // Each ordinary visitor is capped at a separately sampled 15..45s,
        // including dial; an explicit shorter fixture/session limit wins.
        // Both the session socket deadlines and owned context close prevent
        // lingering duplex copies. Authenticated WBD never touches this path.
        lifetime:=v4RandomDecoyLifetime()
        fallback:=*opt.Fallback
        if fallback.SessionTimeout>0&&fallback.SessionTimeout<lifetime {
            lifetime=fallback.SessionTimeout
        }
        fallback.SessionTimeout=lifetime
        decoyCtx,stopDecoy:=context.WithTimeout(ctx,lifetime)
        defer stopDecoy()
        guard.Finish(true)
        stopped:=make(chan struct{})
        go func(){
            select{
            case <-decoyCtx.Done(): assoc.Close()
            case <-stopped:
            }
        }()
        _,fallbackErr:=FallbackFromHello(decoyCtx,conn,hello,fallback)
        close(stopped)
        assoc.Close()
        if fallbackErr!=nil{return nil,fmt.Errorf("%w: %w",ErrV4FallbackHandled,fallbackErr)}
        return nil,ErrV4FallbackHandled
    }
    tlsCfg.Timeout=guard.Remaining()
    tlsConn,err:=handshakeServerRecognizedConn(ctx,conn,hello,tlsCfg)
    if err!=nil{return nil,candidateError(ctx,err)}
    if err:=guard.Rearm();err!=nil{return nil,err}
    req,offered,err:=v4ReadRequest(tlsConn)
    if err!=nil{_ = v4WriteFailure(tlsConn,admissionStatus(err));return nil,candidateError(ctx,err)}
    authenticated:=false
    if opt.Authenticate!=nil {
        authenticated=opt.Authenticate(req.Username,req.Password)
    }else{
        authenticated=credentialsMatch(req.Username,req.Password,cfg.ExpectedUsername,cfg.ExpectedPassword)
    }
    if !authenticated {
        _=v4WriteFailure(tlsConn,admissionAuthFail)
        return nil,ErrAdmissionAuth
    }
    serverFeatures:=v4RequiredFeatures
    if opt.fec2ProbeOnly||opt.fec2Product {serverFeatures |= v4FeatureFEC2}
    selectedGameFec:=opt.GameFec
    selectedNormalFec:=uint8(0)
    if opt.perClientMixedMode {
        // This switch runs strictly AFTER original TLS, username/password,
        // and request integrity, never on raw SYN, tuple, or ClientHello.
        switch req.Policy.Transport {
        case TransportNormal:
            if req.DesiredLanes!=1||req.LaneID!=1||
                req.Policy.DesiredLanes!=1||offered.GameFec!=0 {
                _=v4WriteFailure(tlsConn,admissionParamFail)
                return nil,ErrAdmissionUnsupported
            }
            serverFeatures,err=v4ProtectedNormalFECFeatures(req.Policy)
            if err==nil{
                _,err=v4ProtectedNormalFECProfile(req.Policy,offered.NormalFec,true)
            }
            if err!=nil{
                _=v4WriteFailure(tlsConn,admissionParamFail)
                return nil,err
            }
            selectedNormalFec=offered.NormalFec
            selectedGameFec=0
        case TransportGame:
            if (req.DesiredLanes!=2&&req.DesiredLanes!=4)||
                req.Policy.DesiredLanes!=req.DesiredLanes||
                req.LaneID<1||req.LaneID>req.DesiredLanes||
                offered.NormalFec!=0 {
                _=v4WriteFailure(tlsConn,admissionParamFail)
                return nil,ErrAdmissionUnsupported
            }
            // The existing Game client always advertises FEC2 capability
            // even when its actual Game FEC setting is off. Byte21 is the
            // already protected per-cohort strength, not a new protocol.
            serverFeatures=v4RequiredFeatures|v4FeatureFEC2
            selectedGameFec=offered.GameFec
        default:
            _=v4WriteFailure(tlsConn,admissionParamFail)
            return nil,ErrAdmissionUnsupported
        }
    }else {
        if opt.perClientNormalFEC {
            serverFeatures,err=v4ProtectedNormalFECFeatures(req.Policy)
            if err!=nil{
                _=v4WriteFailure(tlsConn,admissionParamFail)
                return nil,err
            }
            if _,err=v4ProtectedNormalFECProfile(req.Policy,offered.NormalFec,true);err!=nil{
                _=v4WriteFailure(tlsConn,admissionParamFail)
                return nil,err
            }
            selectedNormalFec=offered.NormalFec
        }else{
            // Preserve existing old standalone server fixed-strength rules.
            if offered.NormalFec!=0&&offered.NormalFec!=opt.NormalFec{
                _=v4WriteFailure(tlsConn,admissionParamFail)
                return nil,ErrAdmissionUnsupported
            }
            selectedNormalFec=offered.NormalFec
        }
    }
    if offered.Features!=serverFeatures||offered.GameFec!=selectedGameFec||
       (selectedGameFec!=0&&req.Policy.Transport!=TransportGame){
        _=v4WriteFailure(tlsConn,admissionParamFail)
        return nil,ErrAdmissionUnsupported
    }
    if err:=req.Policy.SupportedNow();err!=nil{
        _=v4WriteFailure(tlsConn,admissionParamFail)
        return nil,err
    }
    if cfg.PolicyAllow!=nil {
        if err:=cfg.PolicyAllow(req.Policy);err!=nil {
            _=v4WriteFailure(tlsConn,admissionParamFail)
            return nil,errors.Join(ErrAdmissionUnsupported,err)
        }
    }
    if cfg.ValidateRequest!=nil {
        if err:=cfg.ValidateRequest(req);err!=nil {
            _=v4WriteFailure(tlsConn,admissionParamFail)
            return nil,errors.Join(ErrAdmissionParams,err)
        }
    }
    source:=cfg.Random
    if source==nil {source=rand.Reader}
    var gameAttempt [16]byte
    var gameAttemptOut *[16]byte
    if req.Policy.Transport==TransportGame{gameAttemptOut=&gameAttempt}
    epoch,nonce,finish,err:=opt.Epochs.prepare(req.Username,req.TunnelID,req.LaneID,offered.Epoch,source,opt.AllowLaneReplacement,gameAttemptOut)
    if err!=nil {
        _=v4WriteFailure(tlsConn,admissionParamFail)
        return nil,fmt.Errorf("%w: %w",ErrV4ServerEpochReserve,err)
    }
    // Every unsuccessful pre-detach path MUST roll back the reserved epoch.
    // finish is idempotent; the authenticated successful branch explicitly
    // commits only after protected reply and DetachTransition both succeed.
    defer finish(false)
    // This is a local generation token from the existing verified server
    // lifecycle, not a client claim.
    req.LeaseEpoch=epoch
    lease:=""
    manualLease,manualErr:=v4ServerSelectedAdmissionLease4(opt.ManualLease4,opt.ManualLeases4,req.Username,req.AutoLease,cfg.AllocateLease!=nil)
    if manualErr!=nil{
        _=v4WriteFailure(tlsConn,admissionParamFail)
        return nil,manualErr
    }
    if req.AutoLease {
        if manualLease!="" {
            // The server-owned credential roster selects a stable /32 only
            // after protected authentication. Carry it in the ALREADY
            // EXISTING auto-lease reply field; never publish a manual-only
            // server lease alongside a nonempty negotiated auto lease.
            lease=manualLease
            manualLease=""
        }else{
            if cfg.AllocateLease==nil {
                _=v4WriteFailure(tlsConn,admissionParamFail);return nil,ErrAdmissionParams
            }
            lease,err=cfg.AllocateLease(req)
            if err!=nil || lease=="" {
                status:=admissionParamFail
                if errors.Is(err,logicaltunnel.ErrLeaseAddressInUse){status=v4AdmissionAddressInUse}
                if errors.Is(err,logicaltunnel.ErrLeaseAddressChangeWhileActive){status=v4AdmissionAddressChangeWhileActive}
                _=v4WriteFailure(tlsConn,status);return nil,errors.Join(ErrAdmissionParams,err)
            }
        }
    }
    // Manual provisioned /32 remains server-local, not a new wire field:
    // legacy V4 manual reply expects zero lease bytes.
    result:=AdmissionResult{
        Lease4:lease,DesiredLanes:req.DesiredLanes,RecordVersion:V4RecordVersion,Policy:req.Policy,
        LaneID:req.LaneID,IncarnationNonce:nonce,TunnelID:append([]byte(nil),req.TunnelID...),
        ClientLimit:req.ClientLimit,ServerLimit:cfg.ServerLimit,
    }
    // Credentials and policy have already been verified. This owner
    // inherits the client's protected startup-pad and QoS selectors;
    // the server process default cannot override it.
    ext:=V4Extension{Features:serverFeatures,Epoch:epoch,
        GameFec:selectedGameFec,NormalFec:selectedNormalFec,
        StartupPadding:offered.StartupPadding,QoS:offered.QoS}
    state:=tlsConn.ConnectionState()
    keys,err:=v4DeriveRecordKeys(&state,result,ext)
    if err!=nil{return nil,err}
    result.Keys=keys
    result.TLSCipherSuite=state.CipherSuite
    // Prepare the immutable copy; publish only after protected reply+detach.
    frozen,err:=v4ColdSnapshot(result,epoch,req.Username,true,ext.Features,ext.StartupPadding,ext.QoS)
    if err!=nil{return nil,err}
    boundary,err:=assoc.PrepareTransition(int(cfg.ServerLimit))
    if err!=nil{return nil,err}
    // The original SYN's MSS is a *limit*, captured on the same protected
    // session's actual association. It is not authentication and never
    // authorizes a native owner without the credential-checked cold source.
    observedPeer,err:=v4PeerTransportFromAssociation(assoc)
    if err!=nil{assoc.AbortTransition();return nil,err}
    // The private native owner may reserve a fresh Rust generation only after
    // a real credential-checked protected request and the exact Go boundary.
    // It MUST NOT activate or deliver early data until Detach completes.
    var prepared v4PreparedOwner
    if opt.ownerBridge!=nil {
        prepared,err=opt.ownerBridge.prepare(frozen,boundary,observedPeer)
        if err!=nil {assoc.AbortTransition();return nil,fmt.Errorf("%w: %w",ErrV4ServerOwnerPrepare,err)}
        if prepared==nil {assoc.AbortTransition();return nil,ErrV4ServerOwnerPrepare}
        // abort is idempotent and must not destroy an already committed owner.
        defer prepared.abort()
    }
    reply,err:=v4ReplyWire(result,ext)
    if err!=nil{assoc.AbortTransition();return nil,err}
    if err:=writeFull(tlsConn,reply);err!=nil{
        assoc.AbortTransition()
        // The original FakeTCP TLS reply Write waits for a cumulative
        // TCP ACK. The client may already have verified the reply and
        // detached into Rust M4; under loss its final bootstrap ACK may
        // never reach this server. Distinguish this precise cold stage
        // from failure to authenticate or decode the protected request.
        return nil,fmt.Errorf("%w: %w",ErrV4ProtectedReplyAckWait,candidateError(ctx,err))
    }
    early,err:=assoc.DetachTransition()
    if err!=nil{assoc.AbortTransition();return nil,fmt.Errorf("%w: %w",ErrV4ServerDetachTransition,err)}
    // The exact flow at protected Prepare cannot change between routing
    // handoff and CommitAdmission. A changed association invalidates this
    // candidate; never silently attach another peer's TCP sequence space.
    if assoc.Flow()!=observedPeer.flow {
        assoc.AbortTransition()
        return nil,ErrAdmissionParams
    }
    if prepared!=nil {
        // A native failure AFTER protected reply is fatal: never publish Go
        // epoch, keep owner inactive and abort this candidate, not a peer lane.
        if err:=prepared.commit(early,assoc.SenderNext());err!=nil{
            prepared.abort()
            return nil,fmt.Errorf("%w: %w",ErrV4ServerNativeCommit,err)
        }
    }
    finish(true) // Go epoch commits only after Rust prepared owner success.
    success=true
    return &V4ServerSession{
        ServerAdmissionSession:&ServerAdmissionSession{
            TLS:&ServerSession{Hello:hello,Keys:keys},
            Negotiated:result,Boundary:boundary,EarlyRecords:early,
        },Epoch:epoch,verifiedLease4:lease,serverOwnedManualLease4:manualLease,
        coldAuthenticated:true, authenticatedPrincipal:req.Username,
        verifiedNormalFec:selectedNormalFec,verifiedGameFec:selectedGameFec,
        verifiedStartupPadding:ext.StartupPadding,verifiedQoS:ext.QoS,verifiedCold:frozen,
        verifiedPolicy:result.Policy,negotiatedFeatures:ext.Features,
        verifiedRequestedFreshEpoch:offered.Epoch==[16]byte{},verifiedGameAttempt:gameAttempt,
    },nil
}


// V4ColdSessionSnapshot is a cold, Go-only view of a real protected V4
// admission. All fields are private: callers cannot create a *positive*
// snapshot from untrusted wire bytes or an operator's DataPlaneReady boolean.
// It is NOT a Rust C ABI, Prepared/CommitAdmission, live lease, or proof that
// the still-disabled runtimeentry V4 data plane can be switched on.
//
// Rust's TunnelKey/LaneKey generation and exact RX/TX transition boundaries
// are local owner decisions, NOT derivable from Go's wire TunnelID/LaneID.
type V4ColdSessionSnapshot struct {
    qos ClientQoS
    server bool
    features uint16 // exporter-bound private feature, NOT Rust owner authority
    principal string
    tunnelID [16]byte
    epoch [16]byte
    incarnation [16]byte
    laneID uint8
    cipher uint8
    clientLimit uint16
    serverLimit uint16
    keys tlsrecord.KeyPair
    startupPadding uint8 // authenticated extension; NOT a changed native C ABI
}

// ColdSnapshot is copy-only. It never calls engine_create, activates FEC,
// touches the ABI, or changes the legacy runtime V4 fail-closed gate.
// A snapshot must still be consumed by a separately reviewed versioned
// cold Rust command with fresh owner generation and strict sequence boundaries.
func (s *V4ClientSession) ColdSnapshot() (V4ColdSessionSnapshot,error) {
    if s==nil || !s.coldAuthenticated || s.ClientAdmissionSession==nil ||
       s.ClientAdmissionSession.TLS==nil {
        return V4ColdSessionSnapshot{},ErrAdmissionUnsupported
    }
    current,err:=v4ColdSnapshot(s.Negotiated,s.Epoch,s.authenticatedPrincipal,false,s.negotiatedFeatures,s.verifiedStartupPadding,s.verifiedQoS)
    if err!=nil{return V4ColdSessionSnapshot{},err}
    // An apparently valid post-TLS edit to cipher, limits or key material
    // must not yield a fresh "authenticated" authority.
    if current!=s.verifiedCold || s.ClientAdmissionSession.TLS.Keys!=s.verifiedCold.keys ||
       s.Negotiated.Policy!=s.verifiedPolicy {
        return V4ColdSessionSnapshot{},ErrAdmissionParams
    }
    return s.verifiedCold,nil
}
func (s *V4ServerSession) ColdSnapshot() (V4ColdSessionSnapshot,error) {
    if s==nil || !s.coldAuthenticated || s.ServerAdmissionSession==nil ||
       s.ServerAdmissionSession.TLS==nil {
        return V4ColdSessionSnapshot{},ErrAdmissionUnsupported
    }
    current,err:=v4ColdSnapshot(s.Negotiated,s.Epoch,s.authenticatedPrincipal,true,s.negotiatedFeatures,s.verifiedStartupPadding,s.verifiedQoS)
    if err!=nil{return V4ColdSessionSnapshot{},err}
    if current!=s.verifiedCold || s.ServerAdmissionSession.TLS.Keys!=s.verifiedCold.keys ||
       s.Negotiated.Policy!=s.verifiedPolicy {
        return V4ColdSessionSnapshot{},ErrAdmissionParams
    }
    return s.verifiedCold,nil
}
func v4ColdSnapshot(result AdmissionResult,epoch [16]byte,principal string,server bool,features uint16,startupPadding uint8,qos ClientQoS)(V4ColdSessionSnapshot,error){
    var out V4ColdSessionSnapshot
    if startupPadding>2 || !qos.valid() || !v4KnownFeatureSet(features) || principal=="" || epoch==[16]byte{} || result.RecordVersion!=V4RecordVersion ||
       len(result.TunnelID)!=16 || !validAdmissionLaneID(result.LaneID) ||
       result.ClientLimit==0 || result.ServerLimit==0 ||
       result.Policy.Schema!=PolicySchemaV3 || result.Policy.SupportedNow()!=nil {
        return out,ErrAdmissionParams
    }
    // A real protected exporter yields two independent, nonzero direction
    // keys. These checks are defensive, not a substitute for authentication.
    if result.Keys.C2S==result.Keys.S2C ||
       result.Keys.C2S==(tlsrecord.Keys{}) ||
       result.Keys.S2C==(tlsrecord.Keys{}) {
        return out,ErrAdmissionParams
    }
    copy(out.tunnelID[:],result.TunnelID)
    out.server=server
    out.features=features
    out.startupPadding=startupPadding
    out.qos=qos
    out.principal=principal
    out.epoch=epoch
    out.incarnation=result.IncarnationNonce
    out.laneID=result.LaneID
    out.cipher=result.Policy.Cipher
    out.clientLimit=result.ClientLimit
    out.serverLimit=result.ServerLimit
    out.keys=result.Keys // fixed-array value copy, never alias source buffers
    return out,nil
}

// Getters return copies. No serialization, public constructor or engine
// command is exposed before the authenticated Go→Rust C ABI review.
func (s V4ColdSessionSnapshot) Principal()string{return s.principal}
func (s V4ColdSessionSnapshot) QoS()ClientQoS{return s.qos}
func (s V4ColdSessionSnapshot) StartupPaddingMode()uint8{return s.startupPadding}
// Only an authenticated, immutable original Go TLS owner snapshot may
// authorize native Rust startup pad. Caller-mutable Negotiated cannot.
func (s *V4ClientSession) AuthenticatedStartupPaddingMode()(uint8,error){
    cold,err:=s.ColdSnapshot()
    if err!=nil{return 0,err}
    return cold.StartupPaddingMode(),nil
}
func (s *V4ServerSession) AuthenticatedStartupPaddingMode()(uint8,error){
    cold,err:=s.ColdSnapshot()
    if err!=nil{return 0,err}
    return cold.StartupPaddingMode(),nil
}
func (s V4ColdSessionSnapshot) ServerSide()bool{return s.server}
func (s V4ColdSessionSnapshot) TunnelID()[16]byte{return s.tunnelID}
func (s V4ColdSessionSnapshot) Epoch()[16]byte{return s.epoch}
func (s V4ColdSessionSnapshot) Incarnation()[16]byte{return s.incarnation}
func (s V4ColdSessionSnapshot) LaneID()uint8{return s.laneID}
func (s V4ColdSessionSnapshot) Cipher()uint8{return s.cipher}
func (s V4ColdSessionSnapshot) RecordLimits()(uint16,uint16){return s.clientLimit,s.serverLimit}
func (s V4ColdSessionSnapshot) DirectionKeys()tlsrecord.KeyPair{return s.keys}


// V4ColdBundleLen is the exact in-process, VERSIONED, cold-only boundary.
// The output carries raw AEAD keys. It must never be logged, sent on the
// network, persisted by a production process, or exposed as an attestation.
// A *parsed* Rust bundle is UNTRUSTED until a separate authenticated Go
// control capability and owner generation/boundary installation are checked.
const V4ColdBundleLen = 248

func (s V4ColdSessionSnapshot) MarshalColdBundle() ([V4ColdBundleLen]byte,error) {
    var b [V4ColdBundleLen]byte
    if s.principal=="" || s.epoch==[16]byte{} || s.incarnation==[16]byte{} ||
       s.tunnelID==[16]byte{} || !validAdmissionLaneID(s.laneID) ||
       s.cipher<CipherChaCha || s.cipher>CipherXorObfs ||
       !validRecordLimit(s.clientLimit) || !validRecordLimit(s.serverLimit) ||
       s.keys.C2S==(tlsrecord.Keys{}) || s.keys.S2C==(tlsrecord.Keys{}) ||
       s.keys.C2S==s.keys.S2C {
        return b,ErrAdmissionParams
    }
    copy(b[:4],[]byte("WBCO"))
    binary.BigEndian.PutUint16(b[4:6],1)
    binary.BigEndian.PutUint16(b[6:8],V4ColdBundleLen)
    if s.server {b[8]=1}
    b[9]=s.laneID
    b[10]=s.cipher
    // b[11] and future reserved bits MUST remain zero.
    copy(b[12:28],s.tunnelID[:])
    copy(b[28:44],s.epoch[:])
    copy(b[44:60],s.incarnation[:])
    binary.BigEndian.PutUint16(b[60:62],s.clientLimit)
    binary.BigEndian.PutUint16(b[62:64],s.serverLimit)
    domain:=append([]byte("WBD-V4-COLD-PRINCIPAL\x00"),[]byte(s.principal)...)
    hash:=sha256.Sum256(domain)
    copy(b[64:96],hash[:])
    appendDir:=func(offset int,key tlsrecord.Keys) {
        copy(b[offset:offset+32],key.AEADKey[:])
        copy(b[offset+32:offset+44],key.IV[:])
        copy(b[offset+44:offset+76],key.HPKey[:])
    }
    appendDir(96,s.keys.C2S)
    appendDir(172,s.keys.S2C)
    return b,nil
}
