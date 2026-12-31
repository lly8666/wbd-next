//go:build windows

package faketcp

import (
 "context"
 "encoding/binary"
 "errors"
 "net/netip"
 "testing"
 "time"
 "golang.org/x/net/dns/dnsmessage"
)

func TestPlan029PhysicalDNSFrameDoesNotUseTunnelOrSystemResolver(t *testing.T){
 c:=PhysicalDNSConfig{
  Device:"\\Device\\NPF_{12345678-1234-1234-1234-123456789abc}",
  InterfaceIndex:19,SourceMAC:[6]byte{1,2,3,4,5,6},NextHopMAC:[6]byte{7,8,9,10,11,12},
  Source4:netip.MustParseAddr("192.168.1.2"),Resolver4:netip.MustParseAddr("192.168.1.1"),
 }
 name,_:=dnsmessage.NewName("vpn.example.")
 q,e:=(&dnsmessage.Message{Header:dnsmessage.Header{ID:55,RecursionDesired:true},Questions:[]dnsmessage.Question{{Name:name,Type:dnsmessage.TypeA,Class:dnsmessage.ClassINET}}}).Pack()
 if e!=nil{t.Fatal(e)}
 wire,e:=physicalDNSFrame(c,52000,q,55);if e!=nil{t.Fatal(e)}
 if string(wire[:6])!=string(c.NextHopMAC[:])||string(wire[6:12])!=string(c.SourceMAC[:]){t.Fatal("wrong original physical Ethernet destination")}
 if got:=binary.BigEndian.Uint16(wire[12:14]);got!=0x800{t.Fatalf("ether type %x",got)}
 if len(wire)!=14+20+8+len(q){t.Fatal("packet length")}
 if physicalDNSChecksumFold(physicalDNSChecksumSum(wire[14:34]))!=0{t.Fatal("IPv4 checksum")}
 src,dst:=c.Source4.As4(),c.Resolver4.As4()
 if physicalDNSChecksumFold(physicalDNSPseudoSum(src[:],dst[:],wire[34:]))!=0{t.Fatal("UDP checksum")}
}

func TestPlan029PhysicalDNSRejectedOffPathAndWrongTransaction(t *testing.T){
 c:=PhysicalDNSConfig{Device:"\\Device\\NPF_{12345678-1234-1234-1234-123456789abc}",
 InterfaceIndex:19,SourceMAC:[6]byte{1,2,3,4,5,6},NextHopMAC:[6]byte{7,8,9,10,11,12},
 Source4:netip.MustParseAddr("192.168.1.2"),Resolver4:netip.MustParseAddr("192.168.1.1")}
 name,_:=dnsmessage.NewName("vpn.example.")
 resp,e:=(&dnsmessage.Message{Header:dnsmessage.Header{ID:77,Response:true,RecursionAvailable:true},
 Questions:[]dnsmessage.Question{{Name:name,Type:dnsmessage.TypeA,Class:dnsmessage.ClassINET}},
 Answers:[]dnsmessage.Resource{{Header:dnsmessage.ResourceHeader{Name:name,Type:dnsmessage.TypeA,Class:dnsmessage.ClassINET,TTL:25},
 Body:&dnsmessage.AResource{A:[4]byte{203,0,113,7}}}}}).Pack()
 if e!=nil{t.Fatal(e)}
 reverse:=c;reverse.Source4,reverse.Resolver4=c.Resolver4,c.Source4
 reverse.SourceMAC,reverse.NextHopMAC=c.NextHopMAC,c.SourceMAC
 frame,e:=physicalDNSFrame(reverse,53,resp,77)
 if e==nil{t.Fatal("TX forbids privileged source port by design")}
 // A received DNS response needs the inverse UDP tuple; assemble it from
 // the validated source packet then update port and its UDP checksum.
 frame,e=physicalDNSFrame(reverse,52000,resp,77);if e!=nil{t.Fatal(e)}
 binary.BigEndian.PutUint16(frame[34:36],53);binary.BigEndian.PutUint16(frame[36:38],52000)
 binary.BigEndian.PutUint16(frame[40:42],0)
 src,dst:=reverse.Source4.As4(),reverse.Resolver4.As4()
 binary.BigEndian.PutUint16(frame[40:42],physicalDNSChecksumFold(physicalDNSPseudoSum(src[:],dst[:],frame[34:])))
 ips,ok:=physicalDNSReply(frame,c,52000,77,name)
 if !ok||len(ips)!=1||ips[0]!=netip.MustParseAddr("203.0.113.7"){t.Fatalf("valid physical reply %v %v",ips,ok)}
 if _,ok:=physicalDNSReply(frame,c,52000,78,name);ok{t.Fatal("mismatched transaction accepted")}
 frame[26]=1
 if _,ok:=physicalDNSReply(frame,c,52000,77,name);ok{t.Fatal("off-path source accepted")}
}


