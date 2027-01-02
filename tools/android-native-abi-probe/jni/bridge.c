#include <jni.h>
#include <unistd.h>
#include "libnative_probe_go.h"

JNIEXPORT jint JNICALL Java_org_wbdnext_nativeabiprobe_ProbeActivity_nativeStart
    (JNIEnv *e,jclass c,jint r,jint w) { (void)e;(void)c; return NativeProbeStart(r,w); }
JNIEXPORT jint JNICALL Java_org_wbdnext_nativeabiprobe_ProbeActivity_nativeStop
    (JNIEnv *e,jclass c) { (void)e;(void)c; return NativeProbeStop(); }
JNIEXPORT jint JNICALL Java_org_wbdnext_nativeabiprobe_ProbeActivity_nativeGoUID
    (JNIEnv *e,jclass c) { (void)e;(void)c; return NativeProbeGoUID(); }
JNIEXPORT jint JNICALL Java_org_wbdnext_nativeabiprobe_ProbeActivity_nativeRustUID
    (JNIEnv *e,jclass c) { (void)e;(void)c; return NativeProbeRustUID(); }
JNIEXPORT jint JNICALL Java_org_wbdnext_nativeabiprobe_ProbeActivity_nativeJNIUID
    (JNIEnv *e,jclass c) { (void)e;(void)c; return (jint)getuid(); }
