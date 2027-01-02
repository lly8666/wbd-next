package realityfront

import (
 "bytes"
 "context"
 "crypto/tls"
 "encoding/hex"
 "encoding/json"
 "fmt"
 "net/netip"
 "os"
 "sync"
 "sync/atomic"
 "testing"
 "time"
 "github.com/lly8666/wobuzhidao/internal/faketcp"
 "github.com/lly8666/wobuzhidao/internal/logicaltunnel"
)
type h3443HostBridge struct{
 prepared atomic.Bool
 boundary atomic.Uint32
 tx atomic.Uint32
 emit func(uint32,uint32)error
}
type h3443HostPrepared struct{b *h3443HostBridge}
func(b *h3443HostBridge)prepare(s V4ColdSessionSnapshot,boundary uint32,_ v4PeerTransport)(v4PreparedOwner,error){
 if _,e:=s.MarshalColdBundle();e!=nil{return nil,e};b.boundary.Store(boundary);b.prepared.Store(true);return &h3443HostPrepared{b},nil
}
func(p *h3443HostPrepared)commit(_ []faketcp.TransitionPacket,tx uint32)error{p.b.tx.Store(tx);return p.b.emit(tx,p.b.boundary.Load())}
func(*h3443HostPrepared)abort(){}
func TestH3443HostPeer(t *testing.T){
 if os.Getenv("H3443_PRIVATE_PEER")!="1"{t.Fatal("private peer fixture only")}
 weak:=os.Getenv("H3443_WEAK")=="1"
 if os.Geteuid()!=0{t.Fatal("original raw peer test requires authorized host root")}
 ctx,cancel:=context.WithTimeout(context.Background(),120*time.Second);defer cancel()
 if e:=faketcp.SetPublicV4AdvertisedMSS(1420);e!=nil{t.Fatal(e)}
 ip:=netip.MustParseAddr("10.248.79.2")
 raw,e:=faketcp.OpenColdRawEndpoint("wan0",ip,faketcp.PacketPersonaLegacy,443);if e!=nil{t.Fatal(e)}
 defer raw.Close()
 fmt.Println("H3443_SERVER_READY")
 var syn faketcp.Segment
 for{
  s,_,e:=raw.ReadSegment();if e!=nil{t.Fatal(e)}
  if s.Flags==faketcp.FlagSYN && s.DstIP==ip.As4() && s.DstPort==443{syn=s;break}
 }
 if !syn.MSSSet||syn.MSS!=1420||!syn.OriginalSYNPersonaKnown||syn.OriginalSYNPersona!=faketcp.PacketPersonaLegacy{t.Fatal("original SYN MSS/persona mismatch")}
 if syn.SrcIP!=[4]byte{10,248,79,3}{t.Fatalf("unexpected actual upstream/NAT source %v",syn.SrcIP)}
 var b h3443HostBridge;var fragmented,retried atomic.Bool;var first atomic.Uint32
 write:=func(s faketcp.Segment)error{_,e:=raw.WriteSegment(s);return e}
 emit:=func(s faketcp.Segment)error{
  if weak&&b.prepared.Load()&&len(s.Payload)>=9{
   if fragmented.CompareAndSwap(false,true){
    first.Store(s.Seq);n:=len(s.Payload)/3;p1,p2:=s,s;p1.Payload=bytes.Clone(s.Payload[:n]);p2.Seq+=uint32(n);p2.Payload=bytes.Clone(s.Payload[n:2*n])
    if e:=write(p2);e!=nil{return e};if e:=write(p2);e!=nil{return e};return write(p1)
   }
   if s.Seq==first.Load(){retried.Store(true)}
  }
  return write(s)
 }
 server,e:=faketcp.NewServerAssociation(syn,20000,100*time.Millisecond,emit);if e!=nil{t.Fatal(e)};defer server.Close()
 synack,e:=server.SYNACKSegment();if e!=nil{t.Fatal(e)};if e=write(synack);e!=nil{t.Fatal(e)}
 for{
  s,_,e:=raw.ReadSegment();if e!=nil{t.Fatal(e)}
  if s.SrcIP!=syn.SrcIP||s.SrcPort!=syn.SrcPort{continue}
  if _,e=server.HandleSegment(s,time.Now());e!=nil{t.Fatal(e)};break
 }
 marker:=[]byte("LOCAL-FIXTURE-EARLY-NOT-M4")
 b.emit=func(tx,rx uint32)error{return write(faketcp.Segment{SrcIP:syn.DstIP,DstIP:syn.SrcIP,SrcPort:syn.DstPort,DstPort:syn.SrcPort,Seq:tx,Ack:rx,Flags:faketcp.FlagACK|faketcp.FlagPSH,Window:65535,Payload:marker})}
 var wg sync.WaitGroup;wg.Add(2);errCh:=make(chan error,2)
 report:=func(e error){if e!=nil{select{case errCh<-e:default:}}}
 go func(){defer wg.Done();for{
  s,_,e:=raw.ReadSegment();if e!=nil{if ctx.Err()==nil{report(e)};return}
  if s.SrcIP!=syn.SrcIP||s.SrcPort!=syn.SrcPort{continue}
  r,e:=server.HandleSegment(s,time.Now());if e!=nil{report(e);return}
  if r.AckNeeded{if e=emit(server.ACKSegment(r.Ack));e!=nil{report(e);return}}
 }}()
 go func(){defer wg.Done();tick:=time.NewTicker(5*time.Millisecond);defer tick.Stop();for{
  select{case <-ctx.Done():return;case <-tick.C:if _,e:=server.EmitRetransmitDue(time.Now());e!=nil{report(e);return}}
 }}()
 defer func(){cancel();_ = raw.Close();wg.Wait()}()
 cert,e:=tls.LoadX509KeyPair(os.Getenv("H3443_CERT"),os.Getenv("H3443_KEY"));if e!=nil{t.Fatal("fixture certificate load")}
 route,e:=hex.DecodeString(h3443RouteKeyHex);if e!=nil{t.Fatal("fixture key parse")}
 store,e:=NewV4EpochStore(1);if e!=nil{t.Fatal(e)}
 leases,e:=logicaltunnel.NewLeaseRegistry(netip.MustParsePrefix("10.66.0.0/24"),32);if e!=nil{t.Fatal(e)}
 ss,e:=EstablishServerV4(ctx,server,ServerAdmissionConfig{
 TLS:ServerConfig{ServerName:"target.test",RouteKey:route,TLSConfig:&tls.Config{Certificates:[]tls.Certificate{cert}},Timeout:20*time.Second},
 ExpectedUsername:"fixture",ExpectedPassword:h3443Password,ServerLimit:1400,AllocateLease:func(r AdmissionRequest)(string,error){return V4AllocateAutomaticLease(leases,r)},
 },V4ServerOptions{DataPlaneReady:true,Epochs:store,ownerBridge:&b})
 if e!=nil{select{case pe:=<-errCh:t.Fatalf("server protected admission %v packet %v",e,pe);default:t.Fatal(e)}}
 snap,e:=ss.ColdSnapshot();if e!=nil{t.Fatal(e)}
 epoch:=snap.Epoch();lease,e:=ss.AuthenticatedLeaseIPv4();if e!=nil{t.Fatal(e)}
 if weak&&(!fragmented.Load()||!retried.Load()){t.Fatal("weak fixture missing actual split/RTO")}
 cl,sl:=snap.RecordLimits()
 r:=map[string]any{"snapshot_proof":h3443Proof(snap,os.Getenv("H3443_NONCE")),"record_limits":[2]uint16{cl,sl},"uid":os.Geteuid(),"real_server_commit":true,"peer_tls_end":b.tx.Load(),"epoch":hex.EncodeToString(epoch[:]),"authenticated_inner_lease":lease,"nat_ip":syn.SrcIP,"nat_port":syn.SrcPort,"original_syn_mss":syn.MSS,"weak":weak,"fragmented":fragmented.Load(),"actual_retry":retried.Load(),"test_marker_len":len(marker),"scope":"PRIVATE_GO_TLS_FIXTURE_OWNER_NOT_M4"}
 j,_:=json.Marshal(r);fmt.Printf("H3443_SERVER_JSON=%s\n",j)
 // Keep the legitimate raw test owner available for the client's final ACK.
 time.Sleep(4*time.Second)
}
