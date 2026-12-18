/* H3048 stock Android fixture only. An ordinary unbound app socket; no root or Network API. */
package org.wbdnext.roottraffic;

import android.os.Bundle;

import java.io.DataInputStream;
import java.io.IOException;
import java.net.ConnectException;
import java.net.Inet6Address;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.net.NoRouteToHostException;
import java.net.Socket;
import java.net.SocketTimeoutException;
import java.net.UnknownHostException;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;

final class m0_android_root_dns_v6 {
    private static final String SERVER = "fd42:b0d:79::2";
    private static final String CLIENT = "fd42:b0d:79::3";
    private static final int PORT = 38179;

    private static void status(Bundle out, String value) {
        out.putString("dns_audit_v6_app", value);
    }

    static void run(String host, Bundle out) throws IOException {
        if (!host.matches("v6\\.[0-9a-f]{16}\\.m0\\.test"))
            throw new IllegalArgumentException("owned fixture name required");
        InetAddress[] addresses;
        try {
            addresses = InetAddress.getAllByName(host);
        } catch (UnknownHostException e) {
            status(out, "PLATFORM_AAAA_UNAVAILABLE");
            return;
        }
        InetAddress server = InetAddress.getByName(SERVER);
        if (addresses.length != 1 || !(addresses[0] instanceof Inet6Address)
                || !server.equals(addresses[0])) {
            status(out, "PLATFORM_AAAA_MISMATCH");
            return;
        }
        out.putString("dns_audit_v6_platform_aaaa", "true");
        byte[] request = ("H3048 " + host + "\n").getBytes(StandardCharsets.US_ASCII);
        byte[] expected = "WBD H3048 IPv6\n".getBytes(StandardCharsets.US_ASCII);
        try (Socket socket = new Socket()) {
            try {
                socket.connect(new InetSocketAddress(addresses[0], PORT), 5000);
            } catch (NoRouteToHostException e) {
                status(out, "NO_ROUTE");
                return;
            } catch (SocketTimeoutException e) {
                status(out, "CONNECT_TIMEOUT");
                return;
            } catch (ConnectException e) {
                status(out, "CONNECT_FAILED");
                return;
            } catch (IOException e) {
                status(out, "CONNECT_IO_ERROR");
                return;
            }
            if (!InetAddress.getByName(CLIENT).equals(socket.getLocalAddress())
                    || !server.equals(socket.getInetAddress())) {
                status(out, "OTHER_IPV6_PATH");
                return;
            }
            socket.setSoTimeout(5000);
            try {
                socket.getOutputStream().write(request);
                socket.shutdownOutput();
                DataInputStream in = new DataInputStream(socket.getInputStream());
                byte[] answer = new byte[expected.length];
                in.readFully(answer);
                status(out, Arrays.equals(answer, expected) && in.read() == -1 ? "PASS" : "WIRE_MISMATCH");
            } catch (IOException e) {
                status(out, "HANDSHAKE_IO_ERROR");
            }
        }
    }
}
