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
 "fmt"
 "math/big"
 "net"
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

func TestH3428BRealTLSGate(t *testing.T){
 for _,gate:=range []bool{false,true}{
  for _,weak:=range []bool{false,true}{
   t.Run(fmt.Sprintf("gate=%t_weak=%t",gate,weak),func(t *testing.T){ h3428bRun(t,gate,weak,false) })
  }
 }
}
func TestH3428BRealTLSGateCancel(t *testing.T){ h3428bRun(t,true,false,true) }
func h3428bRun(t *testing.T,useGate,weak,cancelAtArm bool){
 ctx,cancel:=context.WithTimeout(context.Background(),12*time.Second); defer cancel()
 // The existing explicit pre-SYN product setter is mandatory. This
 // isolated packet channel has no physical MTU lookup; use a fixed 1460B
 // IPv4 fixture envelope minus 40B IPv4/TCP, identically in both arms.
 if e:=faketcp.SetPublicV4AdvertisedMSS(1420);e!=nil{t.Fatal(e)}
 const earlyText="LOCAL-FIXTURE-EARLY-NOT-M4"
 payload:=[]byte(earlyText)
 flow:=faketcp.ClientFlow{LocalIP:[4]byte{192,0,2,2},PeerIP:[4]byte{192,0,2,1},LocalPort:41301,PeerPort:443}
 toServer:=make(chan faketcp.Segment,512)
 toClient:=make(chan faketcp.Segment,512)
 earlyInjected:=make(chan struct{})
 earlyConsumed:=make(chan struct{})
 stopClient:=make(chan struct{}); clientDone:=make(chan struct{}); serverDone:=make(chan struct{})
 armReq:=make(chan chan struct{})
 errCh:=make(chan error,8)
 var b h3428bBridge
 var demand atomic.Bool
 var fragmented atomic.Bool
 var retrySeen atomic.Bool
 var firstReplySeq atomic.Uint32
 var stopClosed atomic.Bool
 var captureFinal atomic.Bool
 captured:=make(chan faketcp.Segment,1)
 copySeg:=func(s faketcp.Segment)faketcp.Segment{s.Payload=bytes.Clone(s.Payload);return s}
 enqueue:=func(q chan<- faketcp.Segment,s faketcp.Segment)error{
  select{case q<-copySeg(s): return nil;case <-ctx.Done():return ctx.Err()}
 }
 report:=func(e error){if e!=nil{select{case errCh<-e:default:}}}
 client,e:=faketcp.NewClientAssociation(flow,10000,100*time.Millisecond,func(s faketcp.Segment)error{if captureFinal.Load(){captured<-copySeg(s);return nil};return enqueue(toServer,s)})
 if e!=nil{t.Fatal(e)};defer client.Close()
 if e=client.Start(time.Now());e!=nil{t.Fatal(e)}
 syn:=<-toServer
 // Deliberately reshape just one actual protected TLS segment in the
 // isolated wire: split sequence/payload, reverse first two pieces,
 // drop tail once, then permit the actual sender RTO retry.
 serverEmit:=func(s faketcp.Segment)error{
  if weak&&b.prepared.Load()&&len(s.Payload)>=9 {
   if fragmented.CompareAndSwap(false,true){
    firstReplySeq.Store(s.Seq)
    n:=len(s.Payload)/3
    p1,p2:=copySeg(s),copySeg(s)
    p1.Payload=bytes.Clone(s.Payload[:n])
    p2.Seq+=uint32(n);p2.Payload=bytes.Clone(s.Payload[n:2*n])
    if e:=enqueue(toClient,p2);e!=nil{return e}
    if e:=enqueue(toClient,p2);e!=nil{return e}
    return enqueue(toClient,p1) // final third deliberately dropped
   }
   if s.Seq==firstReplySeq.Load(){retrySeen.Store(true)}
  }
  return enqueue(toClient,s)
 }
 server,e:=faketcp.NewServerAssociation(syn,20000,100*time.Millisecond,serverEmit)
 if e!=nil{t.Fatal(e)};defer server.Close()
 synack,e:=server.SYNACKSegment();if e!=nil{t.Fatal(e)}
 if e=client.HandleSegment(synack,time.Now());e!=nil{t.Fatal(e)}
 if _,e=server.HandleSegment(<-toServer,time.Now());e!=nil{t.Fatal(e)}
 stream,ok:=client.BootstrapConn().(*faketcp.BootstrapStream);if !ok{t.Fatal("original bootstrap stream")}
 b.inject=func(tx,rx uint32)error{
  p:=faketcp.Segment{SrcIP:flow.PeerIP,DstIP:flow.LocalIP,SrcPort:flow.PeerPort,DstPort:flow.LocalPort,Seq:tx,Ack:rx,Flags:faketcp.FlagACK|faketcp.FlagPSH,Window:65535,Payload:payload}
  if e:=enqueue(toClient,p);e!=nil{return e}
  close(earlyInjected);return nil
 }
 // Independent real server receive and retransmit pump.
 go func(){
  defer close(serverDone)
  tick:=time.NewTicker(5*time.Millisecond);defer tick.Stop()
  for{
   select{
   case <-ctx.Done():return
   case <-tick.C:
    if _,e:=server.EmitRetransmitDue(time.Now());e!=nil{report(e);return}
   case s:=<-toServer:
    rr,e:=server.HandleSegment(s,time.Now())
    if e!=nil{report(e);return}
    if rr.AckNeeded{if e=serverEmit(server.ACKSegment(rr.Ack));e!=nil{report(e);return}}
   }
  }
 }()
 // Single client reader: nil queue when armed without actual demand.
 // Original HandleSegment stays exactly the product association.
 go func(){
  defer close(clientDone)
  tick:=time.NewTicker(time.Millisecond);defer tick.Stop()
  armed:=false
  for{
   var q <-chan faketcp.Segment
   if !armed||demand.Load()||client.H3428BPendingSender()!=0{q=toClient}
   select{
   case <-ctx.Done():return
   case <-stopClient:return
   case a:=<-armReq:
    stream.H3428BObserveReadDemand(func(v bool){demand.Store(v)})
    armed=true;close(a)
   case <-tick.C:
    if _,e:=client.EmitRetransmitDue(time.Now());e!=nil{report(e);return}
   case s:=<-q:
    if e:=client.HandleSegment(s,time.Now());e!=nil{report(e);return}
    if bytes.Equal(s.Payload,payload){close(earlyConsumed)}
   }
  }
 }()
 stop:=func(){if stopClosed.CompareAndSwap(false,true){close(stopClient)}; <-clientDone}
 defer func(){cancel();stop();<-serverDone}()
 cert,roots:=h3428bCert(t)
 key:=[]byte("0123456789abcdef0123456789abcdef")
 store,e:=NewV4EpochStore(1);if e!=nil{t.Fatal(e)}
 policy:=AdmissionPolicy{Schema:PolicySchemaV3,Transport:TransportNormal,DesiredLanes:1,FECMode:FECOff,Cipher:CipherChaCha}
 type reply struct{s *V4ServerSession;e error}
 res:=make(chan reply,1)
 go func(){
  s,e:=EstablishServerV4(ctx,server,ServerAdmissionConfig{
   TLS:ServerConfig{ServerName:"target.test",RouteKey:key,TLSConfig:&tls.Config{Certificates:[]tls.Certificate{cert}},Timeout:8*time.Second},
   ExpectedUsername:"fixture",ExpectedPassword:"secret",ServerLimit:1400,
  },V4ServerOptions{DataPlaneReady:true,Epochs:store,ownerBridge:&b})
  res<-reply{s,e}
 }()
 var conn net.Conn=stream
 if useGate{
  conn=&h3428bConn{Conn:stream,arm:func()error{
   a:=make(chan struct{})
   select{case armReq<-a:case <-ctx.Done():return ctx.Err()}
   select{case <-a:
    if cancelAtArm {cancel();return ctx.Err()}
    return nil
   case <-ctx.Done():return ctx.Err()}
  }}
 }
 cs,ce:=EstablishClientV4(ctx,conn,ClientAdmissionConfig{
  TLS:ClientConfig{ServerName:"target.test",RouteKey:key,VerifyServer:true,RootCAs:roots,Timeout:8*time.Second},
  Username:"fixture",Password:"secret",TunnelID:[]byte("0123456789abcdef"),
  ClientLimit:1400,LaneID:1,DesiredLanes:1,Policy:policy,
 },V4ClientOptions{DataPlaneReady:true})
 if cancelAtArm{
  if ce==nil||cs!=nil{t.Fatal("canceled armed fixture produced authenticated session")}
  begin:=time.Now();stop();<-serverDone
  if time.Since(begin)>time.Second{t.Fatal("canceled scheduler join exceeded 1s")}
  if b.txBoundary.Load()!=0{t.Fatal("canceled request reached server commit")}
  select{case r:=<-res: if r.e==nil||r.s!=nil{t.Fatal("server produced session after canceled request")}
  case <-time.After(2*time.Second):t.Fatal("server TLS cancellation did not return")}
  t.Log("H3428B_CANCEL armed=true joined=true server_commit=false")
  return
 }
 if ce!=nil{select{case pe:=<-errCh:t.Fatalf("client %v packet %v",ce,pe);default:t.Fatal(ce)}}
 var ss reply
 select{case ss=<-res:case <-ctx.Done():t.Fatal("server commit timeout")}
 if ss.e!=nil{t.Fatal(ss.e)}
 select{case <-earlyInjected:case <-ctx.Done():t.Fatal("early injection timeout")}
 if !useGate{
  select{case <-earlyConsumed:case <-ctx.Done():t.Fatal("baseline race not reproduced")}
 }else{
  // Server has truly committed; client purposely waits before Detach.
  // A gated physical queue must still retain our early fixture datagram.
  select{case <-earlyConsumed:t.Fatal("gate consumed early fixture");case <-time.After(20*time.Millisecond):}
 }
 stop() // no other reader can dequeue while exact original Detach freezes boundary
 h,e:=client.Detach();if e!=nil{t.Fatal(e)}
 a,e:=cs.ColdSnapshot();if e!=nil{t.Fatal(e)}
 s,e:=ss.s.ColdSnapshot();if e!=nil{t.Fatal(e)}
 if a.DirectionKeys()!=s.DirectionKeys()||a.Epoch()!=s.Epoch()||a.ServerSide()||!s.ServerSide(){t.Fatal("actual original cold exporter/snapshot mismatch")}
 tx:=b.txBoundary.Load()
 if weak&&(!fragmented.Load()||!retrySeen.Load()){t.Fatal("missing real split/loss/RTO evidence")}
 if useGate{
  if h.ReceiveNext!=tx{t.Fatalf("gate boundary=%d actual server final TLS=%d",h.ReceiveNext,tx)}
  found:=0
  for len(toClient)>0{
   p:=<-toClient
   if p.Seq==tx&&bytes.Equal(p.Payload,payload){
    found++
    if got,e:=client.RepeatGameColdFinalACK(&p);got||e!=nil{t.Fatal("fresh early frame classified as stale TLS")}
   }else if len(p.Payload)>0 && int32(p.Seq+uint32(len(p.Payload))-tx)>0{
    t.Fatalf("unexpected data after frozen boundary seq=%d len=%d",p.Seq,len(p.Payload))
   }
  }
  if found!=1{t.Fatalf("native queue must own exactly one early frame, found=%d",found)}
 }else{
  if h.ReceiveNext!=tx+uint32(len(payload)){t.Fatalf("baseline observed boundary=%d wanted old bug %d",h.ReceiveNext,tx+uint32(len(payload)))}
 }
 // Preserve the pure final ACK generated by unchanged original association.
 // Capture only this test ACK from the unchanged original emit callback.
 captureFinal.Store(true)
 if ok,e:=client.RepeatGameColdFinalACK(nil);!ok||e!=nil{t.Fatalf("repeat final ACK ok=%v err=%v",ok,e)}
 select{case p:=<-captured:
  if p.Seq!=h.SendNext||p.Ack!=h.ReceiveNext||p.Flags!=faketcp.FlagACK||p.Window!=h.AdvertisedWindow||len(p.Payload)!=0{t.Fatal("frozen final ACK mismatch")}
 default:t.Fatal("no frozen final ACK")}
 cancel();<-serverDone
 t.Logf("H3428B_REAL_TLS gate=%t weak=%t real_server_commit=true snapshot_match=true peer_tls_end=%d detach_next=%d early_len=%d early_retained=%t fragmented=%t actual_retry=%t stopped=true",useGate,weak,tx,h.ReceiveNext,len(payload),useGate,fragmented.Load(),retrySeen.Load())
}
