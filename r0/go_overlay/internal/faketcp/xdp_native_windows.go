//go:build windows

package faketcp

// WinXDP cold endpoint only. The original packet codec is reused unchanged.
// Once TakeNative joins the Go readers/writers, Rust uses these same rings
// directly; no Go per-packet FFI in the steady path.
import (
 "fmt"
 "encoding/binary"
 "runtime"
 "sync"
 "syscall"
 "unsafe"
)

type XdpEndpoint struct {
 cfg NpcapConfig
 dll *syscall.DLL
 read,write,close *syscall.Proc
 handles [2]uintptr
 gate *npcapCallGate
 sendMu sync.Mutex
 ipID uint16
 gameIDs [4]uint16
 gameCfgs []NpcapConfig
 carrierKind uint64 // 0 WinXDP/Ethernet, 1 WinDivert/IP
}

// The production DLL must export this WinXDP cold entry.
func OpenXdpEndpoint(path string,index uint32,cfg NpcapConfig)(*XdpEndpoint,bool,error){
 // The legacy single-port symbol installs an IPv4 filter. Even without
 // timed renewal, IPv6 must use the address-scoped IPv6 port-set rule.
 if cfg.Flow.IsIPv6(){return OpenXdpRotatableEndpoint(path,index,cfg)}
 dll,err:=syscall.LoadDLL(path)
 if err!=nil{return nil,false,err}
 open,err:=dll.FindProc("wbd_m0_win_xdp_open")
 if err!=nil{_ = dll.Release();return nil,false,nil}
 if err=cfg.Validate();err!=nil{_ = dll.Release();return nil,true,err}
 read,err:=dll.FindProc("wbd_m0_win_xdp_read")
 if err!=nil{_ = dll.Release();return nil,true,err}
 write,err:=dll.FindProc("wbd_m0_win_xdp_write")
 if err!=nil{_ = dll.Release();return nil,true,err}
 closeProc,err:=dll.FindProc("wbd_m0_win_xdp_close")
 if err!=nil{_ = dll.Release();return nil,true,err}
 e:=&XdpEndpoint{cfg:cfg,dll:dll,read:read,write:write,close:closeProc,gate:newNpcapCallGate(cfg.Generation),ipID:1}
 rc,_,_:=open.Call(uintptr(index),uintptr(cfg.Flow.LocalPort),uintptr(unsafe.Pointer(&e.handles[0])))
 runtime.KeepAlive(e)
 if int32(rc)!=0{_ = dll.Release();return nil,true,fmt.Errorf("WinXDP open rc=%d",int32(rc))}
 fmt.Printf("WBD_XDP_COLD_OWNER_READY ifindex=%d port=%d\n",index,cfg.Flow.LocalPort)
 return e,true,nil
}
func(e *XdpEndpoint) ReadSegment(generation uint64)(Segment,[]byte,error){
 if err:=e.gate.begin(generation);err!=nil{return Segment{},nil,err}
 defer e.gate.end()
 var frame [4096]byte
 for !e.gate.isClosed(){
  n,readErr:=e.readRaw(frame[:])
  if readErr!=nil{return Segment{},nil,readErr}
  if n==0{continue}
  seg,packet,ok,err:=e.decodeInbound(frame[:n],e.cfg.Flow)
  if err!=nil{return Segment{},nil,err}
  if ok{return seg,packet,nil}
 }
 return Segment{},nil,ErrNpcapClosed
}
func(e *XdpEndpoint) WriteSegment(generation uint64,seg Segment)([]byte,error){
 if err:=e.gate.begin(generation);err!=nil{return nil,err}
 defer e.gate.end()
 e.sendMu.Lock();defer e.sendMu.Unlock()
 packet,frame,err:=e.encodeOutbound(seg,e.cfg,e.ipID)
 if err!=nil{return nil,err}
 e.ipID++
 return packet,e.writeRaw(frame)
}
func(e *XdpEndpoint) TakeNative(generation uint64)([2]uintptr,error){
 if generation!=e.cfg.Generation{return [2]uintptr{},ErrNpcapStaleGeneration}
 if !e.gate.close(){return [2]uintptr{},ErrNpcapClosed}
 e.gate.wait()
 // RX's bounded synchronous wait and all TX calls are joined. Nothing
 // reopens the program/socket or drains pending frames in a second reader.
 if e.carrierKind==1{fmt.Println("WBD_DIVERT_COLD_HANDOFF same_rx_tx_handles=1")}else{fmt.Println("WBD_XDP_COLD_HANDOFF same_rx_tx_umem=1")}
 return e.handles,nil
}
func(e *XdpEndpoint) Close()error{
 if !e.gate.close(){return nil}
 e.gate.wait()
 return e.CloseAfterRustJoin()
}
// Called only by the original product owner after both Rust workers join,
// or by Close if Go never handed off the endpoint.
func(e *XdpEndpoint) CloseAfterRustJoin()error{
 if e.dll==nil{return nil}
 e.close.Call(e.handles[0],e.handles[1])
 e.handles=[2]uintptr{}
 err:=e.dll.Release()
 e.dll=nil
 return err
}

