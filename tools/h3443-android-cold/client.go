package realityfront

import (
 "bytes"
 "context"
 "crypto/x509"
 "encoding/hex"
 "encoding/json"
 "fmt"
 "net"
 "os"
 "strings"
 "sync"
 "sync/atomic"
 "time"
 "golang.org/x/sys/unix"
 "github.com/lly8666/wobuzhidao/internal/faketcp"
 "github.com/lly8666/wobuzhidao/internal/logicaltunnel"
)

type h3443Conn struct{net.Conn;arm func()error}
func(c *h3443Conn)H3428BArmProtectedReplyGate()error{return c.arm()}

// This helper is copied only into the isolated Android test assembly.
// It does not activate product M4, configure VPN routes or create a TUN.
func H3443RunCold(fd int,name string,gate bool,nonce string) (answer string){
 rep:=map[string]any{"gate":gate,"uid":os.Geteuid(),"attach":"NOT_RUN","lease_acquired":false,"owned_fd_closed":false,"pass":false,"scope":"PRIVATE_COLD_TLS_FIXTURE_NOT_M4"}
 finish:=func(){b,_:=json.Marshal(rep);answer=string(b)}
 defer finish()
 status,_:=os.ReadFile("/proc/self/status")
 for _,line:=range strings.Split(string(status),"\n"){if strings.HasPrefix(line,"CapEff:")||strings.HasPrefix(line,"CapPrm:"){p:=strings.Fields(line);if len(p)==2{rep[strings.TrimSuffix(p[0],":")]=p[1]}}}
 contextBytes,_:=os.ReadFile("/proc/self/attr/current");rep["selinux"]=strings.TrimSpace(string(contextBytes))
 if os.Geteuid()<10000 || rep["CapEff"]!="0000000000000000" || rep["CapPrm"]!="0000000000000000"{
  _=unix.Close(fd);rep["failure"]="not ordinary App UID/caps";return
 }
 ctx,cancel:=context.WithTimeout(context.Background(),25*time.Second);defer cancel()
 if err:=faketcp.SetPublicV4AdvertisedMSS(1420);err!=nil{_=unix.Close(fd);rep["failure"]=err.Error();return}
 carrier,err:=h3437Open(fd,name)
 if err!=nil{rep["failure"]=err.Error();_,e:=unix.FcntlInt(uintptr(fd),unix.F_GETFD,0);rep["owned_fd_closed"]=e==unix.EBADF;return}
 defer func(){e:=carrier.stop();_,f:=unix.FcntlInt(uintptr(fd),unix.F_GETFD,0);rep["owned_fd_closed"]=e==nil&&f==unix.EBADF;if e!=nil{rep["failure"]=e.Error();rep["pass"]=false}}()
 rep["attach"]="OK";rep["lease_acquired"]=true;rep["guest"]=carrier.guest;rep["gateway"]=carrier.gateway;rep["guest_port"]=41301;rep["peer_ip"]=[4]byte{10,248,79,2};rep["peer_port"]=443
 flow:=faketcp.ClientFlow{LocalIP:carrier.guest,PeerIP:[4]byte{10,248,79,2},LocalPort:41301,PeerPort:443}
 marker:=[]byte("LOCAL-FIXTURE-EARLY-NOT-M4")
 var capture atomic.Bool
 captured:=make(chan faketcp.Segment,1)
 client,err:=faketcp.NewClientAssociation(flow,10000,100*time.Millisecond,func(s faketcp.Segment)error{if capture.Load(){captured<-s};return carrier.write(s)})
 if err!=nil{rep["failure"]=err.Error();return};defer client.Close()
 if err=client.Start(time.Now());err!=nil{rep["failure"]=err.Error();return}
 for client.State()!=faketcp.ClientAssociationEstablished{
  if ctx.Err()!=nil{rep["failure"]="original SYN timeout";return}
  if _,err=client.EmitRetransmitDue(time.Now());err!=nil{rep["failure"]=err.Error();return}
  s,ok,e:=carrier.readOne();if e!=nil{rep["failure"]=e.Error();return}
  if ok&&flow.MatchesInbound(s){
   if s.Flags&(faketcp.FlagSYN|faketcp.FlagACK)==(faketcp.FlagSYN|faketcp.FlagACK)&&(!s.MSSSet||s.MSS<536||s.MSS>1460){rep["failure"]="invalid peer MSS";return}
   if err=client.HandleSegment(s,time.Now());err!=nil{rep["failure"]=err.Error();return}
  }
 }
 rep["syn_established"]=true
 stream,ok:=client.BootstrapConn().(*faketcp.BootstrapStream);if !ok{rep["failure"]="not original BootstrapStream";return}
 earlyConsumed:=make(chan struct{});errCh:=make(chan error,1)
 report:=func(e error){if e!=nil{select{case errCh<-e:default:}}}
 stopClient:=make(chan struct{});clientDone:=make(chan struct{});var stopOnce sync.Once
 stop:=func(){stopOnce.Do(func(){close(stopClient)});<-clientDone;rep["cold_reader_joined"]=true}
 armReq:=make(chan chan struct{});var demand atomic.Bool
 go func(){
  defer close(clientDone);armed:=false
  arm:=func(a chan struct{}){stream.H3428BObserveReadDemand(func(v bool){demand.Store(v)});armed=true;close(a)}
  for{
   select{case <-ctx.Done():return;case <-stopClient:return;case a:=<-armReq:arm(a);default:}
   if _,e:=client.EmitRetransmitDue(time.Now());e!=nil{report(e);return}
   if armed&&!demand.Load()&&client.H3428BPendingSender()==0{
    select{case <-ctx.Done():return;case <-stopClient:return;case a:=<-armReq:arm(a);case <-time.After(time.Millisecond):};continue
   }
   s,ok,e:=carrier.readOne();if e!=nil{report(e);return}
   if !ok||!flow.MatchesInbound(s){continue}
   if e=client.HandleSegment(s,time.Now());e!=nil{report(e);return}
   if bytes.Equal(s.Payload,marker){close(earlyConsumed)}
  }
 }()
 defer stop()
 var conn net.Conn=stream
 if gate{conn=&h3443Conn{stream,func()error{a:=make(chan struct{});select{case armReq<-a:case <-ctx.Done():return ctx.Err()};select{case <-a:return nil;case <-ctx.Done():return ctx.Err()}}}}
 roots:=x509.NewCertPool();if !roots.AppendCertsFromPEM([]byte(h3443CertPEM)){rep["failure"]="fixture CA parse";return}
 key,err:=hex.DecodeString(h3443RouteKeyHex);if err!=nil{rep["failure"]="fixture route key parse";return}
 policy:=AdmissionPolicy{Schema:PolicySchemaV3,Transport:TransportNormal,DesiredLanes:1,FECMode:FECOff,Cipher:CipherChaCha}
 var install logicaltunnel.InstallationID;copy(install[:],[]byte("1234567890abcdef"));tunnel:=logicaltunnel.DerivedTunnelID("fixture",install)
 cs,err:=EstablishClientV4(ctx,conn,ClientAdmissionConfig{
 TLS:ClientConfig{ServerName:"target.test",RouteKey:key,VerifyServer:true,RootCAs:roots,Timeout:15*time.Second},
 Username:"fixture",Password:h3443Password,TunnelID:tunnel.Bytes(),ClientLimit:1400,LaneID:1,DesiredLanes:1,Policy:policy,AutoLease:true,InstallationID:install[:],
 },V4ClientOptions{DataPlaneReady:true})
 if err!=nil{select{case pe:=<-errCh:rep["failure"]=fmt.Sprintf("client admission failed: %v / packet %v",err,pe);default:rep["failure"]=err.Error()};return}
 rep["real_tls_admitted"]=true
 snap,err:=cs.ColdSnapshot();if err!=nil{rep["failure"]=err.Error();return}
 epoch:=snap.Epoch();rep["epoch"]=hex.EncodeToString(epoch[:]);rep["snapshot_proof"]=h3443Proof(snap,nonce);cl,sl:=snap.RecordLimits();rep["record_limits"]=[2]uint16{cl,sl}
 lease,err:=cs.AuthenticatedLeaseIPv4();if err!=nil{rep["failure"]=err.Error();return};rep["authenticated_inner_lease"]=lease
 if gate{select{case <-earlyConsumed:rep["failure"]="candidate cold consumed early marker";return;case <-time.After(200*time.Millisecond):}}else{
  select{case <-earlyConsumed:rep["go_early_consumed"]=true;case <-ctx.Done():rep["failure"]="baseline early marker not arrived";return;case e:=<-errCh:rep["failure"]=e.Error();return}
 }
 stop()
 h,err:=client.Detach();if err!=nil{rep["failure"]=err.Error();return}
 rep["detach_next"]=h.ReceiveNext;rep["peer_mss"]=h.Peer.MSS
 if err=carrier.handoff();err!=nil{rep["failure"]=err.Error();return};rep["handoff_consumed"]=true
 if gate{retained,e:=carrier.expect(flow,h.ReceiveNext,marker);if e!=nil||!retained{rep["failure"]=fmt.Sprintf("Rust steady receipt retained=%t err=%v",retained,e);return};rep["rust_steady_retained"]=true}
 capture.Store(true)
 if ok,e:=client.RepeatGameColdFinalACK(nil);!ok||e!=nil{rep["failure"]="frozen ACK failed";return}
 select{case p:=<-captured:if p.Seq!=h.SendNext||p.Ack!=h.ReceiveNext||p.Flags!=faketcp.FlagACK||p.Window!=h.AdvertisedWindow||len(p.Payload)!=0{rep["failure"]="frozen ACK boundary";return};default:rep["failure"]="missing frozen ACK";return}
 rep["frozen_ack"]=true;rep["cold_rx"]=carrier.rawRX.Load();rep["cold_tx"]=carrier.rawTX.Load();rep["pass"]=true
 return
}
