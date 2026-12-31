package org.wbdnext.roottraffic;

import android.app.Activity;
import android.app.ActivityManager;
import android.app.Instrumentation;
import android.content.Intent;
import android.os.Bundle;
import android.os.Process;
import android.os.SystemClock;
import java.io.ByteArrayOutputStream;
import java.net.DatagramPacket;
import java.net.DatagramSocket;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.util.Arrays;

// Fixture-only ordinary UID: no root, Network.bindSocket, DNS, route or OS settings.
public final class h3362_android_cn_ipv4_traffic extends Instrumentation {
    private Bundle args;
    private static final int UDP = 45921, TCP = 45922;
    private static final String WIFI = "10.248.79.3";

    @Override public void onCreate(Bundle input) {
        super.onCreate(input);
        args = input;
        start();
    }

    private static void require(boolean ok, String stage) {
        if (!ok) throw new IllegalStateException(stage);
    }

    private void foreground(Activity activity) {
        long end = SystemClock.elapsedRealtime() + 6000;
        waitForIdleSync();
        do {
            ActivityManager.RunningAppProcessInfo me = new ActivityManager.RunningAppProcessInfo();
            ActivityManager.getMyMemoryState(me);
            if (me.importance == ActivityManager.RunningAppProcessInfo.IMPORTANCE_FOREGROUND &&
                activity.hasWindowFocus()) return;
            SystemClock.sleep(100);
        } while (SystemClock.elapsedRealtime() < end);
        throw new IllegalStateException("ordinary app was not foreground");
    }

    private void probe(Bundle out) throws Exception {
        int uid = Process.myUid();
        require(uid >= 10000 && uid == getTargetContext().getApplicationInfo().uid, "ordinary UID");
        int octet = Integer.parseInt(args.getString("target_octet"));
        require(octet == 8 || octet == 9 || octet == 10, "only isolated target aliases");
        byte[] packed=octet==8?new byte[]{(byte)223,5,5,5}:octet==9?new byte[]{114,114,114,114}:new byte[]{9,9,9,9};
        InetAddress dst=InetAddress.getByAddress(packed);
        String source = args.getString("source_ipv4");
        require(source != null && (WIFI.equals(source) || source.matches("10\\.66\\.0\\.(12[89]|1[3-9][0-9]|2[0-4][0-9]|25[0-4])")), "only isolated source addresses");
        int salt = Integer.parseInt(args.getString("salt"));
        int mtu = Integer.parseInt(args.getString("udp_mtu"));
        require(mtu >= 512 && mtu <= 1452, "invalid UDP near-MTU budget");
        byte[] tcpUp = m0_android_root_traffic.data(65573, salt+64);
        byte[] tcpDown = m0_android_root_traffic.data(131101, salt+96);
        ByteArrayOutputStream udpUp = new ByteArrayOutputStream(), udpDown = new ByteArrayOutputStream();
        int[] sizes = new int[]{47, 512, 987, mtu};
        try (DatagramSocket udp = new DatagramSocket()) {
            udp.connect(dst, UDP);
            udp.setSoTimeout(4000);
            String actual = udp.getLocalAddress().getHostAddress();
            out.putString("udp_source", actual);
            require(source.equals(actual), "wrong UDP source route");
            for (int i=0; i<sizes.length; i++) {
                byte[] up = m0_android_root_traffic.data(sizes[i], salt+i);
                byte[] down = m0_android_root_traffic.data(sizes[i], salt+32+i);
                DatagramPacket reply = new DatagramPacket(new byte[2048], 2048);
                udp.send(new DatagramPacket(up, up.length));
                udp.receive(reply);
                byte[] wire = Arrays.copyOf(reply.getData(), reply.getLength());
                require(Arrays.equals(wire, down), "UDP response bytes");
                udpUp.write(up);
                udpDown.write(wire);
            }
        }
        try (Socket tcp = new Socket()) {
            tcp.connect(new InetSocketAddress(dst, TCP), 6000);
            tcp.setSoTimeout(4000);
            String actual = tcp.getLocalAddress().getHostAddress();
            out.putString("tcp_source", actual);
            require(source.equals(actual), "wrong TCP source route");
            tcp.getOutputStream().write(tcpUp);
            tcp.shutdownOutput();
            ByteArrayOutputStream reply = new ByteArrayOutputStream();
            byte[] buf = new byte[8192];
            for (int n; (n=tcp.getInputStream().read(buf))!=-1;) {
                reply.write(buf, 0, n);
                require(reply.size() <= tcpDown.length, "TCP response too large");
            }
            require(Arrays.equals(reply.toByteArray(), tcpDown), "TCP response or EOF");
        }
        out.putInt("uid", uid);
        out.putString("target", dst.getHostAddress());
        out.putString("socket_path", "default-unbound");
        out.putString("tcp_up", m0_android_root_traffic.sha(tcpUp));
        out.putString("tcp_down", m0_android_root_traffic.sha(tcpDown));
        out.putString("tcp_eof", "true");
        out.putString("udp_up", m0_android_root_traffic.sha(udpUp.toByteArray()));
        out.putString("udp_down", m0_android_root_traffic.sha(udpDown.toByteArray()));
        out.putInt("udp_bytes_each", udpUp.size());
    }

    @Override public void onStart() {
        Bundle out = new Bundle();
        Activity activity = null;
        int status = Activity.RESULT_CANCELED;
        try {
            Intent intent = new Intent(getTargetContext(), m0_android_root_traffic.Foreground.class);
            intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
            activity = startActivitySync(intent);
            foreground(activity);
            probe(out);
            foreground(activity);
            out.putString("foreground", "true");
            out.putString("result", "PASS");
            status = Activity.RESULT_OK;
        } catch (Exception error) {
            out.putString("result", "FAIL");
            out.putString("failure", error.getClass().getSimpleName() + ": " + error.getMessage());
        } finally {
            if (activity != null) {
                final Activity active = activity;
                runOnMainSync(() -> active.finish());
            }
            finish(status, out);
        }
    }
}