// Normal and Game rotations use the same mutable TCP port-set carrier.
// This does not open a second Wintun or XDP ring for a candidate.
func OpenXdpRotatableEndpoint(path string,index uint32,cfg NpcapConfig)(*XdpEndpoint,bool,error){
 if err:=cfg.Validate();err!=nil{return nil,true,err}
 local:=cfg.Flow.LocalIP[:]
 if cfg.Flow.IsIPv6(){local=cfg.Flow.LocalIP6[:]}
 e,ok,err:=openXdpPortSet(path,index,[]uint16{cfg.Flow.LocalPort},false,local)
 if err!=nil||!ok{return e,ok,err}
 e.cfg=cfg;e.gate=newNpcapCallGate(cfg.Generation)
 return e,true,nil
}
// Generic cold lane endpoint; preserve the original Game name for callers.
type XdpLaneCandidate = XdpGameCandidate

// One interface-owned pair for the original Game group, not one pair per lane.
// Only this single cold reader calls RX; per-lane association callbacks are
// serialized by the existing cold TX mutex. Rust borrows after all join.
func OpenXdpGameEndpoint(path string,index uint32,cfgs []NpcapConfig)(*XdpEndpoint,bool,error){
 if len(cfgs)!=2&&len(cfgs)!=4{return nil,true,fmt.Errorf("Game requires two or four lanes")}
 if cfgs[0].Flow.IsIPv6(){return OpenXdpRotatableGameEndpoint(path,index,cfgs)}
 var ports [4]uint16
 for i,cfg:=range cfgs{
  if err:=cfg.Validate();err!=nil{return nil,true,err}
  ports[i]=cfg.Flow.LocalPort
 }
 e,available,err:=openXdpPorts(path,index,ports[:len(cfgs)],false)
 if err!=nil||!available{return e,available,err}
 e.cfg=cfgs[0];e.gameCfgs=cfgs
 for i:=range cfgs{e.gameIDs[i]=1}
 return e,true,nil
}
func openXdpPorts(path string,index uint32,ports []uint16,udp bool)(*XdpEndpoint,bool,error){
 return openXdpPortSet(path,index,ports,udp,nil)
}
// The opt-in carrier uses the same initial cold handoff, but allows a
// later candidate port on the existing XSK. Never silently fall back.
func OpenXdpRotatableGameEndpoint(path string,index uint32,cfgs []NpcapConfig)(*XdpEndpoint,bool,error){
 if len(cfgs)!=2&&len(cfgs)!=4{return nil,true,fmt.Errorf("rotatable Game requires two or four lanes")}
 var ports [4]uint16
 first:=cfgs[0].Flow
 local:=first.LocalIP[:]
 if first.IsIPv6(){local=first.LocalIP6[:]}
 for i,cfg:=range cfgs{
  if err:=cfg.Validate();err!=nil{return nil,true,err}
  if cfg.Flow.LocalIP!=first.LocalIP||cfg.Flow.LocalIP6!=first.LocalIP6{return nil,true,fmt.Errorf("rotatable Game local IP mismatch")}
  ports[i]=cfg.Flow.LocalPort
 }
 e,ok,err:=openXdpPortSet(path,index,ports[:len(cfgs)],false,local)
 if err!=nil||!ok{return e,ok,err}
 e.cfg=cfgs[0];e.gameCfgs=cfgs
 for i:=range cfgs{e.gameIDs[i]=1}
 return e,true,nil
}
func openXdpPortSet(path string,index uint32,ports []uint16,udp bool,local []byte)(*XdpEndpoint,bool,error){
 dll,err:=syscall.LoadDLL(path)
 if err!=nil{return nil,false,err}
 symbol:="wbd_m0_win_xdp_open_ports"
 if len(local)==4{symbol="wbd_m0_win_xdp_open_rotatable"}else if len(local)==16{symbol="wbd_m0_win_xdp_open_rotatable_ipv6"}
 open,err:=dll.FindProc(symbol)
 if err!=nil{_ = dll.Release();return nil,false,nil}
 read,err:=dll.FindProc("wbd_m0_win_xdp_read")
 if err!=nil{_ = dll.Release();return nil,true,err}
 write,err:=dll.FindProc("wbd_m0_win_xdp_write")
 if err!=nil{_ = dll.Release();return nil,true,err}
 closeProc,err:=dll.FindProc("wbd_m0_win_xdp_close")
 if err!=nil{_ = dll.Release();return nil,true,err}
 e:=&XdpEndpoint{dll:dll,read:read,write:write,close:closeProc,gate:newNpcapCallGate(1),ipID:1}
 var protocol uintptr
 if udp{protocol=1}
 var rc uintptr
 if local!=nil{
  rc,_,_=open.Call(uintptr(index),uintptr(unsafe.Pointer(&local[0])),uintptr(unsafe.Pointer(&ports[0])),uintptr(len(ports)),uintptr(unsafe.Pointer(&e.handles[0])))
 }else{
  rc,_,_=open.Call(uintptr(index),uintptr(unsafe.Pointer(&ports[0])),uintptr(len(ports)),protocol,uintptr(unsafe.Pointer(&e.handles[0])))
 }
 runtime.KeepAlive(local);runtime.KeepAlive(ports);runtime.KeepAlive(e)
 if int32(rc)!=0{_ = dll.Release();return nil,true,fmt.Errorf("WinXDP ports open rc=%d",int32(rc))}
 fmt.Printf("WBD_XDP_COLD_OWNER_READY ifindex=%d ports=%d udp=%t\n",index,len(ports),udp)
 return e,true,nil
}
func(e *XdpEndpoint) ReadGameSegmentUntil(stop <-chan struct{})(int,Segment,error){
 if err:=e.gate.begin(1);err!=nil{return 0,Segment{},err}
 defer e.gate.end()
 var frame [4096]byte
 for !e.gate.isClosed(){
  select{case <-stop:return 0,Segment{},ErrNpcapClosed;default:}
  n,err:=e.readRaw(frame[:])
  if err!=nil{return 0,Segment{},err}
  if n==0{continue}
  for i,cfg:=range e.gameCfgs{
   seg,_,ok,err:=e.decodeInbound(frame[:n],cfg.Flow)
   if err!=nil{return 0,Segment{},err}
   if ok{return i,seg,nil}
  }
 }
 return 0,Segment{},ErrNpcapClosed
}
func(e *XdpEndpoint) WriteGameSegment(i int,seg Segment)([]byte,error){
 if err:=e.gate.begin(1);err!=nil{return nil,err}
 defer e.gate.end()
 e.sendMu.Lock();defer e.sendMu.Unlock()
 packet,frame,err:=e.encodeOutbound(seg,e.gameCfgs[i],e.gameIDs[i])
 if err!=nil{return nil,err}
 e.gameIDs[i]++
 return packet,e.writeRaw(frame)
}
func(e *XdpEndpoint) readRaw(frame []byte)(int,error){
 rc,_,_:=e.read.Call(e.handles[0],uintptr(unsafe.Pointer(&frame[0])),uintptr(len(frame)))
 runtime.KeepAlive(frame)
 n:=int32(rc)
 if n<0||int(n)>len(frame){return 0,fmt.Errorf("%s cold read rc=%d",e.carrierName(),n)}
 return int(n),nil
}
func(e *XdpEndpoint) writeRaw(frame []byte)error{
 rc,_,_:=e.write.Call(e.handles[1],uintptr(unsafe.Pointer(&frame[0])),uintptr(len(frame)))
 runtime.KeepAlive(frame)
 if int32(rc)!=1{return fmt.Errorf("%s cold write rc=%d",e.carrierName(),int32(rc))}
 return nil
}

