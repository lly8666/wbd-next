#include <jni.h>
#include <dlfcn.h>
#include <unistd.h>
#include <stdlib.h>
#include "libwbd_go.h"

JNIEXPORT jstring JNICALL Java_org_wbdnext_productabiprobe_ProbeActivity_nativeBuild(JNIEnv *env, jclass cl) {
    (void)cl;
    char *marker = WBDProductABIBuild();
    if (!marker) return NULL;
    jstring result = (*env)->NewStringUTF(env, marker);
    free(marker);
    return result;
}
JNIEXPORT jint JNICALL Java_org_wbdnext_productabiprobe_ProbeActivity_nativeUID(JNIEnv *env, jclass cl) {
    (void)env; (void)cl;
    return getuid();
}
JNIEXPORT jboolean JNICALL Java_org_wbdnext_productabiprobe_ProbeActivity_nativeEngineLoaded(JNIEnv *env, jclass cl) {
    (void)env; (void)cl;
    // NOLOAD requires existing loaded DSO; only inspect symbols, never invoke.
    void *handle = dlopen("libwbd_engine.so", RTLD_NOW | RTLD_NOLOAD);
    if (!handle) return JNI_FALSE;
    void *commit = dlsym(handle, "wbd_m0_embedded_go_commit");
    void *stop = dlsym(handle, "wbd_m0_embedded_go_stop");
    dlclose(handle);
    return commit && stop ? JNI_TRUE : JNI_FALSE;
}
