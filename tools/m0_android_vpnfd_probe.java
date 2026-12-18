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
    private boolean business;
    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        socketName = getIntent().getStringExtra("session");
        business = getIntent().getBooleanExtra("business", false);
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
        startService(new Intent(this, Service.class).putExtra("session", socketName).putExtra("business", business));
    }
    public static final class Service extends VpnService {
        @Override public int onStartCommand(Intent intent, int flags, int id) {
            final String name = intent == null ? null : intent.getStringExtra("session");
            if (name == null || VpnService.prepare(this) != null) {
                stopSelf(id);
                return START_NOT_STICKY;
            }
            final boolean business = intent.getBooleanExtra("business", false);
            new Thread(() -> {
                try (LocalSocket socket = new LocalSocket(LocalSocket.SOCKET_SEQPACKET)) {
                    socket.connect(new LocalSocketAddress(name, LocalSocketAddress.Namespace.ABSTRACT));
                    if (socket.getPeerCredentials().getUid() != 0) throw new java.io.IOException("peer UID");
                    Builder builder = new Builder().setSession("WBD isolated fixture");
                    socket.setSoTimeout(business ? 20000 : 4000);
                    if (business) {
                        byte[] offer = new byte[128];
                        int size = socket.getInputStream().read(offer);
                        String text = new String(offer, 0, Math.max(size, 0), java.nio.charset.StandardCharsets.US_ASCII);
                        java.util.regex.Matcher m = java.util.regex.Pattern.compile("WBDVPN1 ((?:[0-9]{1,3}[.]){3}[0-9]{1,3})/32 ([0-9]{3,4})").matcher(text);
                        if (!m.matches()) throw new java.io.IOException("invalid authenticated offer");
                        int mtu = Integer.parseInt(m.group(2));
                        if (mtu < 576 || mtu > 1500) throw new java.io.IOException("invalid authenticated MTU");
                        builder.addAddress(m.group(1), 32).setMtu(mtu).addRoute("0.0.0.0", 0);
                    } else {
                        builder.addAddress("192.0.2.1", 32).addRoute("192.0.2.0", 24).setMtu(1280);
                    }
                    try (ParcelFileDescriptor tun = builder.establish()) {
                        if (tun == null) throw new java.io.IOException("not established");
                        Log.i(TAG, "OS_TUN_ESTABLISHED");
                        socket.setFileDescriptorsForSend(new java.io.FileDescriptor[]{tun.getFileDescriptor()});
                        try { socket.getOutputStream().write('T'); }
                        finally { socket.setFileDescriptorsForSend(null); }
                        if (socket.getInputStream().read() != 'A') throw new java.io.IOException("handoff response");
                        Log.i(TAG, "ROOT_ACKED_OS_TUN");
                        if (business) {
                            socket.setSoTimeout(0);
                            socket.getInputStream().read();
                        }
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