// One original FakeTCP cold candidate. These procs target the current
// authenticated Game4 runtime, not the ring handles already loaned to Rust.
// The existing native workers remain the sole RX/TX producers/consumers.
type XdpGameCandidate struct{
 group uint64
 cfg NpcapConfig
 port,read,write *syscall.Proc
 gate *npcapCallGate
 sendMu sync.Mutex
 ipID uint16
 native bool // cold serialized transfer; no Go ring access after handoff
 layer3 bool // WinDivert uses IP; internal cold ABI keeps a synthetic Ethernet wrapper
}
func BeginXdpGameCandidate(group uint64,cfg NpcapConfig,port,read,write *syscall.Proc,layer3 ...bool)(*XdpGameCandidate,error){
 if group==0||port==nil||read==nil||write==nil{return nil,ErrNpcapClosed}
 l3:=len(layer3)==1&&layer3[0]
 if len(layer3)>1{return nil,ErrNpcapConfig}
 if l3{
  if cfg.Generation==0||cfg.Flow.Validate()!=nil{return nil,ErrNpcapConfig}
 }else if err:=cfg.Validate();err!=nil{return nil,err}
 rc,_,_:=port.Call(uintptr(group),uintptr(cfg.Flow.LocalPort),1)
 if rc!=0{return nil,fmt.Errorf("WinXDP candidate port rc=%d",rc)}
 return &XdpGameCandidate{group:group,cfg:cfg,port:port,read:read,write:write,
  gate:newNpcapCallGate(cfg.Generation),ipID:1,layer3:l3},nil
}
func(c *XdpGameCandidate) ReadSegment()(Segment,error){
 if err:=c.gate.begin(c.cfg.Generation);err!=nil{return Segment{},err}
 defer c.gate.end()
 var frame [4096]byte
 for !c.gate.isClosed(){
  rc,_,_:=c.read.Call(uintptr(c.group),uintptr(c.cfg.Flow.LocalPort),uintptr(unsafe.Pointer(&frame[0])),uintptr(len(frame)))
  runtime.KeepAlive(&frame)
  n:=int32(rc)
  if n<0||int(n)>len(frame){return Segment{},fmt.Errorf("WinXDP candidate read rc=%d",n)}
  if n==0{continue}
  seg,_,ok,err:=decodeNpcapInbound(frame[:n],c.cfg.Flow)
  if err!=nil{return Segment{},err}
  if ok{return seg,nil}
 }
 return Segment{},ErrNpcapClosed
}
// L3 candidate FFI shares the existing private Ethernet envelope contract.
// Only the authenticated tuple is carried; zero MAC bytes are never sent on
// WinDivert or used to select a route.
func encodeNativeColdCandidateFrame(seg Segment,cfg NpcapConfig,ipID uint16,layer3 bool)([]byte,error){
 if !layer3{_,frame,err:=encodeNpcapOutbound(seg,cfg,ipID);return frame,err}
 if cfg.Generation==0||cfg.Flow.Validate()!=nil{return nil,ErrNpcapConfig}
 if !cfg.Flow.matchesSegment(seg,false){return nil,ErrNpcapOutboundFlow}
 packet:=MarshalSegment(seg,ipID,cfg.Persona)
 if !cfg.Flow.matchesPacket(packet,false){return nil,ErrNpcapOutboundFlow}
 frame:=make([]byte,14+len(packet))
 if cfg.Flow.IsIPv6(){binary.BigEndian.PutUint16(frame[12:14],0x86dd)}else{binary.BigEndian.PutUint16(frame[12:14],0x0800)}
 copy(frame[14:],packet)
 return frame,nil
}
func(c *XdpGameCandidate) WriteSegment(seg Segment)error{
 if err:=c.gate.begin(c.cfg.Generation);err!=nil{return err}
 defer c.gate.end()
 c.sendMu.Lock();defer c.sendMu.Unlock()
 frame,err:=encodeNativeColdCandidateFrame(seg,c.cfg,c.ipID,c.layer3)
 if err!=nil{return err}
 c.ipID++
 rc,_,_:=c.write.Call(uintptr(c.group),uintptr(c.cfg.Flow.LocalPort),uintptr(unsafe.Pointer(&frame[0])),uintptr(len(frame)))
 runtime.KeepAlive(frame)
 if int32(rc)!=1{return fmt.Errorf("WinXDP candidate write rc=%d",int32(rc))}
 return nil
}
// Join the original Go candidate reader/writer without releasing the port.
// The native proof command then takes the queued frames from the same RX owner.
func(c *XdpGameCandidate) TakeNative()error{
 if !c.gate.close(){return ErrNpcapClosed}
 c.gate.wait();c.native=true;return nil
}
func(c *XdpGameCandidate) CandidatePort()uint16{return c.cfg.Flow.LocalPort}
// Only an uncommitted candidate is discarded through this interface.
// The future native slot commit must transfer its exact port instead.
func(c *XdpGameCandidate) Close()error{
 if !c.native&&!c.gate.close(){return nil}
 c.gate.wait()
 c.native=false
 rc,_,_:=c.port.Call(uintptr(c.group),uintptr(c.cfg.Flow.LocalPort),0)
 if rc!=0{return fmt.Errorf("WinXDP candidate port retirement rc=%d",rc)}
 return nil
}

