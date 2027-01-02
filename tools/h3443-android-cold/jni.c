#include <jni.h>
#include <stdlib.h>
#include "libh3443go.h"

JNIEXPORT jstring JNICALL Java_org_wbdnext_rootlessprobe_NativeTap_run(JNIEnv *env,jclass cls,jint fd,jbyteArray name,jbyteArray seed,jbyteArray token,jboolean gate){
 (void)cls;(void)seed;
 if(!name) return NULL;
 jsize n=(*env)->GetArrayLength(env,name);
 if(n<=0||n>15)return NULL;
 jbyte b[16];
 (*env)->GetByteArrayRegion(env,name,0,n,b);
 if((*env)->ExceptionCheck(env))return NULL;
 if(!token||(*env)->GetArrayLength(env,token)!=32)return NULL;
 jbyte nonce[32];(*env)->GetByteArrayRegion(env,token,0,32,nonce);
 if((*env)->ExceptionCheck(env))return NULL;
 char *out=WBDH3443Run(fd,(char*)b,n,gate?1:0,(char*)nonce,32);
 if(!out)return NULL;
 jstring result=(*env)->NewStringUTF(env,out);
 free(out);return result;
}
