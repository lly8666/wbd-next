//go:build linux && cgo && wbd_v4_embedded_go

// Package v4productcli is the ORIGINAL-Go Linux command runtime for the
// genuine V4/TLS -> Rust M1/M3 generation -> M4 raw/TUN continuous owner.
//
// No V3 data or test-synthetic traffic is used. The existing old Go CLI
// remains unaffected. The first formal capability is Normal/off; Fixed,
// Auto and Game2/4 require separate real V4 native sender/receiver promotion.
package v4productcli

import (
    "context"
    "crypto/rand"
    "crypto/x509"
    "crypto/subtle"
    "crypto/tls"
    "encoding/binary"
    "encoding/hex"
    "encoding/json"
    "errors"
    "flag"
    "fmt"
    "io"
    "log"
    "net"
    "net/netip"
    "os"
    "os/exec"
    "os/signal"
    "runtime"
    "strconv"
    "strings"
    "sync"
    "sync/atomic"
    "syscall"
    "time"
    "unsafe"

    "github.com/lly8666/wobuzhidao/internal/faketcp"
    "github.com/lly8666/wobuzhidao/internal/logicaltunnel"
    "github.com/lly8666/wobuzhidao/internal/realityfront"
    "github.com/lly8666/wobuzhidao/internal/reconnect"
    "github.com/lly8666/wobuzhidao/internal/v4routekey"
)

const tunSetIFF=0x400454ca

const maxPrivateArgBytes = 4096

// Refuse symlinks, world/group-readable files, nonregular files and oversized
// secrets. Kernel O_NOFOLLOW and f.Stat apply to the SAME opened descriptor;
// caller never logs secret bytes or publishes their contents in argv.
func readPrivateArgFile(path string)(string,error){
    if path=="" {return "",fmt.Errorf("missing secret path")}
    fd,err:=syscall.Open(path,syscall.O_RDONLY|syscall.O_CLOEXEC|syscall.O_NOFOLLOW,0)
    if err!=nil{return "",err}
    f:=os.NewFile(uintptr(fd),"private-credential")
    defer f.Close()
    st,err:=f.Stat()
    if err!=nil{return "",err}
    if !st.Mode().IsRegular()||st.Mode().Perm()&0077!=0{
        return "",fmt.Errorf("secret must be a regular owner-only file")
    }
    b,err:=io.ReadAll(io.LimitReader(f,maxPrivateArgBytes+1))
    if err!=nil{return "",err}
    if len(b)==0||len(b)>maxPrivateArgBytes{
        return "",fmt.Errorf("secret length invalid")
    }
    value:=strings.TrimSuffix(strings.TrimSuffix(string(b),"\n"),"\r")
    if value==""||strings.IndexByte(value,0)>=0{
        return "",fmt.Errorf("secret contents invalid")
    }
    return value,nil
}


type config struct{
    role string
    logFile string // Linux-only optional owned rolling stdout/stderr file
    androidRoot androidRootOptions
    tetherInterface,tetherSubnet string
    tetherIfIndex int
    keepaliveMin,keepaliveMax uint
    systemVPN systemVPNRequest
    virtualClient *androidVirtualClientState // explicit Android virtual experiment; never a CLI flag
    systemVPNPeer *net.UnixConn
    systemVPNCancel context.CancelFunc
    management *serverManagement
    rawInterface string
    localIP netip.Addr
    serverAuto bool // omitted local-ip: one NIC, exact addresses per usable family
    serverEndpoints []originalServerEndpoint // immutable per-family cold budgets, not active listeners
    peerIP netip.Addr // numeric peer pinned to the active cold generation
    peerName string   // configured transport hostname, separate from TLS SNI
    directDNS netip.Addr
    localPort uint16
    peerPort uint16
    tunName string
    tunCIDR string
    serverName string
    decoyTarget string // server-only fixed ordinary-TLS target
    routeKey []byte
    tlsRoots *x509.CertPool
    tlsVerifyServer bool // client-only: default OFF (insecure legacy compatibility)
    tlsCert string
    tlsKey string
    username string
    password string
    users map[string]string
    manualClientLeases4 map[string]string // authenticated account -> server-owned unique /32
    autoClientReservations automaticClientReservations
    tunnel [16]byte
    autoIP bool
    expectedLease4 netip.Addr
    requestedLease4 netip.Addr
    installation [16]byte
    leasePool netip.Prefix
    manualClientLease4 netip.Prefix // server-local manual /32, authenticated generations only
    fecMode realityfront.FecV2Mode
    peerPersona realityfront.V4PublicNativePeerPersona
    fecProfile realityfront.FecV2Profile
    // Each client opts into its own original authenticated V3 record AEAD.
    // The server never supplies a process-global override for a peer.
    recordCipher uint8
    gameLanes uint8
    // Server-only one-443 protected Normal/Game2/Game4 cold acceptor.
    // Not serialized or present in FakeTCP/TLS prelude.
    mixedModes bool
    gameFecEnabled bool
    gameFecProfile uint8
    qos realityfront.ClientQoS // client-selected, frozen in each protected V3 admission
    qosEgressFq bool // explicit server opt-in on a dedicated raw underlay device
    privatePeerTCP bool // ordinary TCP on authenticated 10.66.0.0/15 leases only
    privatePeerTCPRequired bool // explicit enable retains the strict CLI configuration check
    fullCone bool // independent server-only policy for tunneled IPv4 UDP egress
    fullConeExplicit bool // server requested a policy rather than inheriting the default
    startupPaddingMode uint8 // client V2 Normal/FEC/Game cold: 0 off, 1 TLS, 2 flows; server CLI not authority
    game4CopyStagger bool
    game4CopyWideStagger bool
    outerMTU int
    // Cold-only timer rotation. Zero retains the legacy disabled default.
    reconnectMaxAttempts int
    reconnectAttemptsUsed int // selected-network bootstrap handoff, not another budget
    reconnectBudget *reconnect.Budget
    rotationInterval time.Duration
    rotationJitter time.Duration
    rotationGeneration uint64
    disableOuterRepair bool
    recordLimit uint16
    innerMTU int
    // Cold generation's kernel-selected path budget; zero for the older
    // non-path-supervised product. Never user-supplied or serialized.
    underlayBudgetMTU int
    // Process-scoped original Rust TUN reader. Never included in config
    // wire/user arguments; only initialized by genuine cold OS Go owner.
    sharedTun *realityfront.V4LinuxSharedTun
    // Transient generation safety: a pending new-path TLS session cannot
    // mutate an active generation's authenticated inner IPv4 address.
    leaseMustStay bool
    tunFqMaxrateMbps int
    tunTxQLenPackets int
}
// Cold default uses a contiguous pool wholly within the owned TUN, disjoint
// from server and explicitly reserved static /32 addresses. LeaseRegistry
// remains sole owner of 7-day device lease allocation, renewal and expiry.
func defaultV4ServerLeasePool(tun netip.Prefix,statics map[string]string)(netip.Prefix,error){
 if !tun.IsValid()||!tun.Addr().Is4()||tun.Bits()>29{return netip.Prefix{},fmt.Errorf("server TUN too small for disjoint automatic IPv4 pool")}
 // The dedicated LAN reserves 10.67 for explicit client requests.
 // Choose the largest disjoint automatic pool inside 10.66 only.
 // Preserve the explicit alternate-TUN CLI path for isolated/custom use.
 space:=tun.Masked()
 bits:=24
 if space==privatePeerPrefix{
  space=netip.MustParsePrefix("10.66.0.0/16")
  bits=16
 }else if tun.Bits()>=bits{bits=tun.Bits()+1}
 lo:=uint64(binary.BigEndian.Uint32(space.Addr().AsSlice()))
 end:=lo+(uint64(1)<<uint(32-space.Bits()))
 blocked:=[]uint64{uint64(binary.BigEndian.Uint32(tun.Addr().AsSlice()))}
 for _,v:=range statics{
  fixed,e:=netip.ParsePrefix(v)
  if e!=nil||!fixed.Addr().Is4()||fixed.Bits()!=32{return netip.Prefix{},fmt.Errorf("invalid fixed /32")}
  blocked=append(blocked,uint64(binary.BigEndian.Uint32(fixed.Addr().AsSlice())))
 }
 for ;bits<=30;bits++{
  size:=uint64(1)<<uint(32-bits)
  for i:=uint64(0);i<4096&&size*(i+1)<=end-lo;i++{
   at:=end-size*(i+1);free:=true
   for _,v:=range blocked{if v>=at&&v<at+size{free=false;break}}
   if !free{continue}
   var raw [4]byte
   binary.BigEndian.PutUint32(raw[:],uint32(at))
   return netip.PrefixFrom(netip.AddrFrom4(raw),bits),nil
  }
 }
 return netip.Prefix{},fmt.Errorf("no disjoint automatic IPv4 pool within server TUN")
}

// This SYN presentation was observed by the original FakeTCP association,
// not supplied by credentials. Use it ONLY after protected TLS authenticates
// the lane; never turn an untrusted pre-TLS hint into account authority.
// Shared Normal and Game owners must not all inherit the Windows CLI fallback.
func originalV4ColdAssocPeerPersona(assoc *faketcp.ServerAssociation,
 fallback realityfront.V4PublicNativePeerPersona,
)(realityfront.V4PublicNativePeerPersona,bool){
 if assoc==nil{return fallback,false}
 profile:=assoc.PeerTCPProfile()
 if !profile.OriginalSYNPersonaKnown{return fallback,false}
 if profile.OriginalSYNPersona==faketcp.PacketPersonaWindows11{
  return realityfront.V4PeerWindows11,true
 }
 return realityfront.V4PeerLegacy,true
}

