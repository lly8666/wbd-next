package org.wbdnext.rootlessprobe;
final class FdNative {
    static { System.loadLibrary("h3421fd"); }
    static native String inspect(int fd);
}
