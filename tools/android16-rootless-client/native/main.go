//go:build android && cgo && wbd_v4_embedded_go && wbd_virtual_lan_m4_experiment
package main
/*
#include <stdint.h>
#include <stdlib.h>
int h3456_auth(uintptr_t cb, uint64_t ticket, const char *lease,const char *name,int mtu);
int h3456_ready(uintptr_t cb,uint64_t ticket,int mask);
int h3456_terminal(uintptr_t cb,uint64_t ticket,int mask);
int h3456_release(uintptr_t cb);
void h3456_log(const char *line);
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
 "strconv"
 "unicode"
 "unicode/utf8"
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
func safe(line string)bool{
 low:=strings.ToLower(line)
 for _,x:=range []string{"password","route-key","route_key","private key","credential","installation"}{if strings.Contains(low,x){return false}}
 for _,x:=range []string{"WBD_ANDROID_VIRTUAL_","V4_ORIGINAL_GO_CLIENT_NATIVE_READY","V4_PUBLIC_GO_RX_HANDOFF","V4_PUBLIC_NATIVE_STOP_DRAINED","V4_PUBLIC_SHARED_TUN_STOP","WBD_DUAL_RUST_TCP_SELECTED","WBD_DUAL_RUST_TCP_OWNER_START","WBD_DUAL_RUST_TCP_OWNER_STOP","V4_PUBLIC_RECORD_CIPHER","V4_PUBLIC_CLIENT_OUTER_","V4_PUBLIC_ACTUAL_PEER_SYNACK_MSS_V1","V4_PUBLIC_COLD_STAGE","V4_PUBLIC_ANDROID_POSTAUTH_STAGE","H3456_NATIVE_"}{if strings.Contains(line,x){return true}}
 return false
}
func emit(line string){if !safe(line){return};p:=C.CString(line);C.h3456_log(p);C.free(unsafe.Pointer(p))}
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
 user:=strconv.Itoa(os.Geteuid()/100000)
 expected:=filepath.Join("/data/user",user,"org.wbdnext.android.rootless","files","wbd-installation-id")
 if s==expected{return true}
 return user=="0"&&s=="/data/data/org.wbdnext.android.rootless/files/wbd-installation-id"
}
func utf(p *C.uint8_t,n C.int,max int) (string,bool){
 if p==nil||n<1||int(n)>max{return "",false}
 b:=C.GoBytes(unsafe.Pointer(p),n)
 s:=string(b);for x:=range b{b[x]=0}
 return s,utf8.ValidString(s)&&!strings.ContainsAny(s,"\x00\r\n")
}
//export wbd_h3456_prepare
func wbd_h3456_prepare(env,owner,cb C.uintptr_t,peer *C.uint8_t,peerLen C.int,sni *C.uint8_t,sniLen C.int,user *C.uint8_t,userLen C.int,password *C.uint8_t,passwordLen C.int,key *C.uint8_t,ca *C.uint8_t,caLen C.int,installation *C.char,peerPort,localPort,outerMTU C.int) C.uint64_t{
 sessions.Lock();defer sessions.Unlock()
 if sessions.s!=nil||env==0||owner==0||cb==0||key==nil||caLen<0||caLen>1048576||(caLen>0&&ca==nil)||installation==nil{return 0}
 uid:=os.Geteuid()%100000;if uid<10000||uid>=20000{return 0}
 path:=C.GoString(installation);if !validInstall(path){return 0}
 peerText,pok:=utf(peer,peerLen,64);server,sok:=utf(sni,sniLen,1012);account,uok:=utf(user,userLen,128);pass,pwok:=utf(password,passwordLen,512)
 endpoint,err:=netip.ParseAddr(peerText)
 if !pok||!sok||!uok||!pwok||err!=nil||!endpoint.Is4()||utf8.RuneCountInString(server)>253||strings.ContainsFunc(server,func(r rune)bool{return unicode.IsSpace(r)||unicode.IsControl(r)})||strings.TrimSpace(account)!=account||
 peerPort<1||peerPort>65535||localPort<40000||localPort>=60000||outerMTU<576||outerMTU>1500{return 0}
 var roots *x509.CertPool
 trust:="OS_STORE"
 if caLen>0{
  roots=x509.NewCertPool();pem:=C.GoBytes(unsafe.Pointer(ca),caLen)
  if !roots.AppendCertsFromPEM(pem){return 0}
  trust="APP_PEM"
 }
 rk:=C.GoBytes(unsafe.Pointer(key),32)
 p,err:=v4productcli.NewAndroidInnerTunJNI(uintptr(env),uintptr(owner));if err!=nil{return 0}
 ctx,cancel:=context.WithCancel(context.Background());sessions.next++;t:=sessions.next
 s:=&hostSession{ticket:t,cb:cb,platform:p,ctx:ctx,cancel:cancel}
 s.opts=v4productcli.AndroidVirtualClientOptions{PeerIPv4:endpoint,LocalPort:uint16(localPort),PeerPort:uint16(peerPort),ServerName:server,Username:account,Password:pass,RouteKey:rk,TLSRoots:roots,InstallationIDFile:path,OuterIPMTU:int(outerMTU)}
 s.opts.OnAuthenticatedTun=func(lease,name string,mtu int){l:=C.CString(lease);n:=C.CString(name);rc:=C.h3456_auth(s.cb,C.uint64_t(s.ticket),l,n,C.int(mtu));C.free(unsafe.Pointer(l));C.free(unsafe.Pointer(n));if rc!=0{s.cancel();return};s.auth.Store(true)}
 sessions.s=s
 emit(fmt.Sprintf("H3456_NATIVE_CONFIG peer_ipv4=%s peer_port=%d tls_verify=1 trust=%s",endpoint.String(),peerPort,trust))
 return C.uint64_t(t)
}
func current(t C.uint64_t)*hostSession{sessions.Lock();defer sessions.Unlock();if sessions.s==nil||sessions.s.ticket!=uint64(t){return nil};return sessions.s}
func clear(s *hostSession){sessions.Lock();defer sessions.Unlock();if sessions.s==s{sessions.s=nil}}
func(s *hostSession)erase(){for i:=range s.opts.RouteKey{s.opts.RouteKey[i]=0};s.opts.Password="";s.opts.TLSRoots=nil}
func(s *hostSession)finish(mask int){
 if mask&incomplete==0{s.erase();clear(s)}
 _=C.h3456_terminal(s.cb,C.uint64_t(s.ticket),C.int(mask))
 if mask&incomplete==0{_ = C.h3456_release(s.cb)}
}
//export wbd_h3456_abort
func wbd_h3456_abort(t C.uint64_t)C.int{
 s:=current(t);if s==nil{return C.int(incomplete)}
 sessions.Lock();if s.submitted{sessions.Unlock();return C.int(incomplete)};s.submitted=true;sessions.Unlock()
 s.cancel()
 if s.platform.Close()!=nil{return C.int(incomplete)}
 s.erase()
 if C.h3456_release(s.cb)!=0{return C.int(incomplete)}
 clear(s)
 return C.int(releasedBefore|joined|outerClosed|innerClosed|registryReleased)
}
//export wbd_h3456_cancel
func wbd_h3456_cancel(t C.uint64_t){if s:=current(t);s!=nil{s.cancel()}}
//export wbd_h3456_submit
func wbd_h3456_submit(t C.uint64_t,fd C.int,name *C.char,kind *C.char)C.int{
 s:=current(t);if fd<3{return -1}
 if s==nil||name==nil||kind==nil{_ = unix.Close(int(fd));return -1}
 sessions.Lock();if s.submitted{sessions.Unlock();_ = unix.Close(int(fd));return -1};s.submitted=true;sessions.Unlock()
 n:=C.GoString(name);k:=C.GoString(kind)
 // Always return after launching the actual Go worker; Java's sole control executor must stay free.
 go s.coordinate(int(fd),n,k)
 return 0
}
var nativeFailureCodes=regexp.MustCompile(`(bind real TUN|authenticated shared TUN bind|authenticated client IPv4 bind|virtual original authenticated Entry consume|virtual original authenticated start|set native outer repair|original native Rust Health config rc|original native Rust Health range config rc|original native Rust Health readback rc|original public M2 feedback bind|Normal padding config)=(-?[0-9]{1,10})`)
func emitNativeFailureCodes(err error){if err==nil{return};for _,match:=range nativeFailureCodes.FindAllStringSubmatch(err.Error(),-1){emit("H3456_NATIVE_FAILURE_CODE operation="+strings.ReplaceAll(match[1]," ","_")+" rc="+match[2])}}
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
  if ok{if C.h3456_ready(s.cb,C.uint64_t(s.ticket),7)!=0{s.cancel()}}else{s.cancel()}
  r=<-result
 }
 <-done // actual worker returned, not just the channel indicating intent
 s.cancel()
 mask:=joined
 if r.exit.Adopted{mask|=adopted}
 if r.exit.Closed{mask|=closed|outerClosed|innerClosed|registryReleased}
 if r.released{mask|=releasedBefore|outerClosed|innerClosed|registryReleased}
 if r.exit.StopIncomplete||(!r.exit.Closed&&!r.released){mask|=incomplete}
 if r.err!=nil{emit("H3456_NATIVE_SESSION_RETURN error_present=1");emit(fmt.Sprintf("H3456_NATIVE_SESSION_ERROR stage=%s type=%T",r.stage,r.err));emitNativeFailureCodes(r.err)}else{emit("H3456_NATIVE_SESSION_RETURN error_present=0")}
 // If owner retained, keep original capture and actual resources in place.
 captureClosed:=false
 if mask&incomplete==0{captureClosed=cap.close();if !captureClosed{mask|=incomplete}}
 _,owner,stop:=cap.proof.read()
 if owner{mask|=ownerEver;if stop{mask|=originalDrained}else{mask|=incomplete}}
 emit(fmt.Sprintf("H3456_NATIVE_TERMINAL_DETAIL mask=%d owner_started=%t original_stop_drained=%t capture_closed=%t stop_incomplete=%t",mask,owner,stop,captureClosed,mask&incomplete!=0))
 s.finish(mask)
}
func main(){}
