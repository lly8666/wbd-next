package realityfront

import (
 "bytes"
 "context"
 "crypto/ecdsa"
 "crypto/elliptic"
 "crypto/rand"
 "crypto/tls"
 "crypto/x509"
 "crypto/x509/pkix"
 "math/big"
 "net"
 "net/netip"
 "os"
 "strconv"
 "sync"
 "sync/atomic"
 "testing"
 "time"

 "github.com/lly8666/wobuzhidao/internal/faketcp"
)

type h3428bConn struct { net.Conn; arm func() error }
func (c *h3428bConn) H3428BArmProtectedReplyGate()error { return c.arm() }

type h3428bBridge struct {
 prepared atomic.Bool
 txBoundary atomic.Uint32
 rxBoundary atomic.Uint32
 inject func(uint32,uint32)error
}
type h3428bPrepared struct { b *h3428bBridge }
func (b *h3428bBridge) prepare(s V4ColdSessionSnapshot, boundary uint32, _ v4PeerTransport)(v4PreparedOwner,error){
 if _,err:=s.MarshalColdBundle();err!=nil{return nil,err}
 b.rxBoundary.Store(boundary); b.prepared.Store(true)
 return &h3428bPrepared{b},nil
}
func (p *h3428bPrepared) commit(_ []faketcp.TransitionPacket, tx uint32)error {
 p.b.txBoundary.Store(tx)
 return p.b.inject(tx,p.b.rxBoundary.Load())
}
func (*h3428bPrepared) abort(){}

func h3428bCert(t *testing.T)(tls.Certificate,*x509.CertPool){
 t.Helper(); k,e:=ecdsa.GenerateKey(elliptic.P256(),rand.Reader); if e!=nil{t.Fatal(e)}
 now:=time.Now()
 cc:=&x509.Certificate{SerialNumber:big.NewInt(1),Subject:pkix.Name{CommonName:"target.test"},DNSNames:[]string{"target.test"},NotBefore:now.Add(-time.Hour),NotAfter:now.Add(time.Hour),KeyUsage:x509.KeyUsageDigitalSignature,ExtKeyUsage:[]x509.ExtKeyUsage{x509.ExtKeyUsageServerAuth},BasicConstraintsValid:true}
 der,e:=x509.CreateCertificate(rand.Reader,cc,cc,&k.PublicKey,k); if e!=nil{t.Fatal(e)}
 cert,e:=x509.ParseCertificate(der); if e!=nil{t.Fatal(e)}
 roots:=x509.NewCertPool(); roots.AddCert(cert)
 return tls.Certificate{Certificate:[][]byte{der},PrivateKey:k},roots
}

