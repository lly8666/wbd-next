package org.wbdnext.roottraffic;

import android.app.Activity;
import android.app.Instrumentation;
import android.content.Context;
import android.net.ConnectivityManager;
import android.net.LinkAddress;
import android.net.LinkProperties;
import android.net.Network;
import android.net.NetworkCapabilities;
import android.os.Bundle;
import android.os.Process;
import android.os.SystemClock;
import java.io.ByteArrayOutputStream;
import java.net.DatagramPacket;
import java.net.DatagramSocket;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.security.MessageDigest;
import java.util.Arrays;
import java.util.Locale;

/** Ordinary UID sockets: this test package never invokes a root service. */
public final class m0_android_root_traffic extends Instrumentation {
    private Bundle args;
    private static final int UDP = 45911;
    private static final int TCP = 45912;

    @Override public void onCreate(Bundle input) {
        args = input;
        start();
    }

    static byte[] data(int n, int salt) {
        byte[] bytes = new byte[n];
        for (int i = 0; i < n; i++) bytes[i] = (byte)(i * 17 + (i / 251) + salt);
        return bytes;
    }

    static String sha(byte[] bytes) throws Exception {
        StringBuilder s = new StringBuilder();
        for (byte b : MessageDigest.getInstance("SHA-256").digest(bytes)) s.append(String.format(Locale.ROOT, "%02x", b & 0xff));
        return s.toString();
    }

    private void findPhysicalNetwork(Bundle out) {
        String ifname=args.getString("iface"), addr=args.getString("ipv4"), transport=args.getString("transport");
        boolean wifi="WIFI".equals(transport);
        if ((!wifi && !"ETHERNET".equals(transport)) || ifname==null ||
            !ifname.matches(wifi?"wlan[0-9]+":"eth[0-9]+") || !"10.248.79.3".equals(addr)) {
            throw new IllegalArgumentException("invalid owned physical Network lookup parameters");
        }
        int capability=wifi?NetworkCapabilities.TRANSPORT_WIFI:NetworkCapabilities.TRANSPORT_ETHERNET;
        ConnectivityManager cm=(ConnectivityManager)getTargetContext().getSystemService(Context.CONNECTIVITY_SERVICE);
        long limit=SystemClock.elapsedRealtime()+18000;
        do {
            for (Network net : cm.getAllNetworks()) {
                NetworkCapabilities nc=cm.getNetworkCapabilities(net);
                LinkProperties lp=cm.getLinkProperties(net);
                if (nc==null || !nc.hasTransport(capability) ||
                    lp==null || !ifname.equals(lp.getInterfaceName())) continue;
                for (LinkAddress ip : lp.getLinkAddresses()) {
                    if (!addr.equals(ip.getAddress().getHostAddress()) || ip.getPrefixLength()!=24) continue;
                    long handle=net.getNetworkHandle();
                    if (handle<=0) throw new IllegalStateException("invalid platform Network handle");
                    out.putString("network_handle",Long.toString(handle));
                    out.putString("network_transport",transport);
                    out.putString("network_ifname",ifname);
                    out.putString("network_ipv4",addr);
                    return;
                }
            }
            SystemClock.sleep(250);
        } while (SystemClock.elapsedRealtime()<limit);
        throw new IllegalStateException("stock AOSP exposes no "+transport+" Network for owned DHCP interface/address");
    }

