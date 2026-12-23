package org.wbdnext.rootclient;

import java.util.Properties;

/** Cold, local settings only. No Android permission, process, or network operation. */
final class RootM0ConnectionOptions {
    static final int ROOT_TUN_TX_QUEUE=2048;
    static final boolean DEFAULT_OUTER_REPAIR=true;
    static final int DEFAULT_OUTER_MTU = 1350;
    static final String BOOTSTRAP_DNS = "dns.direct";
    static final String PRIORITY = "client-priority";
    static final String SCHEDULER = "packet-scheduler";
    static final String EXPECTED_LEASE4 = "expected-lease4";
    static final String PRIVATE_PEER_TCP = "private-peer-tcp";
    static final String DEFAULT_PRIORITY = "normal";
    static final String DEFAULT_SCHEDULER = "flow-fair";

    final String peer, sni, mode, bootstrapDns, clientPriority, packetScheduler;
    final int port, outerMtu, fecProfile;

    private RootM0ConnectionOptions(Properties p) {
        peer = ServerAddress.canonical(p.getProperty("peer"));
        sni = p.getProperty("sni", "").trim();
        if (sni.isEmpty() || sni.length() > 253 || sni.chars().anyMatch(ch ->
            Character.isWhitespace(ch) || Character.isISOControl(ch))) {
            throw new IllegalArgumentException("请填写独立 TLS 服务器名称（SNI）");
        }
        port = number(p.getProperty("port", "443"), 1, 65535, "服务器端口");
        int minMtu = ServerAddress.isIPv6Literal(peer) ? 1280 : 576;
        outerMtu = number(p.getProperty("outer_mtu", Integer.toString(DEFAULT_OUTER_MTU)), minMtu, 1500, "外层 IP MTU");
        mode = choice(p.getProperty("fec_mode", "normal"), "传输模式",
            "normal", "fec-fixed", "fec-auto", "game2", "game4", "game2-fixed", "game4-fixed");
        fecProfile = number(p.getProperty("fec_profile", "1"), 0, 6, "固定 FEC 档位");
        bootstrapDns = canonicalBootstrap(p.getProperty(BOOTSTRAP_DNS, ""));
        clientPriority = canonicalPriority(p.getProperty(PRIORITY, DEFAULT_PRIORITY));
        packetScheduler = canonicalScheduler(p.getProperty(SCHEDULER, DEFAULT_SCHEDULER));
    }

    static RootM0ConnectionOptions from(Properties p) {
        if (p == null) throw new IllegalArgumentException("配置为空");
        return new RootM0ConnectionOptions(p);
    }

    static String canonicalBootstrap(String raw) {
        String s = raw == null ? "" : raw.trim();
        if (s.isEmpty()) return "";
        try {
            s = ServerAddress.canonical(s);
            if (ServerAddress.isIPv4Literal(s) || ServerAddress.isIPv6Literal(s)) return s;
        } catch (IllegalArgumentException ignored) {
            // Replace the generic server-address hint with this field's contract.
        }
        throw new IllegalArgumentException("直连解析器须为单个 IPv4 或 IPv6 地址");
    }

    static String canonicalExpectedLease4(String raw) {
        String ip=raw==null?"":raw.trim();
        if(ip.isEmpty())return "";
        if(ip.endsWith("/32"))ip=ip.substring(0,ip.length()-3);
        if(ServerAddress.isIPv4Literal(ip)){
            String[] parts=ip.split("\\.");
            int a=Integer.parseInt(parts[0]),b=Integer.parseInt(parts[1]);
            int c=Integer.parseInt(parts[2]),d=Integer.parseInt(parts[3]);
            if(a==10&&b==67&&(c!=0||d!=0)&&(c!=255||d!=255))return ip;
        }
        throw new IllegalArgumentException("固定隧道 IPv4 须为一个 10.67 主机地址（可带 /32）");
    }

    static void writeExpectedLease4(Properties p,String raw) {
        String ip=canonicalExpectedLease4(raw);
        if(ip.isEmpty())p.remove(EXPECTED_LEASE4);
        else p.setProperty(EXPECTED_LEASE4,ip);
    }

    static boolean privatePeerTcp(Properties options) {
        return "true".equals(options.getProperty(PRIVATE_PEER_TCP));
    }

    static void writePrivatePeerTcp(Properties options,boolean enabled) {
        if(enabled)options.setProperty(PRIVATE_PEER_TCP,"true");
        else options.remove(PRIVATE_PEER_TCP);
    }

    static String canonicalPriority(String value) {
        return choice(value, "客户端优先级", "low", DEFAULT_PRIORITY, "high");
    }

    static String canonicalScheduler(String value) {
        return choice(value, "数据包调度", DEFAULT_SCHEDULER, "small-strict");
    }

    static void writeAdvanced(Properties p, String bootstrap, String priority, String scheduler) {
        String parsedBootstrap = canonicalBootstrap(bootstrap);
        String parsedPriority = canonicalPriority(priority);
        String parsedScheduler = canonicalScheduler(scheduler);
        if (parsedBootstrap.isEmpty()) p.remove(BOOTSTRAP_DNS);
        else p.setProperty(BOOTSTRAP_DNS, parsedBootstrap);
        p.setProperty(PRIORITY, parsedPriority);
        p.setProperty(SCHEDULER, parsedScheduler);
    }

    // Normal and Game share the authenticated V3 declaration. The service
    // still has to use its real protected admission; no UI value is trusted
    // by the remote simply because it is present in a profile.
    int admissionPriority() {
        return clientPriority.equals("low") ? 1 : clientPriority.equals("high") ? 2 : 0;
    }

    int admissionScheduler() {
        return packetScheduler.equals("small-strict") ? 1 : 0;
    }

    int lanes() {
        return mode.startsWith("game2") ? 2 : mode.startsWith("game4") ? 4 : 1;
    }

    String nativeMode() {
        return lanes() == 1 ? mode : lanes() == 2 ? "game2" : "game4";
    }

    String nativeGameFec() {
        return lanes() != 1 && mode.endsWith("-fixed") ? "fixed" + fecProfile : "off";
    }

    void writeTo(Properties p) {
        p.setProperty("peer", peer);
        p.setProperty("sni", sni);
        p.setProperty("port", Integer.toString(port));
        p.setProperty("outer_mtu", Integer.toString(outerMtu));
        p.setProperty("fec_mode", mode);
        p.setProperty("fec_profile", Integer.toString(fecProfile));
        writeAdvanced(p, bootstrapDns, clientPriority, packetScheduler);
    }

    private static String choice(String value, String label, String... options) {
        for (String option : options) if (option.equals(value)) return option;
        throw new IllegalArgumentException("请选择有效的" + label);
    }

    private static int number(String value, int min, int max, String label) {
        try {
            int n = Integer.parseInt(value);
            if (n >= min && n <= max) return n;
        } catch (NumberFormatException ignored) {
            // Keep errors local and never include user-entered field content.
        }
        throw new IllegalArgumentException(label + "须在 " + min + "–" + max + " 之间");
    }
}