func plan029PhysicalReplyFrame(t *testing.T,query dnsmessage.Name,answers []dnsmessage.Resource) ([]byte,PhysicalDNSConfig){
 t.Helper()
 c:=PhysicalDNSConfig{Device:"\\Device\\NPF_{12345678-1234-1234-1234-123456789abc}",
 InterfaceIndex:19,SourceMAC:[6]byte{1,2,3,4,5,6},NextHopMAC:[6]byte{7,8,9,10,11,12},
 Source4:netip.MustParseAddr("192.168.1.2"),Resolver4:netip.MustParseAddr("192.168.1.1")}
 resp,e:=(&dnsmessage.Message{Header:dnsmessage.Header{ID:99,Response:true,RecursionAvailable:true},
 Questions:[]dnsmessage.Question{{Name:query,Type:dnsmessage.TypeA,Class:dnsmessage.ClassINET}},
 Answers:answers}).Pack()
 if e!=nil{t.Fatal(e)}
 inverse:=c
 inverse.Source4,inverse.Resolver4=c.Resolver4,c.Source4
 inverse.SourceMAC,inverse.NextHopMAC=c.NextHopMAC,c.SourceMAC
 frame,e:=physicalDNSFrame(inverse,50000,resp,99)
 if e!=nil{t.Fatal(e)}
 binary.BigEndian.PutUint16(frame[34:36],53)
 binary.BigEndian.PutUint16(frame[36:38],50000)
 binary.BigEndian.PutUint16(frame[40:42],0)
 src,dst:=inverse.Source4.As4(),inverse.Resolver4.As4()
 sum:=physicalDNSChecksumFold(physicalDNSPseudoSum(src[:],dst[:],frame[34:]))
 if sum==0{sum=0xffff}
 binary.BigEndian.PutUint16(frame[40:42],sum)
 return frame,c
}

func TestPlan029PhysicalCNAMEChainAndUnrelatedAProtection(t *testing.T){
 name,_:=dnsmessage.NewName("vpn.example.")
 alias,_:=dnsmessage.NewName("edge.example.")
 unrelated,_:=dnsmessage.NewName("unrelated.example.")
 answers:=[]dnsmessage.Resource{
  {Header:dnsmessage.ResourceHeader{Name:unrelated,Type:dnsmessage.TypeA,Class:dnsmessage.ClassINET,TTL:60},
   Body:&dnsmessage.AResource{A:[4]byte{203,0,113,99}}},
  {Header:dnsmessage.ResourceHeader{Name:name,Type:dnsmessage.TypeCNAME,Class:dnsmessage.ClassINET,TTL:60},
   Body:&dnsmessage.CNAMEResource{CNAME:alias}},
  {Header:dnsmessage.ResourceHeader{Name:alias,Type:dnsmessage.TypeA,Class:dnsmessage.ClassINET,TTL:30},
   Body:&dnsmessage.AResource{A:[4]byte{203,0,113,7}}},
 }
 wire,c:=plan029PhysicalReplyFrame(t,name,answers)
 ips,ok:=physicalDNSReply(wire,c,50000,99,name)
 if !ok||len(ips)!=1||ips[0]!=netip.MustParseAddr("203.0.113.7"){
  t.Fatalf("want linked CNAME A only, got %v valid=%v",ips,ok)
 }
 wire,c=plan029PhysicalReplyFrame(t,name,answers[:1])
 ips,ok=physicalDNSReply(wire,c,50000,99,name)
 if !ok||len(ips)!=0{t.Fatalf("unrelated DNS A must not be endpoint: %v %v",ips,ok)}
}


