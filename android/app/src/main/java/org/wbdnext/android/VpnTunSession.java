package org.wbdnext.android;

import java.io.Closeable;
import java.io.IOException;

/** The caller retains this OS lease; the core must duplicate a borrowed fd. */
final class VpnTunSession<D extends Closeable> {
    interface Open<D> { D open() throws IOException; }
    interface Attach<D> { boolean attach(D descriptor) throws IOException; }
    interface Stop { void stop() throws IOException; }

    private D active;

    synchronized boolean start(boolean consentGranted, Open<D> open, Attach<D> attach, Stop stop) throws IOException {
        if (!consentGranted || active != null) return false;
        D descriptor = open.open();
        if (descriptor == null) return false;
        boolean attached = false;
        try {
            attached = attach.attach(descriptor);
            if (attached) active = descriptor;
            return attached;
        } finally {
            if (!attached) stopAndClose(stop, descriptor);
        }
    }

    synchronized boolean active() { return active != null; }

    synchronized void stop(Stop stop) throws IOException {
        D descriptor = active;
        active = null;
        if (descriptor != null) stopAndClose(stop, descriptor);
    }

    private static void stopAndClose(Stop stop, Closeable descriptor) throws IOException {
        try (Closeable owned = descriptor) {
            stop.stop();
        }
    }
}
