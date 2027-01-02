#include <jni.h>
#include <unistd.h>
#include <stdint.h>
#include <string.h>
#include <sys/ioctl.h>
#include <linux/if.h>
#include <linux/if_tun.h>
#include <android/log.h>
#include "_cgo_export.h"
static JavaVM *vm;
static jobject owner;
void h3436_log(const char *s){__android_log_write(ANDROID_LOG_INFO,"H3436",s);}
int h3436_acquire(const char *lease,int mss,int cl,int sl,char *name,int *attached){
 JNIEnv *e=NULL;int a=0,fd=-1;
 if((*vm)->GetEnv(vm,(void**)&e,JNI_VERSION_1_6)==JNI_EDETACHED){
  if((*vm)->AttachCurrentThread(vm,&e,NULL)!=JNI_OK)return -10;a=1;
 }
 if(!e)return -11;
 *attached=a;
 jclass c=(*e)->GetObjectClass(e,owner);
 jmethodID method=(*e)->GetMethodID(e,c,"acquireForFixture","(Ljava/lang/String;III)I");
 if(method){
   jstring s=(*e)->NewStringUTF(e,lease);
   fd=(*e)->CallIntMethod(e,owner,method,s,mss,cl,sl);
   (*e)->DeleteLocalRef(e,s);
 }
 if((*e)->ExceptionCheck(e)){(*e)->ExceptionDescribe(e);(*e)->ExceptionClear(e);fd=-12;}
 if(fd>=0){
   struct ifreq req={0};if(ioctl(fd,TUNGETIFF,&req)<0){close(fd);fd=-13;}
   else {memcpy(name,req.ifr_name,16);name[15]=0;
      jmethodID receipt=(*e)->GetMethodID(e,c,"recordActual","(Ljava/lang/String;)V");
      if(receipt){jstring jn=(*e)->NewStringUTF(e,name);(*e)->CallVoidMethod(e,owner,receipt,jn);(*e)->DeleteLocalRef(e,jn);}
      if((*e)->ExceptionCheck(e)){(*e)->ExceptionDescribe(e);(*e)->ExceptionClear(e);}
   }
 }
 (*e)->DeleteLocalRef(e,c);
 if(a)(*vm)->DetachCurrentThread(vm);
 return fd;
}
JNIEXPORT jint JNICALL Java_org_wbdnext_vpncallbackprobe_ProbeVpnService_nativeStart(JNIEnv *e,jclass cls,jobject svc,jint mode,jbyteArray nonce){
 (void)cls;if(owner)return -9;if((*e)->GetArrayLength(e,nonce)!=16)return -8;
 (*e)->GetJavaVM(e,&vm);owner=(*e)->NewGlobalRef(e,svc);
 uint8_t b[16];(*e)->GetByteArrayRegion(e,nonce,0,16,(jbyte*)b);
 int rc=H3436Start(mode,b);if(rc!=0){(*e)->DeleteGlobalRef(e,owner);owner=NULL;}
 return rc;
}
JNIEXPORT jint JNICALL Java_org_wbdnext_vpncallbackprobe_ProbeVpnService_nativeStop(JNIEnv *e,jclass cls){
 (void)cls;int rc=H3436Stop();if(owner){(*e)->DeleteGlobalRef(e,owner);owner=NULL;}return rc;
}