func parse(role string,args []string)(config,error){
    var c config
    c.role=role
    if role!="client"&&role!="server"{return c,fmt.Errorf("unknown role")}
    flags:=flag.NewFlagSet("wbd-v4-"+role,flag.ContinueOnError)
    if runtime.GOOS!="android"{flags.StringVar(&c.logFile,"log-file","","Linux: optional owned rolling log path; current and previous each at most 4 MiB (default stdout/stderr)")}
    c.androidRoot.register(flags,role)
    if runtime.GOOS=="android"&&role=="client"{
        flags.StringVar(&c.tetherInterface,"android-tether-interface","","explicit active Android sharing downstream")
        flags.StringVar(&c.tetherSubnet,"android-tether-subnet","","selected Android sharing IPv4 subnet")
        flags.IntVar(&c.tetherIfIndex,"android-tether-ifindex",0,"selected Android sharing interface index")
        flags.UintVar(&c.keepaliveMin,"health.keepalive_min_seconds",0,"Idle keepalive minimum (requires maximum)")
        flags.UintVar(&c.keepaliveMax,"health.keepalive_max_seconds",0,"Idle keepalive maximum (requires minimum; Game <= 30 seconds)")
        flags.StringVar(&c.systemVPN.socket,"dev-android-vpn-session","","development: previously authorized private Android VPN session")
        flags.IntVar(&c.systemVPN.uid,"dev-android-vpn-app-uid",0,"development: exact Android owner UID of that VPN session")
    }
    if role=="server"{
        flags.BoolVar(&c.fullCone,"full-cone",true,"Full Cone NAT for tunneled IPv4 UDP (kernel nf_tables via Netlink, nft CLI or iptables; all use NFQUEUE); use --full-cone=false to disable")
    }
    iface:=flags.String("raw-interface","","real Linux underlay device")
    ip:=flags.String("local-ip","","native IPv4/IPv6; server omission selects both usable families on raw-interface; explicit 0.0.0.0 or :: selects one address of that family; client omission selects physical source")
    peer:=flags.String("peer-ip","","client: bare IPv4, IPv6 or hostname; separate from TLS server-name")
    directDNS:=flags.String("dns.direct","","client: single physical DNS server IP for peer-ip hostname (no system resolver fallback)")
    defaultPort:=uint(0)
    if role=="server"{defaultPort=443}
    port:=flags.Uint("local-port",defaultPort,"original FakeTCP local port (server default 443)")
    remotePort:=flags.Uint("peer-port",0,"remote FakeTCP port (client)")
    tunName:=flags.String("tun-name","wbdv40","owned original Linux TUN name")
    defaultTun:=""
    if role=="server"{defaultTun="10.66.0.1/15"}
    tunCIDR:=flags.String("tun-ipv4",defaultTun,"owned real TUN IPv4 CIDR (server default 10.66.0.1/15)")
    name:=flags.String("server-name","","original TLS recognized SNI")
    decoy:=flags.String("decoy","","server-only ordinary TLS target host:port; per-visitor random 15..45s cutoff, max8 concurrent splices")
    route:=flags.String("route-key-hex","","legacy/expert pre-shared 32-byte route key hex (64 characters)")
    routeShort:=flags.String("route-key","","8..32 ASCII letters/digits; v2 4096-iteration mobile-friendly PBKDF2 once then persistent 32B cache (prefer 24..32 random)")
    routeShortFile:=flags.String("route-key-file","","owner-only file with 8..32 short route-key; avoids argv disclosure")
    routeCache:=flags.String("route-key-cache-file","","persistent owner-only derived key cache; default user config directory")
    caPEM:=flags.String("tls-ca-pem","","client application-scoped trusted server CA/certificate PEM (used with TLS verification)")
    verifyTLS:=flags.Bool("tls-verify-server",false,"verify TLS certificate chain and server-name; default false (insecure legacy compatibility)")
    cert:=flags.String("tls-cert","","original server TLS PEM")
    key:=flags.String("tls-key","","original server private PEM")
    user:=flags.String("username","","original protected admission user")
    pass:=flags.String("password","","original protected admission password; prefer --password-file on shared devices")
    passFile:=flags.String("password-file","","mode-0600 regular secret file, no symlinks")
    routeFile:=flags.String("route-key-hex-file","","mode-0600 route key hex file, no symlinks")
    tunnel:=flags.String("tunnel-id","","manual 16B tunnel-id (auto-ip derives from installation)")
    autoIP:=flags.Bool("auto-ip",false,"client protected automatic IPv4 assignment")
    var expectedLease4,requestedLease4 string
    if role=="client"{
        flags.StringVar(&expectedLease4,"expected-lease4","","check a server-assigned IPv4 locally; does not request an address")
        flags.StringVar(&requestedLease4,"request-lease4","","optional 10.67 IPv4 host to request; blank uses the automatic pool")
    }
    installPath:=flags.String("installation-id-file",".wbd-next-installation-id","portable 0600 installation identity")
    leasePool:=flags.String("lease-pool","","optional server IPv4 pool CIDR; dedicated LAN defaults within 10.66")
    manualLease:=flags.String("manual-client-lease4","","server-verified fixed client /32 for manual TLS generation replacement; requires tunnel-id, not a user inner MTU")
    usersFile:=flags.String("users-file","","server: 0600 JSON object username->password")
    manualLeasesFile:=flags.String("manual-client-leases-file","","server mode-0600 JSON username->unique /32 bound only after protected auth")
    autoReservationsFile:=flags.String("auto-client-reservations-file","","server mode-0600 JSON array of account and installation IPv4 reservations")
    defaultMode:="normal"
    if role=="server"{defaultMode="shared"}
    mode:=flags.String("mode",defaultMode,"normal, fec-fixed, fec-auto, game2, game4; server defaults shared")
    peerPersona:=flags.String("peer-persona","legacy","expected original Go TLS peer envelope: legacy or windows11 (server-only)")
    profile:=flags.Uint("fec-profile",1,"FEC2 profile 0..6 for normal fixed; auto uses strong startup")
    cipherName:=flags.String("record-cipher","chacha20-poly1305","client authenticated V4 record cipher: chacha20-poly1305, aes-128-gcm, aes-256-gcm or xor-obfs")
    gameFec:=flags.String("game-fec","off","Game2/4 inner fixed FEC: off or fixed0..fixed6; BOTH authenticated endpoints must match; no Game Auto")
    clientPriority:=flags.String("client-priority","normal","client: low|normal|high declared in authenticated TLS")
    packetScheduler:=flags.String("packet-scheduler","flow-fair","client: flow-fair|small-strict for authenticated ready scheduling")
    qosEgressFq:=flags.Bool("qos-egress-fq",false,"server: own an fq root on explicitly selected, dedicated raw-interface; do not replace an existing root")
    peerTCP:=flags.Bool("private-peer-tcp",true,"ordinary TCP in the authenticated 10.66.0.0/15 LAN when eligible; false disables")
    startupPadding:=flags.String("startup-padding","off","Client requests off|tls|flows inside protected TLS admission; server follows verified per-session choice; fixed parity never padded")
    game4Copy:=flags.String("game4-copy-schedule","","Game4 default stagger-4-50-140; explicit stagger-4-20-60 legacy fallback or immediate rollback; Game2 unchanged")
    outerRepair:=flags.String("outer-repair","on","outer DATA retransmission on|off; FEC parity and actual receipt feedback remain enabled")
    outerMTUDefault:=1460
    if role=="client"&&runtime.GOOS=="android"{outerMTUDefault=1350}
    outerMTU:=flags.Int("outer-mtu",outerMTUDefault,"outer complete IP MTU (IPv4 576..1500; IPv6 1280..1500, no L2); inner TUN MTU automatic/read-only")
    reconnectMax:=flags.Int("reconnect-max-attempts",0,"client: maximum additional attempts after failure (0 unlimited)")
    reconnectUsed:=flags.Int("reconnect-attempts-used",0,"internal selected-network bootstrap attempts already used")
    rotateInterval:=flags.Duration("rotation-interval",0,"client: cold authenticated lane/group rotation on unchanged physical network (e.g. 5m); 0 disables")
    rotateJitter:=flags.Duration("rotation-jitter",0,"client: bounded random ±jitter for each rotation (e.g. 3s with --rotation-interval 18s); 0 preserves exact interval")
    dualTCP:=flags.Bool("dual-rust-tcp",true,"native Rust TCP (always enabled)")
    tunFqRate:=flags.Int("tun-fq-maxrate-mbps",0,"owned Linux TUN per-flow fq maxrate Mbps: default 0 (H2586); 600 historical comparison")
    tunTxQLen:=flags.Int("tun-txqlen-packets",2048,"owned original Linux TUN TX queue: 2048 bounded default, 500 explicit rollback")
    if err:=flags.Parse(args);err!=nil{return c,startupFault("FLAG_SYNTAX",err)}
    if err:=c.androidRoot.validate();err!=nil{return c,startupFault("ANDROID_NETWORK_SCOPE",err)}
    if !*dualTCP{return c,fmt.Errorf("legacy TCP path retired; native Rust TCP is required")}
    modeGiven,autoGiven,qosGiven,peerTCPGiven:=false,false,false,false
    flags.Visit(func(f *flag.Flag){
        switch f.Name{
        case "mode":modeGiven=true
        case "auto-ip":autoGiven=true
        case "client-priority","packet-scheduler":qosGiven=true
        case "full-cone":c.fullConeExplicit=true
        case "private-peer-tcp":peerTCPGiven=true
        }
    })
    if c.fullConeExplicit&&flags.NArg()!=0{return c,fmt.Errorf("full-cone accepts --full-cone=true or --full-cone=false, not a positional value")}
    if role=="server"&&qosGiven{return c,fmt.Errorf("client-priority and packet-scheduler are client-only")}
    if *qosEgressFq&&(role!="server"||*iface==*tunName){return c,fmt.Errorf("qos-egress-fq requires a dedicated server raw-interface")}
    if c.fullCone&&(*iface==""||*iface==*tunName){return c,fmt.Errorf("full-cone requires an IPv4 egress raw-interface distinct from tun-name")}
    switch *clientPriority{
    case "normal":
    case "low":c.qos.Priority=1
    case "high":c.qos.Priority=2
    default:return c,fmt.Errorf("client-priority requires low, normal or high")
    }
    switch *packetScheduler{
    case "flow-fair":
    case "small-strict":c.qos.Scheduler=1
    default:return c,fmt.Errorf("packet-scheduler requires flow-fair or small-strict")
    }
    c.qosEgressFq=*qosEgressFq
    if role=="server"&&*manualLease!=""&&!modeGiven{*mode="normal"}
    if role=="client"&&*tunCIDR==""&&*tunnel==""&&!autoGiven{*autoIP=true}
    if *passFile!="" {
        if *pass!="" {return c,fmt.Errorf("password and password-file are mutually exclusive")}
        value,e:=readPrivateArgFile(*passFile)
        if e!=nil{return c,fmt.Errorf("invalid password-file: %w",e)}
        *pass=value
    }
    if *routeShortFile!="" {
        if *routeShort!="" {return c,fmt.Errorf("route-key and route-key-file are mutually exclusive")}
        short,e:=readPrivateArgFile(*routeShortFile)
        if e!=nil{return c,fmt.Errorf("invalid route-key-file: %w",e)}
        *routeShort=short
    }
    if *routeFile!="" {
        if *route!=""||*routeShort!="" {return c,fmt.Errorf("route-key, route-key-hex and route-key-hex-file are mutually exclusive")}
        value,e:=readPrivateArgFile(*routeFile)
        if e!=nil{return c,fmt.Errorf("invalid route-key-hex-file: %w",e)}
        *route=value
    }
    if *usersFile!=""{
        if role!="server"||*user!=""||*pass!=""{return c,fmt.Errorf("users-file replaces single server credentials")}
        raw,e:=readPrivateArgFile(*usersFile)
        if e!=nil{return c,fmt.Errorf("users-file: %w",e)}
        if e=json.Unmarshal([]byte(raw),&c.users);e!=nil||len(c.users)==0||len(c.users)>256{
            return c,fmt.Errorf("users-file must be bounded nonempty JSON object")
        }
        for username,password:=range c.users{
            if len(username)<1||len(username)>128||strings.TrimSpace(username)!=username||
               len(password)<1||len(password)>512{return c,fmt.Errorf("invalid users-file credentials")}
        }
    }
    if *manualLeasesFile!=""{
        if role!="server"||*manualLease!=""||*usersFile==""{
            return c,fmt.Errorf("manual-client-leases-file requires users-file, not singleton lease")
        }
        raw,e:=readPrivateArgFile(*manualLeasesFile)
        if e!=nil{return c,fmt.Errorf("manual-client-leases-file: %w",e)}
        if e=json.Unmarshal([]byte(raw),&c.manualClientLeases4);e!=nil||
            len(c.manualClientLeases4)==0||len(c.manualClientLeases4)>len(c.users){
            return c,fmt.Errorf("manual-client-leases-file must be a nonempty authenticated-user subset")
        }
        seen:=make(map[netip.Addr]bool,len(c.manualClientLeases4))
        for username,lease:=range c.manualClientLeases4{
            if _,ok:=c.users[username];!ok{return c,fmt.Errorf("manual lease account not in protected roster")}
            p,e:=netip.ParsePrefix(lease)
            if e!=nil||!p.Addr().Is4()||p.Bits()!=32||p.String()!=lease||
                p.Addr().IsUnspecified()||p.Addr().IsMulticast()||
                p.Addr().IsLoopback()||p.Addr().IsLinkLocalUnicast()||
                seen[p.Addr()]{return c,fmt.Errorf("manual lease must be unique canonical IPv4 /32")}
            seen[p.Addr()]=true
        }
    }
    switch *mode{
    case "normal":c.fecMode=realityfront.FecV2Off
    case "fec-fixed":c.fecMode=realityfront.FecV2Fixed
    case "fec-auto":c.fecMode=realityfront.FecV2Auto
    case "game2":c.gameLanes=2;c.fecMode=realityfront.FecV2Off
    case "game4":c.gameLanes=4;c.fecMode=realityfront.FecV2Off
    case "shared":
        if role!="server"{return c,fmt.Errorf("shared protected Normal/Game mode is server-only")}
        c.mixedModes=true
        c.fecMode=realityfront.FecV2Off
    default:return c,fmt.Errorf("V4 mode %q not installed in native public owner",*mode)
    }
    switch *peerPersona{
    case "legacy":c.peerPersona=realityfront.V4PeerLegacy
    case "windows11":
        if role!="server"{return c,fmt.Errorf("windows11 peer persona requires original Go server")}
        c.peerPersona=realityfront.V4PeerWindows11
    default:return c,fmt.Errorf("unsupported trusted peer persona %q",*peerPersona)
    }
    if *profile>6{return c,fmt.Errorf("fec-profile must be 0..6")}
    selected,e:=realityfront.ParseRecordCipherName(*cipherName)
    if e!=nil{return c,fmt.Errorf("record-cipher must be chacha20-poly1305, aes-128-gcm, aes-256-gcm or xor-obfs: %w",e)}
    if role=="server"&&selected!=realityfront.CipherChaCha{
        return c,fmt.Errorf("record-cipher is per authenticated client; server cannot force a global V4 cipher")
    }
    c.recordCipher=selected
    if selected==realityfront.CipherXorObfs&&c.gameLanes!=0{
        return c,fmt.Errorf("xor-obfs supports Normal/Fixed/Auto only; Game2/Game4 is not supported")
    }
    switch *startupPadding{
    case "off":c.startupPaddingMode=0
    case "tls":c.startupPaddingMode=1
    case "flows":c.startupPaddingMode=2
    default:return c,fmt.Errorf("startup-padding must be off, tls or flows")
    }
    if *gameFec!="off"{
        if c.gameLanes==0||len(*gameFec)!=6||!strings.HasPrefix(*gameFec,"fixed")||
           (*gameFec)[5]<'0'||(*gameFec)[5]>'6'{
            return c,fmt.Errorf("game-fec must be off or fixed0..fixed6 on game2/game4")
        }
        c.gameFecEnabled=true
        c.gameFecProfile=uint8((*gameFec)[5]-'0')
    }
    if *game4Copy=="" {
        if c.gameLanes==4 {*game4Copy="stagger-4-50-140"
        } else {*game4Copy="immediate"}
    }
    switch *game4Copy{
    case "immediate":
    case "stagger-4-20-60","stagger-4-50-140":
        if c.gameLanes!=4{
            return c,fmt.Errorf("game4-copy-schedule stagger requires game4")
        }
        c.game4CopyStagger=true
        c.game4CopyWideStagger=*game4Copy=="stagger-4-50-140"
    default:return c,fmt.Errorf("game4-copy-schedule must be immediate, stagger-4-20-60 or stagger-4-50-140")
    }
    if *outerMTU<576||*outerMTU>1500{return c,fmt.Errorf("outer-mtu must be 576..1500 (IPv6 minimum 1280)")}
    if err:=validateOriginalRotationPolicy(role,*rotateInterval,*rotateJitter);err!=nil{return c,err}
    // H2586/H2587 default: no fixed per-flow TUN maxrate; 600 remains
    // the explicit historical comparison on this owned device.
    if *tunFqRate!=0 && *tunFqRate!=600 {
        return c,fmt.Errorf("tun-fq-maxrate-mbps must be 0 or 600")
    }
    c.tunFqMaxrateMbps=*tunFqRate
    if *tunTxQLen!=500&&*tunTxQLen!=2048{return c,fmt.Errorf("tun-txqlen-packets must be 500 or 2048")}
    c.tunTxQLenPackets=*tunTxQLen
    switch *outerRepair{
    case "on":c.disableOuterRepair=false
    case "off":c.disableOuterRepair=true
    default:return c,fmt.Errorf("outer-repair must be on or off")
    }
    c.outerMTU=*outerMTU
    if *reconnectMax<0||*reconnectUsed<0||(*reconnectMax>0&&*reconnectUsed>*reconnectMax)||(role!="client"&&(*reconnectMax!=0||*reconnectUsed!=0)){return c,fmt.Errorf("invalid client reconnect attempt budget")}
    c.reconnectMaxAttempts=*reconnectMax
    c.reconnectAttemptsUsed=*reconnectUsed
    c.rotationInterval=*rotateInterval
    c.rotationJitter=*rotateJitter
    c.autoIP=*autoIP
    if role=="client"{
        expected, err:=parseExpectedClientLease4(expectedLease4)
        if err!=nil{return c,err}
        preferred,err:=parseRequestedLease4(requestedLease4)
        if err!=nil{return c,err}
        if (expected.IsValid()||preferred.IsValid())&&(!c.autoIP||*tunCIDR!=""){
            return c,fmt.Errorf("expected-lease4 and request-lease4 requires server-authorized auto-ip without an explicit tun-ipv4")
        }
        if preferred.IsValid(){
            if expected.IsValid()&&expected!=preferred{return c,fmt.Errorf("requested and expected IPv4 values differ")}
            expected=preferred
        }
        c.expectedLease4=expected
        c.requestedLease4=preferred
    }
    if role=="server"{
        if c.autoIP{return c,fmt.Errorf("auto-ip client-only; configure server lease-pool")}
        if *leasePool!=""{
            prefix,e:=netip.ParsePrefix(*leasePool)
            if e!=nil||!prefix.Addr().Is4()||prefix.Bits()>30||prefix.Bits()<1{
                return c,fmt.Errorf("lease-pool requires bounded IPv4 CIDR")
            }
            c.leasePool=prefix.Masked()
        }
        if *manualLease!=""{
            if *leasePool!=""{return c,fmt.Errorf("manual-client-lease4 and lease-pool are mutually exclusive")}
            p,e:=netip.ParsePrefix(*manualLease)
            if e!=nil||!p.Addr().Is4()||p.Bits()!=32||
                p.Addr().IsUnspecified()||p.Addr().IsMulticast()||
                p.Addr().IsLoopback()||p.Addr().IsLinkLocalUnicast(){
                return c,fmt.Errorf("manual-client-lease4 requires one server-provisioned valid IPv4 /32")
            }
            c.manualClientLease4=p
        }
    }else if *usersFile!=""||*leasePool!=""||*manualLease!=""||*manualLeasesFile!=""||*autoReservationsFile!=""{
        return c,fmt.Errorf("users-file/lease-pool/manual-client-lease4 server-only")
    }
    c.fecProfile=realityfront.FecV2Profile(*profile)
    if role=="client"&&c.autoIP&&*tunCIDR==""{*tunCIDR="169.254.240.1/32"}
    validCredentials:=*user!=""&&*pass!=""
    if role=="server"&&len(c.users)>0{validCredentials=true}
    if *iface==""||len(*tunName)==0||len(*tunName)>15||
       *tunCIDR==""||*name==""||!validCredentials||
       *port==0||*port>65535||(len(*route)>0&&len(*route)<32){
        return c,fmt.Errorf("missing/invalid real original V4 TLS/raw/TUN settings")
    }
    // Only omission selects auto dual-stack. Explicit aliases remain
    // requests for one exact address of the indicated family.
    if role=="server"{
        c.serverAuto=true
        flags.Visit(func(f *flag.Flag){if f.Name=="local-ip"{c.serverAuto=false}})
        if !c.serverAuto&&*ip==""{*ip="0.0.0.0"}
    }
    var err error
    if *ip!="" {
        c.localIP,err=netip.ParseAddr(*ip)
        if err!=nil||c.localIP.Is4In6()||c.localIP.Zone()!=""||
           (!c.localIP.IsUnspecified()&&!usableOuterAddr(c.localIP)){
            return c,fmt.Errorf("local-ip requires bare IPv4 or native IPv6")
        }
        if role=="client"&&c.localIP.IsUnspecified(){return c,fmt.Errorf("client local-ip must be a concrete address")}
    }
    if role=="client"{
        if err=c.configurePeer(*peer,*directDNS);err!=nil{return c,err}
    }else if *directDNS!=""{return c,fmt.Errorf("dns.direct is client-only")}
    if configOuterIPv6(c)&&c.outerMTU<1280{return c,fmt.Errorf("IPv6 outer-mtu must be 1280..1500")}
    c.rawInterface=*iface
    c.localPort=uint16(*port)
    c.tunName=*tunName
    c.tunCIDR=*tunCIDR
    c.serverName=*name
    if *decoy!="" {
        if role!="server"{return c,fmt.Errorf("decoy is server-only")}
        host,portText,e:=net.SplitHostPort(*decoy)
        if e!=nil||host==""||strings.TrimSpace(host)!=host{return c,fmt.Errorf("decoy needs fixed host:port")}
        targetPort,e:=strconv.Atoi(portText)
        if e!=nil||targetPort<1||targetPort>65535{return c,fmt.Errorf("decoy port invalid")}
        if endpoint,e:=netip.ParseAddr(host);e==nil&&endpoint==c.localIP&&uint16(targetPort)==c.localPort{return c,fmt.Errorf("decoy cannot target own raw listener")}
        if c.gameLanes>0{return c,fmt.Errorf("decoy requires shared/normal server entry; legacy fixed Game listener has no ordinary TLS dispatch")}
        c.decoyTarget=*decoy
    }
    c.username=*user
    c.password=*pass
    if *routeShort!="" {
        if *route!=""||*routeFile!="" {return c,fmt.Errorf("route-key, route-key-hex and route-key-hex-file are mutually exclusive")}
        cachePath:=*routeCache
        if cachePath=="" {cachePath,err=v4routekey.DefaultCachePath(role,*name);if err!=nil{return c,err}}
        c.routeKey,_,err=v4routekey.Resolve(*routeShort,cachePath)
        if err!=nil{return c,fmt.Errorf("invalid/persisted route-key: %w",err)}
    }else{
        if *routeCache!="" {return c,fmt.Errorf("route-key-cache-file requires short route-key")}
        c.routeKey,err=hex.DecodeString(*route)
        if err!=nil||len(c.routeKey)!=32{
            return c,fmt.Errorf("route-key (8..32 alphanumeric) or legacy 32-byte route-key-hex required; no online bootstrap")
        }
    }
    if role=="server"&&*verifyTLS{return c,fmt.Errorf("tls-verify-server is client-only")}
    c.tlsVerifyServer=role=="client"&&*verifyTLS
    if role=="server"&&*caPEM!=""{
        return c,fmt.Errorf("tls-ca-pem is a client-only setting; server uses tls-cert and tls-key")
    }
    if role=="client"&&*caPEM!=""{
        pem,e:=os.ReadFile(*caPEM)
        if e!=nil{return c,fmt.Errorf("load server TLS trust PEM: %w",e)}
        if len(pem)==0||len(pem)>1<<20{return c,fmt.Errorf("invalid TLS trust PEM size")}
        roots:=x509.NewCertPool()
        if !roots.AppendCertsFromPEM(pem){return c,fmt.Errorf("trusted server TLS PEM contains no certificate")}
        c.tlsRoots=roots
    }
    if role=="client"&&c.autoIP{
        if *tunnel!=""||*installPath==""{return c,fmt.Errorf("auto-ip derives tunnel ID, do not pass manual ID")}
        installation,e:=logicaltunnel.ResolveInstallation("",*installPath,false)
        if e!=nil{return c,fmt.Errorf("installation-id-file: %w",e)}
        c.installation=installation
        c.tunnel=logicaltunnel.DerivedTunnelID(c.username,installation)
    }else if *tunnel!=""{
        raw,e:=hex.DecodeString(*tunnel)
        if e!=nil||len(raw)!=16{return c,fmt.Errorf("invalid manual tunnel-id")}
        copy(c.tunnel[:],raw)
    }
    if role=="client"&&!c.autoIP&&*tunnel==""{
        install,e:=logicaltunnel.ResolveInstallation("",*installPath,false)
        if e!=nil{return c,fmt.Errorf("installation-id-file: %w",e)}
        c.installation=install
        c.tunnel=logicaltunnel.DerivedTunnelID(c.username,install)
    }
    if c.tunnel==[16]byte{}&&!(role=="server"&&(c.leasePool.IsValid()||len(c.manualClientLeases4)>0||c.mixedModes)){
        return c,fmt.Errorf("manual tunnel-id required without auto-IP/lease-pool")
    }
    if role=="server"{
        if *cert==""||*key==""{return c,fmt.Errorf("tls-cert and tls-key required")}
        c.tlsCert=*cert;c.tlsKey=*key
    }else{
        if *remotePort==0||*remotePort>65535{return c,fmt.Errorf("peer-port invalid")}
        c.peerPort=uint16(*remotePort)
    }
    tunPrefix,e:=netip.ParsePrefix(*tunCIDR)
    if e!=nil||!tunPrefix.Addr().Is4(){return c,fmt.Errorf("invalid tun-ipv4")}
    if role=="server"&&c.mixedModes&&!c.leasePool.IsValid(){
        c.leasePool,e=defaultV4ServerLeasePool(tunPrefix,c.manualClientLeases4)
        if e!=nil{return c,e}
    }
    if role=="server"&&c.manualClientLease4.IsValid(){
        if !tunPrefix.Contains(c.manualClientLease4.Addr())||
           c.manualClientLease4.Addr()==tunPrefix.Addr(){
            return c,fmt.Errorf("manual client /32 must be distinct from server TUN IPv4 inside its owned subnet")
        }
    }
    if role=="server"&&len(c.manualClientLeases4)>0{
        for _,lease:=range c.manualClientLeases4{
            p,e:=netip.ParsePrefix(lease)
            if e!=nil||!tunPrefix.Contains(p.Addr())||p.Addr()==tunPrefix.Addr(){
                return c,fmt.Errorf("manual per-account /32 must be inside owned TUN subnet, excluding server")
            }
            if c.leasePool.IsValid()&&c.leasePool.Contains(p.Addr()){
                return c,fmt.Errorf("manual account /32 collides with automatic pool")
            }
        }
    }
    if role=="server"&&c.leasePool.IsValid(){
        if tunPrefix.Masked()==netip.MustParsePrefix("10.66.0.0/15")&&
            (c.leasePool.Bits()<16||!netip.MustParsePrefix("10.66.0.0/16").Contains(c.leasePool.Addr())){
            return c,fmt.Errorf("10.66.0.0/15 needs an automatic lease-pool inside 10.66.0.0/16")
        }
        if !tunPrefix.Contains(c.leasePool.Addr())||
           tunPrefix.Bits()>c.leasePool.Bits()||
           c.leasePool.Contains(tunPrefix.Addr()){
            return c,fmt.Errorf("server tun-ipv4 must route the whole client pool but reserve its own IP outside the pool")
        }
    }
    c.privatePeerTCP,c.privatePeerTCPRequired,e=privatePeerTCPPolicy(c,tunPrefix,*peerTCP,peerTCPGiven)
    if e!=nil{return c,e}
    if *autoReservationsFile!=""{
        if *usersFile=="" {return c,fmt.Errorf("auto-client-reservations-file requires users-file")}
        data,err:=readPrivateArgFile(*autoReservationsFile)
        if err!=nil{return c,fmt.Errorf("auto-client-reservations-file: %w",err)}
        var entries []automaticClientReservationConfig
        if err=json.Unmarshal([]byte(data),&entries);err!=nil{return c,fmt.Errorf("auto-client-reservations-file must be a JSON array")}
        c.autoClientReservations,err=checkAutomaticClientReservations(entries,c.users,c.manualClientLeases4,tunPrefix,c.leasePool)
        if err!=nil{return c,err}
    }
    if c.keepaliveMin!=0||c.keepaliveMax!=0{
        if c.keepaliveMin==0||c.keepaliveMax<c.keepaliveMin||c.keepaliveMax>3600{
            return c,fmt.Errorf("health keepalive range requires 1 <= min <= max <= 3600 seconds")
        }
        if c.gameLanes!=0&&c.keepaliveMax>30{
            return c,fmt.Errorf("Game keepalive must be at most 30 seconds for the existing server idle timer")
        }
    }
    if c.tetherInterface!=""||c.tetherSubnet!=""||c.tetherIfIndex!=0{
        if c.tetherInterface==""||c.tetherSubnet==""||c.tetherIfIndex<=0||c.gameLanes!=0||c.systemVPN.enabled()||!c.androidRoot.all{
            return c,fmt.Errorf("Android sharing requires a selected downstream and Normal all-app Root mode")
        }
    }
    if e:=c.systemVPN.validate(c);e!=nil{return c,e}
    return c,nil
}
func runIP(args ...string)error{
    cmd:=exec.Command("ip",args...)
    output,err:=cmd.CombinedOutput()
    if err!=nil{return fmt.Errorf("owned Linux ip %v: %w %s",args,err,output)}
    return nil
}
// Only the original Go owner of a newly-created TUN may resize its TX
// queue, once before protected Rust workers can write. The old Linux kernel
// qlen500 dropped 594 packets at 100Mbps, matching 597 Windows business
// first-source gaps; owned qlen2048 twice produced zero TUN TX drops.
func validateOwnedTunTxQueueReadback(raw []byte,name string,packets int)error{
    var links []struct{
        IfName string `json:"ifname"`
        IfIndex int `json:"ifindex"`
        MTU int `json:"mtu"`
        QLen int `json:"txqlen"`
        LinkType string `json:"link_type"`
        Flags []string `json:"flags"`
    }
    if err:=json.Unmarshal(raw,&links);err!=nil{return fmt.Errorf("TUN tx queue JSON readback: %w",err)}
    if len(links)!=1||links[0].IfName!=name||links[0].IfIndex<=0||
       links[0].MTU<576||links[0].MTU>1500||links[0].QLen!=packets||
       links[0].LinkType!="none"{return fmt.Errorf("original Linux TUN tx queue identity mismatch")}
    seen:=map[string]bool{}
    for _,flag:=range links[0].Flags{seen[flag]=true}
    if !seen["UP"]||!seen["POINTOPOINT"]||!seen["NOARP"]{
        return fmt.Errorf("original Linux TUN tx queue flag readback mismatch")
    }
    return nil
}
func setOwnedTunTxQueue(name string,packets int)error{
    if packets!=500&&packets!=2048{return fmt.Errorf("unsupported bounded owned TUN txqlen %d",packets)}
    if err:=runIP("link","set","dev",name,"txqueuelen",strconv.Itoa(packets));err!=nil{return err}
    if runtime.GOOS=="android"{return androidCheckOwnedTunQueue(name,packets)}
    raw,err:=exec.Command("ip","-j","link","show","dev",name).CombinedOutput()
    if err!=nil{return fmt.Errorf("owned TUN queue readback: %w %s",err,raw)}
    return validateOwnedTunTxQueueReadback(raw,name,packets)
}
// Only the newly-owned ephemeral TUN is modified: never host/global sysctls
// or arbitrary application TCP sockets. If tc/kernel fq is unavailable,
// fail closed instead of claiming protected startup traffic.
func setOwnedTunFq(name string,rateMbps int)error{
    if rateMbps==0{return nil}
    if rateMbps!=600{return fmt.Errorf("unsupported owned TUN fq rate")}
    // The default kernel fq flow_limit=100 dropped two real warmup UDP
    // frames at 370Mbps despite a 500Mbps outer line (flows_plimit=2).
    // 256 near-MTU packets are at most ~384KiB per flow; global fq
    // limit=10000 remains unchanged and bounds aggregate queue memory.
    cmd:=exec.Command("tc","qdisc","replace","dev",name,"root","fq",
        "maxrate",strconv.Itoa(rateMbps)+"mbit","flow_limit","256")
    if b,err:=cmd.CombinedOutput();err!=nil{
        return fmt.Errorf("owned TUN fq setup: %w %s",err,b)
    }
    b,err:=exec.Command("tc","-d","qdisc","show","dev",name).CombinedOutput()
    if err!=nil{return fmt.Errorf("owned TUN fq readback: %w %s",err,b)}
    for _,line:=range strings.Split(string(b),"\n"){
        if strings.HasPrefix(line,"qdisc fq ") &&
            strings.Contains(line," root ") &&
            strings.Contains(line," maxrate 600Mbit") &&
            strings.Contains(line," flow_limit 256"){
            return nil
        }
    }
    return fmt.Errorf("owned TUN fq maxrate readback mismatch on %s",name)
}
// Opt-in only: add a named root to a dedicated physical egress, never
// replace an existing root. Delete only this exact handle after all owners
// stop; neither inner TUN MTU nor interface-global defaults are rewritten.
func installOwnedQoSEgressFq(device string,tc func(...string)([]byte,error))(func()error,error){
    var token [2]byte
    if _,err:=rand.Read(token[:]);err!=nil{return nil,err}
    handle:=fmt.Sprintf("%x:",1+int(binary.BigEndian.Uint16(token[:]))%0xfffe)
    if _,err:=tc("qdisc","add","dev",device,"root","handle",handle,"fq");err!=nil{
        return nil,fmt.Errorf("owned QoS egress fq on %s: %w",device,err)
    }
    readback:=func()(bool,error){
        raw,err:=tc("-j","qdisc","show","dev",device)
        if err!=nil{return false,err}
        var qdiscs []struct{
            Kind string `json:"kind"`
            Handle string `json:"handle"`
            Root bool `json:"root"`
        }
        if err=json.Unmarshal(raw,&qdiscs);err!=nil{return false,err}
        for _,q:=range qdiscs{if q.Root&&q.Kind=="fq"&&q.Handle==handle{return true,nil}}
        return false,nil
    }
    deleteOwned:=func()error{
        _,err:=tc("qdisc","del","dev",device,"root","handle",handle)
        return err
    }
    if ok,err:=readback();err!=nil||!ok{
        return nil,errors.Join(fmt.Errorf("owned QoS egress fq kernel readback mismatch on %s",device),err,deleteOwned())
    }
    log.Printf("WBD_QOS_EGRESS_FQ interface=%s handle=%s kernel_readback=1",device,handle)
    return func()error{
        ok,err:=readback()
        if err!=nil||!ok{return err}
        if err=deleteOwned();err!=nil{return err}
        log.Printf("WBD_QOS_EGRESS_FQ_STOP interface=%s handle=%s owned_qdisc_deleted=1",device,handle)
        return nil
    },nil
}
// A real iproute2 readback is a receipt, not the planned Rust budget.
// This is cold setup/reconfiguration only; never called on packet hot path.
func validateOwnedTunMTUReadback(raw []byte,name string)(int,error){
 var links []struct{
  IfName string `json:"ifname"`
  IfIndex int `json:"ifindex"`
  MTU int `json:"mtu"`
  LinkType string `json:"link_type"`
 }
 if err:=json.Unmarshal(raw,&links);err!=nil{return 0,fmt.Errorf("TUN MTU JSON: %w",err)}
 if len(links)!=1||links[0].IfName!=name||links[0].IfIndex<=0||
  links[0].LinkType!="none"||links[0].MTU<576||links[0].MTU>1500{
  return 0,fmt.Errorf("owned TUN MTU OS identity/size mismatch")
 }
 return links[0].MTU,nil
}
func readOwnedTunMTU(name string)(int,error){
    if runtime.GOOS=="android"{return androidReadOwnedTunMTU(name)}
 raw,err:=exec.Command("ip","-j","link","show","dev",name).CombinedOutput()
 if err!=nil{return 0,fmt.Errorf("owned TUN MTU readback: %w: %s",err,raw)}
 return validateOwnedTunMTUReadback(raw,name)
}
type ownedTun struct{
    androidRoute androidOwnedRoute
    f *os.File
    name string
    cidr string
    cleaned bool
    mtu int
    authenticatedIPv4 ownedIPv4LeaseState
}
var errAndroidLocalVnet = errors.New("Android kernel does not support the optional local TUN VNET mode")
func localVnetNotSupported(e syscall.Errno) bool {
    return e==syscall.EINVAL||e==syscall.ENOTTY||e==syscall.EOPNOTSUPP||e==syscall.ENOSYS
}