func TestPlan029PhysicalTCOnlySameValidatedSourceQuestionIDAndNoUnboundDial(t *testing.T){
 name,_:=dnsmessage.NewName("vpn.example.")
 other,_:=dnsmessage.NewName("foreign.example.")
 c:=PhysicalDNSConfig{
  Device:"\\Device\\NPF_{12345678-1234-1234-1234-123456789abc}",
  InterfaceIndex:19,SourceMAC:[6]byte{1,2,3,4,5,6},NextHopMAC:[6]byte{7,8,9,10,11,12},
  Source4:netip.MustParseAddr("192.168.1.2"),
  Resolver4:netip.MustParseAddr("192.168.1.1"),
 }
 answer,e:=(&dnsmessage.Message{Header:dnsmessage.Header{
  ID:99,Response:true,Truncated:true},
  Questions:[]dnsmessage.Question{{Name:name,Type:dnsmessage.TypeA,
   Class:dnsmessage.ClassINET}}}).Pack()
 if e!=nil{t.Fatal(e)}
 inverse:=c
 inverse.Source4,inverse.Resolver4=c.Resolver4,c.Source4
 inverse.SourceMAC,inverse.NextHopMAC=c.NextHopMAC,c.SourceMAC
 frame,e:=physicalDNSFrame(inverse,50000,answer,99)
 if e!=nil{t.Fatal(e)}
 binary.BigEndian.PutUint16(frame[34:36],53)
 binary.BigEndian.PutUint16(frame[36:38],50000)
 binary.BigEndian.PutUint16(frame[40:42],0)
 src,dst:=inverse.Source4.As4(),inverse.Resolver4.As4()
 sum:=physicalDNSChecksumFold(physicalDNSPseudoSum(src[:],dst[:],frame[34:]))
 if sum==0{sum=0xffff}
 binary.BigEndian.PutUint16(frame[40:42],sum)
 if ips,ok,tc:=physicalDNSReplyState(frame,c,50000,99,name);ok||!tc||len(ips)!=0{
  t.Fatalf("expected validated TC only: %v %v %v",ips,ok,tc)
 }
 if _,ok:=physicalDNSReply(frame,c,50000,99,name);ok{
  t.Fatal("truncated UDP must never be published as usable A")
 }
 if _,ok,tc:=physicalDNSReplyState(frame,c,50000,98,name);ok||tc{
  t.Fatal("wrong transaction triggered TCP")
 }
 if _,ok,tc:=physicalDNSReplyState(frame,c,50000,99,other);ok||tc{
  t.Fatal("wrong question triggered TCP")
 }
 frame[26]^=1 // source becomes foreign and checksum invalid
 if _,ok,tc:=physicalDNSReplyState(frame,c,50000,99,name);ok||tc{
  t.Fatal("off-path packet triggered TCP")
 }
 // No cold-selected NIC means no TCP attempt, before any dial/OS write.
 c.InterfaceIndex=0
 if _,err:=physicalBootstrapTCPSameEndpoint(context.Background(),c,
  answer,99,name);!errors.Is(err,ErrPhysicalDNS){
  t.Fatalf("unbound TCP fallback not rejected: %v",err)
 }
}

