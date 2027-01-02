//go:build linux && cgo && wbd_v4_embedded_go && wbd_virtual_lan_m4_experiment

package faketcp

import (
 "context"
 "errors"
 "fmt"
 "net"
 "sync"
 "sync/atomic"
 "time"
)
// The exact pinned BootstrapStream source is optionally installed with a
// callback field and empty Read-wait / contiguous Feed-progress hooks.
// This method is only compiled in the same opt-in source assembly.
func(c *BootstrapStream) setVirtualReadDemand(f func(bool)){
 c.mu.Lock();defer c.mu.Unlock();c.virtualReadDemand=f
}

type virtualArmRequest struct{stream *BootstrapStream;done chan struct{}}
type virtualArmConn struct{net.Conn;gate *VirtualColdGate;stream *BootstrapStream}
func(c *virtualArmConn) H3448ArmProtectedReplyGate()error{
 if c.stream==nil{return fmt.Errorf("virtual cold gate requires original BootstrapStream")}
 return c.gate.arm(c.stream)
}

// Own the only virtual cold reader before/during original FakeTCP and TLS.
// The arm boundary is real handshake completion and before protected
// request write; no inference from encrypted record type/payload.
type VirtualColdGate struct{
 ep *VirtualColdEndpoint
 assoc *ClientAssociation
 flow ClientFlow
 armReq chan virtualArmRequest
 stop,done chan struct{}
 demand atomic.Bool
 mu sync.Mutex
 started,stopped bool
 runErr error
}
func NewVirtualColdGate(ep *VirtualColdEndpoint,assoc *ClientAssociation)(*VirtualColdGate,error){
 if ep==nil||assoc==nil{return nil,fmt.Errorf("invalid virtual cold owner")}
 flow:=assoc.Flow()
 if flow.IsIPv6()||flow.LocalIP!=ep.Info().Guest{return nil,fmt.Errorf("virtual guest flow mismatch")}
 if !ep.readerMode.CompareAndSwap(0,1){return nil,ErrVirtualReaderClaimed}
 return &VirtualColdGate{ep:ep,assoc:assoc,flow:flow,armReq:make(chan virtualArmRequest),stop:make(chan struct{}),done:make(chan struct{})},nil
}
func(g *VirtualColdGate) BootstrapConn(conn net.Conn)net.Conn{
 stream,_:=conn.(*BootstrapStream)
 return &virtualArmConn{Conn:conn,gate:g,stream:stream}
}
func(g *VirtualColdGate) arm(stream *BootstrapStream)error{
 r:=virtualArmRequest{stream:stream,done:make(chan struct{})}
 select{case g.armReq<-r:case <-g.stop:return net.ErrClosed;case <-g.done:return net.ErrClosed}
 select{case <-r.done:return nil;case <-g.stop:return net.ErrClosed;case <-g.done:return net.ErrClosed}
}
// Run forwards only original-flow, complete parsed segments to the
// existing Go association callback; raw DATA never travels here after
// joined quiesce, and the steady owner is never given a second reader.
func(g *VirtualColdGate) Run(ctx context.Context,handle func(Segment,[]byte)error)(retErr error){
 g.mu.Lock()
 if g.started||g.stopped{g.mu.Unlock();return ErrVirtualReaderClaimed}
 g.started=true;g.mu.Unlock()
 defer func(){g.mu.Lock();g.runErr=retErr;g.stopped=true;close(g.done);g.mu.Unlock()}()
 if ctx==nil||handle==nil{return fmt.Errorf("virtual gate invalid callbacks")}
 armed:=false
 ticker:=time.NewTicker(time.Millisecond);defer ticker.Stop()
 arm:=func(r virtualArmRequest){
   // Single real receiver is between bounded receive calls here. Same
   // BootstrapStream.mu serializes empty-read demand and contiguous Feed
   // consumption so a later demand cannot be erased by stale progress.
   r.stream.setVirtualReadDemand(func(v bool){g.demand.Store(v)})
   armed=true;close(r.done)
 }
 for{
  select{
  case <-ctx.Done():return nil
  case <-g.stop:return nil
  case r:=<-g.armReq:arm(r)
  default:
  }
  if armed&&!g.demand.Load()&&g.assoc.sender.Pending()==0{
   // Wake finite cold wait on Stop/arm, or actual pending sender/read
   // demand observed on next pass. The Go reader does NOT poll/consume
   // TAP without demand. No hot path thread or post-detach Go queue.
   select{
   case <-ctx.Done():return nil
   case <-g.stop:return nil
   case r:=<-g.armReq:arm(r)
   case <-ticker.C:
   };continue
  }
  s,packet,ok,err:=g.ep.readOne()
  if err!=nil{
   select{case <-ctx.Done():return nil;case <-g.stop:return nil;default:return err}
  }
  if ok&&g.flow.MatchesInbound(s){if err=handle(s,packet);err!=nil{return err}}
 }
}
// Always joins the actual Run goroutine before returning, including Run
// error. Stop-before-start closes done and prohibits later Run. No hidden
// timeout that could falsely release the owned descriptor.
func(g *VirtualColdGate) StopReader()error{
 if g==nil{return nil}
 g.mu.Lock()
 if !g.stopped{
    g.stopped=true;close(g.stop)
    if !g.started{close(g.done)}
 }
 g.mu.Unlock()
 <-g.done
 g.mu.Lock();defer g.mu.Unlock();return g.runErr
}
func(g *VirtualColdGate) QuiesceRX()error{
 if err:=g.StopReader();err!=nil{return err}
 // A true caller cancellation is already handled by the product context.
 // Native flip ensures no future cold Read, while original 2 ACKs can TX.
 return errors.Join(g.ep.quiesceRX())
}
