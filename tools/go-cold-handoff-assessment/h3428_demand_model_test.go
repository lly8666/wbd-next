package faketcp

import (
    "bytes"
    "testing"
    "time"
)

// Candidate scheduler logic only. The real TLS read-wait event hook and
// physical sole-reader integration are NOT implemented by this pure model.
type h3428DemandModel struct {
    demand bool
    stopped bool
}
func (g *h3428DemandModel) canRead(a *ClientAssociation) bool {
    return !g.stopped && (g.demand || a.sender.Pending()!=0)
}
func (g *h3428DemandModel) feed(a *ClientAssociation,s Segment,now time.Time) error {
    before:=a.bootstrap.NextSeq()
    err:=a.HandleSegment(s,now)
    if a.bootstrap.NextSeq()!=before { g.demand=false }
    return err
}
func (g *h3428DemandModel) needMore(){if !g.stopped {g.demand=true}}
func (g *h3428DemandModel) stop(){g.stopped=true;g.demand=false}

func TestH3428DemandModelKeepsEarlyPayloadForNativeOwner(t *testing.T) {
    flow:=ClientFlow{LocalIP:[4]byte{192,0,2,2},PeerIP:[4]byte{192,0,2,1},LocalPort:41031,PeerPort:443}
    var emitted []Segment
    a,err:=NewClientAssociation(flow,100,time.Second,func(s Segment)error{emitted=append(emitted,s);return nil})
    if err!=nil{t.Fatal(err)}
    defer a.Close()
    now:=time.Now()
    if err=a.Start(now);err!=nil{t.Fatal(err)}
    synack:=Segment{SrcIP:flow.PeerIP,DstIP:flow.LocalIP,SrcPort:flow.PeerPort,DstPort:flow.LocalPort,Seq:200,Ack:101,Flags:FlagSYN|FlagACK,Window:65535}
    if err=a.HandleSegment(synack,now);err!=nil{t.Fatal(err)}
    g:=&h3428DemandModel{}
    // Exact source Sender demand permits pure ACKs while TLS has no read demand.
    pending:=a.sender.Enqueue([]byte{42},now)
    if pending==nil||!g.canRead(a){t.Fatal("missing pending sender demand")}
    beforeRetry:=len(emitted)
    retried,err:=a.EmitRetransmitDue(now.Add(3*time.Second))
    if err!=nil||!retried||len(emitted)!=beforeRetry+1||emitted[len(emitted)-1].Seq!=pending.Seq || !bytes.Equal(emitted[len(emitted)-1].Payload,pending.Payload) {
      t.Fatal("original sender retry changed")
    }
    ack:=synack;ack.Flags=FlagACK;ack.Seq=201;ack.Ack=a.sender.NextSeq()
    if err=g.feed(a,ack,now);err!=nil{t.Fatal(err)}
    if a.sender.Pending()!=0||g.canRead(a){t.Fatal("pure ACK should clear sender demand without TLS bytes")}
    // A real empty BootstrapStream read would now demand more bytes; simulate
    // the event explicitly. Future out-of-order DATA leaves current next
    // unchanged and must not stop reading the missing segment.
    g.needMore()
    // The first reply frame may cumulatively acknowledge the outstanding
    // request. Keep this exact pending request state until the piggyback.
    if a.sender.Enqueue([]byte{43},now)==nil{t.Fatal("request pending")}
    ack.Ack=a.sender.NextSeq()
    future:=ack;future.Flags=FlagACK|FlagPSH;future.Seq=203;future.Payload=[]byte{3,4}
    if !g.canRead(a){t.Fatal("missing read demand")}
    if err=g.feed(a,future,now);err!=nil{t.Fatal(err)}
    if a.bootstrap.NextSeq()!=201||!g.canRead(a)||a.sender.Pending()!=0{t.Fatal("out-of-order reply must clear piggyback ACK and leave read demand live")}
    if err=g.feed(a,future,now);err!=nil{t.Fatal(err)}
    if !g.canRead(a){t.Fatal("duplicate out-of-order frame must leave demand live")}
    first:=future;first.Seq=201;first.Payload=[]byte{1,2}
    if err=g.feed(a,first,now);err!=nil{t.Fatal(err)}
    if a.bootstrap.NextSeq()!=205||g.canRead(a){t.Fatal("contiguous progress must stop read permission")}
    var got [4]byte
    n,err:=a.BootstrapConn().Read(got[:])
    if err!=nil||n!=4||!bytes.Equal(got[:],[]byte{1,2,3,4}){t.Fatalf("read reply prefix n=%d err=%v",n,err)}
    // Another true TLS read-wait event for the remaining final bytes.
    g.needMore()
    last:=future;last.Seq=205;last.Payload=[]byte{5,6,7}
    if err=g.feed(a,last,now);err!=nil{t.Fatal(err)}
    if g.canRead(a)||a.bootstrap.NextSeq()!=208{t.Fatal("final reply did not pause")}
    n,err=a.BootstrapConn().Read(got[:3])
    if err!=nil||n!=3||!bytes.Equal(got[:3],[]byte{5,6,7}){t.Fatalf("read final piece n=%d err=%v",n,err)}
    early:=last;early.Seq=208;early.Payload=[]byte{9,8,7,6}
    // The next datagram is deliberately not passed to HandleSegment: in
    // implementation it remains on TAP or in the sole owner's in-flight slot.
    if g.canRead(a){t.Fatal("early native datagram may be consumed by Go")}
    g.stop()
    g.needMore()
    if g.canRead(a){t.Fatal("Stop must not restart RX")}
    h,err:=a.Detach()
    if err!=nil{t.Fatal(err)}
    if h.ReceiveNext!=208{t.Fatalf("expected final TLS boundary 208 got %d",h.ReceiveNext)}
    before:=len(emitted)
    handled,err:=a.RepeatGameColdFinalACK(&last)
    if !handled||err!=nil||len(emitted)!=before+1{t.Fatal("frozen final ACK guard must still work")}
    frozen:=emitted[len(emitted)-1]
    if frozen.Seq!=h.SendNext||frozen.Ack!=h.ReceiveNext||frozen.Flags!=FlagACK||len(frozen.Payload)!=0{t.Fatalf("unexpected final ACK %+v",frozen)}
    handled,err=a.RepeatGameColdFinalACK(&early)
    if handled||err!=nil{t.Fatal("native early datagram treated as old TLS")}
    t.Logf("H3428_DEMAND_MODEL: final_tls_boundary=%d native_early_unfed=true sender_ack=true retry=true piggyback_ack=true out_of_order=true duplicate=true stop=true",h.ReceiveNext)
}
