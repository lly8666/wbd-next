//go:build windows

package faketcp

import (
    "errors"
    "io"
    "net/netip"
    "testing"
    "unsafe"
)

// A pure ABI/layout test; does not pretend to own a real pcap_t or give
// original-Go TLS credentials to a fake driver.
func TestNpcapNativeFnsV1Layout(t *testing.T) {
    pointer := unsafe.Sizeof(uintptr(0))
    if unsafe.Sizeof(NpcapNativeFnsV1{}) != 6*pointer {
        t.Fatal("Rust NpcapFns sendqueue layout changed")
    }
    if unsafe.Offsetof(NpcapNativeFnsV1{}.SendPacket) != pointer ||
        unsafe.Offsetof(NpcapNativeFnsV1{}.GetEvent) != 2*pointer ||
        unsafe.Offsetof(NpcapNativeFnsV1{}.QueueAlloc) != 3*pointer ||
        unsafe.Offsetof(NpcapNativeFnsV1{}.QueueTransmit) != 4*pointer ||
        unsafe.Offsetof(NpcapNativeFnsV1{}.QueueDestroy) != 5*pointer {
        t.Fatal("C function table field offsets changed")
    }
}
func TestNpcapNativeCaptureRequiresLiveOwnedLoan(t *testing.T) {
    lease := &NpcapNativeCaptureLease{}
    if _,err:=lease.Native();!errors.Is(err,ErrNpcapClosed){
        t.Fatalf("empty lease produced native authority: %v",err)
    }
    if err:=lease.CloseAfterRustJoin();err!=nil{t.Fatal(err)}
    if err:=lease.CloseAfterRustJoin();err!=nil{t.Fatal(err)}
    if _,err:=lease.Native();!errors.Is(err,ErrNpcapClosed){
        t.Fatalf("closed lease produced native authority: %v",err)
    }
}

func TestNpcapNativeGameColdReadTimeoutYieldsBeforeCaptureLoan(t *testing.T){
 e:=&NpcapEndpoint{gate:newNpcapCallGate(1)}
 done:=make(chan struct{});reads:=0
 _,_,err:=e.readSegmentUntil(1,done,func(_ **pcapHeader,_ *uintptr)int32{
  reads++;if reads==3{close(done)};return 0
 })
 if !errors.Is(err,ErrNpcapClosed)||reads!=3{t.Fatalf("idle NPF never yielded: %d %v",reads,err)}
 if !e.gate.close(){t.Fatal("NPF gate cannot join after signal")}
 e.gate.wait()
}
func TestNpcapNativeGameColdReadKeepsGenuineEOF(t *testing.T){
 e:=&NpcapEndpoint{gate:newNpcapCallGate(1)};done:=make(chan struct{})
 _,_,err:=e.readSegmentUntil(1,done,func(_ **pcapHeader,_ *uintptr)int32{return -2})
 if !errors.Is(err,io.EOF){t.Fatalf("unexpected NPF EOF masked: %v",err)}
 close(done);reads:=0
 _,_,err=e.readSegmentUntil(1,done,func(_ **pcapHeader,_ *uintptr)int32{reads++;return -2})
 if !errors.Is(err,ErrNpcapClosed)||reads!=0{t.Fatalf("read after transfer: %d %v",reads,err)}
}

func TestNpcapNativeNonblockingIsRequiredAfterReaderJoin(t *testing.T) {
    for _,tc:=range []struct{set,get int32;ok bool}{
        {0,1,true},{0,0,false},{-1,1,false},{-1,-1,false},{0,-1,false},
    }{
        if got:=npcapNativeNonblockingReadback(tc.set,tc.get);got!=tc.ok{
            t.Fatalf("unqualified capture would be lent to Rust: set=%d get=%d got=%t",tc.set,tc.get,got)
        }
    }
}

