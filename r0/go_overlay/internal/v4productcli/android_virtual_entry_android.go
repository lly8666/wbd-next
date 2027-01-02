//go:build android && cgo && wbd_v4_embedded_go && wbd_virtual_lan_m4_experiment

package v4productcli

import (
 "context"
 "crypto/x509"
 "errors"
 "fmt"
 "log"
 "net/netip"
 "os"
 "sync/atomic"
 "time"

 "github.com/lly8666/wobuzhidao/internal/faketcp"
 "github.com/lly8666/wobuzhidao/internal/logicaltunnel"
 "github.com/lly8666/wobuzhidao/internal/realityfront"
)

// App-private configuration. The endpoint itself supplies the actual leased
// local IPv4 and effective virtual link proof; a fake raw name/ifindex is not
// an option. TLS verification, AutoLease, Normal/Off and ChaCha are mandatory.
type AndroidVirtualClientOptions struct {
 PeerIPv4 netip.Addr
 LocalPort,PeerPort uint16
 ServerName,Username,Password string
 RouteKey []byte // existing derived 32-byte route key, not a new protocol
 TLSRoots *x509.CertPool
 InstallationIDFile string
 ExpectedLease4,RequestedLease4 string
 OuterIPMTU int // zero selects original Android configured cap (1350)
 QoS realityfront.ClientQoS
 KeepaliveMinSeconds,KeepaliveMaxSeconds uint
 DisableOuterRepair bool
 // Host observation only; called exclusively after actual provider receipt.
 OnAuthenticatedTun func(lease,name string,mtu int)
}

// Adoption is independent of ordinary errors and the host Shell/TAP owner.
// Closed means the native worker (if any), Go inner provider and registry
// gave their real close receipts. The host still owns external controller Stop.
type AndroidVirtualClientExit struct {
 Adopted bool
 Closed bool
 StopIncomplete bool
}

var androidVirtualRunning atomic.Bool

// Distinguish a real failed Stop receipt from an ordinary terminated session.
// Incomplete Stop must not be treated as permission to close or replace owners.
func IsAndroidVirtualStopIncomplete(err error)bool{return errors.Is(err,errOriginalNativeStopIncomplete)}

