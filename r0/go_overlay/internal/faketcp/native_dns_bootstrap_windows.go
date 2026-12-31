//go:build windows

package faketcp

// PLAN029/H3356: bounded cold physical UDP DNS retries. A validated TC=1 or
// exhausted UDP response budget permits TCP/53 on the SAME dns.direct endpoint, with explicit physical
// source/interface binding and a shared deadline. No system resolver, Wintun,
// cross-direction fallback or persistent worker. Server bootstrap only.
import (
 "bytes"
 "context"
 "crypto/rand"
 "encoding/binary"
 "errors"
 "fmt"
 "io"
 "math/bits"
 "net"
 "net/netip"
 "os"
 "path/filepath"
 "strings"
 "syscall"
 "time"

 "golang.org/x/net/dns/dnsmessage"
)

var ErrPhysicalDNS = errors.New("faketcp: physical server bootstrap DNS failed")

type PhysicalDNSConfig struct {
 Device string
 SourceMAC, NextHopMAC [6]byte
 Source4, Resolver4 netip.Addr
 // Actual cold-selected physical NIC, never the owned Wintun interface.
 // Required for both native UDP and same-endpoint TCP fallback.
 InterfaceIndex uint32
 Layer3 bool // explicitly selected WinDivert cold DNS uses a bound ordinary socket
}

func (c PhysicalDNSConfig) valid() bool {
 return c.InterfaceIndex!=0 &&
  (c.Layer3||(c.SourceMAC!=([6]byte{}) && c.NextHopMAC!=([6]byte{}))) &&
  c.Source4.Is4() && !c.Source4.IsUnspecified() &&
  c.Resolver4.Is4() && !c.Resolver4.IsUnspecified() &&
  !c.Resolver4.IsMulticast() && c.Source4!=c.Resolver4
}

// Ones-complement checksums for the exact on-wire IPv4/UDP DNS frame.
func physicalDNSChecksumSum(b []byte) uint32 {
 var sum uint32
 for len(b)>1 {sum+=uint32(binary.BigEndian.Uint16(b[:2]));b=b[2:]}
 if len(b)>0 {sum+=uint32(b[0])<<8}
 return sum
}
func physicalDNSChecksumFold(sum uint32) uint16 {
 for sum>>16!=0 {sum=(sum&0xffff)+(sum>>16)}
 return ^uint16(sum)
}
func physicalDNSPseudoSum(source,dest []byte,udp []byte)uint32{
 sum:=physicalDNSChecksumSum(source)+physicalDNSChecksumSum(dest)
 sum+=17+uint32(len(udp))
 return sum+physicalDNSChecksumSum(udp)
}

func physicalDNSFrame(c PhysicalDNSConfig,sourcePort uint16,wire []byte,id uint16)([]byte,error){
 if !c.valid()||sourcePort<1024||len(wire)<12||len(wire)>1000 {return nil,ErrPhysicalDNS}
 total:=20+8+len(wire)
 frame:=make([]byte,14+total)
 copy(frame[0:6],c.NextHopMAC[:]);copy(frame[6:12],c.SourceMAC[:])
 binary.BigEndian.PutUint16(frame[12:14],0x0800)
 ip:=frame[14:34]
 ip[0]=0x45;binary.BigEndian.PutUint16(ip[2:4],uint16(total))
 binary.BigEndian.PutUint16(ip[4:6],id)
 binary.BigEndian.PutUint16(ip[6:8],0x4000)
 ip[8]=64;ip[9]=17
 s,d:=c.Source4.As4(),c.Resolver4.As4()
 copy(ip[12:16],s[:]);copy(ip[16:20],d[:])
 binary.BigEndian.PutUint16(ip[10:12],physicalDNSChecksumFold(physicalDNSChecksumSum(ip)))
 udp:=frame[34:42]
 binary.BigEndian.PutUint16(udp[0:2],sourcePort)
 binary.BigEndian.PutUint16(udp[2:4],53)
 binary.BigEndian.PutUint16(udp[4:6],uint16(8+len(wire)))
 copy(frame[42:],wire)
 check:=physicalDNSChecksumFold(physicalDNSPseudoSum(s[:],d[:],frame[34:]))
 if check==0 {check=0xffff}
 binary.BigEndian.PutUint16(udp[6:8],check)
 return frame,nil
}