// Original kernel-owned /dev/net/tun FD, never a synthetic traffic adapter.
func openTun(name,cidr string,mtu int,vnet bool)(*ownedTun,error){
    return openTunMode(name,cidr,mtu,vnet,false)
}
func openTunMode(name,cidr string,mtu int,vnet,rxGSO bool)(*ownedTun,error){
    if rxGSO&&(!vnet||runtime.GOOS!="linux"){return nil,fmt.Errorf("H3240 requires owned Linux VNET TUN")}
    fd,err:=os.OpenFile("/dev/net/tun",os.O_RDWR,0)
    if err!=nil{return nil,err}
    var ifr [40]byte
    copy(ifr[:16],[]byte(name))
    flags:=uint16(0x1001) // IFF_TUN | IFF_NO_PI
    if vnet { flags|=0x4000 } // IFF_VNET_HDR, local device only
    // The new offload configuration must never modify an existing TUN,
    // including an unattached persistent interface owned elsewhere.
    if rxGSO { flags|=0x8000 } // IFF_TUN_EXCL; existing interface fails closed
    binary.NativeEndian.PutUint16(ifr[16:18],flags)
    _,_,errno:=syscall.Syscall(syscall.SYS_IOCTL,fd.Fd(),tunSetIFF,
        uintptr(unsafe.Pointer(&ifr[0])))
    if errno!=0{
        _=fd.Close()
        if vnet&&runtime.GOOS=="android"&&localVnetNotSupported(errno){return nil,errAndroidLocalVnet}
        return nil,errno
    }
    if vnet {
        // Default remains write-only GSO. H3240 opts in to owned Linux
        // TUN IPv4 TCP source aggregation and deferred L4 checksum only.
        var offloads uintptr
        if rxGSO{offloads=3} // TUN_F_CSUM | TUN_F_TSO4, no ECN/TSO6/UFO/USO
        _,_,errno=syscall.Syscall(syscall.SYS_IOCTL,fd.Fd(),0x400454d0,offloads) // TUNSETOFFLOAD
        if errno!=0{
            _=fd.Close()
            if runtime.GOOS=="android"&&localVnetNotSupported(errno){return nil,errAndroidLocalVnet}
            return nil,errno
        }
        if runtime.GOOS=="android"||rxGSO{
            var size int32
            _,_,errno=syscall.Syscall(syscall.SYS_IOCTL,fd.Fd(),0x800454d7,uintptr(unsafe.Pointer(&size))) // TUNGETVNETHDRSZ
            if errno!=0||size!=10{
                _=fd.Close()
                if rxGSO{return nil,fmt.Errorf("H3240 VNET header ABI mismatch: errno=%v size=%d",errno,size)}
                if errno==0||localVnetNotSupported(errno){return nil,errAndroidLocalVnet}
                return nil,errno
            }
        }
        if rxGSO{
            // Bound the owned interface only, before it is brought up.
            // Never rely on gso_max_segs: Rust has a one-record carry.
            if err:=runIP("link","set","dev",name,"gso_max_size","65535");err!=nil{_ = fd.Close();return nil,err}
            raw,err:=exec.Command("ip","-j","-d","link","show","dev",name).Output()
            if err!=nil{_ = fd.Close();return nil,err}
            var links []struct{GsoMaxSize int `json:"gso_max_size"`;GsoMaxSegs int `json:"gso_max_segs"`}
            if err=json.Unmarshal(raw,&links);err!=nil||len(links)!=1||links[0].GsoMaxSize!=65535{_ = fd.Close();return nil,fmt.Errorf("H3240 GSO max size readback mismatch")}
            log.Printf("H3240_TUN_RX_GSO_NEGOTIATED flags=%d hdr=10 gso_max_size=%d gso_max_segs=%d",offloads,links[0].GsoMaxSize,links[0].GsoMaxSegs)
            log.Printf("WBD_M0_LOCAL_TUN_VNET name=%s rx_gso=1",name)
        }else{log.Printf("WBD_M0_LOCAL_TUN_VNET name=%s rx_gso=0",name)}
    }
    device:=&ownedTun{f:fd,name:name,cidr:cidr,mtu:mtu}
    // This public TUN is IPv4-only. At MTU>=1280 Linux would otherwise create
    // IPv6 link-local/RS traffic, which the IPv4 driver correctly rejects.
    // Set only our newly-owned device, before bringing it up; no host sysctl.
    err=os.WriteFile("/proc/sys/net/ipv6/conf/"+name+"/disable_ipv6",[]byte("1\n"),0)
    if err!=nil&&!errors.Is(err,os.ErrNotExist){_ = device.Close();return nil,err}
    if err=runIP("addr","add",cidr,"dev",name);err==nil{
        err=runIP("link","set","dev",name,"mtu",strconv.Itoa(mtu),"up")
    }
    if err==nil {
        var applied int
        applied,err=readOwnedTunMTU(name)
        if err==nil&&applied!=mtu {err=fmt.Errorf("owned TUN OS-applied MTU mismatch requested=%d actual=%d",mtu,applied)}
    }
    if err!=nil{_ = device.Close();return nil,err}
    return device,nil
}
func (d *ownedTun)Close()error{
    if d.cleaned{return nil}
    // Rust Stop must have returned before the product caller enters here.
    routeErr:=d.androidRoute.close()
    if err:=d.f.Close();err!=nil{return errors.Join(routeErr,err)}
    d.cleaned=true
    if routeErr!=nil{return routeErr}
    return nil // ephemeral TUN auto-deletes on last kernel FD close
}

type ownedServerMasquerade struct{
    rule []string
    command func(...string)([]byte,error)
    active bool
}
// Each server process installs exactly one uniquely tagged POSTROUTING rule
// scoped to its own TUN IPv4 subnet and the explicitly selected underlay.
// Never flush chains, edit other services' rules or touch host sysctls.
func linuxMasqueradeRule(c config,tag string)([]string,error){
    if c.role!="server"||tag==""||strings.IndexFunc(tag,func(r rune)bool{
        return !(r>='a'&&r<='z'||r>='0'&&r<='9'||r=='-')
    })>=0{return nil,fmt.Errorf("invalid server NAT owner tag")}
    prefix,e:=netip.ParsePrefix(c.tunCIDR)
    if e!=nil||!prefix.Addr().Is4()||prefix.Bits()>30||
       c.rawInterface==""||c.rawInterface==c.tunName{
        return nil,fmt.Errorf("invalid server TUN/underlay MASQUERADE scope")
    }
    rule:=[]string{"-s",prefix.Masked().String(),"-o",c.rawInterface,
        "-m","comment","--comment",tag}
    if c.fullCone{rule=append(rule,"!","-p","udp")}
    return append(rule,"-j","MASQUERADE"),nil
}
func linuxMasqueradeCommand(args ...string)([]byte,error){
    return exec.Command("iptables",append([]string{"-w","3"},args...)...).CombinedOutput()
}
func installOwnedServerMasquerade(c config,
    command func(...string)([]byte,error))(*ownedServerMasquerade,error){
    if c.role!="server"||command==nil{return nil,fmt.Errorf("server NAT requires owned command")}
    var token [8]byte
    if _,e:=rand.Read(token[:]);e!=nil{return nil,fmt.Errorf("server NAT owner ID: %w",e)}
    tag:="wbd-v4-"+hex.EncodeToString(token[:])
    rule,e:=linuxMasqueradeRule(c,tag)
    if e!=nil{return nil,e}
    if e=c.serviceNet().rule(serverRuleReceipt{Kind:"masquerade",Tag:tag,Device:c.rawInterface,Source:c.tunCIDR,FullCone:c.fullCone},true);e!=nil{return nil,e}
    obj:=&ownedServerMasquerade{rule:rule,command:command}
    args:=append([]string{"-t","nat","-I","POSTROUTING","1"},rule...)
    if out,e:=command(args...);e!=nil{return nil,fmt.Errorf("add owned IPv4 MASQUERADE: %w: %s",e,out)}
    obj.active=true
    check:=append([]string{"-t","nat","-C","POSTROUTING"},rule...)
    if out,e:=command(check...);e!=nil{
        return nil,errors.Join(fmt.Errorf("MASQUERADE kernel readback: %w: %s",e,out),obj.Close())
    }
    // IPv4 forwarding is a global security policy, not owned by this TUN.
    // Tell the operator if it is disabled; never silently claim internet egress.
    if b,e:=os.ReadFile("/proc/sys/net/ipv4/ip_forward");e==nil&&strings.TrimSpace(string(b))!="1"{
        log.Printf("V4_PUBLIC_SERVER_NAT_WARNING ip_forward=0 owner_rule_applied=1 external_forwarding_not_ready=1")
    }
    log.Printf("V4_PUBLIC_SERVER_MASQUERADE_APPLIED tun_subnet=%s underlay=%s tag=%s kernel_readback=1",
        rule[1],c.rawInterface,rule[7])
    return obj,nil
}
func(n *ownedServerMasquerade)Close()error{
    if n==nil||!n.active{return nil}
    args:=append([]string{"-t","nat","-D","POSTROUTING"},n.rule...)
    out,e:=n.command(args...)
    if e!=nil{return fmt.Errorf("owned MASQUERADE delete failed, rule preserved: %w: %s",e,out)}
    n.active=false
    log.Printf("V4_PUBLIC_SERVER_MASQUERADE_STOP_DRAINED owned_rule_deleted=1")
    return nil
}

func originalRandomISN()(uint32,error){
    var b [4]byte
    if _,err:=rand.Read(b[:]);err!=nil{return 0,err}
    n:=binary.BigEndian.Uint32(b[:])
    if n==0{return 1,nil}
    return n,nil
}
var errPublicNativePeerDead=errors.New("original Rust authenticated peer dead; Go cold TLS reauthorization required")
var errPublicNativeWorkersStopped=errors.New("original Rust local native workers stopped; exact Stop required")
var errOriginalNativeStopIncomplete=errors.New("original native Stop incomplete; no replacement allowed")
func originalNativeStopReceipt(e error)error{if e==nil{return nil};return errors.Join(errOriginalNativeStopIncomplete,e)}
func originalNativeTerminal(e error)bool{return errors.Is(e,errPublicNativePeerDead)||errors.Is(e,errPublicNativeWorkersStopped)}

// Only after authenticated Rust HealthClock dead AND a real TUN wake may the
// original Go cold client retry a transient TLS/FakeTCP timeout. This never
// retries a rejected credential, certificate or protocol invariant error,
// and never changes the Rust data/PN/MTU owner or one-use ciphertext.
func nativeColdTLSRetryable(err error)bool{
    if errors.Is(err,context.DeadlineExceeded)||errors.Is(err,syscall.ETIMEDOUT)||
       errors.Is(err,faketcp.ErrBootstrapTimeout){return true}
    var ne net.Error
    return errors.As(err,&ne)&&ne.Timeout()
}
// Original FakeTCP WaitEstablished only observes state: it does not drive
// SYN retransmission. The first cold SYN can precede peer server readiness.
// Advance its ORIGINAL bounded 1s RTO/MaxSYNRetries on the Go cold path only.
func waitForOriginalColdSYN(ctx context.Context,assoc *faketcp.ClientAssociation)error{
    for {
        stepCtx,stop:=context.WithTimeout(ctx,time.Second)
        e:=assoc.WaitEstablished(stepCtx)
        stop()
        if e==nil{return nil}
        if ctx.Err()!=nil{return ctx.Err()}
        if !errors.Is(e,context.DeadlineExceeded){return e}
        if _,e=assoc.EmitRetransmitDue(time.Now());e!=nil{return e}
    }
}
// A genuine original FakeTCP ClientAssociation drives SYN RTO while cold
// establishing, but the synchronous protected TLS Write/Read stage also
// needs its already-implemented Sender.RetransmitDue. A missing client
// cumulative ACK or DATA segment otherwise waits for the 15s absolute TLS
// deadline without a single sender retransmission under 15-30% netem loss.
//
// This ONLY polls the existing original sender while Established. Sender
// chooses its own RTO, backoff, original seq/ACK/payload, peer window and
// segment quotas. No new wire data, crypto, M4 DATA, timer owner after Detach,
// extra controller or extended authentication deadline is introduced.
func driveOriginalClientColdBootstrapRTO(
    ctx context.Context,assoc *faketcp.ClientAssociation,
)func()(uint64,error){
    scoped,cancel:=context.WithCancel(ctx)
    type result struct{ count uint64; err error }
    done:=make(chan result,1)
    go func(){
        ticker:=time.NewTicker(100*time.Millisecond)
        defer ticker.Stop()
        var count uint64
        for{
            select{
            case <-scoped.Done():done<-result{count:count};return
            case <-ticker.C:
            }
            switch assoc.State(){
            case faketcp.ClientAssociationDetached,faketcp.ClientAssociationClosed:
                done<-result{count:count}
                return
            case faketcp.ClientAssociationEstablished:
                resent,err:=assoc.EmitRetransmitDue(time.Now())
                if err!=nil{done<-result{count:count,err:err};return}
                if resent{count++}
            }
        }
    }()
    var once sync.Once
    var out result
    return func()(uint64,error){
        once.Do(func(){cancel();out=<-done})
        return out.count,out.err
    }
}

func originalColdRetryAllowed(role string,authorized,ready bool,retries int,runErr,closeErr error)bool{
    return role=="client"&&authorized&&!ready&&retries<2&&closeErr==nil&&nativeColdTLSRetryable(runErr)
}
// Terminal configuration/authentication/ownership failures must not be hidden by
// an unlimited connection retry. Generic transport failures (including EOF
// or a socket disappearing during path changes) remain recoverable.
func originalReconnectPermanent(err error)bool{
    if err==nil{return false}
    if errors.Is(err,errOriginalNativeStopIncomplete)||errors.Is(err,os.ErrPermission)||
       errors.Is(err,context.Canceled)||errors.Is(err,realityfront.ErrAdmissionAuth)||
       errors.Is(err,realityfront.ErrAdmissionVersion)||errors.Is(err,realityfront.ErrAdmissionUnsupported)||
       errors.Is(err,realityfront.ErrAdmissionParams){return true}
    var unknown x509.UnknownAuthorityError
    var hostname x509.HostnameError
    var certificate x509.CertificateInvalidError
    var verification *tls.CertificateVerificationError
    return errors.As(err,&unknown)||errors.As(err,&hostname)||errors.As(err,&certificate)||errors.As(err,&verification)
}
func originalReconnectBudget(c config)*reconnect.Budget{
    if c.reconnectBudget!=nil{return c.reconnectBudget}
    b:=reconnect.New(c.reconnectMaxAttempts,time.Second,30*time.Second)
    b.Resume(c.reconnectAttemptsUsed)
    return b
}
var errOriginalReconnectExhausted=errors.New("client reconnect attempts exhausted")
func originalReserveReconnect(c config,budget *reconnect.Budget,reason error)(time.Duration,error){
    if originalReconnectPermanent(reason){return 0,reason}
    attempt,delay,ok:=budget.Next()
    if !ok{
        log.Printf("WBD_RECONNECT_EXHAUSTED limit=%d attempts=%d",c.reconnectMaxAttempts,budget.Attempt())
        return 0,errors.Join(errOriginalReconnectExhausted,reason)
    }
    log.Printf("WBD_RECONNECT_RETRY attempt=%d limit=%d delay_ms=%d",attempt,c.reconnectMaxAttempts,delay.Milliseconds())
    return delay,nil
}
func nativeColdFailureClass(err error)string{
    if errors.Is(err,errOriginalNativeStopIncomplete){return "native-stop-incomplete"}
    if errors.Is(err,errPublicNativeWorkersStopped){return "local-workers-stopped"}
    if nativeColdTLSRetryable(err){return "timeout"}
    if errors.Is(err,context.Canceled){return "cancelled"}
    if errors.Is(err,io.EOF){return "eof"}
    return "other"
}

