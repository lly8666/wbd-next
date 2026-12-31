package org.wbdnext.rootclient;

import java.net.InetAddress;

public final class LocalIPv6DisplayTest {
    private static void check(boolean value){if(!value)throw new AssertionError();}
    private static String label(String ip,boolean translated,boolean temp,boolean deprecated,
                                boolean tentative,boolean failed)throws Exception{
        return LocalIPv6Display.label(InetAddress.getByName(ip),translated,temp,deprecated,tentative,failed);
    }
    public static void main(String[] args)throws Exception{
        check(label("fe80::1234",false,false,false,false,false).contains("仅链路本地"));
        check(label("fd00::1234",false,false,false,false,false).contains("本地唯一 ULA"));
        String global=label("2001:db8::1234",false,true,false,false,false);
        check(global.contains("全局")&&global.contains("临时"));
        check(label("2001:db8::1234",false,false,true,false,false).contains("已弃用"));
        check(label("fe80::1234",false,false,false,true,false).contains("检测中，不可用"));
        check(label("2001:db8::1234",false,false,false,true,true).contains("地址冲突，不可用"));
        check(label("64:ff9b::192.0.2.1",true,false,false,false,false)==null);
        for(String ip:new String[]{"::","::1","ff02::1","192.0.2.1"})
            check(label(ip,false,false,false,false,false)==null);
        System.out.println("PASS LocalIPv6DisplayTest");
    }
}