func physicalDNSReplyState(frame []byte,c PhysicalDNSConfig,port,id uint16,name dnsmessage.Name)([]netip.Addr,bool,bool){
 return physicalDNSAddressReplyState(frame,c,port,id,name,dnsmessage.TypeA)
}
func physicalDNSAddressReplyState(frame []byte,c PhysicalDNSConfig,port,id uint16,name dnsmessage.Name,qtype dnsmessage.Type)([]netip.Addr,bool,bool){
 ips,valid,tc,_:=physicalDNSAddressReplyStateTTL(frame,c,port,id,name,qtype)
 return ips,valid,tc
}
func physicalDNSAddressReplyStateTTL(frame []byte,c PhysicalDNSConfig,port,id uint16,name dnsmessage.Name,qtype dnsmessage.Type)([]netip.Addr,bool,bool,time.Duration){
 ip,ok:=extractEthernetIPv4(frame)
 if !ok||len(ip)<28||ip[9]!=17||binary.BigEndian.Uint16(ip[6:8])&0x3fff!=0{return nil,false,false,0}
 ihl:=int(ip[0]&0x0f)*4
 if ihl<20||len(ip)<ihl+8||physicalDNSChecksumFold(physicalDNSChecksumSum(ip[:ihl]))!=0{return nil,false,false,0}
 dst,src:=c.Source4.As4(),c.Resolver4.As4()
 if string(ip[12:16])!=string(src[:])||string(ip[16:20])!=string(dst[:]){return nil,false,false,0}
 udp:=ip[ihl:]
 if binary.BigEndian.Uint16(udp[0:2])!=53||binary.BigEndian.Uint16(udp[2:4])!=port{return nil,false,false,0}
 used:=int(binary.BigEndian.Uint16(udp[4:6]))
 if used<8||used>len(udp){return nil,false,false,0}
 udp=udp[:used]
 if binary.BigEndian.Uint16(udp[6:8])!=0 && physicalDNSChecksumFold(physicalDNSPseudoSum(src[:],dst[:],udp))!=0{return nil,false,false,0}
 return physicalDNSAddressAnswerPayloadTTL(udp[8:],id,name,qtype)
}
func physicalDNSAnswerPayload(wire []byte,id uint16,name dnsmessage.Name)([]netip.Addr,bool,bool){
 return physicalDNSAddressAnswerPayload(wire,id,name,dnsmessage.TypeA)
}
func physicalDNSAddressAnswerPayload(wire []byte,id uint16,name dnsmessage.Name,qtype dnsmessage.Type)([]netip.Addr,bool,bool){
 ips,valid,tc,_:=physicalDNSAddressAnswerPayloadTTL(wire,id,name,qtype)
 return ips,valid,tc
}
func physicalDNSAddressAnswerPayloadTTL(wire []byte,id uint16,name dnsmessage.Name,qtype dnsmessage.Type)([]netip.Addr,bool,bool,time.Duration){
 if qtype!=dnsmessage.TypeA&&qtype!=dnsmessage.TypeAAAA{return nil,false,false,0}
 var p dnsmessage.Parser
 h,err:=p.Start(wire)
 if err!=nil||!h.Response||h.ID!=id||h.OpCode!=0{return nil,false,false,0}
 q,e:=p.Question()
 if e!=nil||q.Type!=qtype||q.Class!=dnsmessage.ClassINET||
  !strings.EqualFold(q.Name.String(),name.String()){return nil,false,false,0}
 if _,e=p.Question();e!=dnsmessage.ErrSectionDone{return nil,false,false,0}
 // A valid original UDP truncation immediately authorizes same-endpoint
 // physical TCP without waiting for the remaining UDP attempts. Wrong question/source/ID never triggers a dial.
 if h.Truncated{return nil,false,true,0}
 if h.RCode==dnsmessage.RCodeServerFailure||h.RCode==dnsmessage.RCodeRefused{return nil,false,false,0}
 if h.RCode!=dnsmessage.RCodeSuccess{return nil,true,false,0}
 // A records for unrelated owners are not valid answers to this query.
 // Follow only CNAME links rooted at the exact requested QNAME; a public
 // DNS resolver may return unrelated additional names. Bounded 16 RRs.
 var answers []dnsmessage.Resource
 for i:=0;i<=16;i++{
  a,e:=p.Answer()
  if e==dnsmessage.ErrSectionDone{break}
  if e!=nil||i==16{return nil,false,false,0}
  answers=append(answers,a)
 }
 ttl:=^uint32(0)
 allowed:=map[string]bool{strings.ToLower(name.String()):true}
 for depth:=0;depth<8;depth++{
  grown:=false
  for _,a:=range answers{
   if a.Header.Class!=dnsmessage.ClassINET||a.Header.Type!=dnsmessage.TypeCNAME||
      !allowed[strings.ToLower(a.Header.Name.String())]{continue}
   cname,ok:=a.Body.(*dnsmessage.CNAMEResource);if !ok{return nil,false,false,0}
   if a.Header.TTL<ttl{ttl=a.Header.TTL}
   key:=strings.ToLower(cname.CNAME.String())
   if !allowed[key]{allowed[key]=true;grown=true}
  }
  if !grown{break}
 }
 var out []netip.Addr
 for _,a:=range answers{
  if len(out)>=8{break}
  if a.Header.Type!=qtype||a.Header.Class!=dnsmessage.ClassINET||
     !allowed[strings.ToLower(a.Header.Name.String())]{continue}
  var addr netip.Addr
  switch qtype{
  case dnsmessage.TypeA:
   body,ok:=a.Body.(*dnsmessage.AResource);if !ok{continue}
   addr=netip.AddrFrom4(body.A)
  case dnsmessage.TypeAAAA:
   body,ok:=a.Body.(*dnsmessage.AAAAResource);if !ok{continue}
   addr=netip.AddrFrom16(body.AAAA)
   if addr.Is4In6()||!addr.IsGlobalUnicast(){continue}
  }
  if addr.IsUnspecified()||addr.IsMulticast()||addr.IsLoopback(){continue}
  if a.Header.TTL<ttl{ttl=a.Header.TTL}
  duplicate:=false
  for _,v:=range out{if v==addr{duplicate=true;break}}
  if !duplicate{out=append(out,addr)}
 }
 if len(out)==0{ttl=0}
 return out,true,false,time.Duration(ttl)*time.Second
}

