//go:build android && cgo && wbd_v4_embedded_go

package v4productcli

/*
#include <jni.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
typedef struct {
 JavaVM *vm;
 jobject owner;
 jmethodID establish;
 jmethodID close;
 jmethodID readback;
} wbd_inner_tun_jni;

static JNIEnv *wbd_inner_env(wbd_inner_tun_jni *s,int *attached) {
 JNIEnv *env=NULL;
 *attached=0;
 jint rc=(*s->vm)->GetEnv(s->vm,(void**)&env,JNI_VERSION_1_6);
 if(rc==JNI_EDETACHED){
  if((*s->vm)->AttachCurrentThread(s->vm,&env,NULL)!=JNI_OK)return NULL;
  *attached=1;
 }else if(rc!=JNI_OK)return NULL;
 return env;
}
static wbd_inner_tun_jni *wbd_inner_new(uintptr_t rawEnv,uintptr_t rawOwner){
 JNIEnv *env=(JNIEnv*)rawEnv;
 jobject owner=(jobject)rawOwner;
 if(!env||!owner)return NULL;
 wbd_inner_tun_jni *s=calloc(1,sizeof(*s));
 if(!s)return NULL;
 if((*env)->GetJavaVM(env,&s->vm)!=JNI_OK){free(s);return NULL;}
 jclass cls=(*env)->GetObjectClass(env,owner);
 if(!cls){free(s);return NULL;}
 s->establish=(*env)->GetMethodID(env,cls,"establishForNative","(Ljava/lang/String;I)I");
 if((*env)->ExceptionCheck(env)){(*env)->ExceptionClear(env);(*env)->DeleteLocalRef(env,cls);free(s);return NULL;}
 s->close=(*env)->GetMethodID(env,cls,"closeForNative","()Z");
 if((*env)->ExceptionCheck(env)){(*env)->ExceptionClear(env);(*env)->DeleteLocalRef(env,cls);free(s);return NULL;}
 s->readback=(*env)->GetMethodID(env,cls,"readbackForNative","(Ljava/lang/String;)Ljava/lang/String;");
 (*env)->DeleteLocalRef(env,cls);
 if((*env)->ExceptionCheck(env)){(*env)->ExceptionClear(env);free(s);return NULL;}
 if(!s->establish||!s->close||!s->readback){free(s);return NULL;}
 s->owner=(*env)->NewGlobalRef(env,owner);
 if(!s->owner){free(s);return NULL;}
 return s;
}
static int wbd_inner_establish(wbd_inner_tun_jni *s,const char *lease,int mtu){
 int attached=0;
 JNIEnv *env=wbd_inner_env(s,&attached);
 if(!env)return -10;
 int fd=-11;
 jstring jlease=(*env)->NewStringUTF(env,lease);
 if(jlease){
  fd=(*env)->CallIntMethod(env,s->owner,s->establish,jlease,mtu);
  (*env)->DeleteLocalRef(env,jlease);
 }
 if((*env)->ExceptionCheck(env)){(*env)->ExceptionClear(env);fd=-12;}
 if(attached)(*s->vm)->DetachCurrentThread(s->vm);
 return fd;
}
static int wbd_inner_readback(wbd_inner_tun_jni *s,const char *name,char *out,size_t cap){
 int attached=0;
 JNIEnv *env=wbd_inner_env(s,&attached);
 if(!env)return -10;
 int rc=-11;
 jstring jname=(*env)->NewStringUTF(env,name);
 if(jname){
  jstring value=(jstring)(*env)->CallObjectMethod(env,s->owner,s->readback,jname);
  if(!(*env)->ExceptionCheck(env)&&value){
   const char *text=(*env)->GetStringUTFChars(env,value,NULL);
   if(text){size_t len=strlen(text);if(len<cap){memcpy(out,text,len+1);rc=0;}(*env)->ReleaseStringUTFChars(env,value,text);}
   (*env)->DeleteLocalRef(env,value);
  }
  (*env)->DeleteLocalRef(env,jname);
 }
 if((*env)->ExceptionCheck(env)){(*env)->ExceptionClear(env);rc=-12;}
 if(attached)(*s->vm)->DetachCurrentThread(s->vm);
 return rc;
}
static int wbd_inner_close(wbd_inner_tun_jni *s){
 int attached=0;
 JNIEnv *env=wbd_inner_env(s,&attached);
 if(!env)return -2; // Retain reference for caller retry; no illegal JNI use.
 jboolean ok=(*env)->CallBooleanMethod(env,s->owner,s->close);
 if((*env)->ExceptionCheck(env)){(*env)->ExceptionClear(env);ok=JNI_FALSE;}
 (*env)->DeleteGlobalRef(env,s->owner);
 if(attached)(*s->vm)->DetachCurrentThread(s->vm);
 free(s);
 return ok==JNI_TRUE?0:-1;
}
*/
import "C"