func TestPhysicalServerAAAAUsesExactQnameAndNativeAddresses(t *testing.T){
 name,_:=dnsmessage.NewName("vpn.example.")
 cname,_:=dnsmessage.NewName("edge.example.")
 foreign,_:=dnsmessage.NewName("unrelated.example.")
 rr:=func(n dnsmessage.Name,ip string)dnsmessage.Resource{
  return dnsmessage.Resource{Header:dnsmessage.ResourceHeader{Name:n,Type:dnsmessage.TypeAAAA,Class:dnsmessage.ClassINET,TTL:30},
   Body:&dnsmessage.AAAAResource{AAAA:netip.MustParseAddr(ip).As16()}}
 }
 msg:=dnsmessage.Message{Header:dnsmessage.Header{ID:99,Response:true},
  Questions:[]dnsmessage.Question{{Name:name,Type:dnsmessage.TypeAAAA,Class:dnsmessage.ClassINET}},
  Answers:[]dnsmessage.Resource{
   rr(foreign,"2001:db8::99"),
   {Header:dnsmessage.ResourceHeader{Name:name,Type:dnsmessage.TypeCNAME,Class:dnsmessage.ClassINET,TTL:30},Body:&dnsmessage.CNAMEResource{CNAME:cname}},
   rr(cname,"2001:db8::2"),rr(cname,"::ffff:192.0.2.1"),rr(cname,"fe80::1"),rr(cname,"2001:db8::2"),
  }}
 wire,err:=msg.Pack();if err!=nil{t.Fatal(err)}
 ips,ok,tc:=physicalDNSAddressAnswerPayload(wire,99,name,dnsmessage.TypeAAAA)
 if !ok||tc||len(ips)!=1||ips[0]!=netip.MustParseAddr("2001:db8::2"){t.Fatalf("AAAA: %v %t %t",ips,ok,tc)}
 if _,ok,_:=physicalDNSAnswerPayload(wire,99,name);ok{t.Fatal("AAAA accepted as original A question")}
 msg.Header.Truncated=true
 wire,err=msg.Pack();if err!=nil{t.Fatal(err)}
 if _,ok,tc=physicalDNSAddressAnswerPayload(wire,99,name,dnsmessage.TypeAAAA);ok||!tc{t.Fatal("wrong truncated AAAA handling")}
}

func TestH3310DivertColdIPCodecNoMAC(t *testing.T){
 for _,v6:=range []bool{false,true}{
  f:=NpcapFlow{LocalPort:52000,PeerPort:443}
  if v6{f.LocalIP6=netip.MustParseAddr("fd42::2").As16();f.PeerIP6=netip.MustParseAddr("fd42::1").As16()
  }else{f.LocalIP=[4]byte{192,0,2,2};f.PeerIP=[4]byte{192,0,2,1}}
  cfg:=NpcapConfig{Flow:f,Generation:1,Persona:PacketPersonaWindows11}
  ep:=&XdpEndpoint{carrierKind:1}
  outbound:=Segment{SrcIP:f.LocalIP,DstIP:f.PeerIP,SrcIP6:f.LocalIP6,DstIP6:f.PeerIP6,SrcPort:f.LocalPort,DstPort:f.PeerPort,Flags:FlagSYN,Seq:7,Window:65535}
  packet,raw,err:=ep.encodeOutbound(outbound,cfg,9)
  if err!=nil||len(packet)!=len(raw)||raw[0]>>4!=map[bool]byte{false:4,true:6}[v6]{t.Fatalf("L3 cold output %v %v",v6,err)}
  inbound:=Segment{SrcIP:f.PeerIP,DstIP:f.LocalIP,SrcIP6:f.PeerIP6,DstIP6:f.LocalIP6,SrcPort:f.PeerPort,DstPort:f.LocalPort,Flags:FlagSYN|FlagACK,Seq:9,Ack:8,Window:65535}
  p:=MarshalSegment(inbound,10,cfg.Persona)
  seg,owned,ok,err:=ep.decodeInbound(p,f)
  if err!=nil||!ok||seg.Seq!=9||len(owned)!=len(p){t.Fatalf("L3 cold input %v %v %v",v6,ok,err)}
  if _,_,ok,_:=ep.decodeInbound(packet,f);ok{t.Fatal("outbound reflected as inbound")}
  inbound.SrcPort++
  if _,_,ok,_:=ep.decodeInbound(MarshalSegment(inbound,10,cfg.Persona),f);ok{t.Fatal("foreign peer port accepted")}
 }
 c:=PhysicalDNSConfig{Layer3:true,InterfaceIndex:19,Source4:netip.MustParseAddr("192.0.2.2"),Resolver4:netip.MustParseAddr("192.0.2.1")}
 if !c.valid(){t.Fatal("valid L3 DNS unexpectedly requires MAC")}
 c.Layer3=false
 if c.valid(){t.Fatal("L2 DNS no longer requires MAC")}
}

type h3356DNSTimeout struct{}
func(h3356DNSTimeout) Error()string{return "test timeout"}
func(h3356DNSTimeout) Timeout()bool{return true}
func(h3356DNSTimeout) Temporary()bool{return true}