func TestWinXDPColdOuterIPv6FrameAndExactTuple(t *testing.T){
    local:=netip.MustParseAddr("2001:db8:1::2").As16()
    peer:=netip.MustParseAddr("2001:db8:2::3").As16()
    cfg:=NpcapConfig{Device:"\\Device\\NPF_{12345678-1234-1234-1234-123456789abc}",
      SourceMAC:[6]byte{2,1,2,3,4,5},NextHopMAC:[6]byte{2,6,7,8,9,10},
      Flow:NpcapFlow{LocalIP6:local,PeerIP6:peer,LocalPort:43000,PeerPort:443},Persona:PacketPersonaWindows11,Generation:1}
    seg:=Segment{SrcIP6:local,DstIP6:peer,SrcPort:43000,DstPort:443,Seq:7,Flags:FlagSYN,Window:65535,MSS:1400,MSSSet:true,SACKPermitted:true,WindowScaleSet:true,WindowScale:DefaultWindowScale}
    packet,frame,err:=encodeNpcapOutbound(seg,cfg,0)
    if err!=nil||len(frame)!=14+len(packet)||frame[12]!=0x86||frame[13]!=0xdd{t.Fatalf("cold IPv6 frame: %v",err)}
    reverse:=NpcapFlow{LocalIP6:peer,PeerIP6:local,LocalPort:443,PeerPort:43000}
    parsed,_,ok,err:=decodeNpcapInbound(frame,reverse)
    if err!=nil||!ok||parsed.SrcIP6!=local||parsed.DstIP6!=peer||parsed.MSS!=1400{t.Fatalf("cold IPv6 tuple: %t %v %#v",ok,err,parsed)}
    reverse.PeerIP6[9]^=1
    if _,_,ok,err=decodeNpcapInbound(frame,reverse);ok||err!=nil{t.Fatalf("foreign IPv6 tuple reached cold parser: %t %v",ok,err)}
}

func TestH3357DivertColdCandidateSyntheticHeaderExactTuple(t *testing.T){
 for _,v6:=range []bool{false,true}{
  cfg:=NpcapConfig{Generation:2,Persona:PacketPersonaWindows11}
  cfg.Flow.LocalPort=43001;cfg.Flow.PeerPort=443
  seg:=Segment{SrcPort:43001,DstPort:443,Flags:FlagSYN,Seq:9,Window:65535,MSS:1240,MSSSet:true}
  reverse:=NpcapFlow{LocalPort:443,PeerPort:43001}
  if v6{
   cfg.Flow.LocalIP6=netip.MustParseAddr("2001:db8::2").As16()
   cfg.Flow.PeerIP6=netip.MustParseAddr("2001:db8::3").As16()
   seg.SrcIP6=cfg.Flow.LocalIP6;seg.DstIP6=cfg.Flow.PeerIP6
   reverse.LocalIP6=seg.DstIP6;reverse.PeerIP6=seg.SrcIP6
  }else{
   cfg.Flow.LocalIP=netip.MustParseAddr("192.0.2.2").As4()
   cfg.Flow.PeerIP=netip.MustParseAddr("192.0.2.3").As4()
   seg.SrcIP=cfg.Flow.LocalIP;seg.DstIP=cfg.Flow.PeerIP
   reverse.LocalIP=seg.DstIP;reverse.PeerIP=seg.SrcIP
  }
  if cfg.Validate()==nil{t.Fatal("L3 without MAC must not pass L2 config")}
  frame,err:=encodeNativeColdCandidateFrame(seg,cfg,7,true)
  if err!=nil||len(frame)<54{t.Fatalf("L3 cold frame v6=%t err=%v",v6,err)}
  for _,b:=range frame[:12]{if b!=0{t.Fatal("not a synthetic private envelope")}}
  parsed,packet,ok,err:=decodeNpcapInbound(frame,reverse)
  if err!=nil||!ok||parsed.SrcPort!=43001||len(packet)!=len(frame)-14{t.Fatalf("tuple v6=%t ok=%t err=%v",v6,ok,err)}
  seg.SrcPort++
  if _,err=encodeNativeColdCandidateFrame(seg,cfg,7,true);!errors.Is(err,ErrNpcapOutboundFlow){t.Fatalf("foreign port accepted: %v",err)}
  if _,err=encodeNativeColdCandidateFrame(seg,cfg,7,false);err==nil{t.Fatal("L2 path accepted absent MAC")}
 }
}