func physicalDNSReply(frame []byte,c PhysicalDNSConfig,port,id uint16,name dnsmessage.Name)([]netip.Addr,bool){
 ips,ok,tc:=physicalDNSReplyState(frame,c,port,id,name)
 return ips,ok&&!tc
}

// TCP is used after validated truncation or exhaustion of the bounded UDP
// attempts on this same selected physical endpoint. Never call net.LookupHost or let Windows choose an
// unbound interface under the Wintun /1 capture route.
func physicalBootstrapTCPSameEndpoint(ctx context.Context,c PhysicalDNSConfig,
 query []byte,id uint16,name dnsmessage.Name)([]netip.Addr,error){
 return physicalBootstrapTCPAddressSameEndpoint(ctx,c,query,id,name,dnsmessage.TypeA,nil)
}
func physicalBootstrapTCPAddressSameEndpoint(ctx context.Context,c PhysicalDNSConfig,
 query []byte,id uint16,name dnsmessage.Name,qtype dnsmessage.Type,ttlOut *time.Duration)([]netip.Addr,error){
 if ctx==nil||ctx.Err()!=nil||!c.valid()||c.InterfaceIndex==0||len(query)<12||len(query)>1000{
  return nil,ErrPhysicalDNS
 }
 tcpCtx,cancel:=context.WithTimeout(ctx,3500*time.Millisecond)
 defer cancel()
 src:=c.Source4.As4()
 dialer:=net.Dialer{
  LocalAddr:&net.TCPAddr{IP:net.IP(src[:])},
  Control:func(network,address string,raw syscall.RawConn)error{
   var sockErr error
   if err:=raw.Control(func(fd uintptr){
    // Winsock IP_UNICAST_IF=31 accepts the ifindex in network byte order.
    // Windows x64/ARM64 are little-endian. Unselected/foreign NICs fail.
    sockErr=syscall.SetsockoptInt(syscall.Handle(fd),syscall.IPPROTO_IP,
     31,int(bits.ReverseBytes32(c.InterfaceIndex)))
   });err!=nil{return err}
   return sockErr
  },
 }
 conn,err:=dialer.DialContext(tcpCtx,"tcp4",net.JoinHostPort(c.Resolver4.String(),"53"))
 if err!=nil{return nil,fmt.Errorf("%w: same-endpoint physical TCP dial: %v",ErrPhysicalDNS,err)}
 defer conn.Close()
 stopCancel:=context.AfterFunc(tcpCtx,func(){_ = conn.Close()});defer stopCancel()
 if actual,ok:=conn.LocalAddr().(*net.TCPAddr);!ok||
  !actual.IP.Equal(net.IP(src[:])){
  return nil,fmt.Errorf("%w: physical TCP source changed",ErrPhysicalDNS)
 }
 if deadline,ok:=tcpCtx.Deadline();ok{
  if err=conn.SetDeadline(deadline);err!=nil{return nil,err}
 }
 length:=[]byte{byte(len(query)>>8),byte(len(query))}
 if _,err=io.Copy(conn,bytes.NewReader(append(length,query...)));err!=nil{
  return nil,fmt.Errorf("%w: physical TCP write: %v",ErrPhysicalDNS,err)
 }
 var prefix [2]byte
 if _,err=io.ReadFull(conn,prefix[:]);err!=nil{return nil,fmt.Errorf("%w: physical TCP length: %v",ErrPhysicalDNS,err)}
 n:=int(binary.BigEndian.Uint16(prefix[:]))
 if n<12||n>2048{return nil,ErrPhysicalDNS}
 response:=make([]byte,n)
 if _,err=io.ReadFull(conn,response);err!=nil{return nil,fmt.Errorf("%w: physical TCP response: %v",ErrPhysicalDNS,err)}
 var p dnsmessage.Parser
 h,e:=p.Start(response)
 if e!=nil||!h.Response||h.ID!=id||h.Truncated{return nil,ErrPhysicalDNS}
 q,e:=p.Question()
 if e!=nil||q.Type!=qtype||q.Class!=dnsmessage.ClassINET||
  !strings.EqualFold(q.Name.String(),name.String()){return nil,ErrPhysicalDNS}
 if e=p.SkipAllQuestions();e!=nil{return nil,ErrPhysicalDNS}
 // The same CNAME/A parser used for UDP validates the DNS payload.
 ips,ok,truncated,ttl:=physicalDNSAddressAnswerPayloadTTL(response,id,name,qtype)
 if !ok||truncated||len(ips)==0{return nil,ErrPhysicalDNS}
 if ttlOut!=nil{*ttlOut=ttl}
 return ips,nil
}

