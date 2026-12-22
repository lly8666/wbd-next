package org.wbdnext.rootclient;

/** Ordinary Android underlays. Explicit Wi-Fi/Ethernet LANs can lack INTERNET. */
final class PhysicalUnderlayPolicy {
    private PhysicalUnderlayPolicy(){}
    static boolean accepts(boolean wifi,boolean cellular,boolean ethernet,
                           boolean vpn,boolean generalUse,boolean internet,
                           boolean carrierSignalling){
        if(vpn||!generalUse||carrierSignalling)return false;
        return cellular?internet:wifi||ethernet;
    }
    static int defaultRank(boolean wifi, boolean cellular, boolean nativeIPv4,
                           boolean nativeIPv6, boolean wantsIPv4, boolean wantsIPv6){
        boolean compatible=wantsIPv4?nativeIPv4:wantsIPv6?nativeIPv6:nativeIPv4||nativeIPv6;
        if(wifi&&compatible)return 0;
        if(cellular&&compatible)return 1;
        return 2; // Still available for an explicit manual choice.
    }
    static int automaticScore(int rank,boolean current,boolean internet,boolean translated){
        // Validation is not proof of compatibility with the user's endpoint.
        // An unvalidated Android default can still be a legitimate Internet link.
        if(!current||!internet||rank==2)return Integer.MAX_VALUE;
        return 2*rank+(translated?1:0);
    }
    // Android's RFC7335 CLAT /32 is not an ordinary directly connected LAN.
    static String clatInterface(String parent){
        if(parent==null||!parent.matches("[A-Za-z0-9_.-]{1,12}")||parent.startsWith("v4-"))return null;
        return "v4-"+parent;
    }
    static boolean clatAddress(String addr,int bits){
        return bits==32&&addr!=null&&addr.matches("192\\.0\\.0\\.[1-7]");
    }
    static boolean useClat(boolean nativeIPv4,boolean globalIPv6,int nat64Bits,
                           String parent,String stacked,String addr,int addrBits){
        String expected=clatInterface(parent);
        return !nativeIPv4&&globalIPv6&&nat64Bits==96&&expected!=null&&
            expected.equals(stacked)&&clatAddress(addr,addrBits);
    }
}
