package org.wbdnext.android;

import java.io.Closeable;
import java.io.IOException;

final class VpnTunSessionContract {
    private static void need(boolean ok) { if (!ok) throw new AssertionError(); }

    public static void main(String[] args) throws IOException {
        VpnTunSession<Closeable> session = new VpnTunSession<>();
        int[] calls = new int[4];
        VpnTunSession.Open<Closeable> open = () -> { calls[0]++; return () -> calls[3]++; };
        VpnTunSession.Attach<Closeable> attach = fd -> { calls[1]++; return true; };
        VpnTunSession.Stop stop = () -> calls[2]++;
        need(!session.start(false, open, attach, stop));
        need(calls[0] == 0 && calls[1] == 0);
        need(!session.start(true, open, fd -> false, stop));
        need(calls[0] == 1 && calls[2] == 1 && calls[3] == 1);
        try {
            session.start(true, open, fd -> { throw new IOException("attach"); }, stop);
            throw new AssertionError("failed attach must propagate");
        } catch (IOException expected) { need(calls[2] == 2 && calls[3] == 2); }
        need(session.start(true, open, attach, stop));
        need(!session.start(true, open, attach, stop));
        need(calls[0] == 3 && calls[1] == 1 && calls[3] == 2);
        try {
            session.stop(() -> { throw new IOException("stop"); });
            throw new AssertionError("failed stop must propagate");
        } catch (IOException expected) { need(calls[3] == 3); }
        session.stop(stop);
        need(calls[2] == 2 && calls[3] == 3);
        need(session.start(true, open, attach, stop));
        session.stop(stop);
        need(calls[2] == 3 && calls[3] == 4);
    }
}
