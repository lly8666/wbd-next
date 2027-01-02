package faketcp

import (
    "testing"
    "time"
)

// This is deliberately a counterexample/observation of the existing source,
// not a new implementation or a passing virtual carrier test.
// A packet following the last TLS bytes can already be received before Detach
// once the peer sees the cumulative ACK. The current client stream has no
// distinction between those opaque byte strings before detach.
func TestH3428ObservedClientPreDetachEarlyPayloadChangesBoundary(t *testing.T) {
    flow:=ClientFlow{LocalIP:[4]byte{192,0,2,2},PeerIP:[4]byte{192,0,2,1},LocalPort:41031,PeerPort:443}
    var emitted []Segment
    a,err:=NewClientAssociation(flow,100,time.Second,func(s Segment)error{emitted=append(emitted,s);return nil})
    if err!=nil{t.Fatal(err)}
    defer a.Close()
    if err=a.Start(time.Now());err!=nil{t.Fatal(err)}
    synack:=Segment{SrcIP:flow.PeerIP,DstIP:flow.LocalIP,SrcPort:flow.PeerPort,DstPort:flow.LocalPort,Seq:200,Ack:101,Flags:FlagSYN|FlagACK,Window:65535}
    if err=a.HandleSegment(synack,time.Now());err!=nil{t.Fatal(err)}
    tls:=synack
    tls.Flags=FlagACK|FlagPSH
    tls.Seq=201
    tls.Payload=[]byte{1,2,3}
    if err=a.HandleSegment(tls,time.Now());err!=nil{t.Fatal(err)}
    if got:=emitted[len(emitted)-1].Ack;got!=204{t.Fatalf("original cold ACK got %d",got)}
    // The TLS consumer reads the original reply. The existing association
    // remains ESTABLISHED while the higher layer validates and exports keys.
    b:=make([]byte,3)
    n,err:=a.BootstrapConn().Read(b)
    if err!=nil||n!=3{t.Fatalf("bootstrap read n=%d err=%v",n,err)}
    early:=tls
    early.Seq=204
    early.Payload=[]byte{9,8,7,6}
    if err=a.HandleSegment(early,time.Now());err!=nil{t.Fatal(err)}
    if got:=emitted[len(emitted)-1].Ack;got!=208{t.Fatalf("observed ACK no longer demonstrates counterexample: %d",got)}
    h,err:=a.Detach()
    if err!=nil{t.Fatal(err)}
    if h.ReceiveNext!=208{t.Fatalf("observed detached boundary no longer demonstrates counterexample: %d",h.ReceiveNext)}
    // This frame is now behind the incorrectly advanced boundary. The
    // current old-TLS ACK classifier cannot distinguish its provenance.
    handled,err:=a.RepeatGameColdFinalACK(&early)
    if !handled||err!=nil{t.Fatalf("counterexample changed: old duplicate handled=%t err=%v",handled,err)}
    t.Logf("H3428_OBSERVED_PREDETACH: expected_tls_end=204 actual_receive_boundary=%d early_bytes=4 old_duplicate_classified=%t",h.ReceiveNext,handled)
}