// LookupPhysicalServerA starts with one exact physical UDP DNS query. A
// validated TC=1 or bounded UDP timeout may use the SAME physical endpoint over TCP.
// It never calls GetAddrInfo, the system resolver, Wintun, or an unbound socket.
// The caller must first select and verify the ORIGINAL physical underlay.
func LookupPhysicalServerA(ctx context.Context,c PhysicalDNSConfig,host string)([]netip.Addr,error){
 return lookupPhysicalServerAddress(ctx,c,host,dnsmessage.TypeA,nil)
}
// An AAAA query is independent of the transport family used to reach the
// existing configured resolver. This path still uses that exact IPv4 DNS
// endpoint and WinXDP, never Wintun/system DNS or an invented fallback.
func LookupPhysicalServerAAAA(ctx context.Context,c PhysicalDNSConfig,host string)([]netip.Addr,error){
 return lookupPhysicalServerAddress(ctx,c,host,dnsmessage.TypeAAAA,nil)
}
func LookupPhysicalServerAWithTTL(ctx context.Context,c PhysicalDNSConfig,host string)([]netip.Addr,time.Duration,error){
 var ttl time.Duration
 ips,err:=lookupPhysicalServerAddress(ctx,c,host,dnsmessage.TypeA,&ttl)
 return ips,ttl,err
}
func LookupPhysicalServerAAAAWithTTL(ctx context.Context,c PhysicalDNSConfig,host string)([]netip.Addr,time.Duration,error){
 var ttl time.Duration
 ips,err:=lookupPhysicalServerAddress(ctx,c,host,dnsmessage.TypeAAAA,&ttl)
 return ips,ttl,err
}
func lookupPhysicalServerAddress(ctx context.Context,c PhysicalDNSConfig,host string,qtype dnsmessage.Type,ttlOut *time.Duration)([]netip.Addr,error){
 if ctx==nil||!c.valid()||ctx.Err()!=nil{return nil,ErrPhysicalDNS}
 ctx,cancel:=context.WithTimeout(ctx,4*time.Second);defer cancel()
 if host==""||len(host)>253||strings.ContainsAny(host,"/\\:@ "){return nil,ErrPhysicalDNS}
 name,e:=dnsmessage.NewName(strings.TrimSuffix(host,".")+".")
 if e!=nil{return nil,ErrPhysicalDNS}
 var seed [4]byte
 if _,e=rand.Read(seed[:]);e!=nil{return nil,ErrPhysicalDNS}
 id:=binary.BigEndian.Uint16(seed[:2])
 port:=uint16(49152+binary.BigEndian.Uint16(seed[2:])%16384)
 query,e:=(&dnsmessage.Message{
  Header:dnsmessage.Header{ID:id,RecursionDesired:true},
  Questions:[]dnsmessage.Question{{Name:name,Type:qtype,Class:dnsmessage.ClassINET}},
 }).Pack()
 if e!=nil{return nil,e}
 if c.Layer3{return physicalBootstrapUDPBound(ctx,c,query,id,name,qtype,ttlOut)}
 frame,e:=physicalDNSFrame(c,port,query,id)
 if e!=nil{return nil,e}

 executable,exeErr:=os.Executable();if exeErr!=nil{return nil,exeErr}
 carrier,available,openErr:=openXdpPorts(filepath.Join(filepath.Dir(executable),"wbd_engine.dll"),c.InterfaceIndex,[]uint16{port},true)
 if openErr!=nil{return nil,openErr}
 if !available{return nil,fmt.Errorf("%w: WinXDP entry absent",ErrPhysicalDNS)}
 defer carrier.Close()
 var raw [2048]byte
 ips,tc,err:=physicalDNSUDPExchange(ctx,physicalDNSWaits[:],
  func()error{return carrier.writeRaw(frame)},
  func(_ time.Time)([]byte,error){
   n,e:=carrier.readRaw(raw[:]);if e!=nil{return nil,e};return raw[:n],nil
  },
  func(b []byte)([]netip.Addr,bool,bool){ips,valid,tc,ttl:=physicalDNSAddressReplyStateTTL(b,c,port,id,name,qtype);if valid&&ttlOut!=nil{*ttlOut=ttl};return ips,valid,tc})
 // The old XDP filter/owner MUST be released before any ordinary bound TCP.
 if tc||errors.Is(err,errPhysicalDNSUDPTimeout){
  if e=carrier.Close();e!=nil{return nil,e}
  if e=ctx.Err();e!=nil{return nil,e}
  return physicalBootstrapTCPAddressSameEndpoint(ctx,c,query,id,name,qtype,ttlOut)
 }
 return ips,err
}

