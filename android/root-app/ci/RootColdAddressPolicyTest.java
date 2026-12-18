package org.wbdnext.rootclient;

import java.net.InetAddress;

public final class RootColdAddressPolicyTest {
    private static void check(boolean value,String message){
        if(!value)throw new AssertionError(message);
    }
    public static void main(String[] args)throws Exception{
        check(!PhysicalNetwork.eligibleNativeIPv6(InetAddress.getByName("fe80::1")),"reject link-local");
        check(!PhysicalNetwork.eligibleNativeIPv6(InetAddress.getByName("::1")),"reject loopback");
        check(!PhysicalNetwork.eligibleNativeIPv6(InetAddress.getByName("ff02::1")),"reject multicast");
        check(!PhysicalNetwork.eligibleNativeIPv6(InetAddress.getByName("::ffff:192.0.2.8")),"reject mapped IPv4");
        check(PhysicalNetwork.eligibleNativeIPv6(InetAddress.getByName("fd00:7::1")),"permit routed ULA");
        check(PhysicalNetwork.eligibleNativeIPv6(InetAddress.getByName("2001:db8::1")),"permit global scope");
        check(PhysicalNetwork.nativeLocalSource("fd00:7::1","2001:db8::2").isEmpty(),
            "IPv6 actual source belongs to marked native route");
        check(PhysicalNetwork.nativeLocalSource("192.0.2.3","192.0.2.4").equals("192.0.2.3"),
            "IPv4 source stays exact");
        check(PhysicalNetwork.nativeLocalSource("","test.example").isEmpty(),
            "explicit DNS original Go path remains unpinned");
        check(PhysicalNetwork.nativeLocalSource("192.0.2.3","test.example").equals("192.0.2.3"),
            "selected IPv4-only cellular retains family");
        check(PhysicalNetwork.nativeIPv6Peer(java.util.Arrays.asList(
            InetAddress.getByName("192.0.2.3"),InetAddress.getByName("fe80::1"),
            InetAddress.getByName("64:ff9b::c000:0203"),
            InetAddress.getByName("64:ff9b:1::c000:0203")),null)==null,
            "typed DNS result cannot supply IPv4/link-local/synthesized IPv6");
        check(InetAddress.getByName(PhysicalNetwork.nativeIPv6Peer(java.util.Arrays.asList(
            InetAddress.getByName("fe80::1"),InetAddress.getByName("fd00:7::1")),null))
            .equals(InetAddress.getByName("fd00:7::1")),"first eligible typed AAAA");
        check(PhysicalNetwork.nativeIPv6Peer(java.util.Collections.emptyList(),null)==null,
            "empty/error response is not a peer");
        String failure="SERVER_COLD_IPV6_SOURCE_UNAVAILABLE|"+
            PhysicalNetwork.ColdFailure.IPV6_SOURCE_UNAVAILABLE.notice;
        java.util.Locale prior=java.util.Locale.getDefault();
        try{
            java.util.Locale.setDefault(java.util.Locale.CHINA);
            check(RootReleaseCopy.status(failure,false,false,false).startsWith("所选网络"),"Chinese native source advice");
            java.util.Locale.setDefault(java.util.Locale.US);
            check(RootReleaseCopy.status(failure,false,false,false).startsWith("Select a network"),"English native source advice");
        }finally{java.util.Locale.setDefault(prior);}
        System.out.println("ROOT_COLD_ADDRESS_POLICY_PASS");
    }
}
