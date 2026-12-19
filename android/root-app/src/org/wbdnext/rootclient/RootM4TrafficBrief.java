package org.wbdnext.rootclient;

import java.util.regex.Matcher;
import java.util.regex.Pattern;

/** Current generation, in memory only. Do not re-enable legacy raw debug exports. */
final class RootM4TrafficBrief {
    private static final Pattern LIVE=Pattern.compile(
        "V4_PUBLIC_ANDROID_LIVE (normal|game) tx=([0-9]{1,20}) rx=([0-9]{1,20})");
    private RootM4TrafficBrief(){}
    static String fromNative(String line){
        if(line==null||line.length()>128)return null;
        String body=OriginalGoMilestones.goTimePrefix(line)?line.substring(20):line;
        Matcher m=LIVE.matcher(body);
        if(!m.matches())return null;
        return ("game".equals(m.group(1))?"Game 副本 / 交付":"Normal 发送 / 接收记录")+
            "  "+m.group(2)+" / "+m.group(3)+"（本次连接累计）";
    }
}
