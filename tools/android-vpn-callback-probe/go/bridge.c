#include <jni.h>
#include <stdint.h>
#include <android/log.h>
#include "_cgo_export.h"
void h3436_log(const char *s){__android_log_write(ANDROID_LOG_INFO,"H3436",s);}
JNIEXPORT jint JNICALL Java_org_wbdnext_vpncallbackprobe_ProbeVpnService_nativeStart(JNIEnv *e,jclass cls,jobject owner,jint mode,jbyteArray nonce){
 (void)cls;if((*e)->GetArrayLength(e,nonce)!=16)return -8;
 uint8_t bytes[16];(*e)->GetByteArrayRegion(e,nonce,0,16,(jbyte*)bytes);
 return H3436Start((uintptr_t)e,(uintptr_t)owner,mode,bytes);
}
JNIEXPORT jint JNICALL Java_org_wbdnext_vpncallbackprobe_ProbeVpnService_nativeStop(JNIEnv *e,jclass cls){
 (void)e;(void)cls;return H3436Stop();
}
