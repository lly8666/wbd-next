package org.wbdnext.rootlessprobe;
import android.os.ParcelFileDescriptor;
interface IProbeService {
    String runProbe(boolean active) = 2;
    ParcelFileDescriptor openTap() = 3;
    String tapInfo() = 4;
    String closeTap() = 5;
    String readTun(in ParcelFileDescriptor fd, in byte[] nonce) = 6;
    void destroy() = 16777114;
}
