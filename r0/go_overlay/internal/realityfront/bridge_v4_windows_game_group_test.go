//go:build windows && wbd_v4_embedded_go
package realityfront

import (
 "context"
 "errors"
 "testing"
 "time"

 "github.com/lly8666/wobuzhidao/internal/faketcp"
)

// Protected GameFec is the SAME original Go V4 TLV as the Linux owner.
// This unit prevents accepting unknown profile selectors before creating a
// native Rust group; it never claims Game M4/kernel/WinForms product PASS.
func TestM0WindowsGameFecProtectedExtensionBounds(t *testing.T){
 client:=make([]*faketcp.ClientAssociation,2)
 server:=make([]*faketcp.ServerAssociation,2)
 for _,invalid:=range []uint8{8,255}{
  _,err:=V4WindowsEstablishOriginalGameClientGroup(
   context.Background(),"",client,ClientAdmissionConfig{},invalid)
  if !errors.Is(err,ErrAdmissionUnsupported){
   t.Fatalf("untrusted Game2 FEC2 client profile=%d admitted: %v",invalid,err)
  }
  _,err=V4WindowsEstablishOriginalGameServerGroup(
   context.Background(),"",server,ServerAdmissionConfig{},nil,invalid)
  if !errors.Is(err,ErrAdmissionUnsupported){
   t.Fatalf("untrusted Game2 FEC2 server profile=%d admitted: %v",invalid,err)
  }
 }
 // H2202: the SECOND optional client byte is the *new* protected
 // startup-padding selector, not another FEC2 profile. In particular,
 // (GameFec=off, Padding=tls) is legal V2 configuration and must not be
 // misclassified as conflicting FEC. Unknown padding is fail-closed.
 _,err:=V4WindowsEstablishOriginalGameClientGroup(
  context.Background(),"",client,ClientAdmissionConfig{},0,3)
 if !errors.Is(err,ErrAdmissionUnsupported){
  t.Fatalf("unknown V2 Game2 startup padding accepted: %v",err)
 }
 _,err=V4WindowsEstablishOriginalGameClientGroup(
  context.Background(),"",client,ClientAdmissionConfig{},0,0,1)
 if !errors.Is(err,ErrAdmissionParams){
  t.Fatalf("extra V2 Game2 extension fields accepted: %v",err)
 }
 // With a valid original Game carrier policy, a valid padding value must
 // reach the real-association guard and reject these nil associations.
 policy,policyErr:=FixedPolicyForClient(2,4)
 if policyErr!=nil{t.Fatalf("source Game2 carrier policy: %v",policyErr)}
 cfg:=ClientAdmissionConfig{Policy:policy,DesiredLanes:2}
 _,err=V4WindowsEstablishOriginalGameClientGroup(
  context.Background(),"",client,cfg,0,1)
 if !errors.Is(err,ErrAdmissionParams){
  t.Fatalf("valid Game2 V2 tls padding did not reach association guard: %v",err)
 }
 // The server's optional argument is STILL only GameFec; the verified
 // client padding comes from each TLS session and may never be forced by
 // a second local server argument.
 _,err=V4WindowsEstablishOriginalGameServerGroup(
  context.Background(),"",server,ServerAdmissionConfig{},nil,0,1)
 if !errors.Is(err,ErrAdmissionParams){
  t.Fatalf("untrusted server-side startup override accepted: %v",err)
 }
}

func TestM0WindowsGameOriginalV3CarrierPolicyMatchesLinuxFixedFour(t *testing.T){
 for _,lanes:=range []int{2,4}{
  policy,err:=FixedPolicyForClient(lanes,4)
  if err!=nil{t.Fatalf("Linux original V3 Game%d policy: %v",lanes,err)}
  // With missing actual associations we must reach the original
  // authenticated per-lane association check, not reject the legitimate
  // V3 fixed4 outer carrier before original TLS can even begin.
  cfg:=ClientAdmissionConfig{Policy:policy,DesiredLanes:uint8(lanes)}
  clients:=make([]*faketcp.ClientAssociation,lanes)
  _,err=V4WindowsEstablishOriginalGameClientGroup(
   context.Background(),"",clients,cfg,0)
  if !errors.Is(err,ErrAdmissionParams){
   t.Fatalf("original Game%d fixed4 V3 policy rejected before TLS: %v",lanes,err)
  }
 }
}