var errPhysicalDNSUDPTimeout=fmt.Errorf("%w: bounded UDP response timeout",ErrPhysicalDNS)
var physicalDNSWaits=[4]time.Duration{300*time.Millisecond,450*time.Millisecond,700*time.Millisecond,750*time.Millisecond}

// Repeated requests reuse the exact transaction and receive owner. A
// reader is either a native bounded synchronous XDP read or a connected
// UDP socket with the supplied deadline. No per-retry goroutine or reopen.
func physicalDNSUDPExchange(ctx context.Context,waits []time.Duration,send func()error,
 read func(time.Time)([]byte,error),parse func([]byte)([]netip.Addr,bool,bool))([]netip.Addr,bool,error){
 for _,wait:=range waits{
  if e:=ctx.Err();e!=nil{return nil,false,e}
  until:=time.Now().Add(wait)
  if deadline,ok:=ctx.Deadline();ok&&deadline.Before(until){until=deadline}
  if e:=send();e!=nil{return nil,false,e}
  for time.Now().Before(until){
   if e:=ctx.Err();e!=nil{return nil,false,e}
   raw,e:=read(until)
   if e!=nil{
    if err:=ctx.Err();err!=nil{return nil,false,err}
    if nerr,ok:=e.(net.Error);ok&&nerr.Timeout(){break}
    return nil,false,e
   }
   if len(raw)==0{continue}
   ips,valid,tc:=parse(raw)
   if tc{return nil,true,nil}
   if !valid{continue}
   if len(ips)==0{return nil,false,fmt.Errorf("%w: no usable answer",ErrPhysicalDNS)}
   return ips,false,nil
  }
 }
 if e:=ctx.Err();e!=nil{return nil,false,e}
 return nil,false,errPhysicalDNSUDPTimeout
}