import (
 "context"
 "fmt"
 "net/netip"
 "os"
 "runtime"
 "strconv"
 "strings"
 "sync"
 "syscall"
 "unsafe"
)

// AndroidInnerTunJNI is the ordinary-app VpnService owner reference, not an
// exported JNI application entry. The existing host creates it synchronously
// from its Java JNI invocation (borrowed env/object are valid on that thread).
type AndroidInnerTunJNI struct {
 mu sync.Mutex
 handle *C.wbd_inner_tun_jni
}

func NewAndroidInnerTunJNI(env,owner uintptr)(*AndroidInnerTunJNI,error){
 runtime.LockOSThread()
 defer runtime.UnlockOSThread()
 h:=C.wbd_inner_new(C.uintptr_t(env),C.uintptr_t(owner))
 if h==nil{return nil,fmt.Errorf("Android inner TUN owner registration failed")}
 return &AndroidInnerTunJNI{handle:h},nil
}
func(j *AndroidInnerTunJNI)Establish(ctx context.Context,lease netip.Prefix,mtu int)(*os.File,error){
 j.mu.Lock();defer j.mu.Unlock()
 if err:=ctx.Err();err!=nil{return nil,err}
 if j.handle==nil{return nil,fmt.Errorf("Android inner TUN owner closed")}
 text:=C.CString(lease.String());defer C.free(unsafe.Pointer(text))
 fd:=C.wbd_inner_establish(j.handle,text,C.int(mtu))
 if fd<0{return nil,fmt.Errorf("Android VpnService establish=%d",fd)}
 f:=os.NewFile(uintptr(fd),"android-system-vpn-tun")
 if f==nil{_ = syscall.Close(int(fd));return nil,fmt.Errorf("invalid Android VPN descriptor")}
 // Cancel racing the normal Builder.establish call cannot leak the new copy.
 if err:=ctx.Err();err!=nil{_ = f.Close();return nil,err}
 return f,nil
}
func(j *AndroidInnerTunJNI)Readback(ctx context.Context,name string)(netip.Prefix,int,error){
 j.mu.Lock();defer j.mu.Unlock()
 if err:=ctx.Err();err!=nil{return netip.Prefix{},0,err}
 if j.handle==nil{return netip.Prefix{},0,fmt.Errorf("Android inner TUN owner closed")}
 n:=C.CString(name);defer C.free(unsafe.Pointer(n))
 var out [64]C.char
 rc:=C.wbd_inner_readback(j.handle,n,&out[0],C.size_t(len(out)))
 if rc!=0{return netip.Prefix{},0,fmt.Errorf("Android VPN actual interface readback=%d",rc)}
 if err:=ctx.Err();err!=nil{return netip.Prefix{},0,err}
 fields:=strings.Fields(C.GoString(&out[0]))
 if len(fields)!=2{return netip.Prefix{},0,fmt.Errorf("invalid Android VPN readback")}
 prefix,err:=netip.ParsePrefix(fields[0]);if err!=nil||!prefix.Addr().Is4()||prefix.Bits()!=32{return netip.Prefix{},0,fmt.Errorf("invalid Android VPN actual IPv4 /32")}
 mtu,err:=strconv.Atoi(fields[1]);if err!=nil||mtu<576||mtu>1500{return netip.Prefix{},0,fmt.Errorf("invalid Android VPN applied MTU")}
 return prefix,mtu,nil
}
func(j *AndroidInnerTunJNI)Close()error{
 if j==nil{return nil}
 j.mu.Lock();defer j.mu.Unlock()
 if j.handle==nil{return nil}
 rc:=C.wbd_inner_close(j.handle)
 if rc != -2{j.handle=nil}
 if rc!=0{return fmt.Errorf("Android VPN Java owner close=%d",rc)}
 return nil
}