func TestM0WindowsGame4StaggeredNativeStageBoundedPartialNoInventedLane(t *testing.T){
 var rows [4]v4WindowsGameRawRecord
 rows[0].Lane=1
 rows[0].Length=51
 rows[0].PacketNumber=2
 rows[0].LogicalID=8
 rows[0].Wire[0]=0x10
 partial,err:=decodeOriginalGameStagedRecords(rows[:],1)
 if err!=nil||len(partial)!=1||partial[0].Lane!=1||len(partial[0].Wire)!=51 {
  t.Fatalf("delayed Game4 group forced all four copies: %v %#v",err,partial)
 }
 // The first due record gets independent private caller bytes.
 rows[0].Wire[0]=0xaa
 if partial[0].Wire[0]!=0x10{t.Fatal("borrowed unsafe native staged buffer")}
 empty,err:=decodeOriginalGameStagedRecords(rows[:],0)
 if err!=nil||len(empty)!=0{t.Fatal("no due record is not a real error")}
 if _,err=decodeOriginalGameStagedRecords(rows[:],5);err==nil{
  t.Fatal("native over-limit result was accepted")
 }
 rows[1]=rows[0]
 if _,err=decodeOriginalGameStagedRecords(rows[:],2);err==nil{
  t.Fatal("same lane counted twice in one real NPF batch")
 }
 rows[1].Lane=2
 records,err:=decodeOriginalGameStagedRecords(rows[:],2)
 if err!=nil||len(records)!=2||records[1].Lane!=2{
  t.Fatal("independently due lane must be accepted",err)
 }
}

func TestH2702WindowsGameColdCancelWakesSender(t *testing.T){
 flow:=faketcp.ClientFlow{LocalIP:[4]byte{192,0,2,1},PeerIP:[4]byte{192,0,2,2},LocalPort:41031,PeerPort:443}
 emitted:=make(chan struct{},1)
 assoc,err:=faketcp.NewClientAssociation(flow,100,time.Second,func(seg faketcp.Segment)error{
  if len(seg.Payload)>0{select{case emitted<-struct{}{}:default:}}
  return nil
 })
 if err!=nil{t.Fatal(err)}
 defer assoc.Close()
 if err=assoc.Start(time.Now());err!=nil{t.Fatal(err)}
 if err=assoc.HandleSegment(faketcp.Segment{SrcIP:flow.PeerIP,DstIP:flow.LocalIP,SrcPort:443,DstPort:41031,Seq:500,Ack:101,Flags:faketcp.FlagSYN|faketcp.FlagACK,Window:65535},time.Now());err!=nil{t.Fatal(err)}
 policy,err:=FixedPolicyForClient(2,4)
 if err!=nil{t.Fatal(err)}
 cfg:=ClientAdmissionConfig{TLS:ClientConfig{ServerName:"target.test",RouteKey:make([]byte,32),Timeout:30*time.Second},Username:"game-fec",Password:"secret",TunnelID:[]byte("gamefec012345678"),ClientLimit:1400,LaneID:1,DesiredLanes:2,Policy:policy}
 ctx,cancel:=context.WithCancel(context.Background());defer cancel()
 done:=make(chan error,1)
 go func(){_,e:=establishWindowsGameLaneTLS(ctx,assoc,cfg,[16]byte{1},0,0,ClientQoS{});done<-e}()
 select{case <-emitted:case e:=<-done:t.Fatalf("TLS did not enter original send: %v",e);case <-time.After(5*time.Second):t.Fatal("no ClientHello")}
 // The original emitter has returned without any peer ACK.
 select{case e:=<-done:t.Fatalf("unacknowledged write unexpectedly finished: %v",e);case <-time.After(50*time.Millisecond):}
 cancel()
 select{
 case e:=<-done:
  if !errors.Is(e,context.Canceled)||assoc.State()!=faketcp.ClientAssociationClosed{t.Fatalf("cancel did not abort original association: %v state=%v",e,assoc.State())}
 case <-time.After(3*time.Second):t.Fatal("canceled cold sender still waiting on original deadline")
 }
}
