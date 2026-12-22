package org.wbdnext.rootclient;

import java.net.InetAddress;
import java.util.Arrays;

public final class RootCellularTest {
    private static void check(boolean valid){if(!valid)throw new AssertionError();}
    public static void main(String[] args)throws Exception{
        check(PhysicalUnderlayPolicy.defaultRank(false,true,false,true,false,false)==1);
        check(PhysicalUnderlayPolicy.defaultRank(false,true,false,true,true,false)==2);
        check(PhysicalUnderlayPolicy.accepts(false,true,false,false,true,true,false));
        check(!PhysicalUnderlayPolicy.accepts(false,true,false,false,true,false,false)); // cellular service APN
        check(!PhysicalUnderlayPolicy.accepts(false,true,false,false,false,true,false)); // restricted
        check(!PhysicalUnderlayPolicy.accepts(false,true,false,false,true,true,true));   // IMS/EIMS
        check(!PhysicalUnderlayPolicy.accepts(true,false,false,true,true,true,false));   // VPN
        check(PhysicalUnderlayPolicy.accepts(true,false,false,false,true,false,false));  // manual Wi-Fi LAN
        check(PhysicalUnderlayPolicy.accepts(false,false,true,false,true,false,false));  // manual Ethernet LAN
        check(!PhysicalUnderlayPolicy.accepts(true,false,false,false,false,false,false));
        check(PhysicalUnderlayPolicy.automaticScore(1,true,true,false)<Integer.MAX_VALUE);
        check(PhysicalUnderlayPolicy.automaticScore(0,false,true,false)==Integer.MAX_VALUE);
        check(PhysicalUnderlayPolicy.automaticScore(0,true,false,false)==Integer.MAX_VALUE);
        check(PhysicalUnderlayPolicy.automaticScore(1,true,true,true)>PhysicalUnderlayPolicy.automaticScore(1,true,true,false));
        check(PhysicalUnderlayPolicy.automaticScore(2,true,true,false)==Integer.MAX_VALUE);
        InetAddress v6=InetAddress.getByName("2001:db8::53");
        check(v6.getHostAddress().equals(RootSystemLocalDNS.ipv6Resolvers(Arrays.asList(
            InetAddress.getByName("::1"),v6,v6,InetAddress.getByName("192.0.2.1"),InetAddress.getByName("ff02::1")))));
        String line="2026/12/19 00:00:00 V4_PUBLIC_ANDROID_LIVE normal tx=100 rx=99";
        check(RootM4TrafficBrief.fromNative(line).contains("100 / 99"));
        check(RootM4TrafficBrief.fromNative(line.replace("normal","game")).contains("Game"));
        check(RootM4TrafficBrief.fromNative(line+" secret")==null);
        check(RootM4TrafficBrief.fromNative("fake "+line)==null);
        check(RootDiagnosticReceipt.safePostauthFields("phase=NATIVE_SYSTEM_TUN outcome=ok elapsed_ms=1"));
        System.out.println("H3075_CELLULAR_HOST_PASS");
    }
}