// Rust alone owns native Health. Go cold control must never mistake a
// cumulative raw M4 NotSent, transient backpressure, or optional feedback
// scheduling error for 90s of missing authenticated peer activity.
// Only the exact Rust HealthClock terminal flag can reauthorize TLS.
func publicNativeHealthDead(p realityfront.V4PublicLoopPulse)bool{
 return p.AuthenticatedPeerDead
}
func publicNativeTerminalError(p realityfront.V4PublicLoopPulse)error{
 if publicNativeHealthDead(p){return errPublicNativePeerDead}
 if p.NativeWorkersStopped{return errPublicNativeWorkersStopped}
 return nil
}
func monitorPublicNativePeer(ctx context.Context,errs <-chan error,
 live func()bool,pulse func()(realityfront.V4PublicLoopPulse,error),
 predead ...chan<- struct{})error{
 ticker:=time.NewTicker(time.Second);defer ticker.Stop()
 predeadNotified:=false
 for{select{
 case <-ctx.Done():return nil
 case e:=<-errs:return e
 case <-ticker.C:
  if !live(){continue}
  stats,e:=pulse()
  if e!=nil{continue}
  if terminal:=publicNativeTerminalError(stats);terminal!=nil{return terminal}
  // Only original *client* preterminal Health evidence can request
  // cold B. One notification per exact generation; it does not
  // alter Rust Health dead90, local TLS, TUN route or native Stop.
  if !predeadNotified&&stats.AuthenticatedPeerPreDead&&
      len(predead)>0&&predead[0]!=nil{
      select{case predead[0]<-struct{}{}:default:}
      predeadNotified=true
  }
 }}
}

// Cold only: wait for real kernel TUN READABILITY after old Rust Stop/join;
// do not consume a single source. The newly authorized owner reads it.
func waitForNativeReconnectTraffic(ctx context.Context,tun *ownedTun)error{
 fd:=int(tun.f.Fd())
 if fd<0||fd>=1024{return fmt.Errorf("reconnect TUN fd outside select bound %d",fd)}
 for{
  if e:=ctx.Err();e!=nil{return e}
  var rfds syscall.FdSet;rfds.Bits[fd/64]|=int64(1)<<uint(fd%64)
  wait:=syscall.Timeval{Sec:1}
  n,e:=syscall.Select(fd+1,&rfds,nil,nil,&wait)
  if errors.Is(e,syscall.EINTR){continue}
  if e!=nil{return fmt.Errorf("reconnect TUN readiness: %w",e)}
  if n>0{return nil}
 }
}

func productNativeCleanup(c config,tun *ownedTun)func()error{
 // Every Normal off/Fixed/Auto generation can enter the same authenticated
 // dead90 reauthorization path. Rust Stop joins its workers; the original Go
 // Run owner retains the same TUN between generations and closes on final exit.
 // Game has its separate grouped lifetime and never calls this helper.
 return func()error{return nil}
}

// Offline initialization: create a fresh 32B server entry-recognition key
// exactly once, owner-only and no symlink/overwrite. The secret is NEVER
// placed on stdout or in argv. Client imports the file via an offline channel.
func initServerRouteKeyFile(path string)error{
 if path==""{return fmt.Errorf("missing destination for server route-key initialization")}
 var key [32]byte
 if _,err:=rand.Read(key[:]);err!=nil{return err}
 fd,err:=syscall.Open(path,syscall.O_WRONLY|syscall.O_CREAT|syscall.O_EXCL|syscall.O_CLOEXEC|syscall.O_NOFOLLOW,0600)
 if err!=nil{return fmt.Errorf("create route-key file without overwrite: %w",err)}
 f:=os.NewFile(uintptr(fd),"generated-route-key")
 _,err=f.WriteString(hex.EncodeToString(key[:])+"\n")
 if e:=f.Sync();err==nil{err=e}
 if e:=f.Close();err==nil{err=e}
 if err!=nil{return err}
 log.Print("V4_PUBLIC_ROUTE_KEY_GENERATED local_file_only=1 bytes=32 permissions=0600")
 return nil
}
// Address-selection aliases are resolved once, never passed to AF_PACKET.
func chooseUnderlayIPv4(addrs []net.Addr)(netip.Addr,error){
    return chooseUnderlayAddress(addrs,netip.IPv4Unspecified())
}
func chooseUnderlayAddress(addrs []net.Addr,want netip.Addr)(netip.Addr,error){
    family:="IPv4"
    if nativeOuterIPv6(want){family="IPv6"}
    var found netip.Addr
    for _,entry:=range addrs{
        prefix,err:=netip.ParsePrefix(entry.String())
        if err!=nil{continue}
        addr:=prefix.Addr()
        if !nativeOuterSameFamily(addr,want){continue}
        if !want.IsUnspecified(){
            if addr==want{return addr,nil}
            continue
        }
        if !addr.IsGlobalUnicast(){continue}
        if found.IsValid()&&found!=addr{
            return netip.Addr{},fmt.Errorf("raw-interface has multiple %s addresses; specify one via --local-ip",family)
        }
        found=addr
    }
    if !found.IsValid(){
        if !want.IsUnspecified(){return netip.Addr{},fmt.Errorf("server local-ip %s is not assigned to raw-interface",want)}
        return netip.Addr{},fmt.Errorf("raw-interface has no usable non-loopback %s; specify --local-ip explicitly",family)
    }
    return found,nil
}

func (c config) originalClientFlow(localPort uint16)faketcp.ClientFlow{
    f:=faketcp.ClientFlow{LocalPort:localPort,PeerPort:c.peerPort}
    if nativeOuterIPv6(c.peerIP){
        f.LocalIP6,f.PeerIP6=c.localIP.As16(),c.peerIP.As16()
    }else{
        f.LocalIP,f.PeerIP=c.localIP.As4(),c.peerIP.As4()
    }
    return f
}
func (c config) ownsServerEndpoint(f faketcp.ServerFlow)bool{
    if f.ServerPort!=c.localPort||!c.localIP.IsValid(){return false}
    if nativeOuterIPv6(c.localIP){return f.ServerIP==[4]byte{}&&f.ServerIP6==c.localIP.As16()}
    return f.ServerIP6==[16]byte{}&&f.ServerIP==c.localIP.As4()
}
func validOriginalPeerMSS(seg faketcp.Segment)bool{
    if !seg.MSSSet{return false}
    if seg.IsIPv6(){return seg.MSS>=faketcp.DefaultIPv6PeerMSS&&seg.MSS<=1440}
    return seg.MSS>=faketcp.DefaultIPv4PeerMSS&&seg.MSS<=1460
}
func originalClientIPLog(ip netip.Addr)string{
    if nativeOuterIPv6(ip){return "client_ipv6="+ip.String()}
    return "client_ipv4="+ip.String()
}

func Run(role string,args []string)error{
    if !(len(args)==1&&args[0]=="--android-recover-owned-root"){
        androidStartupLog(role,"GO_ENTRY","")
    }
    return runManagedProduct(role,args,nil)
}
// Same original native switches for physical and explicit virtual system VPN
// owners; the original root UID guard remains in runManagedProduct.
func configureOriginalNativeMode(c config)error{
    if err:=os.Setenv("WBD_PRIVATE_PEER_TCP",privatePeerTCPNativeMode(c));err!=nil{return err}
    if err:=os.Setenv("WBD_M0_DUAL_RUST_TCP","1");err!=nil{androidStartupLog(c.role,"PRE_TUN_FAILED","MODE");return err}
    log.Printf("WBD_DUAL_RUST_TCP_SELECTED role=%s paired=1",c.role)
    return nil
}
func runManagedProduct(role string,args []string,management *serverManagement)(retErr error){
 if runtime.GOOS=="android"&&role=="client"&&len(args)==1&&args[0]=="--android-recover-owned-root"{return androidRootRecover()}
 if role=="server"&&len(args)==2&&args[0]=="--init-route-key-file"{
   return initServerRouteKeyFile(args[1])
 }
 cfg,err:=parse(role,args)
    if err!=nil{
        androidStartupLog(role,"GO_ARGS_REJECTED",androidArgumentClass(err))
        return err
    }
    androidStartupLog(role,"GO_ARGS_ACCEPTED","")
    if runtime.GOOS!="android"&&cfg.logFile!=""{
        closeLog,e:=startLinuxRollingLog(cfg.logFile)
        if e!=nil{return fmt.Errorf("log-file: %w",e)}
        defer func(){
            if retErr!=nil{log.Printf("WBD_RUNTIME_ERROR: %v",retErr)}
            closeLog()
        }()
    }
    if runtime.GOOS!="android"{configureLinuxGlibcMmapPolicy()}
    cfg.management=management
    if role=="client"{
        cfg.reconnectBudget=reconnect.New(cfg.reconnectMaxAttempts,time.Second,30*time.Second)
        cfg.reconnectBudget.Resume(cfg.reconnectAttemptsUsed)
    }
    // DNS may be waiting before any TUN/native owner exists. The same
    // process Stop context must cover that cold phase as well as runtime.
    ctx,stop:=signal.NotifyContext(context.Background(),os.Interrupt,syscall.SIGTERM)
    defer stop()
    if runtime.GOOS=="android"&&role=="client"&&os.Geteuid()!=0{
        androidStartupLog(role,"PRE_TUN_FAILED","ROOT_UID")
        return fmt.Errorf("Android root client needs an already authorized root session")
    }
    // Native owner already requires the original authenticated shared /32.
    // Validate the selected actual launch topology, not unrelated parse-only tests.
    if (role=="client"&&!cfg.autoIP) ||
        (role=="server"&&!cfg.leasePool.IsValid()&&!cfg.manualClientLease4.IsValid()&&len(cfg.manualClientLeases4)==0){
        androidStartupLog(role,"PRE_TUN_FAILED","MODE")
        return fmt.Errorf("Rust TCP requires client auto-IP and server verified lease routing")
    }
    if err=configureOriginalNativeMode(cfg);err!=nil{return err}
    iface,err:=net.InterfaceByName(cfg.rawInterface)
    if err!=nil{androidStartupLog(role,"PRE_TUN_FAILED","NETWORK_INTERFACE");return err}
    androidStartupLog(role,"GO_INTERFACE_FOUND","")
    var initial originalLinuxUnderlay
    deviceMTU:=iface.MTU
    if role=="server"{
        if !cfg.serverAuto{
            addresses,e:=iface.Addrs()
            if e!=nil{return fmt.Errorf("inspect server raw-interface: %w",e)}
            alias:=cfg.localIP.IsUnspecified()
            cfg.localIP,e=chooseUnderlayAddress(addresses,cfg.localIP)
            if e!=nil{return e}
            if alias{cfg.logServerUnderlayBind(cfg.localIP)}
            if cfg.decoyTargetsServerAddress(cfg.localIP){
                return fmt.Errorf("decoy cannot target own raw listener")
            }
        }
    }else{
        initial,err=initialOriginalClientPath(ctx,cfg,lookupOriginalPeer,cfg.readOriginalUnderlay)
        if err!=nil{
            if ctx.Err()!=nil{return nil} // stopped before any TUN ownership
            stage:="NETWORK"
            if cfg.peerName!=""{stage="BOOTSTRAP_DNS"}
            androidStartupLog(role,"PRE_TUN_FAILED",startupClass(err,stage))
            return err
        }
        if ctx.Err()!=nil{return nil}
        if cfg.androidRoot.handle!=0{androidStartupLog(role,"GO_MARKED_ROUTE_VERIFIED","")}
        cfg.peerIP=initial.peer
        deviceMTU=initial.mtu
        log.Printf("V4_PUBLIC_UNDERLAY_SELECTED role=client interface=%s local_ip=%s peer_ip=%s peer_port=%d hostname=%t",
            initial.iface,initial.src,initial.peer,cfg.peerPort,cfg.peerName!="")
    }
    var fullConeEgress netip.Addr
    if role=="server"&&cfg.fullCone{
        addresses,e:=iface.Addrs()
        if e!=nil{return fmt.Errorf("read IPv4 NAT egress: %w",e)}
        fullConeEgress,e=configureServerFullCone(&cfg,addresses)
        if e!=nil{return e}
    }
    if cfg.qosEgressFq{
        if iface.Flags&net.FlagLoopback!=0{return fmt.Errorf("qos-egress-fq requires a dedicated non-loopback underlay")}
        cleanup,e:=installOwnedQoSEgressFq(cfg.rawInterface,func(args ...string)([]byte,error){return commandOutput("tc",args...)})
        if e!=nil{return e}
        defer func(){retErr=errors.Join(retErr,cleanup())}()
    }
    if management!=nil {
        cleanup,e:=prepareManagedNetwork(cfg)
        if e!=nil{return e}
        defer func(){retErr=errors.Join(retErr,cleanup())}()
    }
    // Product SYN MSS and initial record offer are computed from the same
    // real cold outer/interface envelope. No inherited 1360/1280 ceiling.
    // Pure Rust pre-TLS derives the advertised SYN ceiling from the same
    // outer/device units as the authenticated data record budget.
    publicMSS,err:=prepareOriginalOuterMTU(&cfg,deviceMTU)
    if err!=nil{androidStartupLog(role,"PRE_TUN_FAILED","MTU");return err}
    androidStartupLog(role,"GO_MTU_READY","")
    if cfg.serverAuto{
        log.Printf("V4_PUBLIC_MTU_PREPARE role=server mtu_budget_version=3 outer_config=%d interface=%d family_budgets=%d tun_planned=%d",cfg.outerMTU,deviceMTU,len(cfg.serverEndpoints),cfg.innerMTU)
    }else{
        log.Printf("V4_PUBLIC_MTU_PREPARE role=%s mtu_budget_version=3 outer_config=%d interface=%d advertised_mss=%d record_offer=%d tun_planned=%d",cfg.role,cfg.outerMTU,deviceMTU,publicMSS,cfg.recordLimit,cfg.innerMTU)
    }
    if cfg.systemVPN.enabled(){
        // The ordinary path supervisor copies this same selected source
        // and route budget into each cold generation. The system VPN
        // uses one generation and must carry identical selected inputs.
        cfg.localIP, cfg.underlayBudgetMTU = initial.src, initial.mtu
        return runSystemVPNNormal(cfg,uint32(iface.Index),publicMSS)
    }
    localGSO:=role=="client"&&os.Getenv("WBD_M0_LINUX_PARITY")!="0"&&os.Getenv("WBD_M0_LOCAL_TUN_GSO")!="0"
    rxGSO:=runtime.GOOS=="linux"&&role=="client"&&cfg.gameLanes==0&&os.Getenv("WBD_H3240_TUN_RX_GSO")=="1"
    if rxGSO&&(!localGSO||!cfg.autoIP||os.Getenv("WBD_M0_ARCH_L1")=="1"||os.Getenv("WBD_M0_ARCH_L3")=="1"){return fmt.Errorf("H3240 requires Normal auto-IP shared VNET reader without L1/L3")}
    androidStartupLog(role,"GO_TUN_OPEN_ATTEMPTED","")
    tun,err:=openTunMode(cfg.tunName,cfg.tunCIDR,cfg.innerMTU,localGSO,rxGSO)
    if runtime.GOOS=="android"&&localGSO&&errors.Is(err,errAndroidLocalVnet){
        // This is before route, DNS or generation ownership, so the original
        // datagram TUN is a safe compatibility path, not a late packet retry.
        log.Print("V4_PUBLIC_ANDROID_LOCAL_TUN_GSO mode=kernel_unsupported rx_gso=0")
        tun,err=openTun(cfg.tunName,cfg.tunCIDR,cfg.innerMTU,false)
    }else if runtime.GOOS=="android"&&err==nil&&localGSO{
        log.Print("V4_PUBLIC_ANDROID_LOCAL_TUN_GSO mode=local_write_only rx_gso=0")
    }
    if err!=nil{androidStartupLog(role,"PRE_TUN_FAILED","TUN_OPEN");return err}
    androidStartupLog(role,"GO_TUN_OPENED","")
    // The Go cold lifetime owns TUN; each Rust generation Stop joins and
    // releases kernel loans before the FINAL Go close or a fresh TLS generation.
    connected:=false
    defer func(){
        retErr=errors.Join(retErr,tun.Close())
        if retErr==nil&&runtime.GOOS=="android"&&role=="client"{log.Printf("V4_PUBLIC_ANDROID_ROOT_NATIVE_KERNEL_CLEARED role=client")}
    }()
    // Server-only owned NAT rule; cleanup is deferred AFTER TUN so it
    // runs first, with the original Rust Stop/driver loan lifecycle intact.
    if role=="server"{
        if cfg.privatePeerTCP{
            closePeer,e:=installPrivatePeerGuard(cfg)
            if e!=nil{return e}
            defer func(){retErr=errors.Join(retErr,closePeer())}()
        }
        nat,e:=installOwnedServerMasquerade(cfg,linuxMasqueradeCommand)
        if e!=nil{return e}
        defer func(){retErr=errors.Join(retErr,nat.Close())}()
        if cfg.fullCone{
            full,e:=installServerFullCone(cfg,fullConeEgress)
            if e!=nil{return fmt.Errorf("Full Cone UDP is enabled: %w; enable kernel nfnetlink_queue with nf_tables support (nft CLI is optional) or iptables NFQUEUE plus raw/security tables, or use --full-cone=false (server.json: full-cone=false)",e)}
            var stopConeWatch func()
            ctx,stopConeWatch=watchServerFullCone(ctx,full.Failures())
            defer func(){
                cause:=context.Cause(ctx)
                stopConeWatch()
                if cause!=nil&&!errors.Is(cause,context.Canceled){retErr=errors.Join(retErr,cause)}
                retErr=errors.Join(retErr,full.Close())
            }()
        }
    }
    if err=setOwnedTunTxQueue(tun.name,cfg.tunTxQLenPackets);err!=nil{androidStartupLog(role,"PRE_TUN_FAILED","TUN_POLICY");return err}
    log.Printf("V4_PUBLIC_TUN_TXQLEN role=%s interface=%s packets=%d readback=REAL_ORIGINAL_LINUX_TUN",cfg.role,tun.name,cfg.tunTxQLenPackets)
    if err=setOwnedTunFq(tun.name,cfg.tunFqMaxrateMbps);err!=nil{androidStartupLog(role,"PRE_TUN_FAILED","TUN_POLICY");return err}
    if cfg.tunFqMaxrateMbps!=0 {
        log.Printf("V4_PUBLIC_TUN_FQ role=%s interface=%s maxrate_mbps=600 flow_limit_packets=256 readback=kernel_fq_600Mbit",cfg.role,tun.name)
    } else {
        log.Printf("V4_PUBLIC_TUN_FQ role=%s interface=%s maxrate_mbps=0 readback=kernel_default",cfg.role,tun.name)
    }
    var leases *logicaltunnel.LeaseRegistry
    var epochs *realityfront.V4EpochStore
    if role=="server"{
        epochs,err=realityfront.NewV4EpochStore(4096)
        if err!=nil{return err}
        if cfg.leasePool.IsValid(){
            leases,err=logicaltunnel.NewLeaseRegistry(cfg.leasePool,4096)
            if err!=nil{return err}
            // Original 7-day lease may recycle INACTIVE devices, but never
            // a live or pending Go TLS/Rust session. The callback runs only
            // on cold authenticated allocation, never on packet hot paths.
            leases.BeforeExpire=func(id logicaltunnel.TunnelID)bool{
                return !epochs.HasLiveTunnel(id)
            }
        }
    }
    // Both Normal and Game auto-/32 use ONE process-wide native Rust
    // reader, even while old A and new B independently own their raw
    // Game/Normal M4 drivers. No additional TUN fd or Go packet pump.
    if role=="client"&&cfg.autoIP{
        var shared *realityfront.V4LinuxSharedTun
        var e error
        if rxGSO{shared,e=realityfront.NewV4LinuxSharedTunRxGSO(tun.f,cfg.tunName,cfg.outerMTU)}else{shared,e=realityfront.NewV4LinuxSharedTun(tun.f,cfg.tunName)}
        if e!=nil{androidStartupLog(role,"PRE_TUN_FAILED","TUN_SHARED");return e}
        cfg.sharedTun=shared
        defer func(){
            if e:=shared.Close();e!=nil{
                retErr=errors.Join(retErr,e)
                log.Printf("V4_PUBLIC_SHARED_TUN_STOP_INCOMPLETE role=client error=%v",e)
            }else{
                log.Printf("V4_PUBLIC_SHARED_TUN_STOP_DRAINED role=client")
            }
        }()
        log.Printf("V4_PUBLIC_SHARED_TUN_READER_READY role=client auto_lease=1 owner=rust_single_kernel_reader game_lanes=%d",cfg.gameLanes)
    }
    if cfg.gameLanes!=0||(role=="server"&&cfg.mixedModes){
        if role=="client"&&cfg.autoIP{
            // Shared native reader atomically promotes B after authenticated
            // Game M4 Ready; A retains old business until that promotion.
            return runOriginalLinuxClientPaths(ctx,cfg,tun,initial)
        }
        return runGame(ctx,cfg,uint32(iface.Index),tun,leases,epochs,&connected)
    }
    if role=="client"&&cfg.autoIP{
        // PLAN028 only for real protected automatic IPv4 on Linux Normal.
        // The one process-shared Rust TUN reader already exists above and
        // remains owned across simultaneous A+B TLS/native generations.
        return runOriginalLinuxClientPaths(ctx,cfg,tun,initial)
    }
    reauthAuthorized:=false
    coldRetries:=0
    for attempt:=uint64(1);;attempt++{
        if ctx.Err()!=nil{return nil}
        var raw faketcp.ColdRawEndpoint
        if role=="server"{
            raw,err=openOriginalServerCold(ctx,cfg,uint32(iface.Index),faketcp.PacketPersonaLegacy)
        }else{
            raw,err=openOriginalClientColdEndpoint(cfg,cfg.localPort)
        }
        if err!=nil{return err}
        // Real AF_PACKET endpoint is now bound to the configured local
        // port. The netns harness must not equate an earlier TUN file
        // with a listening FakeTCP server (SYN startup race).
        log.Printf("V4_PUBLIC_RAW_AF_PACKET_READY role=%s attempt=%d interface=%s port=%d",role,attempt,cfg.rawInterface,cfg.localPort)
        emit:=func(seg faketcp.Segment)error{
            if seg.Flags&faketcp.FlagSYN!=0{
                wire:=faketcp.MarshalSegment(seg,1,faketcp.PacketPersonaLegacy)
                parsed,e:=faketcp.ParseOuterTCP(wire)
                expected:=publicMSS
                if cfg.serverAuto {
                    ep,ok:=cfg.outerEndpointForAddress(originalServerSegmentSource(seg))
                    if !ok{return errOriginalColdAddressGone}
                    expected=ep.mss
                }
                if e!=nil||!parsed.MSSSet||parsed.MSS!=expected{
                    return fmt.Errorf("original current V4 SYN MSS actual bytes inconsistent")
                }
                kind:="SYN";if seg.Flags&faketcp.FlagACK!=0{kind="SYNACK"}
                options:=40
                if parsed.IsIPv6(){options=60}
                log.Printf("V4_PUBLIC_ACTUAL_HANDSHAKE_MSS_V1 side=%s generation=%d kind=%s local_advertised_mss=%d tcp_option_bytes=%x",role,attempt,kind,parsed.MSS,wire[options:options+4])
            }
            _,e:=raw.WriteSegment(seg);return e
        }
        connected=false
        var runErr error
        if role=="client"{
            runErr=runClient(ctx,cfg,uint32(iface.Index),tun,raw,emit,reauthAuthorized,&connected)
        }else{
            runErr=runServer(ctx,cfg,uint32(iface.Index),tun,raw,emit,leases,epochs,reauthAuthorized,&connected)
        }
        closeErr:=raw.Close()
        if reauthAuthorized&&ctx.Err()==nil&&runErr!=nil&&
           !originalNativeTerminal(runErr){
            retry:=originalColdRetryAllowed(role,reauthAuthorized,connected,coldRetries,runErr,closeErr)
            log.Printf("V4_PUBLIC_NATIVE_COLD_TLS_RESULT role=%s attempt=%d class=%s retry=%t",
                role,attempt,nativeColdFailureClass(runErr),retry)
            if retry{
                coldRetries++
                select{case <-ctx.Done():return nil
                case <-time.After(2*time.Second):}
                continue
            }
        }
        if !errors.Is(runErr,errPublicNativePeerDead)||ctx.Err()!=nil{
            return errors.Join(runErr,closeErr)
        }
        if closeErr!=nil{return closeErr}
        reauthAuthorized=true
        coldRetries=0
        log.Printf("V4_PUBLIC_COLD_STAGE role=%s stage=dead_drained unix_ms=%d",role,time.Now().UnixMilli())
        if errors.Is(runErr,errPublicNativeWorkersStopped){
            log.Printf("V4_PUBLIC_NATIVE_LOCAL_STOP_RECONNECT_ARMED role=%s generation=%d old_owner_drained=1",role,attempt)
        }else{log.Printf("V4_PUBLIC_NATIVE_DEAD_RECONNECT_ARMED role=%s generation=%d old_owner_drained=1",role,attempt)}
        if role=="client"{
            if e:=waitForNativeReconnectTraffic(ctx,tun);e!=nil{
                if ctx.Err()!=nil{return nil}
                return e
            }
            log.Printf("V4_PUBLIC_COLD_STAGE role=client stage=tun_trigger unix_ms=%d",time.Now().UnixMilli())
            log.Printf("V4_PUBLIC_NATIVE_RECONNECT_TRIGGER role=client source=real_kernel_tun_ready generation=%d",attempt+1)
        }
        log.Printf("V4_PUBLIC_ORIGINAL_GO_TLS_REAUTHORIZE role=%s generation=%d",role,attempt+1)
    }
}
// Opt-in native V3 diagnostic, OFF by default. Samples only every 250ms;
 // no packet timestamps, packet payloads, heap per-record work or control ACK
 // changes. A bounded series can distinguish TUN-M4 progress from raw-M4 RX
 // and native worker CPU across netem blackhole/restore transitions.
