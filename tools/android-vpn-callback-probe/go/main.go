package main

/*
#include <stdint.h>
#include <stdlib.h>
int h3436_acquire(const char*,int,int,int,char*,int*);
void h3436_log(const char*);
int h3436_rust_attach(int,const char*,uint8_t*);
uint32_t h3436_rust_uid(void);
*/
import "C"
import (
 "context"
 "encoding/binary"
 "fmt"
 "os"
 "sync"
 "syscall"
 "time"
 "unsafe"
)
type acquireCallback func(context.Context,string,uint16,uint16,uint16)(*os.File,string,error)
type session struct { cancel context.CancelFunc; done chan int }
var mu sync.Mutex
var current *session
func logf(f string,a ...any){s:=C.CString(fmt.Sprintf(f,a...));defer C.free(unsafe.Pointer(s));C.h3436_log(s)}
func acquire(ctx context.Context,lease string,mss,cl,sl uint16)(*os.File,string,error){
 if e:=ctx.Err();e!=nil{return nil,"",e}
 c:=C.CString(lease);defer C.free(unsafe.Pointer(c))
 var name [16]C.char;var attached C.int
 fd:=C.h3436_acquire(c,C.int(mss),C.int(cl),C.int(sl),&name[0],&attached)
 if fd<0{return nil,"",fmt.Errorf("JNI acquire rc=%d",fd)}
 f:=os.NewFile(uintptr(fd),"fixture-vpn-tun")
 if f==nil {syscall.Close(int(fd));return nil,"",fmt.Errorf("invalid file")}
 n:=C.GoString(&name[0])
 if e:=ctx.Err();e!=nil {f.Close();return nil,"",e}
 if _,e:=f.Stat();e!=nil {f.Close();return nil,"",e}
 logf("ACQUIRED lease=%s mss=%d client=%d server=%d name=%s go_uid=%d rust_uid=%d jni_attached=%d",lease,mss,cl,sl,n,syscall.Getuid(),C.h3436_rust_uid(),attached)
 return f,n,nil
}
func sum(b []byte)uint16 {var s uint32;for i:=0;i+1<len(b);i+=2{s+=uint32(binary.BigEndian.Uint16(b[i:i+2]))};if len(b)%2!=0{s+=uint32(b[len(b)-1])<<8};for s>>16!=0{s=(s&65535)+(s>>16)};return ^uint16(s)}
func reply(p []byte,nonce []byte)[]byte{
 if len(p)<44||p[0]>>4!=4||p[9]!=17{return nil};h:=int(p[0]&15)*4
 if h<20||len(p)<h+8+len(nonce)||p[12]!=10||p[13]!=66||p[14]!=93||p[15]!=1||p[16]!=192||p[17]!=0||p[18]!=2||p[19]!=2||binary.BigEndian.Uint16(p[h+2:h+4])!=3436{return nil}
 for i,x:=range nonce{if p[h+8+i]!=x{return nil}}
 q:=make([]byte,28+len(nonce));q[0]=0x45;q[8]=64;q[9]=17;binary.BigEndian.PutUint16(q[2:4],uint16(len(q)));copy(q[12:16],p[16:20]);copy(q[16:20],p[12:16]);binary.BigEndian.PutUint16(q[10:12],sum(q[:20]));copy(q[20:22],p[h+2:h+4]);copy(q[22:24],p[h:h+2]);binary.BigEndian.PutUint16(q[24:26],uint16(8+len(nonce)));copy(q[28:],nonce);return q
}
func run(ctx context.Context,mode int,nonce []byte)int{
 // This local gate exercises the signature only; it is NOT peer authentication.
 logf("LOCAL_FIXTURE_GATE mode=%d",mode)
 var cb acquireCallback=acquire
 f,name,e:=cb(ctx,"10.66.93.1",1400,1300,1280)
 if e!=nil{if ctx.Err()!=nil {logf("CANCEL_BEFORE_ACQUIRE");return 2};logf("ACQUIRE_ERROR %v",e);return -1}
 defer f.Close()
 dup,e:=syscall.Dup(int(f.Fd()));if e!=nil{logf("RUST_DUP_ERROR %v",e);return -2}
 c:=C.CString(name);var ip [4]C.uint8_t
 rc:=C.h3436_rust_attach(C.int(dup),c,&ip[0]);C.free(unsafe.Pointer(c))
 logf("RUST_ATTACH rc=%d local=%d.%d.%d.%d",rc,ip[0],ip[1],ip[2],ip[3])
 if rc<0{return -3}
 if mode==2{<-ctx.Done();logf("CANCEL_AFTER_ACQUIRE");return 3}
 if e=syscall.SetNonblock(int(f.Fd()),true);e!=nil{return -4}
 p:=make([]byte,2048);matched:=false;deadline:=time.Now().Add(15*time.Second);observed:=0
 for !matched{
  if ctx.Err()!=nil{return 4};if time.Now().After(deadline){logf("NONCE_TIMEOUT");return -5}
  n,e:=syscall.Read(int(f.Fd()),p);if e==syscall.EAGAIN||e==syscall.EINTR{time.Sleep(5*time.Millisecond);continue};if e!=nil{return -6}
  if n>=20&&p[0]>>4==4&&p[16]==192&&p[17]==0&&p[18]==2&&p[19]==2&&observed<12 {observed++;h:=int(p[0]&15)*4; if h>=20&&n>=h+8{logf("LOCAL_TUN_PACKET bytes=%d proto=%d src=%d.%d.%d.%d dst_port=%d",n,p[9],p[12],p[13],p[14],p[15],binary.BigEndian.Uint16(p[h+2:h+4]))}}
  q:=reply(p[:n],nonce);if q==nil{continue}
  if n,e=syscall.Write(int(f.Fd()),q);e!=nil||n!=len(q){logf("NONCE_WRITE_ERROR %v %d",e,n);return -7};matched=true
 }
 logf("NATIVE_NONCE_MATCH_AND_REPLY");<-ctx.Done();return 1
}
//export H3436Start
func H3436Start(mode C.int,nonce *C.uint8_t) C.int{
 mu.Lock();defer mu.Unlock();if current!=nil{return -9}
 ctx,cancel:=context.WithCancel(context.Background())
 s:=&session{cancel:cancel,done:make(chan int,1)};current=s
 if mode==0{cancel()}
 data:=C.GoBytes(unsafe.Pointer(nonce),16)
 go func(){r:=run(ctx,int(mode),data);logf("NATIVE_DONE rc=%d",r);s.done<-r}()
 return 0
}
//export H3436Stop
func H3436Stop() C.int{
 mu.Lock();defer mu.Unlock();if current==nil{return -9}
 s:=current;current=nil;s.cancel();return C.int(<-s.done)
}
func main(){}
