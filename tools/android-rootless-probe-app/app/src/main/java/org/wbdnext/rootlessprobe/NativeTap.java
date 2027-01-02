package org.wbdnext.rootlessprobe;
final class NativeTap {
 static {
  System.loadLibrary("h3443carrier");
  System.loadLibrary("h3443go");
  System.loadLibrary("h3443jni");
 }
 static void load(){}
 static native String run(int ownedFd,byte[] expectedName,byte[] seed,byte[] token,boolean gate);
}