func startV3ProductTimeline(ctx context.Context,role string,
    pulse func()(realityfront.V4PublicLoopPulse,error),
    outer func()(realityfront.V4PublicOuterCounters,error)){
    if os.Getenv("WBD_V3_TIMELINE")!="1"{return}
    go func(){
        ticker:=time.NewTicker(250*time.Millisecond)
        defer ticker.Stop()
        for{
            select{
            case <-ctx.Done(): return
            case <-ticker.C:
                s,e:=pulse()
                if e!=nil{continue}
                o,e:=outer()
                if e!=nil{continue}
                log.Printf("V4_PUBLIC_TIMELINE role=%s unix_ns=%d rx_records=%d tx_records=%d rx_err=%d tx_err=%d rust_rx_cpu_ns=%d rust_tx_cpu_ns=%d first_wire_bytes=%d repair_wire_bytes=%d",
                    role,time.Now().UnixNano(),s.RxRecords,s.TxRecords,s.RxErrors,s.TxErrors,
                    s.RxThreadCPUns,s.TxThreadCPUns,o.FirstWireBytes,o.RepairAcceptedWireBytes)
            }
        }
    }()
}
func logAuthenticOuter(role string,v realityfront.V4PublicOuterCounters,err error){
    if err!=nil{
        log.Printf("V4_PUBLIC_M2_OUTER_NOT_AVAILABLE role=%s error=%v",role,err)
        return
    }
    log.Printf("V4_PUBLIC_M2_OUTER role=%s policy=outer-opportunistic-v3 loss_trigger=authenticated_mature_gap data_pto=false shadow_sampling_numerator=1 shadow_sampling_denominator=2 admission_pps=32768 repair_pps=8192 byte_credit_pct=9 byte_cap_pct=10 repair_enabled=%d first_wire_bytes=%d repair_accepted_wire_bytes=%d repair_uncertain_wire_bytes=%d real_first_copy=%d authenticated_ack=%d original_frozen_retransmitted=%d driver_uncertain=%d quota_or_capacity_blocked=%d retired_total=%d repair_attempt_limit=%d shadow_limit=%d retain_cap_us=%d candidate_first=%d candidate_retry=%d acked0=%d acked1=%d acked2=%d expired0=%d expired1=%d expired2=%d repair_accepted_retired=%d repair_uncertain_retired=%d repair_abandoned_retired=%d max_queue_age_us=%d late_positive_expired=%d timing_samples=%d srtt_us=%d rttvar_us=%d recent_rtt_us=%d reorder_us=%d pto_us=%d cache_us=%d shadow_outstanding=%d blocked_fresh_global=%d blocked_fresh_shadow=%d blocked_grant=%d blocked_burst=%d blocked_quota=%d blocked_capacity=%d blocked_stale=%d blocked_local_other=%d blocked_global_other=%d blocked_invariant=%d",
        role,func()int{if v.OuterRepairEnabled{return 1};return 0}(),v.FirstWireBytes,v.RepairAcceptedWireBytes,v.RepairUncertainWireBytes,
        v.FirstKernelCopied,v.AuthenticatedAckRetired,
        v.OriginalFrozenRepaired,v.DriverUncertain,
        v.BudgetOrCapacityBlocked,v.RetiredTotal,
        v.RepairAttemptLimit,v.ShadowLimit,v.RetainCapus,
        v.CandidateFirst,v.CandidateRetry,
        v.AckedAttempt0,v.AckedAttempt1,v.AckedAttempt2,
        v.ExpiredAttempt0,v.ExpiredAttempt1,v.ExpiredAttempt2,
        v.RepairAcceptedRetired,v.RepairUncertainRetired,
        v.RepairAbandonedRetired,v.MaxQueueAgeus,
        v.LatePositiveExpired,v.TimingSamples,v.SRTTus,v.RTTVarus,
        v.RecentRTTus,v.Reorderus,v.PTOus,v.Cacheus,v.ShadowOutstanding,
        v.BlockedFreshGlobal,v.BlockedFreshShadow,v.BlockedGrant,
        v.BlockedBurst,v.BlockedQuota,v.BlockedCapacity,v.BlockedStale,
        v.BlockedLocalOther,v.BlockedGlobalOther,v.BlockedInvariant)
}
func logNormalStartupPadding(role string,fec bool,mode string,records,bytes uint64,err error){
    label:="V4_PUBLIC_NORMAL_PADDING"
    if fec{label="V4_PUBLIC_FEC_SOURCE_PADDING"}
    if err!=nil{
        log.Printf("%s_UNAVAILABLE role=%s error=%v",label,role,err)
        return
    }
    log.Printf("%s_RAW_RECEIPT role=%s mode=%s padded_records=%d padded_bytes=%d original_TLS_Rust_M4=1 real_AF_PACKET_send=1",
        label,role,mode,records,bytes)
}
func logAuthenticFecTx(role string,v realityfront.V4PublicFecTxSnapshot,err error){
    if err!=nil{
        log.Printf("V4_PUBLIC_FEC2_TX_NOT_AVAILABLE role=%s error=%v",role,err)
        return
    }
    log.Printf("V4_PUBLIC_FEC2_TX role=%s accepted=%d notready=%d full=%d partial=%d k1=%d k2_4=%d k5_12=%d k13_16=%d rplanned=%d rsent=%d expired=%d pressure_jobs=%d pressure_sources=%d unknown_capacity=%d",
        role,v.Accepted,v.SourceNotReady,v.Full,v.Partial,v.K1,v.K2To4,
        v.K5To12,v.K13To16,v.RPlanned,v.RSent,v.ExpiredJobs,v.PressureJobs,
        v.PressureSources,v.UnknownCapacity)
}
func logAuthenticFecFailures(role string,v realityfront.V4PublicFecTxFailures,err error){
    if err!=nil{
        log.Printf("V4_PUBLIC_FEC2_FAILURE_NOT_AVAILABLE role=%s error=%v",role,err)
        return
    }
    log.Printf("V4_PUBLIC_FEC2_FAILURE role=%s source_payload=%d source_arena=%d source_seal=%d parity_policy=%d parity_arena=%d parity_seal=%d parity_m4_noncopy=%d source_m4_noncopy=%d",
        role,v.SourcePayload,v.SourceArena,v.SourceSeal,v.ParityPolicy,
        v.ParityArena,v.ParitySeal,v.ParityM4Noncopy,v.SourceM4Noncopy)
}
// No legacy 1180/1280 default record cap: deriveMTUBudget is the
// single cold-path source of the actual offer and authenticated TUN ceiling.

// Rust is the sole V4 codec/mode budget oracle. This Go cold helper never
// subtracts a second FEC/Game/type byte. The optional final bool is GameFEC
// for old helper callers; public product always passes it explicitly.
func deriveMTUBudget(outer,device int,peerMSS,recordLimit uint16,
 mode realityfront.FecV2Mode,game bool,gameFEC ...bool)(uint16,int,error){
 return deriveOuterMTUBudget(outer,device,peerMSS,recordLimit,mode,game,false,gameFEC...)
}
func deriveOuterMTUBudget(outer,device int,peerMSS,recordLimit uint16,
 mode realityfront.FecV2Mode,game,ipv6 bool,gameFEC ...bool)(uint16,int,error){
 minOuter:=576
 if ipv6{minOuter=1280}
 if outer<minOuter||outer>1500||device<minOuter||peerMSS==0{
  return 0,0,fmt.Errorf("invalid public outer/device MTU or raw peer MSS")
 }
 if len(gameFEC)>1{return 0,0,fmt.Errorf("ambiguous GameFEC budget")}
 fec:=mode==realityfront.FecV2Fixed||mode==realityfront.FecV2Auto
 if fec&&game{return 0,0,fmt.Errorf("Game and Normal FEC mode cannot combine")}
 gameFecOn:=len(gameFEC)==1&&gameFEC[0]
 if gameFecOn&&!game{return 0,0,fmt.Errorf("GameFEC needs game lanes")}
 var modeID uint32
 switch{
 case gameFecOn:modeID=3
 case game:modeID=2
 case fec:modeID=1
 default:modeID=0
 }
 b,err:=deriveOriginalColdBudget(ipv6,realityfront.V4ColdMTUBudgetInput{
  ConfiguredOuterIPMTU:uint32(outer),PhysicalOuterIPMTU:uint32(device),
  PeerAdvertisedMSS:uint32(peerMSS),AgreedRecordWireCap:uint32(recordLimit),
  IPv4HeaderBytes:20,TCPDataHeaderBytes:20,Mode:modeID,
 })
 if err!=nil{return 0,0,err}
 if b.SingleInnerIPCap<576{
  return 0,0,fmt.Errorf("effective inner IP MTU %d below product floor 576",b.SingleInnerIPCap)
 }
 return uint16(b.RecordWireCap),int(b.SingleInnerIPCap),nil
}
// Select the outer endpoint family only; the leased application network
// and its TUN remain IPv4.
func configOuterIPv6(c config)bool{
 if c.role=="client"&&c.peerIP.IsValid(){return nativeOuterIPv6(c.peerIP)}
 return nativeOuterIPv6(c.localIP)
}
func deriveOriginalColdBudget(ipv6 bool,i realityfront.V4ColdMTUBudgetInput)(realityfront.V4ColdMTUBudgetOutput,error){
 if ipv6{return realityfront.IPv6DeriveColdMTUBudget(i)}
 return realityfront.V4DeriveColdMTUBudget(i)
}
// One cold plan for initial TUN and every selected physical generation.
// Rust determines SYN MSS, record cap, and the automatic inner IP MTU.
func prepareOriginalOuterMTU(c *config,device int)(uint16,error){
 if c.serverAuto{
  var firstMSS uint16
  var budgetErr error
  c.serverEndpoints=nil
  c.innerMTU=0
  c.recordLimit=0 // auto admissions must use the exact address family's offer
  for _,family:=range []netip.Addr{netip.IPv4Unspecified(),netip.IPv6Unspecified()}{
   ep,e:=prepareOriginalEndpointBudget(*c,device,nativeOuterIPv6(family))
   if e!=nil{
    budgetErr=errors.Join(budgetErr,e)
    log.Printf("V4_PUBLIC_SERVER_FAMILY_UNAVAILABLE family=%s stage=mtu error=%v",family,e)
    continue
   }
   ep.addr=family // only the family budget; never pass an unspecified address to the carrier
   c.serverEndpoints=append(c.serverEndpoints,ep)
   log.Printf("V4_PUBLIC_SERVER_FAMILY_BUDGET family=%s mss=%d record_offer=%d inner=%d",family,ep.mss,ep.recordLimit,ep.innerMTU)
   if firstMSS==0{firstMSS=ep.mss}
   if c.innerMTU==0||ep.innerMTU<c.innerMTU{c.innerMTU=ep.innerMTU}
  }
  if firstMSS==0{return 0,budgetErr}
  return firstMSS,nil
 }
 ep,err:=prepareOriginalEndpointBudget(*c,device,configOuterIPv6(*c))
 c.recordLimit,c.innerMTU=ep.recordLimit,ep.innerMTU
 if err==nil&&c.role=="server"{
  ep.addr=c.localIP
  c.serverEndpoints=[]originalServerEndpoint{ep}
 }
 return ep.mss,err
}

func prepareOriginalEndpointBudget(c config,device int,ipv6 bool)(originalServerEndpoint,error){
 var ep originalServerEndpoint
 cold,err:=deriveOriginalColdBudget(ipv6,realityfront.V4ColdMTUBudgetInput{
  ConfiguredOuterIPMTU:uint32(c.outerMTU),PhysicalOuterIPMTU:uint32(device),
  IPv4HeaderBytes:20,TCPDataHeaderBytes:20,Mode:0,
 })
 if err!=nil{return ep,err}
 ep.mss=uint16(cold.LocalSYNAdvertisedMSS)
 ep.recordLimit,ep.innerMTU,err=deriveOuterMTUBudget(c.outerMTU,device,ep.mss,0,c.fecMode,c.gameLanes!=0,ipv6,c.gameFecEnabled)
 if err!=nil{return ep,err}
 if ipv6{err=faketcp.SetPublicIPv6AdvertisedMSS(ep.mss)}else{err=faketcp.SetPublicV4AdvertisedMSS(ep.mss)}
 return ep,err
}
// The authenticated-MTU callback must use the SAME cold kernel path budget
// as the SYN/record offer. Reading only iface.MTU would discard a stricter
// destination-route MTU and break source-locked path handover.
func originalNativeDeviceMTU(c config,interfaceMTU int)(int,error){
    minOuter:=576
    if configOuterIPv6(c){minOuter=1280}
    if interfaceMTU<minOuter||interfaceMTU>65535{
        return 0,fmt.Errorf("invalid kernel interface MTU")
    }
    if c.underlayBudgetMTU==0{return interfaceMTU,nil}
    if c.underlayBudgetMTU<minOuter||c.underlayBudgetMTU>65535{
        return 0,fmt.Errorf("invalid kernel-selected path MTU")
    }
    return min(interfaceMTU,c.underlayBudgetMTU),nil
}
// Called with authenticated record limits before Rust begins reading TUN.
// Multiple Game lanes can only lower the shared TUN MTU. No per-packet work.
func configureTunnelMTU(c config,tun *ownedTun)func(uint16,uint16,uint16)error{
    return func(peerMSS,clientLimit,serverLimit uint16)error{
        iface,err:=net.InterfaceByName(c.rawInterface)
        if err!=nil{return err}
        limit:=min(clientLimit,serverLimit)
        if limit==0{return fmt.Errorf("missing authenticated record limit")}
        deviceMTU,err:=originalNativeDeviceMTU(c,iface.MTU)
        if err!=nil{return err}
        ipv6:=configOuterIPv6(c)
        wire,inner,err:=deriveOuterMTUBudget(c.outerMTU,deviceMTU,peerMSS,limit,c.fecMode,c.gameLanes!=0,ipv6,c.gameFecEnabled)
        if err!=nil{return err}
        if inner!=tun.mtu {
            if err=runIP("link","set","dev",tun.name,"mtu",strconv.Itoa(inner));err!=nil{return err}
        }
        applied,err:=readOwnedTunMTU(tun.name)
        if err!=nil{return err}
        if applied!=inner{return fmt.Errorf("owned TUN OS-applied MTU mismatch requested=%d actual=%d",inner,applied)}
        tun.mtu=applied
        cold,err:=deriveOriginalColdBudget(ipv6,realityfront.V4ColdMTUBudgetInput{
            ConfiguredOuterIPMTU:uint32(c.outerMTU),PhysicalOuterIPMTU:uint32(deviceMTU),
            IPv4HeaderBytes:20,TCPDataHeaderBytes:20,Mode:0,
        })
        if err!=nil{return err}
        log.Printf("V4_PUBLIC_MTU role=%s mtu_budget_version=3 outer_config=%d interface=%d advertised_mss=%d peer_mss=%d local_record_cap=%d peer_record_cap=%d record_wire=%d tun_mtu=%d fec=%s lanes=%d path_budget_mtu=%d",
            c.role,c.outerMTU,iface.MTU,cold.LocalSYNAdvertisedMSS,peerMSS,
            c.recordLimit,limit,wire,tun.mtu,c.fecMode,c.gameLanes,deviceMTU)
        return nil
    }
}