// CarrierKind is attached only during the real authenticated Rust handoff.
// The selected transport is immutable for this generation.
func(e *XdpEndpoint) CarrierKind()uint64{return e.carrierKind}
func(e *XdpEndpoint) carrierName()string{
 if e.carrierKind==1{return "WinDivert"};return "WinXDP"
}
func(e *XdpEndpoint) decodeInbound(raw []byte,flow NpcapFlow)(Segment,[]byte,bool,error){
 if e.carrierKind==0{return decodeNpcapInbound(raw,flow)}
 if !flow.matchesPacket(raw,true){return Segment{},nil,false,nil}
 owned:=append([]byte(nil),raw...)
 seg,err:=ParseOuterTCP(owned)
 if err!=nil{return Segment{},nil,false,err}
 if !flow.matchesSegment(seg,true){return Segment{},nil,false,ErrNpcapConfig}
 return seg,owned,true,nil
}
func(e *XdpEndpoint) encodeOutbound(seg Segment,cfg NpcapConfig,ipID uint16)([]byte,[]byte,error){
 if e.carrierKind==0{return encodeNpcapOutbound(seg,cfg,ipID)}
 if cfg.Generation==0||cfg.Flow.Validate()!=nil||!cfg.Flow.matchesSegment(seg,false){return nil,nil,ErrNpcapOutboundFlow}
 packet:=MarshalSegment(seg,ipID,cfg.Persona)
 if !cfg.Flow.matchesPacket(packet,false){return nil,nil,ErrNpcapOutboundFlow}
 return packet,packet,nil
}
func OpenDivertEndpoint(path string,index uint32,cfg NpcapConfig)(*XdpEndpoint,bool,error){
 return openDivertPortSet(path,index,[]NpcapConfig{cfg})
}
func OpenDivertGameEndpoint(path string,index uint32,cfgs []NpcapConfig)(*XdpEndpoint,bool,error){
 if len(cfgs)!=2&&len(cfgs)!=4{return nil,true,fmt.Errorf("WinDivert Game requires two or four lanes")}
 return openDivertPortSet(path,index,cfgs)
}
func openDivertPortSet(path string,index uint32,cfgs []NpcapConfig)(*XdpEndpoint,bool,error){
 if index==0||len(cfgs)==0{return nil,true,ErrNpcapConfig}
 first:=cfgs[0]
 ports:=make([]uint16,len(cfgs))
 for i,cfg:=range cfgs{
  f:=cfg.Flow
  if cfg.Generation==0||f.Validate()!=nil||cfg.Generation!=first.Generation||
   f.LocalIP!=first.Flow.LocalIP||f.PeerIP!=first.Flow.PeerIP||f.LocalIP6!=first.Flow.LocalIP6||
   f.PeerIP6!=first.Flow.PeerIP6||f.PeerPort!=first.Flow.PeerPort{return nil,true,ErrNpcapConfig}
  ports[i]=f.LocalPort
  for j:=0;j<i;j++{if ports[j]==ports[i]{return nil,true,ErrNpcapConfig}}
 }
 dll,err:=syscall.LoadDLL(path);if err!=nil{return nil,false,err}
 open,err:=dll.FindProc("wbd_m0_win_divert_open")
 if err!=nil{_ = dll.Release();return nil,false,nil}
 read,err:=dll.FindProc("wbd_m0_win_divert_read")
 if err!=nil{_ = dll.Release();return nil,true,err}
 write,err:=dll.FindProc("wbd_m0_win_divert_write")
 if err!=nil{_ = dll.Release();return nil,true,err}
 closeProc,err:=dll.FindProc("wbd_m0_win_divert_close")
 if err!=nil{_ = dll.Release();return nil,true,err}
 e:=&XdpEndpoint{cfg:first,dll:dll,read:read,write:write,close:closeProc,
  gate:newNpcapCallGate(first.Generation),ipID:1,carrierKind:1}
 if len(cfgs)>1{e.gameCfgs=cfgs;for i:=range cfgs{e.gameIDs[i]=1}}
 f:=first.Flow
 family:=uintptr(4);local,peer:=f.LocalIP[:],f.PeerIP[:]
 if f.IsIPv6(){family=6;local,peer=f.LocalIP6[:],f.PeerIP6[:]}
 rc,_,_:=open.Call(uintptr(index),family,uintptr(unsafe.Pointer(&local[0])),
  uintptr(unsafe.Pointer(&peer[0])),uintptr(f.PeerPort),uintptr(unsafe.Pointer(&ports[0])),
  uintptr(len(ports)),uintptr(unsafe.Pointer(&e.handles[0])))
 runtime.KeepAlive(local);runtime.KeepAlive(peer);runtime.KeepAlive(ports);runtime.KeepAlive(e)
 if int32(rc)!=0{_ = dll.Release();return nil,true,fmt.Errorf("WinDivert ports open rc=%d",int32(rc))}
 if e.handles[0]==0||e.handles[1]==0{
  e.close.Call(e.handles[0],e.handles[1]);_ = dll.Release();return nil,true,ErrNpcapConfig
 }
 fmt.Printf("WBD_DIVERT_COLD_OWNER_READY ifindex=%d family=%d ports=%d\n",index,family,len(ports))
 return e,true,nil
}
