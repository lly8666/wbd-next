package org.wbdnext.vpnfdtest;

import android.app.Activity;
import android.content.Intent;
import android.net.LocalSocket;
import android.net.LocalSocketAddress;
import android.net.VpnService;
import android.os.Bundle;
import android.os.ParcelFileDescriptor;
import android.util.Log;

public class VpnFdProbe extends Activity {
    private static final String TAG = "WBDVPNFD";
    private String socketName;
    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        socketName = getIntent().getStringExtra("session");
        if (socketName == null || !socketName.matches("wbd-vpnfd-[0-9a-f]{24}")) { finish(); return; }
        Log.i(TAG, "APP_UID_ORDINARY=" + (android.os.Process.myUid() >= 10000));
        Intent consent = VpnService.prepare(this);
        if (consent == null) startProbe();
        else {
            Log.i(TAG, "CONSENT_REQUESTED");
            startActivityForResult(consent, 1);
        }
    }
    @Override protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (request == 1 && result == RESULT_OK && VpnService.prepare(this) == null) {
            Log.i(TAG, "CONSENT_GRANTED");
            startProbe();
        } else {
            Log.i(TAG, "CONSENT_NOT_GRANTED");
            finish();
        }
    }
    private void startProbe() {
        startService(new Intent(this, Service.class).putExtra("session", socketName));
    }
    public static final class Service extends VpnService {
        @Override public int onStartCommand(Intent intent, int flags, int id) {
            final String name = intent == null ? null : intent.getStringExtra("session");
            if (name == null || VpnService.prepare(this) != null) {
                stopSelf(id);
                return START_NOT_STICKY;
            }
            new Thread(() -> {
                try (ParcelFileDescriptor tun = new Builder().setSession("WBD isolated fixture")
                         .addAddress("192.0.2.1", 32).addRoute("192.0.2.0", 24).setMtu(1280).establish()) {
                    if (tun == null) throw new java.io.IOException("not established");
                    Log.i(TAG, "OS_TUN_ESTABLISHED");
                    try (LocalSocket socket = new LocalSocket(LocalSocket.SOCKET_SEQPACKET)) {
                        socket.connect(new LocalSocketAddress(name, LocalSocketAddress.Namespace.ABSTRACT));
                        if (socket.getPeerCredentials().getUid() != 0) throws new java.io.IOException("peer UID");
                        socket.setFileDescriptorsForSend(new java.io.FileDescriptor[]{tun.getFileDescriptor()});
                        try { socket.getOutputStream().write('T'); }
                        finally { socket.setFileDescriptorsForSend(null); }
                        socket.setSoTimeout(4000);
                        if (socket.getInputStream().read() != 'A') throw new java.io.IOException("handoff response");
                        Log.i(TAG, "ROOT_ACKED_OS_TUN");
                    }
                } catch (Exception ex) {
                    Log.i(TAG, "FIXTURE_FAILED=" + ex.getClass().getSimpleName());
                } finally {
                    Log.i(TAG, "ORDINARY_ORIGINAL_CLOSED");
                    stopSelf(id);
                }
            }, "wbd-vpnfd-private").start();
            return START_NOT_STICKY;
        }
    }
}