func TestH3437ActualTapCold(t *testing.T){
 t.Logf("H3437_FIXTURE_IDENTITY uid=%d real_go_peer_and_tap_client_same_process=true",os.Geteuid())
 gate:=os.Getenv("H3437_GATE")=="1"
 weak:=os.Getenv("H3437_WEAK")=="1"
 fd,e:=strconv.Atoi(os.Getenv("H3437_FD")); if e!=nil||fd<3{t.Fatal("authorized real TAP fd absent")}
 name:=os.Getenv("H3437_TAP")
 ctx,cancel:=context.WithTimeout(context.Background(),20*time.Second);defer cancel()
 // Same explicit fixture MTU as the authorized 1460-byte TAP envelope.
 if e=faketcp.SetPublicV4AdvertisedMSS(1420);e!=nil{t.Fatal(e)}
 carrier,e:=h3437Open(fd,name);if e!=nil{t.Fatal(e)}
 defer func(){if e:=carrier.stop();e!=nil{t.Error(e)}}()
 if carrier.gateway!=[4]byte{192,0,2,1}||carrier.guest==carrier.gateway||carrier.guest==[4]byte{}{t.Fatalf("unexpected real DHCP lease guest=%v gateway=%v",carrier.guest,carrier.gateway)}
 flow:=faketcp.ClientFlow{LocalIP:carrier.guest,PeerIP:carrier.gateway,LocalPort:41301,PeerPort:443}
 raw,e:=faketcp.OpenColdRawEndpoint(name,netip.AddrFrom4(flow.PeerIP),faketcp.PacketPersonaLegacy,flow.PeerPort)
 if e!=nil{t.Fatal(e)}
 defer raw.Close()
 marker:=[]byte("LOCAL-FIXTURE-EARLY-NOT-M4")
 earlyInjected:=make(chan struct{});earlyConsumed:=make(chan struct{})
 errCh:=make(chan error,8)
 var capture atomic.Bool
 captured:=make(chan faketcp.Segment,1)
 report:=func(e error){if e!=nil{select{case errCh<-e:default:}}}
 client,e:=faketcp.NewClientAssociation(flow,10000,100*time.Millisecond,func(s faketcp.Segment)error{
  if capture.Load(){captured<-s}
  return carrier.write(s)
 });if e!=nil{t.Fatal(e)};defer client.Close()
 if e=client.Start(time.Now());e!=nil{t.Fatal(e)}
 // Real AF_PACKET raw server receives the exact guest SYN, including original MSS.
 type got struct{s faketcp.Segment;e error}
 synCh:=make(chan got,1)
 go func(){s,_,e:=raw.ReadSegment();synCh<-got{s,e}}()
 var syn faketcp.Segment
 select{case g:=<-synCh:if g.e!=nil{t.Fatal(g.e)};syn=g.s;case <-ctx.Done():t.Fatal("real server did not receive TAP guest SYN")}
 if syn.Flags!=faketcp.FlagSYN||syn.SrcIP!=flow.LocalIP||syn.DstIP!=flow.PeerIP||!syn.MSSSet||syn.MSS!=1420||!syn.OriginalSYNPersonaKnown||syn.OriginalSYNPersona!=faketcp.PacketPersonaLegacy{t.Fatalf("real SYN identity/structure mismatch: %+v",syn)}
 var b h3428bBridge
 var fragmented,retrySeen atomic.Bool
 var firstReplySeq atomic.Uint32
 writeServer:=func(s faketcp.Segment)error{_,e:=raw.WriteSegment(s);return e}
 serverEmit:=func(s faketcp.Segment)error{
  if weak&&b.prepared.Load()&&len(s.Payload)>=9{
   if fragmented.CompareAndSwap(false,true){
    firstReplySeq.Store(s.Seq);n:=len(s.Payload)/3
    p1,p2:=s,s
    p1.Payload=bytes.Clone(s.Payload[:n]);p2.Seq+=uint32(n);p2.Payload=bytes.Clone(s.Payload[n:2*n])
    if e:=writeServer(p2);e!=nil{return e};if e:=writeServer(p2);e!=nil{return e};return writeServer(p1)
   }
   if s.Seq==firstReplySeq.Load(){retrySeen.Store(true)}
  }
  return writeServer(s)
 }
 server,e:=faketcp.NewServerAssociation(syn,20000,100*time.Millisecond,serverEmit);if e!=nil{t.Fatal(e)};defer server.Close()
 synack,e:=server.SYNACKSegment();if e!=nil{t.Fatal(e)}
 if e=writeServer(synack);e!=nil{t.Fatal(e)}
 // The only guest RX during handshake and TLS is the Rust ColdRx owner.
 for client.State()!=faketcp.ClientAssociationEstablished{
  select{case <-ctx.Done():t.Fatal("guest SYNACK timeout");default:}
  s,ok,e:=carrier.readOne();if e!=nil{t.Fatal(e)};if ok&&flow.MatchesInbound(s){if e=client.HandleSegment(s,time.Now());e!=nil{t.Fatal(e)}}
 }
 ackCh:=make(chan got,1)
 go func(){s,_,e:=raw.ReadSegment();ackCh<-got{s,e}}()
 select{case a:=<-ackCh:if a.e!=nil{t.Fatal(a.e)};if _,e=server.HandleSegment(a.s,time.Now());e!=nil{t.Fatal(e)};case <-ctx.Done():t.Fatal("server final SYN ACK timeout")}
 stream,ok:=client.BootstrapConn().(*faketcp.BootstrapStream);if !ok{t.Fatal("original bootstrap stream")}
 b.inject=func(tx,rx uint32)error{
  s:=faketcp.Segment{SrcIP:flow.PeerIP,DstIP:flow.LocalIP,SrcPort:flow.PeerPort,DstPort:flow.LocalPort,Seq:tx,Ack:rx,Flags:faketcp.FlagACK|faketcp.FlagPSH,Window:65535,Payload:marker}
  if e:=writeServer(s);e!=nil{return e};close(earlyInjected);return nil
 }
 var workers sync.WaitGroup
 stopClient:=make(chan struct{});clientDone:=make(chan struct{});var stopOnce sync.Once
 stop:=func(){stopOnce.Do(func(){close(stopClient)});<-clientDone}
 armReq:=make(chan chan struct{})
 var demand atomic.Bool
 workers.Add(2)
 go func(){defer workers.Done();for{
  s,_,e:=raw.ReadSegment();if e!=nil{if ctx.Err()==nil{report(e)};return}
  if s.SrcIP!=flow.LocalIP||s.SrcPort!=flow.LocalPort {continue}
  rr,e:=server.HandleSegment(s,time.Now());if e!=nil{report(e);return}
  if rr.AckNeeded{if e=serverEmit(server.ACKSegment(rr.Ack));e!=nil{report(e);return}}
 }}()
 go func(){defer workers.Done();tick:=time.NewTicker(5*time.Millisecond);defer tick.Stop();for{
  select{case <-ctx.Done():return;case <-tick.C:if _,e:=server.EmitRetransmitDue(time.Now());e!=nil{report(e);return}}
 }}()
 go func(){
  defer close(clientDone)
  armed:=false
  for{
   select{
   case <-ctx.Done():return
   case <-stopClient:return
   case a:=<-armReq:stream.H3428BObserveReadDemand(func(v bool){demand.Store(v)});armed=true;close(a)
   default:
   }
   if _,e:=client.EmitRetransmitDue(time.Now());e!=nil{report(e);return}
   if armed&&!demand.Load()&&client.H3428BPendingSender()==0{
    // Bounded delay only in cold-only fixture; no read/prefetch.
    select{case <-ctx.Done():return;case <-stopClient:return;case a:=<-armReq:stream.H3428BObserveReadDemand(func(v bool){demand.Store(v)});armed=true;close(a);case <-time.After(time.Millisecond):}
    continue
   }
   s,ok,e:=carrier.readOne();if e!=nil{report(e);return}
   if !ok||!flow.MatchesInbound(s){continue}
   if e=client.HandleSegment(s,time.Now());e!=nil{report(e);return}
   if bytes.Equal(s.Payload,marker){close(earlyConsumed)}
  }
 }()
 defer func(){cancel();stop();_ = raw.Close();workers.Wait()}()
 cert,roots:=h3428bCert(t)
 key:=[]byte("0123456789abcdef0123456789abcdef")
 store,e:=NewV4EpochStore(1);if e!=nil{t.Fatal(e)}
 policy:=AdmissionPolicy{Schema:PolicySchemaV3,Transport:TransportNormal,DesiredLanes:1,FECMode:FECOff,Cipher:CipherChaCha}
 type reply struct{s *V4ServerSession;e error}
 res:=make(chan reply,1)
 go func(){s,e:=EstablishServerV4(ctx,server,ServerAdmissionConfig{
  TLS:ServerConfig{ServerName:"target.test",RouteKey:key,TLSConfig:&tls.Config{Certificates:[]tls.Certificate{cert}},Timeout:12*time.Second},
  ExpectedUsername:"fixture",ExpectedPassword:"secret",ServerLimit:1400,
 },V4ServerOptions{DataPlaneReady:true,Epochs:store,ownerBridge:&b});res<-reply{s,e}}()
 var conn net.Conn=stream
 if gate {conn=&h3428bConn{Conn:stream,arm:func()error{a:=make(chan struct{});select{case armReq<-a:case <-ctx.Done():return ctx.Err()};select{case <-a:return nil;case <-ctx.Done():return ctx.Err()}}}}
 cs,ce:=EstablishClientV4(ctx,conn,ClientAdmissionConfig{
 TLS:ClientConfig{ServerName:"target.test",RouteKey:key,VerifyServer:true,RootCAs:roots,Timeout:12*time.Second},
 Username:"fixture",Password:"secret",TunnelID:[]byte("0123456789abcdef"),ClientLimit:1400,LaneID:1,DesiredLanes:1,Policy:policy,
 },V4ClientOptions{DataPlaneReady:true})
 if ce!=nil{select{case pe:=<-errCh:t.Fatalf("client %v packet %v",ce,pe);default:t.Fatal(ce)}}
 var ss reply
 select{case ss=<-res:case <-ctx.Done():t.Fatal("true server protected commit timeout")}
 if ss.e!=nil{t.Fatal(ss.e)}
 select{case <-earlyInjected:case <-ctx.Done():t.Fatal("early fixture datagram not sent")}
 if gate{select{case <-earlyConsumed:t.Fatal("cold read consumed early datagram");case <-time.After(50*time.Millisecond):}}else{
  select{case <-earlyConsumed:case <-ctx.Done():t.Fatal("baseline early race not observed on actual TAP")}
 }
 stop()
 h,e:=client.Detach();if e!=nil{t.Fatal(e)}
 if e=carrier.handoff();e!=nil{t.Fatal(e)}
 a,e:=cs.ColdSnapshot();if e!=nil{t.Fatal(e)};s,e:=ss.s.ColdSnapshot();if e!=nil{t.Fatal(e)}
 if a.DirectionKeys()!=s.DirectionKeys()||a.Epoch()!=s.Epoch()||a.ServerSide()||!s.ServerSide(){t.Fatal("actual original cold snapshot mismatch")}
 tx:=b.txBoundary.Load()
 retained:=false
 if gate{
  if h.ReceiveNext!=tx{t.Fatalf("real TAP cutoff %d != %d",h.ReceiveNext,tx)}
  retained,e=carrier.expect(flow,tx,marker);if e!=nil||!retained{t.Fatalf("Rust sole SteadyRx failed to receive exact early datagram retained=%v err=%v",retained,e)}
 } else if h.ReceiveNext!=tx+uint32(len(marker)){t.Fatalf("real TAP baseline boundary %d != observed prior bug %d",h.ReceiveNext,tx+uint32(len(marker)))}
 if weak&&(!fragmented.Load()||!retrySeen.Load()){t.Fatal("real split/retransmit not observed")}
 capture.Store(true)
 if ok,e:=client.RepeatGameColdFinalACK(nil);!ok||e!=nil{t.Fatalf("frozen ACK emission %t %v",ok,e)}
 select{case p:=<-captured:if p.Seq!=h.SendNext||p.Ack!=h.ReceiveNext||p.Flags!=faketcp.FlagACK||p.Window!=h.AdvertisedWindow||len(p.Payload)!=0{t.Fatal("frozen ACK mismatch")};default:t.Fatal("missing pure ACK")}
 if e=carrier.stop();e!=nil{t.Fatal(e)}
 t.Logf("H3437_REAL_TAP gate=%t weak=%t guest=%v gateway=%v real_server_commit=true snapshot_match=true peer_tls_end=%d detach_next=%d early_len=%d rust_steady_retained=%t raw_rx=%d raw_tx=%d fragmented=%t actual_retry=%t stopped=true",gate,weak,carrier.guest,carrier.gateway,tx,h.ReceiveNext,len(marker),retained,carrier.rawRX.Load(),carrier.rawTX.Load(),fragmented.Load(),retrySeen.Load())
}
