package org.wbdnext.rootclient;

import java.net.InetAddress;
import java.net.Inet6Address;
import java.util.ArrayList;

/** Local IPv6 presentation only. Never use this as native source authority. */
final class LocalIPv6Display {
    private LocalIPv6Display(){}
    static String label(InetAddress ip,boolean translated,boolean temporary,
                        boolean deprecated,boolean tentative,boolean dadFailed){
        if(!(ip instanceof Inet6Address)||translated||ip.isAnyLocalAddress()||
           ip.isLoopbackAddress()||ip.isMulticastAddress())return null;
        ArrayList<String> kinds=new ArrayList<>();
        byte first=ip.getAddress()[0];
        if(ip.isLinkLocalAddress())kinds.add("仅链路本地");
        else if((first&0xfe)==0xfc)kinds.add("本地唯一 ULA");
        else if(ip.isSiteLocalAddress())kinds.add("站点本地（旧）");
        else if((first&0xe0)==0x20)kinds.add("全局");
        else kinds.add("其他单播");
        if(temporary)kinds.add("临时");
        if(deprecated)kinds.add("已弃用");
        if(dadFailed)kinds.add("地址冲突，不可用");
        else if(tentative)kinds.add("检测中，不可用");
        String value=ip.getHostAddress();
        int zone=value.indexOf('%');
        if(zone>=0)value=value.substring(0,zone);
        return value+"（"+String.join(" · ",kinds)+"）";
    }
}
