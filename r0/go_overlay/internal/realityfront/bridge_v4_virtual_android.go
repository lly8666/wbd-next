//go:build android && cgo && wbd_v4_embedded_go && wbd_virtual_lan_m4_experiment

package realityfront

import (
 "context"
 "net"
 "sync"

 "github.com/lly8666/wobuzhidao/internal/faketcp"
)

// This is the concrete same-DSO registered cold endpoint and sole reader;
// an arbitrary caller-provided callback or raw FD is not a virtual binding.
type V4VirtualClientCarrier struct {
 endpoint *faketcp.VirtualColdEndpoint
 gate *faketcp.VirtualColdGate
 mu sync.Mutex
 attached,started bool
 lateCancel context.CancelFunc
 lateDone <-chan struct{}
}
func NewV4VirtualClientCarrier(endpoint *faketcp.VirtualColdEndpoint,gate *faketcp.VirtualColdGate)(*V4VirtualClientCarrier,error){
 c:=&V4VirtualClientCarrier{endpoint:endpoint,gate:gate}
 if !c.valid(){return nil,ErrAdmissionUnsupported}
 return c,nil
}
func(c *V4VirtualClientCarrier)valid()bool{
 if c==nil||c.endpoint==nil||c.gate==nil{return false}
 info:=c.endpoint.Info()
 return info.CarrierID!=0&&info.Guest!=[4]byte{}&&info.HostMTU>=576&&info.ConsumerCap>=576
}
func(c *V4VirtualClientCarrier)bootstrapConn(conn net.Conn)net.Conn{return c.gate.BootstrapConn(conn)}
func(c *V4VirtualClientCarrier)quiesce(ctx context.Context)error{
 if err:=ctx.Err();err!=nil{return err}
 if err:=c.gate.QuiesceRX();err!=nil{return err}
 return ctx.Err()
}
func(c *V4VirtualClientCarrier)attach(entry uint64,flow faketcp.ClientFlow,handoff faketcp.ClientHandoff)error{
 c.mu.Lock();defer c.mu.Unlock()
 if c.attached{return ErrAdmissionUnsupported}
 if err:=c.endpoint.AttachAuthenticatedEntry(entry,flow,handoff);err!=nil{return err}
 c.attached=true
 return nil
}
func(c *V4VirtualClientCarrier)start(entry uint64)error{
 c.mu.Lock();defer c.mu.Unlock()
 if !c.attached||c.started{return ErrAdmissionUnsupported}
 if err:=c.endpoint.StartAuthenticatedEntry(entry);err!=nil{return err}
 c.started=true
 return nil
}
func(c *V4VirtualClientCarrier)StartLateGuard(ctx context.Context,assoc *faketcp.ClientAssociation,start func(context.Context,...*faketcp.ClientAssociation)<-chan struct{})error{
 c.mu.Lock();defer c.mu.Unlock()
 if !c.started||c.lateDone!=nil||start==nil{return ErrAdmissionUnsupported}
 scoped,cancel:=context.WithCancel(ctx)
 done:=start(scoped,assoc) // original six-timer finite pure ACK guard
 if done==nil{cancel();return ErrAdmissionUnsupported}
 c.lateCancel,c.lateDone=cancel,done
 return nil
}
func(c *V4VirtualClientCarrier)stopLate()error{
 c.mu.Lock();defer c.mu.Unlock()
 if c.lateDone!=nil{c.lateCancel();<-c.lateDone;c.lateCancel=nil;c.lateDone=nil}
 // Native verifies the real bounded late-cap receipt; never a second TX.
 return c.endpoint.RevokeLateGuard()
}
