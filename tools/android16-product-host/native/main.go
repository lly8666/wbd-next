//go:build android && cgo && wbd_v4_embedded_go && wbd_virtual_lan_m4_experiment
package main
/*
#include <stdint.h>
#include <stdlib.h>
int h3452_auth(uintptr_t cb, uint64_t ticket, const char *lease,const char *name,int mtu);
int h3452_ready(uintptr_t cb,uint64_t ticket,int mask);
int h3452_terminal(uintptr_t cb,uint64_t ticket,int mask);
int h3452_release(uintptr_t cb);
void h3452_log(const char *line);
*/
import "C"
import (
 "bufio"
 "context"
 "crypto/rand"
 "crypto/x509"
 "fmt"
 "net/netip"
 "os"
 "path/filepath"
 "regexp"
 "strings"
 "sync"
 "sync/atomic"
 "time"
 "unsafe"
 "golang.org/x/sys/unix"
 "github.com/lly8666/wobuzhidao/internal/faketcp"
 "github.com/lly8666/wobuzhidao/internal/v4productcli"
)
const (
 adopted=1<<iota
 closed
 incomplete
 releasedBefore
 joined
 outerClosed
 innerClosed
 registryReleased
 ownerEver
 originalDrained
)
type evidence struct{mu sync.Mutex;paired,owner,drained,stopped bool;gen string}
var freshOwner=regexp.MustCompile(`^WBD_DUAL_RUST_TCP_OWNER_START generation=([0-9]+) server=false mtu=[0-9]+ carrier=normal$`)
var ownerStop=regexp.MustCompile(`^WBD_DUAL_RUST_TCP_OWNER_STOP generation=([0-9]+)( .*)?$`)
func(e *evidence)observe(line string){
 e.mu.Lock();defer e.mu.Unlock()
 if strings.Contains(line,"WBD_DUAL_RUST_TCP_SELECTED role=client paired=1"){e.paired=true}
 if m:=freshOwner.FindStringSubmatch(line);len(m)==2{e.owner=true;e.gen=m[1]}
 if m:=ownerStop.FindStringSubmatch(line);len(m)==2&&m[1]==e.gen{e.stopped=true}
 if strings.Contains(line,"V4_PUBLIC_NATIVE_STOP_DRAINED role=client"){e.drained=true}
}
func(e *evidence)read()(bool,bool,bool){e.mu.Lock();defer e.mu.Unlock();return e.paired,e.owner,e.drained&&e.stopped}
func safe(line string)bool{
 low:=strings.ToLower(line)
 for _,x:=range []string{"password","route-key","route_key","private key","credential","installation"}{if strings.Contains(low,x){return false}}
 for _,x:=range []string{"WBD_ANDROID_VIRTUAL_","V4_ORIGINAL_GO_CLIENT_NATIVE_READY","V4_PUBLIC_GO_RX_HANDOFF","V4_PUBLIC_NATIVE_STOP_DRAINED","V4_PUBLIC_SHARED_TUN_STOP","WBD_DUAL_RUST_TCP_SELECTED","WBD_DUAL_RUST_TCP_OWNER_START","WBD_DUAL_RUST_TCP_OWNER_STOP","V4_PUBLIC_RECORD_CIPHER","V4_PUBLIC_CLIENT_OUTER_","V4_PUBLIC_ACTUAL_PEER_SYNACK_MSS_V1","V4_PUBLIC_COLD_STAGE","V4_PUBLIC_ANDROID_POSTAUTH_STAGE","H3452_NATIVE_"}{if strings.Contains(line,x){return true}}
 return false
}
func emit(line string){if !safe(line){return};p:=C.CString(line);C.h3452_log(p);C.free(unsafe.Pointer(p))}
type capture struct{one,two int;r *os.File;done chan struct{};proof evidence}
func beginCapture()(*capture,error){
 a,e:=unix.Dup(1);if e!=nil{return nil,e}
 b,e:=unix.Dup(2);if e!=nil{unix.Close(a);return nil,e}
 r,w,e:=os.Pipe();if e!=nil{unix.Close(a);unix.Close(b);return nil,e}
 if e=unix.Dup2(int(w.Fd()),1);e!=nil{r.Close();w.Close();unix.Close(a);unix.Close(b);return nil,e}
 if e=unix.Dup2(int(w.Fd()),2);e!=nil{unix.Dup2(a,1);r.Close();w.Close();unix.Close(a);unix.Close(b);return nil,e}
 w.Close()
 c:=&capture{one:a,two:b,r:r,done:make(chan struct{})}
 go func(){defer close(c.done);defer r.Close();s:=bufio.NewScanner(r);s.Buffer(make([]byte,4096),1024*1024);for s.Scan(){line:=s.Text();c.proof.observe(line);emit(line)}}()
 return c,nil
}
func(c *capture)close()bool{
 e1:=unix.Dup2(c.one,1);e2:=unix.Dup2(c.two,2);unix.Close(c.one);unix.Close(c.two)
 select{case <-c.done:return e1==nil&&e2==nil;case <-time.After(3*time.Second):return false}
}
type hostSession struct{
 ticket uint64;cb C.uintptr_t;platform *v4productcli.AndroidInnerTunJNI;opts v4productcli.AndroidVirtualClientOptions
 ctx context.Context;cancel context.CancelFunc;submitted bool;capture *capture;ep *faketcp.VirtualColdEndpoint
 auth atomic.Bool
}
var sessions struct{sync.Mutex;s *hostSession;next uint64}
func validInstall(s string)bool{
 p:=filepath.Clean(s);return (strings.HasPrefix(p,"/data/user/0/org.wbdnext.android.lab.h3452/files/")||strings.HasPrefix(p,"/data/data/org.wbdnext.android.lab.h3452/files/"))&&filepath.Base(p)=="h3452-installation-id"
}
//export wbd_h3452_prepare
func wbd_h3452_prepare(env,owner,cb C.uintptr_t,password *C.char,key *C.uint8_t,ca *C.uint8_t,caLen C.int,installation *C.char) C.uint64_t{
 sessions.Lock();defer sessions.Unlock()
 if sessions.s!=nil||env==0||owner==0||cb==0||password==nil||key==nil||ca==nil||caLen<=0||caLen>32768||installation==nil{return 0}
 uid:=os.Geteuid()%100000;if uid<10000||uid>=20000{return 0}
 pass:=C.GoString(password);path:=C.GoString(installation);if len(pass)!=32||!validInstall(path){return 0}
 roots:=x509.NewCertPool();pem:=C.GoBytes(unsafe.Pointer(ca),caLen);if !roots.AppendCertsFromPEM(pem){return 0}
 rk:=C.GoBytes(unsafe.Pointer(key),32)
 p,err:=v4productcli.NewAndroidInnerTunJNI(uintptr(env),uintptr(owner));if err!=nil{return 0}
 ctx,cancel:=context.WithCancel(context.Background());sessions.next++;t:=sessions.next
 s:=&hostSession{ticket:t,cb:cb,platform:p,ctx:ctx,cancel:cancel}
 s.opts=v4productcli.AndroidVirtualClientOptions{PeerIPv4:netip.MustParseAddr("10.248.79.2"),LocalPort:44100,PeerPort:443,ServerName:"wbd-listen.example.test",Username:"bench",Password:pass,RouteKey:rk,TLSRoots:roots,InstallationIDFile:path,OuterIPMTU:1350}
 s.opts.OnAuthenticatedTun=func(lease,name string,mtu int){l:=C.CString(lease);n:=C.CString(name);rc:=C.h3452_auth(s.cb,C.uint64_t(s.ticket),l,n,C.int(mtu));C.free(unsafe.Pointer(l));C.free(unsafe.Pointer(n));if rc!=0{s.cancel();return};s.auth.Store(true)}
 sessions.s=s;return C.uint64_t(t)
}
func current(t C.uint64_t)*hostSession{sessions.Lock();defer sessions.Unlock();if sessions.s==nil||sessions.s.ticket!=uint64(t){return nil};return sessions.s}
func clear(s *hostSession){sessions.Lock();defer sessions.Unlock();if sessions.s==s{sessions.s=nil}}
func(s *hostSession)erase(){for i:=range s.opts.RouteKey{s.opts.RouteKey[i]=0};s.opts.Password="";s.opts.TLSRoots=nil}
func(s *hostSession)finish(mask int){
 if mask&incomplete==0{s.erase();clear(s)}
 _=C.h3452_terminal(s.cb,C.uint64_t(s.ticket),C.int(mask))
 if mask&incomplete==0{_ = C.h3452_release(s.cb)}
}
//export wbd_h3452_abort
func wbd_h3452_abort(t C.uint64_t)C.int{
 s:=current(t);if s==nil{return C.int(incomplete)}
 sessions.Lock();if s.submitted{sessions.Unlock();return C.int(incomplete)};s.submitted=true;sessions.Unlock()
 s.cancel()
 if s.platform.Close()!=nil{return C.int(incomplete)}
 s.erase()
 if C.h3452_release(s.cb)!=0{return C.int(incomplete)}
 clear(s)
 return C.int(releasedBefore|joined|outerClosed|innerClosed|registryReleased)
}
//export wbd_h3452_cancel
func wbd_h3452_cancel(t C.uint64_t){if s:=current(t);s!=nil{s.cancel()}}
//export wbd_h3452_submit
func wbd_h3452_submit(t C.uint64_t,fd C.int,name *C.char,kind *C.char)C.int{
 s:=current(t);if fd<3{return -1}
 if s==nil||name==nil||kind==nil{_ = unix.Close(int(fd));return -1}
 sessions.Lock();if s.submitted{sessions.Unlock();_ = unix.Close(int(fd));return -1};s.submitted=true;sessions.Unlock()
 n:=C.GoString(name);k:=C.GoString(kind)
 // Always return after launching the actual Go worker; Java's sole control executor must stay free.
 go s.coordinate(int(fd),n,k)
 return 0
}
var nativeFailureCodes=regexp.MustCompile(`(bind real TUN|authenticated shared TUN bind|authenticated client IPv4 bind|virtual original authenticated Entry consume|virtual original authenticated start|set native outer repair|original native Rust Health config rc|original native Rust Health range config rc|original native Rust Health readback rc|original public M2 feedback bind|Normal padding config)=(-?[0-9]{1,10})`)
func emitNativeFailureCodes(err error){if err==nil{return};for _,match:=range nativeFailureCodes.FindAllStringSubmatch(err.Error(),-1){emit("H3452_NATIVE_FAILURE_CODE operation="+strings.ReplaceAll(match[1]," ","_")+" rc="+match[2])}}
type runResult struct{exit v4productcli.AndroidVirtualClientExit;released bool;err error;stage string}
func(s *hostSession)run(fd int,name,kind string,ready chan<- struct{})(r runResult){
 r.stage="outer_open"
 if kind!="VIRTUAL_7"||!strings.HasPrefix(name,"testtap"){
  ce:=unix.Close(fd);r.err=fmt.Errorf("unowned carrier");if ce==nil{r.released=s.platform.Close()==nil};return
 }
 var mac [6]byte;var xid [4]byte
 if _,err:=rand.Read(mac[:]);err!=nil{ce:=unix.Close(fd);r.err=err;if ce==nil{r.released=s.platform.Close()==nil};return}
 mac[0]=(mac[0]&0xfe)|2
 if _,err:=rand.Read(xid[:]);err!=nil{ce:=unix.Close(fd);r.err=err;if ce==nil{r.released=s.platform.Close()==nil};return}
 ep,err:=faketcp.OpenVirtualColdEndpoint(s.ctx,fd,name,1500,mac,xid);s.ep=ep
 if err!=nil{
  r.err=err
  if ep!=nil{return r} // actual token retained; do not close platform/Shell
  r.released=s.platform.Close()==nil;return
 }
 r.stage="original_run"
 r.exit,r.err=v4productcli.RunAndroidVirtualClient(s.ctx,s.opts,ep,s.platform,ready)
 if !r.exit.Adopted{
  // Original entry rejected before its ownership gate; this wrapper still owns both.
  if ep.Close()==nil{r.released=s.platform.Close()==nil}
 }
 return
}
func(s *hostSession)coordinate(fd int,name,kind string){
 cap,err:=beginCapture()
 if err!=nil{
  ce:=unix.Close(fd);s.cancel()
  if ce==nil&&s.platform.Close()==nil{s.finish(releasedBefore|joined|outerClosed|innerClosed|registryReleased)}else{s.finish(incomplete|joined)}
  return
 }
 s.capture=cap
 ready:=make(chan struct{},1);result:=make(chan runResult,1);done:=make(chan struct{})
 go func(){defer close(done);result<-s.run(fd,name,kind,ready)}()
 var r runResult
 select{
 case r=<-result:
 case <-ready:
  // Only actual original Ready channel plus actual owner evidence may reach Java.
  deadline:=time.Now().Add(4*time.Second);ok:=false
  for time.Now().Before(deadline)&&s.ctx.Err()==nil{
   paired,owner,_:=cap.proof.read();if paired&&owner&&s.auth.Load(){ok=true;break};time.Sleep(20*time.Millisecond)
  }
  if ok{if C.h3452_ready(s.cb,C.uint64_t(s.ticket),7)!=0{s.cancel()}}else{s.cancel()}
  r=<-result
 }
 <-done // actual worker returned, not just the channel indicating intent
 s.cancel()
 mask:=joined
 if r.exit.Adopted{mask|=adopted}
 if r.exit.Closed{mask|=closed|outerClosed|innerClosed|registryReleased}
 if r.released{mask|=releasedBefore|outerClosed|innerClosed|registryReleased}
 if r.exit.StopIncomplete||(!r.exit.Closed&&!r.released){mask|=incomplete}
 if r.err!=nil{emit("H3452_NATIVE_SESSION_RETURN error_present=1");emit(fmt.Sprintf("H3452_NATIVE_SESSION_ERROR stage=%s type=%T",r.stage,r.err));emitNativeFailureCodes(r.err)}else{emit("H3452_NATIVE_SESSION_RETURN error_present=0")}
 // If owner retained, keep original capture and actual resources in place.
 if mask&incomplete==0{if !cap.close(){mask|=incomplete}}
 _,owner,stop:=cap.proof.read()
 if owner{mask|=ownerEver;if stop{mask|=originalDrained}else{mask|=incomplete}}
 s.finish(mask)
}
func main(){}