    @Override public void onStart() {
        Bundle out = new Bundle();
        String stage = "uid";
        try {
            int uid = Process.myUid();
            if (uid < 10000 || uid != getTargetContext().getApplicationInfo().uid) {
                throw new IllegalStateException("expected ordinary application UID");
            }
            out.putInt("uid", uid);
            String phase = args.getString("phase", "business");
            if ("network".equals(phase)) {
                stage = "network";
                findPhysicalNetwork(out);
                out.putString("result", "PASS");
                finish(Activity.RESULT_OK, out);
                return;
            }
            boolean direct = "wifi-control".equals(phase);
            if (!direct && !"business".equals(phase)) throw new IllegalArgumentException("unknown traffic phase");
            stage = "fixture-input";
            InetAddress target = InetAddress.getByAddress(direct ? new byte[] {10, (byte)248, 79, 2}
                                                                : new byte[] {(byte)198, 19, 79, 2});
            String expected = args.getString("lease");
            if (expected == null || (direct ? !"10.248.79.3".equals(expected)
                                            : !expected.matches("10\\.66\\.0\\.[0-9]{3}"))) {
                throw new IllegalArgumentException("unexpected fixture source expectation");
            }
            int udpPort = direct ? UDP + 2 : UDP;
            int tcpPort = direct ? TCP + 2 : TCP;
            out.putString("socket_path", "default-unbound");
            out.putString("traffic_phase", phase);
            int salt = Integer.parseInt(args.getString("salt"));
            int max = Integer.parseInt(args.getString("udp_mtu"));
            if (max < 1010 || max > 1432) throw new IllegalArgumentException("unexpected UDP MTU");
            ByteArrayOutputStream udpUp = new ByteArrayOutputStream();
            ByteArrayOutputStream udpDown = new ByteArrayOutputStream();
            stage = "udp-open";
            try (DatagramSocket sock = new DatagramSocket()) {
                sock.setSoTimeout(9000);
                stage = "udp-connect";
                sock.connect(target, udpPort);
                String source = sock.getLocalAddress().getHostAddress();
                out.putString("udp_source", source);
                out.putInt("udp_local_port", sock.getLocalPort());
                int index = 0;
                for (int n : new int[] {47, 512, 987, max}) {
                    byte[] send = data(n, salt + index);
                    stage = "udp-send-" + index;
                    sock.send(new DatagramPacket(send, send.length));
                    if (!expected.equals(source)) throw new IllegalStateException("unexpected UDP selected source " + source);
                    udpUp.write(send);
                    DatagramPacket packet = new DatagramPacket(new byte[2048], 2048);
                    stage = "udp-recv-" + index;
                    sock.receive(packet);
                    byte[] recv = Arrays.copyOf(packet.getData(), packet.getLength());
                    if (!Arrays.equals(data(n, salt + 32 + index), recv)) throw new IllegalStateException("UDP hash/bytes");
                    udpDown.write(recv);
                    index++;
                }
                out.putString("udp_up", sha(udpUp.toByteArray()));
                out.putString("udp_down", sha(udpDown.toByteArray()));
                out.putString("udp_datagrams", "4");
            }
            stage = "tcp-open";
            try (Socket sock = new Socket()) {
                stage = "tcp-connect";
                sock.connect(new InetSocketAddress(target, tcpPort), 9000);
                String source = sock.getLocalAddress().getHostAddress();
                out.putString("tcp_source", source);
                out.putInt("tcp_local_port", sock.getLocalPort());
                if (!expected.equals(source)) throw new IllegalStateException("unexpected TCP selected source " + source);
                sock.setSoTimeout(12000);
                byte[] send = data(65573, salt + 64);
                stage = "tcp-send";
                sock.getOutputStream().write(send);
                sock.shutdownOutput();
                stage = "tcp-recv-eof";
                ByteArrayOutputStream rx = new ByteArrayOutputStream();
                byte[] chunk = new byte[32768];
                for (int n; (n = sock.getInputStream().read(chunk)) != -1;) {
                    rx.write(chunk, 0, n);
                    if (rx.size() > 131101) throw new IllegalStateException("oversize TCP response");
                }
                if (!Arrays.equals(rx.toByteArray(), data(131101, salt + 96))) throw new IllegalStateException("TCP hash/bytes");
                out.putString("tcp_up", sha(send));
                out.putString("tcp_down", sha(rx.toByteArray()));
                out.putString("tcp_eof", "true");
            }
            out.putString("result", "PASS");
            finish(Activity.RESULT_OK, out);
        } catch (Exception err) {
            out.putString("result", "FAIL");
            out.putString("error_stage", stage);
            out.putString("error", err.toString());
            finish(Activity.RESULT_CANCELED, out);
        }
    }
}