// Account selection happens only after the original marker and genuine TLS
// protected request. Never derive a public pre-TLS verifier from a password.
func originalV4CredentialCheck(c config)func(string,string)bool{
    if len(c.users)==0{return nil}
    return func(username,password string)bool{
        secret,ok:=c.users[username]
        return ok&&subtle.ConstantTimeCompare([]byte(secret),[]byte(password))==1
    }
}
func originalV4AutomaticLease(reg *logicaltunnel.LeaseRegistry,c config)func(realityfront.AdmissionRequest)(string,error){
    if reg==nil{return nil}
    tun,tunErr:=netip.ParsePrefix(c.tunCIDR)
    fixedSpace:=netip.MustParsePrefix("10.67.0.0/16")
    poolSpace:=netip.MustParsePrefix("10.66.0.0/16")
    reserved:=make(map[netip.Addr]automaticClientKey,len(c.manualClientLeases4)+len(c.autoClientReservations)+1)
    for _,raw:=range c.manualClientLeases4 {
        if p,err:=netip.ParsePrefix(raw);err==nil{reserved[p.Addr()]=automaticClientKey{}}
    }
    if c.manualClientLease4.IsValid(){reserved[c.manualClientLease4.Addr()]=automaticClientKey{}}
    for owner,p:=range c.autoClientReservations{reserved[p.Addr()]=owner}
    return func(req realityfront.AdmissionRequest)(string,error){
        if err:=originalV4VerifiedAutoTunnelAfterAuth(req);err!=nil{return "",err}
        id:=logicaltunnel.TunnelID([16]byte(req.TunnelID))
        device:=logicaltunnel.InstallationID([16]byte(req.InstallationID))
        wanted:=req.RequestedLease4
        if wanted.IsValid(){
            if tunErr!=nil||!fixedSpace.Contains(wanted)||!isRequestedPrivateIPv4(wanted)||
                !tun.Contains(wanted)||wanted==tun.Addr()||
                !c.leasePool.IsValid()||c.leasePool.Bits()<16||!poolSpace.Contains(c.leasePool.Masked().Addr()){
                return "",fmt.Errorf("requested IPv4 requires an available 10.67 host on the server TUN and a configured 10.66 pool")
            }
            key:=automaticClientKey{username:req.Username,installation:[16]byte(device)}
            if owner,taken:=reserved[wanted];taken&&owner!=key{return "",logicaltunnel.ErrLeaseAddressInUse}
        }
        lease,e:=reg.AcquireRequested(req.Username,device,id,wanted,req.LeaseEpoch)
        if e!=nil{return "",e}
        return lease.Config.Address4,nil
    }
}
// The Linux kernel must confirm the exact authenticated /32 before Rust can
// read or write the TUN. No user-controlled inner-MTU setting is introduced.
func readOwnedTunIPv4(name string)(netip.Prefix,error){
    if runtime.GOOS=="android"{return androidReadOwnedTunIPv4(name)}
    data,err:=exec.Command("ip","-j","addr","show","dev",name).CombinedOutput()
    if err!=nil{return netip.Prefix{},fmt.Errorf("owned TUN IP readback: %w %s",err,data)}
    var links []struct{
        IfName string `json:"ifname"`
        IfIndex int `json:"ifindex"`
        AddrInfo []struct{
            Family string `json:"family"`
            Local string `json:"local"`
            PrefixLen int `json:"prefixlen"`
        } `json:"addr_info"`
    }
    if err:=json.Unmarshal(data,&links);err!=nil{return netip.Prefix{},err}
    if len(links)!=1||links[0].IfName!=name||links[0].IfIndex<=0{
        return netip.Prefix{},fmt.Errorf("owned TUN IP device identity mismatch")
    }
    var address netip.Prefix
    for _,item:=range links[0].AddrInfo{
        if item.Family!="inet"{continue}
        ip,e:=netip.ParseAddr(item.Local)
        if e!=nil||!ip.Is4()||item.PrefixLen!=32||address.IsValid(){
            return netip.Prefix{},fmt.Errorf("owned TUN IPv4 address set invalid")
        }
        address=netip.PrefixFrom(ip,32)
    }
    if !address.IsValid(){return netip.Prefix{},fmt.Errorf("owned TUN lacks IPv4")}
    return address,nil
}
func checkExpectedClientLeaseBeforeOS(expected, actual netip.Addr)error{
    if err:=expectedClientLease4Matches(expected,actual);err!=nil{
        androidStartupLog("client","EXPECTED_LEASE4_MISMATCH","")
        return err
    }
    return nil
}
func configureAuthenticatedClientIPv4(tun *ownedTun,expected netip.Addr)func(string)error{
    return func(lease string)error{
        prefix,err:=netip.ParsePrefix(lease)
        if err!=nil||!prefix.Addr().Is4()||prefix.Bits()!=32||
           prefix.Addr().IsUnspecified()||prefix.Addr().IsMulticast(){
            return fmt.Errorf("invalid authenticated IPv4 lease")
        }
        if os.Getenv("WBD_PRIVATE_PEER_TCP")=="1"&&!privatePeerPrefix.Contains(prefix.Addr()){
            return fmt.Errorf("private-peer-tcp needs an authenticated address inside 10.66.0.0/15")
        }
        if err:=checkExpectedClientLeaseBeforeOS(expected,prefix.Addr());err!=nil{return err}
        desired:=prefix.String()
        if tun.cidr!=desired{
            if err:=runIP("addr","add",desired,"dev",tun.name);err!=nil{return err}
            if err:=runIP("addr","del",tun.cidr,"dev",tun.name);err!=nil{return err}
        }
        actual,err:=readOwnedTunIPv4(tun.name)
        if err!=nil{return err}
        if actual!=prefix{return fmt.Errorf("client authenticated IPv4 OS readback mismatch")}
        tun.cidr=desired
        tun.authenticatedIPv4.markVerified()
        log.Printf("V4_PUBLIC_LEASE_APPLIED role=client source=original_authenticated_TLS os_readback=%s",desired)
        return nil
    }
}

// Two-phase original M4 handoff: local protected TLS/Rust start is NOT
// a remote native Commit. Require this exact candidate's authenticated
// M4 reverse IPv4 TUN delivery, OR a verified canonical native Normal/Game
// Health kind0 cold Commit receipt sent only after the server's whole
// authenticated M4 group has installed. No synthetic TCP ACK, TLS local
// READY, Go packet pump or new steady-state control wire is evidence.
// A failed server M4 leaves A intact; no Go DATA copies, new control wire,
// unauthenticated timer ownership or unbounded overlap is authorized.
func waitOriginalNativeM4PeerProof(
    ctx context.Context,pulse func()(realityfront.V4PublicLoopPulse,error),
    promote func()error,max time.Duration,
)error{
    if ctx==nil||pulse==nil||promote==nil||max<=0{
        return fmt.Errorf("invalid original authenticated M4 proof barrier")
    }
    timer:=time.NewTimer(max)
    ticker:=time.NewTicker(25*time.Millisecond)
    defer timer.Stop()
    defer ticker.Stop()
    for{
        status,err:=pulse()
        if err!=nil{return fmt.Errorf("native peer M4 evidence: %w",err)}
        if status.AuthenticatedPeerDead{
            return fmt.Errorf("candidate native authenticated peer terminal before M4 proof")
        }
        if status.RxRecords>0||status.AuthenticatedPeerControl{
            return promote()
        }
        select{
        case <-ctx.Done():return ctx.Err()
        case <-timer.C:
            return fmt.Errorf("remote M4 unproved: no authenticated reverse IPv4 or server M4 commit control before cold overlap deadline")
        case <-ticker.C:
        }
    }
}

// Server B may not steal A's downlink from local TLS/native START alone.
// Unlike the client proof barrier, ordinary B uplink records are NOT enough:
// only its authenticated native client Health kind0, sent after B's RAW RX
// socket and worker start, proves the new remote receiver is present.
func waitOriginalNativeServerClientM4Ready(
    ctx context.Context,pulse func()(realityfront.V4PublicLoopPulse,error),
    promote func()error,max time.Duration,
)error{
    if ctx==nil||pulse==nil||promote==nil||max<=0{
        return fmt.Errorf("invalid original server client-native M4 readiness barrier")
    }
    timer:=time.NewTimer(max)
    ticker:=time.NewTicker(25*time.Millisecond)
    defer timer.Stop()
    defer ticker.Stop()
    for{
        status,err:=pulse()
        if err!=nil{return fmt.Errorf("new client M4 readiness evidence: %w",err)}
        if status.AuthenticatedPeerDead{
            return fmt.Errorf("candidate client native terminal before cold readiness")
        }
        if status.AuthenticatedPeerControl{
            return promote()
        }
        select{
        case <-ctx.Done():return ctx.Err()
        case <-timer.C:
            return fmt.Errorf("client B native M4 receiver not proven before bounded overlap deadline")
        case <-ticker.C:
        }
    }
}

func runClient(ctx context.Context,c config,ifindex uint32,tun *ownedTun,
    raw faketcp.ColdRawEndpoint,emit faketcp.SegmentEmitter,coldReauth bool,
    connected *bool,ready ...chan<- struct{})(retErr error){
    virtual:=c.virtualClient!=nil
    if virtual&&(c.systemVPN.enabled()||c.rawInterface!=""||ifindex!=0||!c.localIP.Is4()||!c.peerIP.Is4()||!c.autoIP||!c.tlsVerifyServer||c.fecMode!=realityfront.FecV2Off||c.recordCipher!=realityfront.CipherChaCha||c.gameLanes!=0){return realityfront.ErrAdmissionUnsupported}
    if !virtual {
        dropRST,err:=prepareAndroidCarrierRST(c,c.localPort)
        if err!=nil{return err}
        if dropRST!=nil{defer func(){retErr=errors.Join(retErr,dropRST())}()}
    }
    flow:=c.originalClientFlow(c.localPort)
    isn,err:=originalRandomISN()
    if err!=nil{return err}
    var cold6 *faketcp.IPv6ColdObservation
    if runtime.GOOS=="android"&&flow.IsIPv6(){
        cold6=faketcp.StartIPv6ColdObservation(ifindex,flow)
        cold6.AttachIPv6ColdReceive(raw)
        defer cold6.Close()
        emit=cold6.ObserveEmitter(emit)
    }
    assoc,err:=faketcp.NewClientAssociation(flow,isn,time.Second,emit)
    if err!=nil{return err}
    defer assoc.Close()
    errs:=make(chan error,1)
    var handoffCommitted atomic.Bool
    var goPostHandoffDataCopies atomic.Uint64
    var virtualCarrier *realityfront.V4VirtualClientCarrier
    if virtual {
        virtualCarrier,err=c.virtualClient.startColdReader(ctx,assoc,flow,errs)
        if err!=nil{return err}
    }else{go func(){
        notePeer := runtime.GOOS=="android" && flow.IsIPv6()
        for {
            seg,_,readErr:=raw.ReadSegment()
            if readErr!=nil{
                select{case <-ctx.Done():return;default:}
                select{case errs<-readErr:default:}
                return
            }
            if !flow.MatchesInbound(seg){continue}
            if notePeer {
                notePeer=false
                if seg.Flags&faketcp.FlagRST!=0 {androidStartupLog("client","COLD_UNAUTH_RST_RX","")}
                androidStartupLog("client","COLD_IPV6_PATH","PEER_SEGMENT")
            }
            if seg.Flags&(faketcp.FlagSYN|faketcp.FlagACK)==(faketcp.FlagSYN|faketcp.FlagACK){
                if !validOriginalPeerMSS(seg){
                    if flow.IsIPv6(){androidStartupLog("client","COLD_IPV6_PATH","INVALID_MSS")}
                    select{case errs<-fmt.Errorf("invalid current V4 peer SYNACK MSS %d",seg.MSS):default:}
                    return
                }
                log.Printf("V4_PUBLIC_ACTUAL_PEER_SYNACK_MSS_V1 side=client peer_advertised_mss=%d",seg.MSS)
            }
            if assoc.State()!=faketcp.ClientAssociationDetached{
                e:=assoc.HandleSegment(seg,time.Now())
                if !errors.Is(e,faketcp.ErrClientDetached){
                    if e!=nil&&!(errors.Is(e,faketcp.ErrClientHandshake)&&
                        assoc.State()==faketcp.ClientAssociationSYNSent){
                        select{case errs<-e:default:}
                    }
                    continue
                }
            }
            if handled,_:=assoc.RepeatGameColdFinalACK(&seg);handled{continue}
            if handoffCommitted.Load()&&len(seg.Payload)!=0{
                goPostHandoffDataCopies.Add(1)
            }
        }
    }()}
    coldSynStart:=time.Now()
    if coldReauth{log.Printf("V4_PUBLIC_COLD_STAGE role=client stage=syn_start unix_ms=%d",coldSynStart.UnixMilli())}
    err=assoc.Start(coldSynStart)
    if runtime.GOOS=="android"{
        if err==nil{
            androidStartupLog("client","COLD_SYN_TX_OK","")
        }else{
            class:="other"
            switch {
            case errors.Is(err,syscall.EPERM),errors.Is(err,syscall.EACCES): class="permission_denied"
            case errors.Is(err,syscall.ENETUNREACH),errors.Is(err,syscall.EHOSTUNREACH): class="network_unreachable"
            case errors.Is(err,syscall.EINVAL): class="invalid_argument"
            case errors.Is(err,syscall.EADDRNOTAVAIL): class="source_unavailable"
            case errors.Is(err,syscall.ENOBUFS): class="buffer_pressure"
            }
            androidStartupLog("client","COLD_SYN_TX_FAILED",class)
        }
    }
    if err!=nil{
        if cold6!=nil{cold6.Finish("send_error")}
        return err
    }
    synCtx,cancelSYN:=context.WithTimeout(ctx,20*time.Second)
    defer cancelSYN()
    // A first SYN may precede server AF_PACKET bind just as a post-dead
    // SYN can. Drive the SAME original bounded FakeTCP RTO/MaxSYNRetries
    // at initial connect and cold reauth. Association freezes local MSS at
    // creation; retries cannot change SYN TCP options or skip TLS admission.
    err=waitForOriginalColdSYN(synCtx,assoc)
    cancelSYN()
    if cold6!=nil{
        outcome:="established"
        if ctx.Err()!=nil{outcome="stopped"}else if err!=nil{outcome="not_established"}
        cold6.Finish(outcome)
    }
    if err!=nil{
        if runtime.GOOS=="android" && flow.IsIPv6() && ctx.Err()==nil{
            androidStartupLog("client","COLD_IPV6_PATH","NO_ESTABLISH")
        }
        return err
    }
    androidStartupLog("client","ORIGINAL_ASSOC_ESTABLISHED","")
    // SYN loss must not consume the following independent TLS deadline.
    tlsBudget:=15*time.Second
    dialBudget:=20*time.Second
    if coldReauth{tlsBudget=30*time.Second;dialBudget=35*time.Second}
    dialCtx,cancel:=context.WithTimeout(ctx,dialBudget)
    defer cancel()
    if coldReauth{log.Printf("V4_PUBLIC_COLD_STAGE role=client stage=syn_established unix_ms=%d elapsed_ms=%d",time.Now().UnixMilli(),time.Since(coldSynStart).Milliseconds())}
    var policy realityfront.AdmissionPolicy
    switch c.fecMode{
    case realityfront.FecV2Fixed:
        policy,err=realityfront.PolicyForClientWithInitialAndCipher(1,"fixed",4,4,20,c.recordCipher)
    case realityfront.FecV2Auto:
        policy,err=realityfront.PolicyForClientWithInitialAndCipher(1,"auto",0,4,20,c.recordCipher)
    default:
        policy,err=realityfront.PolicyForClientWithInitialAndCipher(1,"off",0,4,20,c.recordCipher)
    }
    if err!=nil{return err}
    var applyLease func(string)error
    if !c.systemVPN.enabled()&&!virtual{applyLease=configureAuthenticatedClientIPv4(tun,c.expectedLease4)}
    if c.leaseMustStay{
        // New owner must retain the same verified /32 until OLD native
        // Stop; server restart that issues another address must report a
        // real reconfiguration need instead of silently changing live TCP.
        applyLease=func(lease string)error{
            if tun.cidr!=lease{
                return fmt.Errorf("new path authenticated lease differs from active OS tunnel address")
            }
            return configureAuthenticatedClientIPv4(tun,c.expectedLease4)(lease)
        }
    }
    stage:=c.androidRoot.postAuthTrace()
    if c.systemVPN.enabled()||virtual{stage=emitAndroidProductPostAuth}
    nativeConfig:=realityfront.V4LinuxClientProductConfig{
        PostAuthTrace:stage,QoS:c.qos,
        HealthKeepaliveMinSeconds:uint32(c.keepaliveMin), HealthKeepaliveMaxSeconds:uint32(c.keepaliveMax),
        NetworkInterface:c.rawInterface,NetworkIfIndex:ifindex,
        FECMode:c.fecMode,FECProfile:c.fecProfile,DisableOuterRepair:c.disableOuterRepair,
        StartupPaddingMode:c.startupPaddingMode,OuterIPMTU:c.outerMTU,
    }
    if virtual {
        nativeConfig.VirtualCarrier=virtualCarrier
        nativeConfig.AcquireAuthenticatedTun=c.virtualClient.acquire
        nativeConfig.CleanupOwnedNetwork=c.virtualClient.cleanup
    }else if c.systemVPN.enabled(){
        nativeConfig.AcquireAuthenticatedTun=func(ctx context.Context,lease string,mss,clientLimit,serverLimit uint16)(*os.File,string,error){
            var e error
            tun,e=acquireSystemVPN(c,ctx,lease,mss,clientLimit,serverLimit)
            if e!=nil{return nil,"",e}
            return tun.f,tun.name,nil
        }
        nativeConfig.CleanupOwnedNetwork=func()error{
            if tun==nil{return nil}
            return tun.Close()
        }
    }else{
        nativeConfig.Tun=tun.f
        nativeConfig.TunName=c.tunName
        nativeConfig.SharedTun=c.sharedTun
        nativeConfig.CleanupOwnedNetwork=productNativeCleanup(c,tun)
        nativeConfig.ConfigureTunnelMTU=configureTunnelMTU(c,tun)
        nativeConfig.ConfigureLeaseIPv4=applyLease
    }
    var stopColdRTO func()(uint64,error)
    if virtual {
        stopColdRTO=driveOriginalClientColdBootstrapRTO(dialCtx,assoc)
        nativeConfig.VirtualStopColdRTO=func()error{_,e:=stopColdRTO();return e}
    }
    native,err:=realityfront.NewV4LinuxClientProduct(nativeConfig)
    if err!=nil{if stopColdRTO!=nil{_,e:=stopColdRTO();err=errors.Join(err,e)};return err}
    cfg:=realityfront.ClientAdmissionConfig{
        TLS:realityfront.ClientConfig{ServerName:c.serverName,RouteKey:c.routeKey,VerifyServer:c.tlsVerifyServer,RootCAs:c.tlsRoots,Timeout:tlsBudget},
        Username:c.username,Password:c.password,TunnelID:c.tunnel[:],
        AutoLease:c.autoIP,InstallationID:c.installation[:],RequestedLease4:c.requestedLease4,
        ClientLimit:c.recordLimit,DesiredLanes:1,LaneID:1,Policy:policy,
    }
    nativeAdmissionStart:=time.Now()
    if stopColdRTO==nil{stopColdRTO=driveOriginalClientColdBootstrapRTO(dialCtx,assoc)}
    _,err=native.ConnectAuthenticatedPeer(dialCtx,assoc,cfg)
    if err!=nil{androidStartupLog("client","ADMISSION_RETURNED",nativeColdFailureClass(err))}
    endRTO:=stage.Begin("COLD_RTO_STOP")
    resent,retryErr:=stopColdRTO()
    endRTO(retryErr)
    if resent>0{
        log.Printf("V4_PUBLIC_FAKETCP_CLIENT_COLD_DATA_RTO role=client mode=%s actual_original_retransmissions=%d post_detach=0",
            c.fecMode,resent)
    }
    if err!=nil||retryErr!=nil{
        // Failed cold admission still owns a constructed native product.
        // It must release its loans/socket/generation before a new attempt.
        return errors.Join(err,retryErr,originalNativeStopReceipt(native.Close()))
    }
    // Existing client product returns only after authenticated TLS detach,
    // exact Rust M4 RX attachment and native loop start.
    if err=stage.Run("DATA_HANDOFF",func()error{
        if assoc.State()!=faketcp.ClientAssociationDetached{
            return fmt.Errorf("Normal client Rust M4 started without FakeTCP detach")
        }
        if virtual {
            if e:=virtualCarrier.StartLateGuard(ctx,assoc,startOriginalDetachedTLSFinalACK);e!=nil{return e}
            handoffCommitted.Store(true)
            return nil
        }
        if e:=retireOriginalClientColdRX(c,raw,flow);e!=nil{
            return fmt.Errorf("Normal client receive ownership handoff: %w",e)
        }
        handoffCommitted.Store(true)
        repeatOriginalDetachedTLSFinalACK(ctx,assoc)
        return nil
    });err!=nil{return errors.Join(err,originalNativeStopReceipt(native.Close()))}
    if c.rotationGeneration>1&&c.sharedTun!=nil{
        // The Rust candidate is ready to receive real M4 data but does
        // NOT own the default TUN route yet. The currently working A keeps
        // forwarding until native B proves the peer actually committed B.
        // A timeout closes only B and preserves A's exact old mapping.
        err=stage.Run("REMOTE_PROOF",func()error{
            return waitOriginalNativeM4PeerProof(ctx,native.OriginalLoopPulse,
                native.PromoteNormalAfterAuthenticatedPeerRx,30*time.Second)
        })
        if err!=nil{
            log.Printf("V4_PUBLIC_NORMAL_REMOTE_M4_UNPROVEN role=client generation=%d client_port=%d old_tun_route_preserved=1",
                c.rotationGeneration,c.localPort)
            return errors.Join(err,originalNativeStopReceipt(native.Close()))
        }
        log.Printf("V4_PUBLIC_NORMAL_REMOTE_M4_PROVEN role=client generation=%d client_port=%d native_authenticated_control_or_ipv4=1 tun_route_promoted=1",
            c.rotationGeneration,c.localPort)
    }
    if !c.systemVPN.enabled()&&!virtual{
        if err:=activateAndroidRootRoute(c,tun,ifindex);err!=nil{return errors.Join(err,originalNativeStopReceipt(native.Close()))}
    }
    if coldReauth{log.Printf("V4_PUBLIC_COLD_STAGE role=client stage=native_ready unix_ms=%d elapsed_ms=%d",time.Now().UnixMilli(),time.Since(nativeAdmissionStart).Milliseconds())}
    if virtual{log.Printf("V4_PUBLIC_GO_RX_HANDOFF role=client mode=%s virtual_cold_joined=1 rust_ready=1",c.fecMode)}else{log.Printf("V4_PUBLIC_GO_RX_HANDOFF role=client mode=%s filtered=1 rust_ready=1 original_send_fd_open=1",c.fecMode)}
    *connected=true
    log.Printf("V4_PUBLIC_RECORD_CIPHER role=client cipher=%d suite=%s authenticated_TLS=1",c.recordCipher,recordCipherLogName(c.recordCipher))
    if virtual{log.Printf("V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client Rust_owner=active real_virtual_tun=1")}else{log.Printf("V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client Rust_owner=active real_raw_tun=1")}
    if len(ready)>0&&ready[0]!=nil{
        // The only valid promotion point is after protected original TLS,
        // native Rust M4, DATA handoff filter and OS config/readback.
        select{case ready[0]<-struct{}{}:default:}
    }
    startV3ProductTimeline(ctx,"client",native.OriginalLoopPulse,native.OriginalOuterCounters)
    // Rust authenticates dead90. Observe one low-frequency terminal flag in
    // ALL Normal modes; neither ACK nor local driver errors may reauthorize TLS.
    var notifyPreDead chan<- struct{}
    if len(ready)>1{notifyPreDead=ready[1]}
    pulse:=native.OriginalLoopPulse
    if runtime.GOOS=="android"{
        // Piggyback on Health. No extra poll, packet work, or disk sampling.
        var samples uint64
        pulse=func()(realityfront.V4PublicLoopPulse,error){
            stats,e:=native.OriginalLoopPulse()
            if e==nil{
                if samples%5==0{
                    log.Printf("V4_PUBLIC_ANDROID_LIVE normal tx=%d rx=%d",stats.TxRecords,stats.RxRecords)
                }
                samples++
            }
            return stats,e
        }
    }
    err=monitorPublicNativePeer(ctx,errs,
        func()bool{return handoffCommitted.Load()},
        pulse,notifyPreDead)
    log.Printf("V4_PUBLIC_GO_RX_POST_HANDOFF role=client mode=%s go_data_full_copies=%d",c.fecMode,goPostHandoffDataCopies.Load())
    m,n,b,e:=native.OriginalNormalStartupPaddingCounters()
    logNormalStartupPadding("client",c.fecMode!=realityfront.FecV2Off,m,n,b,e)
    counters,countErr:=native.OriginalOuterCounters()
    logAuthenticOuter("client",counters,countErr)
    cpu,cpuErr:=native.OriginalWorkerCPU()
    if cpuErr==nil {
        log.Printf("V4_PUBLIC_WORKER_CPU role=client rx_thread_cpu_ns=%d tx_thread_cpu_ns=%d",cpu.RxNs,cpu.TxNs)
    }else{
        log.Printf("V4_PUBLIC_WORKER_CPU_UNAVAILABLE role=client reason=%v",cpuErr)
    }
    if c.fecMode!=realityfront.FecV2Off {
        tx,txErr:=native.OriginalFecTxSnapshot()
        logAuthenticFecTx("client",tx,txErr)
        fail,failErr:=native.OriginalFecTxFailures()
        logAuthenticFecFailures("client",fail,failErr)
        actual,e:=native.OriginalFECReadback()
        if e!=nil {log.Printf("V4_PUBLIC_FEC2_READBACK_ERROR role=client error=%v",e)}
        if e==nil {log.Printf("V4_PUBLIC_FEC2_READBACK role=client mode=%s requested=%d applied=%d profile=%d pending=%t",actual.Mode,actual.RequestedRevision,actual.AppliedRevision,actual.Profile,actual.Pending)}
            rx,rxErr:=native.OriginalFecRxProof()
            if rxErr==nil {
                log.Printf("V4_PUBLIC_FEC2_RX_PROOF role=client source_seen=%d source_accepted=%d parity_seen=%d parity_accepted=%d systematic_candidate=%d recovered_candidate=%d systematic_tun=%d recovered_tun=%d tun_failed=%d decoder_rejected=%d admission_disabled=%d",
                    rx.SourceSeen,rx.SourceAccepted,rx.ParitySeen,rx.ParityAccepted,rx.SystematicCandidate,rx.RecoveredCandidate,rx.SystematicTun,rx.RecoveredTun,rx.TunFailed,rx.DecoderRejected,rx.AdmissionDisabled)
            }
            stage,stageErr:=native.OriginalFecM1Stage()
            if stageErr==nil {
                log.Printf("V4_PUBLIC_FEC2_M1_STAGE role=client attempted=%d queued=%d not_ready=%d error=%d oversize=%d mode_skipped=%d",
                    stage.Attempted,stage.Queued,stage.NotReady,stage.Error,
                    stage.OversizePrecheck,stage.ModeSkipped)
            }
            ingress,ingressErr:=native.OriginalFecM1Ingress()
            if ingressErr==nil {
                log.Printf("V4_PUBLIC_FEC2_M1_INGRESS role=client read_ipv4=%d small_loaned=%d small_arena_fail=%d jumbo=%d rejected=%d",
                    ingress.ReadIPv4,ingress.SmallLoaned,ingress.SmallArenaFail,
                    ingress.Jumbo,ingress.Rejected)
            }
            ip,ipErr:=native.OriginalFecRxIpClass()
            if ipErr==nil {
                log.Printf("V4_PUBLIC_FEC2_RX_IP_CLASS role=client sys_udp=%d rec_udp=%d sys_tcp=%d rec_tcp=%d other_ip=%d tcp_ack_only=%d tcp_data=%d tcp_other=%d",
                    ip.SystematicUDP,ip.RecoveredUDP,ip.SystematicTCP,ip.RecoveredTCP,
                    ip.OtherIP,ip.TCPAckOnly,ip.TCPData,ip.TCPOther)
            }
            proof,m2err:=native.OriginalFecM2Proof()
            if m2err==nil {
                firstCensored,coverCensored:=0,0
                if proof.FirstCensored{firstCensored=1}
                if proof.CoverageCensored{coverCensored=1}
                log.Printf("V4_PUBLIC_FEC2_M2_PROOF role=client accepted=%d not_sent=%d uncertain=%d unknown_2s=%d unknown_8s=%d covered_2s=%d covered_8s=%d reverse_reports=%d first_censored=%d cover_censored=%d positive_lag_ns=%d positive_samples=%d positive_mean_us=%d positive_mean_known=%t",
                    proof.Accepted,proof.NotSent,proof.Uncertain,proof.Unknown2s,proof.Unknown8s,
                    proof.Covered2s,proof.Covered8s,proof.ReverseReports,firstCensored,coverCensored,
                    proof.PositiveConfirmationLagNs,proof.PositiveConfirmationSamples,
                    proof.PositiveConfirmationMeanUs,proof.PositiveConfirmationMeanKnown)
            }
    }
    closeErr:=originalNativeStopReceipt(native.Close())
    if closeErr==nil{log.Printf("V4_PUBLIC_NATIVE_STOP_DRAINED role=client")}
    if err!=nil{return errors.Join(err,closeErr)}
    return closeErr
}
// Rust native owners have their own 32-lane cap; fake TCP association
// lifetime remains bounded and does not pre-allocate 64 native owners.
// 64 cold slots leave headroom for 32 established WBD lanes, reconnections,
// and up to 8 independently bounded ordinary TLS decoy splices.
const (
    originalV4NativeLaneSlots=32
    originalV4ColdAssociationSlots=64
    originalV4MaxDecoySplices=8
)
func originalV4DecoySlots(c config)chan struct{}{
    if c.decoyTarget==""{return nil}
    return make(chan struct{},originalV4MaxDecoySplices)
}
func originalV4ServerDecoy(c config)*realityfront.FallbackConfig{
    if c.decoyTarget==""{return nil}
    return &realityfront.FallbackConfig{
        Target:c.decoyTarget,ServerName:c.serverName,
        DialTimeout:5*time.Second,SessionTimeout:45*time.Second,MaxBytes:64<<20,
    }
}