func TestH3356PhysicalDNSRetriesSameOwnerAndCancellation(t *testing.T){
 sends,reads:=0,0
 wait:=[]time.Duration{time.Second,time.Second,time.Second,time.Second}
 result,tc,e:=physicalDNSUDPExchange(context.Background(),wait,func()error{sends++;return nil},
  func(time.Time)([]byte,error){reads++;if reads<=2{return nil,h3356DNSTimeout{}};return []byte{1},nil},
  func([]byte)([]netip.Addr,bool,bool){return []netip.Addr{netip.MustParseAddr("203.0.113.1")},true,false})
 if e!=nil||tc||len(result)!=1||sends!=3{t.Fatalf("retry failed %v %v sends=%d",result,e,sends)}
 sends=0
 _,tc,e=physicalDNSUDPExchange(context.Background(),wait,func()error{sends++;return nil},
  func(time.Time)([]byte,error){return []byte{1},nil},
  func([]byte)([]netip.Addr,bool,bool){return nil,false,true})
 if e!=nil||!tc||sends!=1{t.Fatalf("validated TC should leave UDP immediately %v %t %d",e,tc,sends)}
 sends=0
 _,tc,e=physicalDNSUDPExchange(context.Background(),wait,func()error{sends++;return nil},
  func(time.Time)([]byte,error){return nil,h3356DNSTimeout{}},
  func([]byte)([]netip.Addr,bool,bool){t.Fatal("parse on timeout");return nil,false,false})
 if !errors.Is(e,errPhysicalDNSUDPTimeout)||tc||sends!=4{t.Fatalf("exhaustion %v %t %d",e,tc,sends)}
 ctx,cancel:=context.WithCancel(context.Background());sends=0
 _,_,e=physicalDNSUDPExchange(ctx,wait,func()error{sends++;return nil},
  func(time.Time)([]byte,error){cancel();return nil,h3356DNSTimeout{}},
  func([]byte)([]netip.Addr,bool,bool){t.Fatal("parse after cancellation");return nil,false,false})
 if !errors.Is(e,context.Canceled)||sends!=1{t.Fatalf("cancellation %v %d",e,sends)}
}
func TestH3356PhysicalDNSTTLAndExactQuestion(t *testing.T){
 name,_:=dnsmessage.NewName("vpn.example.")
 alias,_:=dnsmessage.NewName("edge.example.")
 foreign,_:=dnsmessage.NewName("foreign.example.")
 msg:=dnsmessage.Message{Header:dnsmessage.Header{ID:7,Response:true},
  Questions:[]dnsmessage.Question{{Name:name,Type:dnsmessage.TypeA,Class:dnsmessage.ClassINET}},
  Answers:[]dnsmessage.Resource{
   {Header:dnsmessage.ResourceHeader{Name:name,Type:dnsmessage.TypeCNAME,Class:dnsmessage.ClassINET,TTL:3},Body:&dnsmessage.CNAMEResource{CNAME:alias}},
   {Header:dnsmessage.ResourceHeader{Name:alias,Type:dnsmessage.TypeA,Class:dnsmessage.ClassINET,TTL:80},Body:&dnsmessage.AResource{A:[4]byte{203,0,113,1}}},
   {Header:dnsmessage.ResourceHeader{Name:foreign,Type:dnsmessage.TypeA,Class:dnsmessage.ClassINET,TTL:0},Body:&dnsmessage.AResource{A:[4]byte{203,0,113,9}}},
  }}
 raw,e:=msg.Pack();if e!=nil{t.Fatal(e)}
 ips,ok,tc,ttl:=physicalDNSAddressAnswerPayloadTTL(raw,7,name,dnsmessage.TypeA)
 if !ok||tc||len(ips)!=1||ttl!=3*time.Second{t.Fatalf("TTL %v %t %t %v",ips,ok,tc,ttl)}
 msg.Answers[0].Header.TTL=0
 raw,_=msg.Pack();_,ok,_,ttl=physicalDNSAddressAnswerPayloadTTL(raw,7,name,dnsmessage.TypeA)
 if !ok||ttl!=0{t.Fatal("zero CNAME TTL must not cache")}
 msg.Questions=append(msg.Questions,msg.Questions[0]);raw,_=msg.Pack()
 if _,ok,tc,_=physicalDNSAddressAnswerPayloadTTL(raw,7,name,dnsmessage.TypeA);ok||tc{t.Fatal("multiple questions admitted")}
}
