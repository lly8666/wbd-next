#include <jni.h>
#include <stdint.h>
#include <stddef.h>
#include <unistd.h>
extern void h3427_run(int fd,const uint8_t *name,size_t name_len,const uint8_t *seed,const uint8_t *token,char *out,size_t cap);
JNIEXPORT jstring JNICALL Java_org_wbdnext_rootlessprobe_NativeTap_run(JNIEnv *env,jclass cls,jint fd,jbyteArray name,jbyteArray seed,jbyteArray token){
    (void)cls;
    uint8_t n[16]={0}, s[10]={0}, t[32]={0};
    char out[4096]={0};
    if(fd<0||!name||!seed||!token||(*env)->GetArrayLength(env,name)<1||(*env)->GetArrayLength(env,name)>15||(*env)->GetArrayLength(env,seed)!=10||(*env)->GetArrayLength(env,token)!=32){
        if(fd>=0)close(fd);
        return (*env)->NewStringUTF(env,"{\"attach\":\"INVALID_ARGUMENT\",\"owned_fd_closed\":true,\"matched_offer\":false}");
    }
    jsize len=(*env)->GetArrayLength(env,name);
    (*env)->GetByteArrayRegion(env,name,0,len,(jbyte *)n);
    (*env)->GetByteArrayRegion(env,seed,0,10,(jbyte *)s);
    (*env)->GetByteArrayRegion(env,token,0,32,(jbyte *)t);
    if((*env)->ExceptionCheck(env)){close(fd);return NULL;}
    h3427_run(fd,n,(size_t)len,s,t,out,sizeof(out));
    return (*env)->NewStringUTF(env,out);
}