// RunAndroidVirtualClient is a synchronous one-session entry used only by the
// ordinary authorized host. It takes endpoint/platform ownership after the
// single-session gate succeeds; caller retains them if rejected before that.
// The host cancels ctx to Stop; after adoption it releases the outer controller
// only after the explicit Closed receipt (never from an error/nil inference).
func RunAndroidVirtualClient(ctx context.Context,opts AndroidVirtualClientOptions,endpoint *faketcp.VirtualColdEndpoint,platform AndroidInnerTunPlatform,ready ...chan<- struct{})(exit AndroidVirtualClientExit,retErr error){
 uid:=os.Geteuid()%100000
 if uid<10000||uid>=20000||endpoint==nil||platform==nil{return exit,realityfront.ErrAdmissionParams}
 if !androidVirtualRunning.CompareAndSwap(false,true){return exit,realityfront.ErrAdmissionUnsupported}
 exit.Adopted=true
 var provider *AndroidInnerTunProvider
 var gate *faketcp.VirtualColdGate
 defer func(){
  if IsAndroidVirtualStopIncomplete(retErr){exit.StopIncomplete=true;return}
  // Gate.StopReader is a joined receipt even when Run returned a read error.
  if gate!=nil{retErr=errors.Join(retErr,gate.StopReader())}
  var cleanup error
  if provider!=nil{cleanup=provider.Close()}else{cleanup=platform.Close()}
  cleanup=errors.Join(cleanup,endpoint.Close())
  if cleanup!=nil{retErr=errors.Join(retErr,originalNativeStopReceipt(cleanup));exit.StopIncomplete=true;return}
  exit.Closed=true
  androidVirtualRunning.Store(false)
 }()
 if err:=ctx.Err();err!=nil{return exit,err}
 info:=endpoint.Info()
 guest:=netip.AddrFrom4(info.Guest)
 outerLinkMTU:=int(min(info.HostMTU,info.ConsumerCap))
 if info.CarrierID==0||outerLinkMTU<576||outerLinkMTU>1500||!usableOuterAddr(guest)||
    !opts.PeerIPv4.Is4()||!usableOuterAddr(opts.PeerIPv4)||opts.LocalPort==0||opts.PeerPort==0||
    opts.ServerName==""||opts.Username==""||opts.Password==""||len(opts.RouteKey)!=32||opts.InstallationIDFile==""{
  return exit,realityfront.ErrAdmissionParams
 }
 outer:=opts.OuterIPMTU
 if outer==0{outer=1350} // same configured default as original Android parse
 if outer<576||outer>1500{return exit,realityfront.ErrAdmissionParams}
 if opts.KeepaliveMinSeconds!=0||opts.KeepaliveMaxSeconds!=0{
  if opts.KeepaliveMinSeconds==0||opts.KeepaliveMaxSeconds<opts.KeepaliveMinSeconds||opts.KeepaliveMaxSeconds>3600{return exit,realityfront.ErrAdmissionParams}
 }
 expected,err:=parseExpectedClientLease4(opts.ExpectedLease4);if err!=nil{return exit,err}
 requested,err:=parseRequestedLease4(opts.RequestedLease4);if err!=nil{return exit,err}
 if requested.IsValid(){if expected.IsValid()&&expected!=requested{return exit,realityfront.ErrAdmissionParams};expected=requested}
 installation,err:=logicaltunnel.ResolveInstallation("",opts.InstallationIDFile,false)
 if err!=nil{return exit,err}
 c:=config{
  role:"client",localIP:guest,peerIP:opts.PeerIPv4,localPort:opts.LocalPort,peerPort:opts.PeerPort,
  serverName:opts.ServerName,username:opts.Username,password:opts.Password,
  routeKey:append([]byte(nil),opts.RouteKey...),tlsRoots:opts.TLSRoots,tlsVerifyServer:true,
  autoIP:true,installation:installation,tunnel:logicaltunnel.DerivedTunnelID(opts.Username,installation),
  expectedLease4:expected,requestedLease4:requested,
  fecMode:realityfront.FecV2Off,recordCipher:realityfront.CipherChaCha,qos:opts.QoS,
  outerMTU:min(outer,outerLinkMTU),keepaliveMin:opts.KeepaliveMinSeconds,keepaliveMax:opts.KeepaliveMaxSeconds,
  disableOuterRepair:opts.DisableOuterRepair,privatePeerTCP:false, // original OS Device VPN private-peer mode
 }
 if err=configureOriginalNativeMode(c);err!=nil{return exit,err}
 log.Printf("WBD_ANDROID_VIRTUAL_NATIVE_MODE dual_tcp=%s private_peer_tcp=%s",os.Getenv("WBD_M0_DUAL_RUST_TCP"),os.Getenv("WBD_PRIVATE_PEER_TCP"))
 // The real existing budget sets the original process MSS. No inferred guest
 // physical route or underlay PMTU is used.
 publicMSS,err:=prepareOriginalOuterMTU(&c,outerLinkMTU)
 if err!=nil{return exit,err}
 provider,err=NewAndroidInnerTunProvider(c,outerLinkMTU,platform)
 if err!=nil{return exit,err}
 log.Printf("WBD_ANDROID_VIRTUAL_OUTER_BUDGET observed_link=%d configured_outer=%d advertised_mss=%d record_offer=%d",outerLinkMTU,c.outerMTU,publicMSS,c.recordLimit)
 c.virtualClient=&androidVirtualClientState{
  acquire:func(ctx context.Context,lease string,mss,cl,sl uint16)(*os.File,string,error){
   f,name,e:=provider.AcquireAuthenticatedTun(ctx,lease,mss,cl,sl)
   if e!=nil{return nil,"",e}
   actualLease,actualName,mtu,ok:=provider.Receipt()
   if !ok||actualLease!=lease||actualName!=name{return nil,"",realityfront.ErrAdmissionParams}
   log.Printf("WBD_ANDROID_VIRTUAL_AUTH_LEASE lease=%s tun=%s mtu=%d peer_mss=%d client_limit=%d server_limit=%d",actualLease,actualName,mtu,mss,cl,sl)
   if opts.OnAuthenticatedTun!=nil{opts.OnAuthenticatedTun(actualLease,actualName,mtu)}
   return f,name,nil
  },
  cleanup:provider.Close,
  startColdReader:func(ctx context.Context,assoc *faketcp.ClientAssociation,flow faketcp.ClientFlow,errs chan<- error)(*realityfront.V4VirtualClientCarrier,error){
   var e error
   gate,e=faketcp.NewVirtualColdGate(endpoint,assoc)
   if e!=nil{return nil,e}
   go func(){
    e:=gate.Run(ctx,func(seg faketcp.Segment,_ []byte)error{
     if !flow.MatchesInbound(seg){return nil}
     if seg.Flags&(faketcp.FlagSYN|faketcp.FlagACK)==(faketcp.FlagSYN|faketcp.FlagACK){
      if !validOriginalPeerMSS(seg){return fmt.Errorf("invalid current V4 virtual peer SYNACK MSS %d",seg.MSS)}
      log.Printf("V4_PUBLIC_ACTUAL_PEER_SYNACK_MSS_V1 side=client peer_advertised_mss=%d",seg.MSS)
     }
     e:=assoc.HandleSegment(seg,time.Now())
     if errors.Is(e,faketcp.ErrClientHandshake)&&assoc.State()==faketcp.ClientAssociationSYNSent{return nil}
     return e
    })
    if e!=nil&&ctx.Err()==nil{select{case errs<-e:default:}}
   }()
   return realityfront.NewV4VirtualClientCarrier(endpoint,gate)
  },
 }
 // Same original cold segment emitter and MSS readback as system VPN.
 emit:=func(seg faketcp.Segment)error{
  if seg.Flags&faketcp.FlagSYN!=0{
   wire:=faketcp.MarshalSegment(seg,1,faketcp.PacketPersonaLegacy)
   parsed,e:=faketcp.ParseOuterTCP(wire)
   if e!=nil||!parsed.MSSSet||parsed.MSS!=publicMSS{return fmt.Errorf("original V4 virtual SYN MSS differs")}
  }
  _,e:=endpoint.WriteSegment(seg);return e
 }
 connected:=false
 return exit,runClient(ctx,c,0,nil,nil,emit,false,&connected,ready...)
}
