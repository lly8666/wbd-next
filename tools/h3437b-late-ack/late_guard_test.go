package guard

import (
 "context"
 "encoding/binary"
 "sync"
 "testing"
 "time"
 "github.com/lly8666/wobuzhidao/internal/faketcp"
)
type receipt struct{seg faketcp.Segment;wire []byte;time time.Time}
func originalDetached(t *testing.T)(*faketcp.ClientAssociation,faketcp.ClientHandoff,chan receipt,*bool){
 t.Helper()
 if e:=faketcp.SetPublicV4AdvertisedMSS(1420);e!=nil{t.Fatal(e)}
 flow:=faketcp.ClientFlow{LocalIP:[4]byte{192,0,2,2},PeerIP:[4]byte{192,0,2,1},LocalPort:41301,PeerPort:443}
 out:=make(chan receipt,16);capture:=new(bool)
 var mu sync.Mutex
 id:=uint16(1)
 assoc,e:=faketcp.NewClientAssociation(flow,100,time.Second,func(s faketcp.Segment)error{
  mu.Lock();wire:=faketcp.MarshalSegment(s,id,faketcp.PacketPersonaLegacy);id++;mu.Unlock()
  if *capture{out<-receipt{s,wire,time.Now()}};return nil
 });if e!=nil{t.Fatal(e)}
 if e=assoc.Start(time.Now());e!=nil{t.Fatal(e)}
 synack:=faketcp.Segment{SrcIP:flow.PeerIP,DstIP:flow.LocalIP,SrcPort:flow.PeerPort,DstPort:flow.LocalPort,Seq:200,Ack:101,Flags:faketcp.FlagSYN|faketcp.FlagACK,Window:65535,WindowScaleSet:true,WindowScale:8}
 if e=assoc.HandleSegment(synack,time.Now());e!=nil{t.Fatal(e)}
 data:=synack;data.Flags=faketcp.FlagACK|faketcp.FlagPSH;data.Seq=201;data.Payload=[]byte{1,2,3}
 if e=assoc.HandleSegment(data,time.Now());e!=nil{t.Fatal(e)}
 b:=make([]byte,3);if n,e:=assoc.BootstrapConn().Read(b);n!=3||e!=nil{t.Fatal("source bootstrap read")}
 h,e:=assoc.Detach();if e!=nil{t.Fatal(e)}
 *capture=true
 return assoc,h,out,capture
}
func check(t *testing.T,r receipt,h faketcp.ClientHandoff,w uint16)uint16{
 t.Helper()
 if r.seg.Seq!=h.SendNext||r.seg.Ack!=h.ReceiveNext||r.seg.Flags!=faketcp.FlagACK||r.seg.Window!=w||len(r.seg.Payload)!=0||r.seg.SACKN!=0{t.Fatalf("frozen ACK source fields %+v expected window=%d",r.seg,w)}
 if len(r.wire)!=40{t.Fatalf("wire len %d",len(r.wire))}
 p,e:=faketcp.ParseIPv4TCP(r.wire);if e!=nil||p.Seq!=r.seg.Seq||p.Ack!=r.seg.Ack||p.Window!=w||p.Flags!=faketcp.FlagACK||len(p.Payload)!=0{t.Fatal("original marshaled ACK fields mismatch")}
 return binary.BigEndian.Uint16(r.wire[4:6])
}
func recv(t *testing.T,out chan receipt)receipt{
 t.Helper();select{case r:=<-out:return r;case <-time.After(6*time.Second):t.Fatal("source guard timeout");return receipt{}}
}
func TestH3437BLateOriginalSixActualTimers(t *testing.T){
 a,h,out,_:=originalDetached(t);defer a.Close()
 ok,e:=a.RepeatGameColdFinalACK(nil);if !ok||e!=nil{t.Fatal("original immediate ACK")}
 prior:=check(t,recv(t,out),h,65535)
 ctx,cancel:=context.WithCancel(context.Background());defer cancel()
 begin:=time.Now();repeatOriginalDetachedTLSFinalACK(ctx,a)
 delays:=[]time.Duration{80,240,560,1120,2240,4480}
 var actual []int64
 for _,ms:=range delays{
  r:=recv(t,out);id:=check(t,r,h,0);if id!=prior+1{t.Fatalf("IP-ID %d after %d",id,prior)};prior=id
  elapsed:=r.time.Sub(begin);want:=ms*time.Millisecond
  if elapsed<want-25*time.Millisecond||elapsed>want+750*time.Millisecond{t.Fatalf("guard timer got %v want %v",elapsed,want)}
  actual=append(actual,elapsed.Milliseconds())
 }
 select{case <-out:t.Fatal("seventh submission");case <-time.After(100*time.Millisecond):}
 t.Logf("H3437B_ORIGINAL_LATE immediate_window=65535 late_window=0 timers_ms=%v count=6 ipid_increments=true exact_tcp_no_payload=true",actual)
}
func TestH3437BLateOwnedCancelJoin(t *testing.T){
 a,h,out,_:=originalDetached(t);defer a.Close()
 ctx,cancel:=context.WithCancel(context.Background())
 done:=h3437bOwnedGuard(ctx,a)
 _=check(t,recv(t,out),h,0)
 cancel()
 select{case <-done:case <-time.After(time.Second):t.Fatal("owned guard cancellation did not join")}
 select{case <-out:t.Fatal("late submission after joined cancel");case <-time.After(600*time.Millisecond):}
 t.Log("H3437B_OWNED_GUARD cancel_returned=true subsequent_submit=0")
}