// The resolver remains the sole configured IPv4 address. Connect verifies
// remote datagram identity; source and IP_UNICAST_IF bind the actual NIC.
// Truncation or bounded UDP timeout grants same-resolver TCP.
func physicalBootstrapUDPBound(ctx context.Context,c PhysicalDNSConfig,query []byte,id uint16,name dnsmessage.Name,qtype dnsmessage.Type,ttlOut *time.Duration)([]netip.Addr,error){
 if !c.Layer3||!c.valid(){return nil,ErrPhysicalDNS}
 udpCtx,cancel:=context.WithCancel(ctx);defer cancel()
 src:=c.Source4.As4()
 d:=net.Dialer{LocalAddr:&net.UDPAddr{IP:net.IP(src[:])},
  Control:func(network,address string,raw syscall.RawConn)error{
   var sockErr error
   if err:=raw.Control(func(fd uintptr){
    sockErr=syscall.SetsockoptInt(syscall.Handle(fd),syscall.IPPROTO_IP,31,int(bits.ReverseBytes32(c.InterfaceIndex)))
   });err!=nil{return err}
   return sockErr
  }}
 conn,err:=d.DialContext(udpCtx,"udp4",net.JoinHostPort(c.Resolver4.String(),"53"))
 if err!=nil{return nil,fmt.Errorf("%w: bound physical UDP dial: %v",ErrPhysicalDNS,err)}
 defer conn.Close()
 stopCancel:=context.AfterFunc(udpCtx,func(){_ = conn.Close()});defer stopCancel()
 if actual,ok:=conn.LocalAddr().(*net.UDPAddr);!ok||!actual.IP.Equal(net.IP(src[:])){
  return nil,fmt.Errorf("%w: bound physical UDP source changed",ErrPhysicalDNS)
 }
 var response [2048]byte
 ips,tc,err:=physicalDNSUDPExchange(udpCtx,physicalDNSWaits[:],
  func()error{
   n,e:=conn.Write(query)
   if e!=nil{return e}
   if n!=len(query){return io.ErrShortWrite}
   return nil
  },
  func(deadline time.Time)([]byte,error){
   if e:=conn.SetReadDeadline(deadline);e!=nil{return nil,e}
   n,e:=conn.Read(response[:]);return response[:n],e
  },
  func(b []byte)([]netip.Addr,bool,bool){ips,valid,tc,ttl:=physicalDNSAddressAnswerPayloadTTL(b,id,name,qtype);if valid&&ttlOut!=nil{*ttlOut=ttl};return ips,valid,tc})
 if tc||errors.Is(err,errPhysicalDNSUDPTimeout){
  if e:=conn.Close();e!=nil{return nil,e}
  if e:=ctx.Err();e!=nil{return nil,e}
  return physicalBootstrapTCPAddressSameEndpoint(ctx,c,query,id,name,qtype,ttlOut)
 }
 return ips,err
}
