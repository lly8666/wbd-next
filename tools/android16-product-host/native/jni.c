#include <jni.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <android/log.h>
#include "_cgo_export.h"
typedef struct{JavaVM* vm;jobject cb;jmethodID auth,ready,terminal;} h3452_cb;
static JNIEnv* env_for(h3452_cb* h,int* attached){
 JNIEnv* e=NULL;*attached=0;jint rc=(*h->vm)->GetEnv(h->vm,(void**)&e,JNI_VERSION_1_6);
 if(rc==JNI_EDETACHED){if((*h->vm)->AttachCurrentThread(h->vm,&e,NULL)!=JNI_OK)return NULL;*attached=1;}
 else if(rc!=JNI_OK)return NULL;
 return e;
}
static int end_call(h3452_cb* h,JNIEnv* e,int attached){
 int rc=0;if((*e)->ExceptionCheck(e)){(*e)->ExceptionClear(e);rc=-1;}if(attached)(*h->vm)->DetachCurrentThread(h->vm);return rc;
}
static h3452_cb* make_cb(JNIEnv* e,jobject o){
 h3452_cb* h=calloc(1,sizeof(*h));if(!h)return NULL;
 if((*e)->GetJavaVM(e,&h->vm)!=JNI_OK){free(h);return NULL;}
 jclass c=(*e)->GetObjectClass(e,o);if(!c){free(h);return NULL;}
 h->auth=(*e)->GetMethodID(e,c,"onAuth","(JLjava/lang/String;Ljava/lang/String;I)V");
 h->ready=(*e)->GetMethodID(e,c,"onReady","(JI)V");h->terminal=(*e)->GetMethodID(e,c,"onTerminal","(JI)V");
 (*e)->DeleteLocalRef(e,c);if((*e)->ExceptionCheck(e)){(*e)->ExceptionClear(e);free(h);return NULL;}
 if(!h->auth||!h->ready||!h->terminal){free(h);return NULL;}
 h->cb=(*e)->NewGlobalRef(e,o);if(!h->cb){free(h);return NULL;}return h;
}
int h3452_auth(uintptr_t p,uint64_t t,const char* l,const char* n,int mtu){
 h3452_cb* h=(h3452_cb*)p;int a;JNIEnv* e=env_for(h,&a);if(!e)return -1;
 jstring jl=(*e)->NewStringUTF(e,l),jn=(*e)->NewStringUTF(e,n);
 if(jl&&jn)(*e)->CallVoidMethod(e,h->cb,h->auth,(jlong)t,jl,jn,(jint)mtu);
 if(jl)(*e)->DeleteLocalRef(e,jl);if(jn)(*e)->DeleteLocalRef(e,jn);
 return end_call(h,e,a);
}
int h3452_ready(uintptr_t p,uint64_t t,int mask){h3452_cb* h=(h3452_cb*)p;int a;JNIEnv* e=env_for(h,&a);if(!e)return -1;(*e)->CallVoidMethod(e,h->cb,h->ready,(jlong)t,(jint)mask);return end_call(h,e,a);}
int h3452_terminal(uintptr_t p,uint64_t t,int mask){h3452_cb* h=(h3452_cb*)p;int a;JNIEnv* e=env_for(h,&a);if(!e)return -1;(*e)->CallVoidMethod(e,h->cb,h->terminal,(jlong)t,(jint)mask);return end_call(h,e,a);}
int h3452_release(uintptr_t p){h3452_cb* h=(h3452_cb*)p;int a;JNIEnv* e=env_for(h,&a);if(!e)return -1;(*e)->DeleteGlobalRef(e,h->cb);if(a)(*h->vm)->DetachCurrentThread(h->vm);free(h);return 0;}
void h3452_log(const char* line){__android_log_write(ANDROID_LOG_INFO,"H3452Native",line);}
JNIEXPORT jlong JNICALL Java_org_wbdnext_android_lab_h3452_GoNativeProductPort_nativePrepare(JNIEnv* e,jclass c,jobject cb,jobject owner,jcharArray pw,jbyteArray key,jbyteArray ca,jstring install){
 (void)c;
 if(!cb||!owner||!pw||!key||!ca||!install)return 0;
 jsize np=(*e)->GetArrayLength(e,pw),nk=(*e)->GetArrayLength(e,key),nc=(*e)->GetArrayLength(e,ca);
 if(np!=32||nk!=32||nc<=0||nc>32768)return 0;
 jchar wp[32];char pass[33];uint8_t rk[32];uint8_t* pem=malloc((size_t)nc);if(!pem)return 0;
 (*e)->GetCharArrayRegion(e,pw,0,np,wp);(*e)->GetByteArrayRegion(e,key,0,nk,(jbyte*)rk);(*e)->GetByteArrayRegion(e,ca,0,nc,(jbyte*)pem);
 for(int i=0;i<32;i++)pass[i]=(char)wp[i];pass[32]=0;
 const char* path=(*e)->GetStringUTFChars(e,install,NULL);
 h3452_cb* h=path?make_cb(e,cb):NULL;
 uint64_t ticket=0;if(h)ticket=wbd_h3452_prepare((uintptr_t)e,(uintptr_t)owner,(uintptr_t)h,pass,rk,pem,nc,(char*)path);
 if(h&&!ticket)h3452_release((uintptr_t)h);if(path)(*e)->ReleaseStringUTFChars(e,install,path);
 memset(wp,0,sizeof(wp));memset(pass,0,sizeof(pass));memset(rk,0,sizeof(rk));memset(pem,0,(size_t)nc);free(pem);return (jlong)ticket;
}
JNIEXPORT jint JNICALL Java_org_wbdnext_android_lab_h3452_GoNativeProductPort_nativeSubmit(JNIEnv* e,jclass c,jlong t,jint fd,jstring name,jstring kind){
 (void)c;const char* n=name?(*e)->GetStringUTFChars(e,name,NULL):NULL;const char* k=kind?(*e)->GetStringUTFChars(e,kind,NULL):NULL;
 int rc=wbd_h3452_submit((uint64_t)t,fd,(char*)n,(char*)k);
 if(n)(*e)->ReleaseStringUTFChars(e,name,n);if(k)(*e)->ReleaseStringUTFChars(e,kind,k);return rc;
}
JNIEXPORT void JNICALL Java_org_wbdnext_android_lab_h3452_GoNativeProductPort_nativeCancel(JNIEnv* e,jclass c,jlong t){(void)e;(void)c;wbd_h3452_cancel((uint64_t)t);}
JNIEXPORT jint JNICALL Java_org_wbdnext_android_lab_h3452_GoNativeProductPort_nativeAbort(JNIEnv* e,jclass c,jlong t){(void)e;(void)c;return wbd_h3452_abort((uint64_t)t);}
