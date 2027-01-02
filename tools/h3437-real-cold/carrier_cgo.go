package realityfront

/*
#include <stdint.h>
#include <stddef.h>
int32_t h3437_open(int32_t,const uint8_t*,size_t,void**,void**,uint8_t*);
int32_t h3437_cold_poll(void*,uint16_t);
int32_t h3437_cold_receive(void*,uint8_t*,size_t,size_t*);
int32_t h3437_control(void*,void*);
int32_t h3437_tx(void*,const uint8_t*,size_t);
int32_t h3437_wait_write(void*,uint16_t);
void* h3437_into_steady(void*);
int32_t h3437_steady_expect(void*,void*,const uint8_t*,const uint8_t*,uint16_t,uint16_t,uint32_t,const uint8_t*,size_t);
int32_t h3437_stop_cold(void*,void*);
int32_t h3437_stop_steady(void*,void*);
*/
import "C"

import (
 "fmt"
 "sync"
 "sync/atomic"
 "unsafe"

 "github.com/lly8666/wobuzhidao/internal/faketcp"
)

// Only the Go cold test scheduler receives via cold. TX is one distinct
// authority, serialized in this cold-only fixture across TLS and ARP.
type h3437Carrier struct {
 cold,tx,steady unsafe.Pointer
 txMu sync.Mutex
 id uint16
 guest,gateway [4]byte
 rawRX, rawTX atomic.Uint64
}
func h3437Open(fd int,name string)(*h3437Carrier,error){
 c:=&h3437Carrier{id:1}
 b:=[]byte(name);var out [8]byte;var cold,tx unsafe.Pointer
 rc:=C.h3437_open(C.int32_t(fd),(*C.uint8_t)(unsafe.Pointer(&b[0])),C.size_t(len(b)),&cold,&tx,(*C.uint8_t)(unsafe.Pointer(&out[0])))
 if rc!=0{return nil,fmt.Errorf("authorised TAP/DHCP open=%d",rc)}
 c.cold=cold;c.tx=tx;copy(c.guest[:],out[:4]);copy(c.gateway[:],out[4:]);return c,nil
}
func(c *h3437Carrier)write(seg faketcp.Segment)error{
 c.txMu.Lock();defer c.txMu.Unlock()
 packet:=faketcp.MarshalSegment(seg,c.id,faketcp.PacketPersonaLegacy);c.id++
 var rc C.int32_t
 for i:=0;i<40;i++{
  rc=C.h3437_tx(c.tx,(*C.uint8_t)(unsafe.Pointer(&packet[0])),C.size_t(len(packet)))
  if rc!=1{break} // only definite EAGAIN; never retry uncertain submission
  if r:=C.h3437_wait_write(c.tx,5);r<0{return fmt.Errorf("cold writable poll=%d",r)}
 }
 if rc!=0{return fmt.Errorf("cold IPv4 TX result=%d",rc)}
 c.rawTX.Add(1);return nil
}
// At most one real L3 datagram consumed, poll is finite and non-consuming.
func(c *h3437Carrier)readOne()(faketcp.Segment,bool,error){
 var z faketcp.Segment
 rc:=C.h3437_cold_poll(c.cold,5)
 if rc==0{return z,false,nil};if rc!=1{return z,false,fmt.Errorf("cold poll=%d",rc)}
 b:=make([]byte,1460);var n C.size_t
 rc=C.h3437_cold_receive(c.cold,(*C.uint8_t)(unsafe.Pointer(&b[0])),C.size_t(len(b)),&n)
 if rc==0{return z,false,nil}
 if rc==2{
  c.txMu.Lock();r:=C.h3437_control(c.cold,c.tx);c.txMu.Unlock()
  if r!=0{return z,false,fmt.Errorf("ARP control=%d",r)}
  return z,false,nil
 }
 if rc!=1||n==0||int(n)>len(b){return z,false,fmt.Errorf("cold receive=%d length=%d",rc,n)}
 c.rawRX.Add(1)
 seg,e:=faketcp.ParseOuterTCP(b[:int(n)]);if e!=nil{return z,false,nil}
 return seg,true,nil
}
// Called after the sole cold reader has joined. No new receive, FD dup,
// close or reopen. Fixture steady read returns only a Rust receipt.
func(c *h3437Carrier)handoff()error{
 p:=C.h3437_into_steady(c.cold);if p==nil{return fmt.Errorf("consume cold RX failed")}
 c.cold=nil;c.steady=p;return nil
}
func(c *h3437Carrier)expect(flow faketcp.ClientFlow,seq uint32,marker []byte)(bool,error){
 c.txMu.Lock();defer c.txMu.Unlock()
 rc:=C.h3437_steady_expect(c.steady,c.tx,(*C.uint8_t)(unsafe.Pointer(&flow.PeerIP[0])),(*C.uint8_t)(unsafe.Pointer(&flow.LocalIP[0])),C.uint16_t(flow.PeerPort),C.uint16_t(flow.LocalPort),C.uint32_t(seq),(*C.uint8_t)(unsafe.Pointer(&marker[0])),C.size_t(len(marker)))
 if rc<0{return false,fmt.Errorf("steady receipt=%d",rc)}
 return rc==1,nil
}
func(c *h3437Carrier)stop()error{
 c.txMu.Lock();defer c.txMu.Unlock()
 if c.tx==nil{return nil}
 var rc C.int32_t
 if c.cold!=nil{rc=C.h3437_stop_cold(c.cold,c.tx);c.cold=nil}else{rc=C.h3437_stop_steady(c.steady,c.tx);c.steady=nil}
 c.tx=nil
 if rc!=0{return fmt.Errorf("same-FD owned stop=%d",rc)}
 return nil
}
