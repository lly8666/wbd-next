package org.wbdnext.rootclient;

import java.net.Inet4Address;
import java.net.InetAddress;
import java.util.LinkedHashSet;
import java.util.List;

/** Only a selected physical Network snapshot may supply these resolver IPs. */
final class RootSystemLocalDNS {
    private static final int LIMIT=4;
    private RootSystemLocalDNS(){}

    // AOSP uses TextUtils.isEmpty for both values before choosing
    // opportunistic. Never treat an unknown nonempty value as permission.
    static boolean unsetMode(String mode){return mode==null||mode.isEmpty();}

    static boolean allowsPlain(String mode,boolean active,String privateName){
        if(active||(privateName!=null&&!privateName.isEmpty()))return false;
        return unsetMode(mode)||"off".equals(mode)||"opportunistic".equals(mode);
    }

    // Older public SDKs can read route destinations but couldn't construct
    // an IpPrefix from the selected LinkAddress. Keep the same IPv4 check.
    static boolean sameIPv4Prefix(InetAddress local,InetAddress peer,int bits){
        if(!(local instanceof Inet4Address)||!(peer instanceof Inet4Address)||bits<1||bits>32)return false;
        byte[] a=local.getAddress(),b=peer.getAddress();
        int same=0;
        for(int i=0;i<4;i++)same=(same<<8)|((a[i]^b[i])&0xff);
        return (same&(-1<<(32-bits)))==0;
    }

    static boolean onLinkGateway(InetAddress gateway){
        return gateway==null||gateway.isAnyLocalAddress();
    }

    static String ipv6Resolvers(List<InetAddress> addresses){
        LinkedHashSet<String> out=new LinkedHashSet<>();
        for(InetAddress addr:addresses){
            if(!(addr instanceof java.net.Inet6Address)||addr.isAnyLocalAddress()||
                addr.isLoopbackAddress()||addr.isMulticastAddress())continue;
            out.add(addr.getHostAddress().split("%",2)[0]);
            if(out.size()==LIMIT)break;
        }
        return String.join(",",out);
    }

    static String canonicalCandidates(List<InetAddress> candidates){
        LinkedHashSet<String> out=new LinkedHashSet<>();
        for(InetAddress ip:candidates){
            if(!(ip instanceof Inet4Address)||!eligible(ip.getHostAddress()))continue;
            out.add(ip.getHostAddress());
            if(out.size()==LIMIT)break;
        }
        return String.join(",",out);
    }

    static String canonicalCSV(String csv){
        if(csv==null||csv.isEmpty())return "";
        String[] values=csv.split(",",-1);
        if(values.length>LIMIT)throw new IllegalArgumentException("too many local Android DNS endpoints");
        LinkedHashSet<String> out=new LinkedHashSet<>();
        for(String value:values){
            if(!eligible(value))throw new IllegalArgumentException("invalid local Android DNS endpoint");
            out.add(value);
        }
        return String.join(",",out);
    }

    private static boolean eligible(String value){
        if(!ServerAddress.isIPv4Literal(value))return false;
        int first=Integer.parseInt(value.substring(0,value.indexOf('.')));
        return first>0&&first!=127&&first<224&&!value.startsWith("169.254.");
    }
}