func recordCipherLogName(cipher uint8)string{
    switch cipher{
    case realityfront.CipherChaCha:return "chacha20-poly1305"
    case realityfront.CipherAES128:return "aes-128-gcm"
    case realityfront.CipherAES256:return "aes-256-gcm"
    case realityfront.CipherXorObfs:return "xor-obfs"
    }
    return "unknown"
}

func runServer(ctx context.Context,c config,ifindex uint32,tun *ownedTun,
    raw faketcp.ColdRawEndpoint,emit faketcp.SegmentEmitter,
    leases *logicaltunnel.LeaseRegistry,epochs *realityfront.V4EpochStore,
    coldReauth bool,connected *bool)(retErr error){
    if epochs==nil{return realityfront.ErrAdmissionParams}
    if leases!=nil||c.manualClientLease4.IsValid()||len(c.manualClientLeases4)>0{
        return runSharedMultiServer(ctx,c,ifindex,tun,raw,emit,leases,epochs,connected)
    }
    certificate,err:=tls.LoadX509KeyPair(c.tlsCert,c.tlsKey)
    if err!=nil{return err}
    product,err:=realityfront.NewV4LinuxServerProduct(
        realityfront.V4LinuxServerProductConfig{
            Fallback:originalV4ServerDecoy(c),FallbackSlots:originalV4DecoySlots(c),
            Epochs:epochs,NetworkInterface:c.rawInterface,NetworkIfIndex:ifindex,
            Tun:tun.f,TunName:c.tunName,
            CleanupOwnedNetwork:productNativeCleanup(c,tun),
            ConfigureTunnelMTU:configureTunnelMTU(c,tun),
            FECMode:c.fecMode,FECProfile:c.fecProfile,DisableOuterRepair:c.disableOuterRepair,
            StartupPaddingMode:c.startupPaddingMode,OuterIPMTU:c.outerMTU,
            PeerPersona:c.peerPersona,Authenticate:originalV4CredentialCheck(c),
        })
    if err!=nil{return err}
    table,err:=faketcp.NewServerAssociationTable(originalV4ColdAssociationSlots,emit)
    if err!=nil{return err}
    reply:=realityfront.ServerAdmissionConfig{
        TLS:realityfront.ServerConfig{ServerName:c.serverName,RouteKey:c.routeKey,
            TLSConfig:&tls.Config{Certificates:[]tls.Certificate{certificate}},
            Timeout:15*time.Second},
        ExpectedUsername:c.username,ExpectedPassword:c.password,ServerLimit:c.recordLimit,
        AllocateLease:originalV4AutomaticLease(leases,c),
        ValidateRequest:func(req realityfront.AdmissionRequest)error{
            if len(req.TunnelID)!=16||req.DesiredLanes!=1||req.LaneID!=1{
                return realityfront.ErrAdmissionParams
            }
            if req.AutoLease{
                if leases==nil{return realityfront.ErrAdmissionParams}
            }else if c.tunnel==[16]byte{}||string(req.TunnelID)!=string(c.tunnel[:]){
                return realityfront.ErrAdmissionParams
            }
            return nil
        },
    }
    errs:=make(chan error,1)
    admitted:=make(chan struct{},1)
    var handoffCommitted atomic.Bool
    var goPostHandoffDataCopies atomic.Uint64
    var firstColdSYN atomic.Bool
    go func(){
        for {
            seg,_,readErr:=raw.ReadSegment()
            if readErr!=nil{
                select{case <-ctx.Done():return;default:}
                select{case errs<-readErr:default:}
                return
            }
            if seg.DstPort!=c.localPort{continue}
            if faketcp.IsInitialSYN(seg){
                if handoffCommitted.Load(){continue}
                if !validOriginalPeerMSS(seg){
                    select{case errs<-fmt.Errorf("invalid current V4 peer SYN MSS %d",seg.MSS):default:}
                    return
                }
                log.Printf("V4_PUBLIC_ACTUAL_PEER_SYN_MSS_V1 side=server peer_advertised_mss=%d",seg.MSS)
                if coldReauth&&firstColdSYN.CompareAndSwap(false,true){log.Printf("V4_PUBLIC_COLD_STAGE role=server stage=first_syn unix_ms=%d",time.Now().UnixMilli())}
                isn,e:=originalRandomISN()
                if e!=nil{select{case errs<-e:default:};return}
                assoc,e:=table.AddSYN(seg,isn,time.Second)
                if errors.Is(e,faketcp.ErrAssociationExists){continue}
                if e!=nil{select{case errs<-e:default:};return}
                synack,e:=assoc.SYNACKSegment()
                if e==nil{e=emit(synack)}
                if e!=nil{select{case errs<-e:default:};return}
                continue
            }
            assoc,ok:=table.GetSegment(seg)
            if !ok || assoc.State()==faketcp.ServerAssociationClosed{continue}
            if state,exists:=assoc.TransitionState();exists &&
               state==faketcp.TransitionDetached{
                // Only post-Detach ciphertext belongs to Rust. During
                // PREPARED the original TLS protected reply is still an
                // in-flight FakeTCP write: sender ACK/window updates MUST
                // continue. Skipping all non-nil transitions deadlocked the
                // server before it could publish the real Rust owner.
                if handoffCommitted.Load()&&len(seg.Payload)!=0{
                    goPostHandoffDataCopies.Add(1)
                }
                continue
            }
            outcome,e:=assoc.HandleSegment(seg,time.Now())
            if e!=nil{
                if !errors.Is(e,faketcp.ErrHandshakeState){
                    select{case errs<-e:default:}
                }
                continue
            }
            if outcome.AckNeeded{if e=emit(assoc.ACKSegment(outcome.Ack));e!=nil{
                select{case errs<-e:default:};return
            }}
            if assoc.State()==faketcp.ServerAssociationEstablished{
                select{case admitted<-struct{}{}:
                    go func(){
                        nativeAcceptStart:=time.Now()
                        _,e:=product.AcceptAuthenticatedPeer(ctx,assoc,reply)
                        if errors.Is(e,realityfront.ErrV4FallbackHandled)||
                           (c.decoyTarget!=""&&(
                            errors.Is(e,realityfront.ErrNotClientHello)||
                            errors.Is(e,realityfront.ErrMalformedHello)||
                            errors.Is(e,realityfront.ErrUnsupportedHello)||
                            errors.Is(e,io.EOF)||errors.Is(e,io.ErrUnexpectedEOF))) {
                            // One ordinary visitor must not exhaust the singleton
                            // cold candidate slot before a real WBD arrival.
                            select{case <-admitted:default:}
                            return
                        }
                        if e==nil&&ctx.Err()!=nil{e=errors.Join(ctx.Err(),product.Close())}
                        if e==nil{
                            state,exists:=assoc.TransitionState()
                            if !exists||state!=faketcp.TransitionDetached{
                                e=errors.Join(fmt.Errorf("Normal server Rust M4 started without FakeTCP detach"),product.Close())
                            }else{
                                flow:=assoc.Flow()
                                if !c.ownsServerEndpoint(flow){
                                    e=errors.Join(fmt.Errorf("Normal server detached flow scope mismatch"),product.Close())
                                }else if filterErr:=raw.ExcludeDetachedDataSet([]faketcp.DetachedPeer{flow.ClientEndpoint()});filterErr!=nil{
                                    e=errors.Join(fmt.Errorf("Normal server receive ownership handoff: %w",filterErr),product.Close())
                                }
                            }
                        }
                        if e!=nil{
                            select{case errs<-e:default:}
                            return
                        }
                        handoffCommitted.Store(true)
                        if coldReauth{log.Printf("V4_PUBLIC_COLD_STAGE role=server stage=native_ready unix_ms=%d elapsed_ms=%d",time.Now().UnixMilli(),time.Since(nativeAcceptStart).Milliseconds())}
                        log.Printf("V4_PUBLIC_GO_RX_HANDOFF role=server mode=%s filtered=1 rust_ready=1 original_send_fd_open=1",c.fecMode)
                        if mi,miErr:=product.ManagementIdentity();miErr==nil{
                            log.Printf("V4_PUBLIC_RECORD_CIPHER role=server cipher=%d suite=%s authenticated_TLS=1",mi.Cipher,recordCipherLogName(mi.Cipher))
                        }
                        log.Printf("V4_ORIGINAL_GO_SERVER_NATIVE_READY role=server Rust_owner=active real_raw_tun=1")
                        startV3ProductTimeline(ctx,"server",product.OriginalLoopPulse,product.OriginalOuterCounters)
                    }()
                default:}
            }
        }
    }()
    err=monitorPublicNativePeer(ctx,errs,func()bool{return handoffCommitted.Load()},product.OriginalLoopPulse)
    // The public product's authenticated readiness is published atomically
    // by the admission worker; only this caller writes the lifecycle flag.
    *connected=handoffCommitted.Load()
    log.Printf("V4_PUBLIC_GO_RX_POST_HANDOFF role=server mode=%s go_data_full_copies=%d",c.fecMode,goPostHandoffDataCopies.Load())
    if *connected{
        m,n,b,fec,e:=product.OriginalNormalStartupPaddingCounters()
        logNormalStartupPadding("server",fec,m,n,b,e)
        counters,countErr:=product.OriginalOuterCounters()
        logAuthenticOuter("server",counters,countErr)
        cpu,cpuErr:=product.OriginalWorkerCPU()
        if cpuErr==nil {
            log.Printf("V4_PUBLIC_WORKER_CPU role=server rx_thread_cpu_ns=%d tx_thread_cpu_ns=%d",cpu.RxNs,cpu.TxNs)
        }else{
            log.Printf("V4_PUBLIC_WORKER_CPU_UNAVAILABLE role=server reason=%v",cpuErr)
        }
        if c.fecMode!=realityfront.FecV2Off {
            tx,txErr:=product.OriginalFecTxSnapshot()
            logAuthenticFecTx("server",tx,txErr)
            fail,failErr:=product.OriginalFecTxFailures()
            logAuthenticFecFailures("server",fail,failErr)
            actual,e:=product.OriginalFECReadback()
            if e!=nil {log.Printf("V4_PUBLIC_FEC2_READBACK_ERROR role=server error=%v",e)}
            if e==nil {log.Printf("V4_PUBLIC_FEC2_READBACK role=server mode=%s requested=%d applied=%d profile=%d pending=%t",actual.Mode,actual.RequestedRevision,actual.AppliedRevision,actual.Profile,actual.Pending)}
            rx,rxErr:=product.OriginalFecRxProof()
            if rxErr==nil {
                log.Printf("V4_PUBLIC_FEC2_RX_PROOF role=server source_seen=%d source_accepted=%d parity_seen=%d parity_accepted=%d systematic_candidate=%d recovered_candidate=%d systematic_tun=%d recovered_tun=%d tun_failed=%d decoder_rejected=%d admission_disabled=%d",
                    rx.SourceSeen,rx.SourceAccepted,rx.ParitySeen,rx.ParityAccepted,rx.SystematicCandidate,rx.RecoveredCandidate,rx.SystematicTun,rx.RecoveredTun,rx.TunFailed,rx.DecoderRejected,rx.AdmissionDisabled)
            }
            stage,stageErr:=product.OriginalFecM1Stage()
            if stageErr==nil {
                log.Printf("V4_PUBLIC_FEC2_M1_STAGE role=server attempted=%d queued=%d not_ready=%d error=%d oversize=%d mode_skipped=%d",
                    stage.Attempted,stage.Queued,stage.NotReady,stage.Error,
                    stage.OversizePrecheck,stage.ModeSkipped)
            }
            ingress,ingressErr:=product.OriginalFecM1Ingress()
            if ingressErr==nil {
                log.Printf("V4_PUBLIC_FEC2_M1_INGRESS role=server read_ipv4=%d small_loaned=%d small_arena_fail=%d jumbo=%d rejected=%d",
                    ingress.ReadIPv4,ingress.SmallLoaned,ingress.SmallArenaFail,
                    ingress.Jumbo,ingress.Rejected)
            }
            ip,ipErr:=product.OriginalFecRxIpClass()
            if ipErr==nil {
                log.Printf("V4_PUBLIC_FEC2_RX_IP_CLASS role=server sys_udp=%d rec_udp=%d sys_tcp=%d rec_tcp=%d other_ip=%d tcp_ack_only=%d tcp_data=%d tcp_other=%d",
                    ip.SystematicUDP,ip.RecoveredUDP,ip.SystematicTCP,ip.RecoveredTCP,
                    ip.OtherIP,ip.TCPAckOnly,ip.TCPData,ip.TCPOther)
            }
            proof,m2err:=product.OriginalFecM2Proof()
            if m2err==nil {
                firstCensored,coverCensored:=0,0
                if proof.FirstCensored{firstCensored=1}
                if proof.CoverageCensored{coverCensored=1}
                log.Printf("V4_PUBLIC_FEC2_M2_PROOF role=server accepted=%d not_sent=%d uncertain=%d unknown_2s=%d unknown_8s=%d covered_2s=%d covered_8s=%d reverse_reports=%d first_censored=%d cover_censored=%d positive_lag_ns=%d positive_samples=%d positive_mean_us=%d positive_mean_known=%t",
                    proof.Accepted,proof.NotSent,proof.Uncertain,proof.Unknown2s,proof.Unknown8s,
                    proof.Covered2s,proof.Covered8s,proof.ReverseReports,firstCensored,coverCensored,
                    proof.PositiveConfirmationLagNs,proof.PositiveConfirmationSamples,
                    proof.PositiveConfirmationMeanUs,proof.PositiveConfirmationMeanKnown)
            }
        }
        closeErr:=originalNativeStopReceipt(product.Close())
        if closeErr==nil{log.Printf("V4_PUBLIC_NATIVE_STOP_DRAINED role=server")}
        if err!=nil{return errors.Join(err,closeErr)}
        return closeErr
    }
    return err
}


