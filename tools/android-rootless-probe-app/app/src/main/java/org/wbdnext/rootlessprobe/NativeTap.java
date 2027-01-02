package org.wbdnext.rootlessprobe;
final class NativeTap {
    static {System.loadLibrary("h3441tap");}
    static void load(){}
    static native String run(int ownedFd,byte[] expectedName,byte[] seed,byte[] token);
}