// PLAN028: one real Go FakeTCP server listening port, many independent
// credential-verified device sessions and ONE Rust-owned physical TUN reader.
// No Go steady-state plaintext/record loop is introduced here. Each admitted
// association owns its own original-Go TLS -> Rust AEAD/PN M1/M4 generation.
type originalV4MultiRecord struct {
    managedAt time.Time
    assoc *faketcp.ServerAssociation
    product *realityfront.V4LinuxServerProduct
    lease string // server verified protected TLS /32, never client claimed
    peer faketcp.DetachedPeer
    ready bool
    stopping bool
    retireAt time.Time // original authenticated predecessor grace
}
// Validate a nonzero per-user tunnel ID only after the ORIGINAL protected
// credential authentication, never from pre-TLS address or packet fields.
// Legacy singleton remains exact-ID bound.
// The username+nonzero persistent installation determines an auto tunnel ID,
// never an unauthenticated packet address or caller-chosen manual ID.
func originalV4VerifiedAutoTunnelAfterAuth(req realityfront.AdmissionRequest)error{
 if !req.AutoLease||req.Username==""||len(req.TunnelID)!=16||len(req.InstallationID)!=16{return realityfront.ErrAdmissionParams}
 var install logicaltunnel.InstallationID
 copy(install[:],req.InstallationID)
 if install==[16]byte{}{return realityfront.ErrAdmissionParams}
 id:=logicaltunnel.DerivedTunnelID(req.Username,install)
 if string(req.TunnelID)!=string(id[:]){return realityfront.ErrAdmissionParams}
 return nil
}
func originalV4SharedLeaseRequestAfterAuth(c config,req realityfront.AdmissionRequest,hasPool bool)error{
 if hasPool&&req.AutoLease{return originalV4VerifiedAutoTunnelAfterAuth(req)}
 return originalV4ManualAccountTunnelAfterAuth(c,req)
}
func originalV4ManualAccountTunnelAfterAuth(c config,req realityfront.AdmissionRequest)error{
    // Only a credential-bound roster may assign an existing protected auto
    // lease; a legacy singleton manual /32 still rejects auto admission.
    if len(req.TunnelID)!=16||(req.AutoLease&&len(c.manualClientLeases4)==0){return realityfront.ErrAdmissionParams}
    if len(c.manualClientLeases4)==0{
        if string(req.TunnelID)!=string(c.tunnel[:]){return realityfront.ErrAdmissionParams}
        return nil
    }
    if _,ok:=c.manualClientLeases4[req.Username];!ok{return realityfront.ErrAdmissionParams}
    if req.AutoLease{
        if err:=originalV4VerifiedAutoTunnelAfterAuth(req);err!=nil{return err}
    }
    nonzero:=false
    for _,b:=range req.TunnelID{if b!=0{nonzero=true;break}}
    if !nonzero{return realityfront.ErrAdmissionParams}
    return nil
}
func runSharedMultiServer(
    ctx context.Context,c config,ifindex uint32,tun *ownedTun,
    raw faketcp.ColdRawEndpoint,emit faketcp.SegmentEmitter,
    leases *logicaltunnel.LeaseRegistry,epochs *realityfront.V4EpochStore,
    connected *bool,
)(retErr error){
    if epochs==nil||connected==nil||
        (leases==nil&&!c.manualClientLease4.IsValid()&&len(c.manualClientLeases4)==0)||
        (c.manualClientLease4.IsValid()&&(leases!=nil||len(c.manualClientLeases4)>0)){
        return realityfront.ErrAdmissionParams
    }
    trustedManualLease:=""
    if c.manualClientLease4.IsValid(){trustedManualLease=c.manualClientLease4.String()}
    certificate,err:=tls.LoadX509KeyPair(c.tlsCert,c.tlsKey)
    if err!=nil{return err}
    shared,err:=realityfront.NewV4LinuxSharedTun(tun.f,c.tunName)
    if err!=nil{return err}
    decoySlots:=originalV4DecoySlots(c)
    table,err:=faketcp.NewServerAssociationTable(originalV4ColdAssociationSlots,emit)
    if err!=nil{
        _=shared.Close()
        return err
    }
    runCtx,cancel:=context.WithCancel(ctx)
    var mu sync.Mutex
    records:=make(map[*faketcp.ServerAssociation]*originalV4MultiRecord,32)
    detached:=make(map[*faketcp.ServerAssociation]faketcp.DetachedPeer,32)
    stopping:=false
    var admitted sync.WaitGroup
    var ever atomic.Bool
    transportErr:=make(chan error,1)
    // Original Go TLS protected credentials and automatic lease allocation
    // are shared policy, while each p has a different immutable cold epoch.
    reply:=realityfront.ServerAdmissionConfig{
        TLS:realityfront.ServerConfig{ServerName:c.serverName,RouteKey:c.routeKey,
            TLSConfig:&tls.Config{Certificates:[]tls.Certificate{certificate}},
            Timeout:15*time.Second},
        ExpectedUsername:c.username,ExpectedPassword:c.password,
        ServerLimit:c.recordLimit,AllocateLease:originalV4AutomaticLease(leases,c),
        ValidateRequest:func(req realityfront.AdmissionRequest)error{
            if len(req.TunnelID)!=16||req.DesiredLanes!=1||req.LaneID!=1{
                return realityfront.ErrAdmissionParams
            }
            if err:=originalV4SharedLeaseRequestAfterAuth(c,req,leases!=nil);err!=nil{return err}
            return nil
        },
    }
    retire:=func(rec *originalV4MultiRecord,reason string)error{
        if rec==nil||rec.product==nil||!rec.ready{return nil}
        // Read the genuine per-owner Rust M2 effective state BEFORE Stop;
        // the shared manual server has no singleton process-wide counters.
        // This is cold Stop only, never a packet path and never CLI intent.
        outer,outerErr:=rec.product.OriginalOuterCounters()
        // Read actual per-session M4 padding before Stop, including Normal
        // owners without a FEC monitor; do not infer copies from CLI intent.
        mode,count,padded,fec,padErr:=rec.product.OriginalNormalStartupPaddingCounters()
        logNormalStartupPadding("server",fec,mode,count,padded,padErr)
        // Read the REAL per-session Rust FEC applied strength before
        // generation-owned Stop; not the server's global CLI default.
        if effective,e:=rec.product.OriginalFECReadback();e==nil{
            log.Printf("V4_PUBLIC_MULTI_NATIVE_FEC_EFFECTIVE role=server mode=%s profile=%d requested=%d applied=%d pending=%t",
                effective.Mode,effective.Profile,effective.RequestedRevision,effective.AppliedRevision,effective.Pending)
        }
        if err:=rec.product.Close();err!=nil{
            return fmt.Errorf("PLAN028 Rust native per-session Stop %s: %w",reason,err)
        }
        mu.Lock()
        delete(detached,rec.assoc)
        delete(records,rec.assoc)
        remaining:=len(detached)
        // A recycled exact tuple needs ClientHello payload after Stop.
        filterErr:=updateOriginalServerDetached(raw,detached)
        mu.Unlock()
        table.Remove(rec.assoc.Flow())
        if filterErr!=nil{return filterErr}
        logAuthenticOuter("server",outer,outerErr)
        log.Printf("V4_PUBLIC_MULTI_NATIVE_STOP_DRAINED reason=%s remaining=%d",
            reason,remaining)
        // Outer counters are diagnostic. Both the original owner and its
        // actual shared-filter removal have already succeeded.
        return nil
    }
    // Close in the invariant order: deny NEW Go admissions, join cold TLS
    // admission goroutines, Stop every committed Rust generation, THEN join
    // the independent native TUN reader; never release the OS TUN first.
    defer func(){
        cancel()
        mu.Lock();stopping=true;mu.Unlock()
        admitted.Wait()
        mu.Lock()
        active:=make([]*originalV4MultiRecord,0,len(records))
        for _,rec:=range records{if rec.ready{active=append(active,rec)}}
        mu.Unlock()
        for _,rec:=range active{
            if err:=retire(rec,"server-close");err!=nil{
                retErr=errors.Join(retErr,err)
            }
        }
        table.Close()
        if err:=shared.Close();err!=nil{
            retErr=errors.Join(retErr,err)
            log.Printf("V4_PUBLIC_SHARED_TUN_STOP_INCOMPLETE error=%v",err)
        }else{
            log.Printf("V4_PUBLIC_SHARED_TUN_STOP_DRAINED role=server")
        }
        *connected=ever.Load()
    }()
    accept:=func(rec *originalV4MultiRecord){
        defer admitted.Done()
        published:=false
        defer func(){
            if !published{
                mu.Lock()
                if !rec.ready{delete(records,rec.assoc)}
                mu.Unlock()
                table.Remove(rec.assoc.Flow())
            }
        }()
        // A shared server may authenticate Windows and independent Linux
        // clients simultaneously. Keep the original wire persona on this
        // single cold association, never reuse a process-wide persona for
        // every Rust RX owner. Unknown SYN remains the explicit CLI default.
        scoped,ok:=originalServerScopedConfig(c,raw,rec.assoc.Flow())
        if !ok{return}
        scopedReply:=reply
        scopedReply.ServerLimit=scoped.recordLimit
        nativePersona,personaKnown:=originalV4ColdAssocPeerPersona(rec.assoc,c.peerPersona)
        cfg:=realityfront.V4LinuxServerProductConfig{
            Fallback:originalV4ServerDecoy(c),FallbackSlots:decoySlots,
            Epochs:epochs,NetworkInterface:c.rawInterface,NetworkIfIndex:ifindex,
            Tun:tun.f,TunName:c.tunName,SharedTun:shared,
            // Only real authenticated auto-lease server sessions reach
            // this path; old manual/standalone duplicate lane stays DENY.
            AllowLaneReplacement:true,
            ManualLease4:trustedManualLease,ManualLeases4:c.manualClientLeases4,
            CleanupOwnedNetwork:productNativeCleanup(c,tun),
            // One authenticated peer cannot mutate a sibling's TUN MTU.
            // The original Rust per-session record/route budgets still apply.
            ConfigureTunnelMTU:nil,
            FECMode:c.fecMode,FECProfile:c.fecProfile,
            // The original TLS policy is this client's owner configuration;
            // server process --mode is not a global FEC admission filter.
            PerClientNormalFEC:true,
            StartupPaddingMode:c.startupPaddingMode,OuterIPMTU:c.outerMTU,
            DisableOuterRepair:c.disableOuterRepair,PeerPersona:nativePersona,
            Authenticate:originalV4CredentialCheck(c),
        }
        p,err:=realityfront.NewV4LinuxServerProduct(cfg)
        if err!=nil{
            log.Printf("V4_PUBLIC_MULTI_ADMISSION_REJECT stage=product")
            return
        }
        mu.Lock();rec.product=p;mu.Unlock()
        sess,err:=p.AcceptAuthenticatedPeer(runCtx,rec.assoc,scopedReply)
        if errors.Is(err,realityfront.ErrV4FallbackHandled){return}
        if err!=nil{
            log.Printf("V4_PUBLIC_MULTI_ADMISSION_REJECT stage=original_tls_or_owner")
            return
        }
        log.Printf("V4_PUBLIC_MULTI_PEER_PERSONA role=server incoming=%d cold_syn_known=%t actual_original_TLS_Rust_M4=1",nativePersona,personaKnown)
        if mi,miErr:=p.ManagementIdentity();miErr==nil{
            log.Printf("V4_PUBLIC_RECORD_CIPHER role=server cipher=%d suite=%s authenticated_TLS=1",mi.Cipher,recordCipherLogName(mi.Cipher))
        }
        lease,err:=sess.AuthenticatedLeaseIPv4()
        if err!=nil||lease==""{
            _=p.Close()
            log.Printf("V4_PUBLIC_MULTI_ADMISSION_REJECT stage=verified_lease")
            return
        }
        state,exists:=rec.assoc.TransitionState()
        flow:=rec.assoc.Flow()
        if !exists||state!=faketcp.TransitionDetached||
           !originalServerFlowOwned(c,raw,flow){
            _=p.Close()
            log.Printf("V4_PUBLIC_MULTI_ADMISSION_REJECT stage=detached_scope")
            return
        }
        peer:=flow.ClientEndpoint()
        mu.Lock()
        if stopping||runCtx.Err()!=nil{
            mu.Unlock()
            _=p.Close()
            return
        }
        detached[rec.assoc]=peer
        if err=updateOriginalServerDetached(raw,detached);err!=nil{
            delete(detached,rec.assoc)
            mu.Unlock()
            _=p.Close()
            log.Printf("V4_PUBLIC_MULTI_ADMISSION_REJECT stage=kernel_filter")
            return
        }
        mu.Unlock()
        // Initial server session publishes its /32 route directly. In an
        // overlap, Rust kept A's exact route: authenticate client B's
        // one-shot cold Health before server B can receive NEW TUN DATA.
        // No registry lock is held across proof polling or native Stop.
        if proofErr:=p.PromoteNormalServerAfterAuthenticatedPeerRx();proofErr!=nil{
            proofErr=waitOriginalNativeServerClientM4Ready(runCtx,
                p.OriginalLoopPulse,p.PromoteNormalServerAfterAuthenticatedPeerRx,
                40*time.Second)
            if proofErr!=nil{
                // Keep detached DATA away from the bootstrap reader until
                // the rejected candidate has actually joined its M4 owner.
                closeErr:=p.Close()
                var restoreErr error
                if closeErr==nil{
                    mu.Lock()
                    delete(detached,rec.assoc)
                    restoreErr=updateOriginalServerDetached(raw,detached)
                    mu.Unlock()
                }
                log.Printf("V4_PUBLIC_MULTI_SERVER_B_CLIENT_UNPROVEN port=%d old_route_preserved=1 reason=%v",
                    flow.ClientPort,proofErr)
                if restoreErr!=nil||closeErr!=nil{
                    select{case transportErr<-errors.Join(restoreErr,closeErr):default:}
                }
                return
            }
            log.Printf("V4_PUBLIC_MULTI_SERVER_B_CLIENT_READY port=%d source=authenticated_client_native_Health old_route_promoted=1",
                flow.ClientPort)
        }
        mu.Lock()
        if stopping||runCtx.Err()!=nil||!originalServerFlowCurrent(raw,flow){
            // Join the exact owner before handing its tuple back to cold.
            mu.Unlock()
            closeErr:=p.Close()
            mu.Lock()
            delete(detached,rec.assoc)
            restoreErr:=updateOriginalServerDetached(raw,detached)
            mu.Unlock()
            if closeErr!=nil||restoreErr!=nil{
                select{case transportErr<-errors.Join(closeErr,restoreErr):default:}
            }
            return
        }
        rec.lease=lease
        rec.peer=peer
        rec.ready=true
        published=true
        for _,sibling:=range records{
            if sibling!=rec&&sibling.ready&&!sibling.stopping&&
               sibling.lease==lease{
                // Match the original mixed-server retirement: B owns NEW
                // TUN dispatch; A can still receive client in-flight DATA
                // until the client has also proved B and during old grace.
                sibling.stopping=true
                grace:=originalLaneRetirementGrace()
                sibling.retireAt=time.Now().Add(grace)
                log.Printf("V4_PUBLIC_MULTI_OLD_RETIRE_SCHEDULED role=server old_client_port=%d new_client_port=%d delay_ms=%d old_rx_alive=1 new_route_active=1",sibling.peer.Port,peer.Port,grace.Milliseconds())
            }
        }
        count:=len(detached)
        mu.Unlock()
        ever.Store(true)
        autoLease:=0
        if leases!=nil{autoLease=1}
        log.Printf("V4_PUBLIC_MULTI_SESSION_READY role=server one_port=%d active_detached_flows=%d auto_lease=%d original_TLS=1 Rust_M4=1",
            c.localPort,count,autoLease)
        if actual,e:=p.OriginalFECReadback();e==nil&&actual.Mode!=realityfront.FecV2Off{
            log.Printf("V4_PUBLIC_FEC2_READBACK role=server mode=%s requested=%d applied=%d profile=%d pending=%t",actual.Mode,actual.RequestedRevision,actual.AppliedRevision,actual.Profile,actual.Pending)
        }
    }
    // Cold FakeTCP slots and Rust native lane slots are separate and bounded.
    // A 32-slot cap is not a claim of 32 long-lived qualified users.
    log.Printf("V4_PUBLIC_MULTI_SERVER_READY role=server port=%d cold_association_slots=%d native_owner_slots=%d shared_rust_tun=1 decoy_max_splices=%d",
        c.localPort,originalV4ColdAssociationSlots,originalV4NativeLaneSlots,cap(decoySlots))
    go func(){
        for {
            seg,_,readErr:=raw.ReadSegment()
            if readErr!=nil{
                if runCtx.Err()!=nil||originalServerColdReadCanceled(ctx,raw,readErr){return}
                select{case transportErr<-readErr:default:}
                return
            }
            if seg.DstPort!=c.localPort{continue}
            if faketcp.IsInitialSYN(seg){
                if !validOriginalPeerMSS(seg){continue}
                isn,e:=originalRandomISN()
                if e!=nil{
                    select{case transportErr<-e:default:}
                    return
                }
                assoc,e:=table.AddSYN(seg,isn,time.Second)
                if errors.Is(e,faketcp.ErrAssociationExists){continue}
                if e!=nil{
                    // One untrusted new SYN cannot evict a live authenticated
                    // generation. Table capacity is bounded and swept.
                    continue
                }
                synack,e:=assoc.SYNACKSegment()
                if e==nil{e=emit(synack)}
                if e!=nil{
                    if errors.Is(e,errOriginalColdAddressGone){table.Remove(assoc.Flow());continue}
                    select{case transportErr<-e:default:}
                    return
                }
                continue
            }
            assoc,ok:=table.GetSegment(seg)
            if !ok||assoc.State()==faketcp.ServerAssociationClosed{continue}
            if state,exists:=assoc.TransitionState();exists&&
               state==faketcp.TransitionDetached{
                // The kernel socket filter already excludes authenticated
                // DATA from Go; ACK, FIN, and new SYN are still visible.
                continue
            }
            outcome,e:=assoc.HandleSegment(seg,time.Now())
            if e!=nil{
                if !errors.Is(e,faketcp.ErrHandshakeState){
                    log.Printf("V4_PUBLIC_MULTI_COLD_SEGMENT_REJECT")
                }
                continue
            }
            if outcome.AckNeeded{
                if e=emit(assoc.ACKSegment(outcome.Ack));e!=nil{
                    if errors.Is(e,errOriginalColdAddressGone){table.Remove(assoc.Flow());continue}
                    select{case transportErr<-e:default:}
                    return
                }
            }
            if assoc.State()!=faketcp.ServerAssociationEstablished{continue}
            mu.Lock()
            if !stopping{
                if _,exists:=records[assoc];!exists{
                    rec:=&originalV4MultiRecord{assoc:assoc}
                    records[assoc]=rec
                    admitted.Add(1)
                    go accept(rec)
                }
            }
            mu.Unlock()
        }
    }()
    ticker:=time.NewTicker(time.Second)
    defer ticker.Stop()
    for {
        select{
        case <-runCtx.Done():
            return nil
        case e:=<-transportErr:
            return e
        case <-ticker.C:
            now:=time.Now()
            if gone:=originalServerRetiredAddresses(raw);len(gone)>0{
                mu.Lock()
                var lost []*originalV4MultiRecord
                for a,rec:=range records{
                    if rec.ready&&gone[originalServerLocalFromFlow(a.Flow())]{
                        rec.stopping=true
                        lost=append(lost,rec)
                    }
                }
                mu.Unlock()
                for _,rec:=range lost{
                    if e:=retire(rec,"outer-local-address-retired");e!=nil{return e}
                }
                releaseOriginalServerRetired(raw,table,gone)
            }
            table.Sweep(now)
            if e:=table.EmitRetransmitDue(now);e!=nil&&!errors.Is(e,errOriginalColdAddressGone){
                return e
            }
            mu.Lock()
            living:=make([]*originalV4MultiRecord,0,len(records))
            expired:=make([]*originalV4MultiRecord,0,1)
            for _,rec:=range records{
                if rec.ready&&!rec.stopping{living=append(living,rec)}
                if rec.ready&&rec.stopping&&!rec.retireAt.IsZero()&&!now.Before(rec.retireAt){
                    rec.retireAt=time.Time{}
                    expired=append(expired,rec)
                }
            }
            mu.Unlock()
            for _,rec:=range expired{
                if e:=retire(rec,"same-protected-normal-grace-expired");e!=nil{return e}
            }
            for _,rec:=range living{
                pulse,e:=rec.product.OriginalLoopPulse()
                if e!=nil{continue}
                if !publicNativeHealthDead(pulse){continue}
                mu.Lock()
                if rec.stopping{mu.Unlock();continue}
                rec.stopping=true
                mu.Unlock()
                if e:=retire(rec,"authenticated-health90");e!=nil{
                    return e
                }
            }
        }
    }
}
