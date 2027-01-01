package org.wbdnext.rootclient;

/** User-facing copy for the original connection and mode states. */
final class RootReleaseCopy {
    private RootReleaseCopy(){}
    static boolean showStopAction(boolean active,boolean pending){return active||pending;}
    static boolean showFooter(CharSequence message){
        String text=message==null?"":message.toString().trim();
        return !text.isEmpty()&&!"未连接".equals(text)&&!"已连接".equals(text);
    }
    static String transport(String value){
        switch(value==null?"":value){
        case "normal":return "Normal";
        case "fec-fixed":return "Normal · 固定 FEC";
        case "fec-auto":return "Normal · 自动 FEC";
        case "game2":return "Game 2";
        case "game4":return "Game 4";
        case "game2-fixed":return "Game 2 · 固定 FEC";
        case "game4-fixed":return "Game 4 · 固定 FEC";
        default:return "传输";
        }
    }
    static String cipher(String value){
        switch(value==null?"":value){
        case "chacha20-poly1305":return "ChaCha20-Poly1305（默认）";
        case "aes-128-gcm":return "AES-128-GCM";
        case "aes-256-gcm":return "AES-256-GCM";
        case "xor-obfs":return "XOR 混淆（无加密，仅低性能设备）";
        default:return "记录保护方式";
        }
    }
    static String status(String source,boolean ready,boolean active,boolean pending){
        String s=source==null?"":source;
        if(s.startsWith("SERVER_COLD_")){
            int label=s.indexOf('|'), english=s.indexOf(" / ",label+1);
            if(label>0&&english>label){
                return "zh".equals(java.util.Locale.getDefault().getLanguage())
                    ?s.substring(label+1,english):s.substring(english+3);
            }
        }
        if(s.equals("REQUESTED_LEASE4_IN_USE"))return "这个固定 IPv4 已被占用。请换一个 10.67 地址，或留空自动分配。";
        if(s.equals("REQUESTED_LEASE4_STOP_PREVIOUS"))return "请先断开旧连接，再用新的 IPv4 设置连接。";
        if(s.equals("EXPECTED_LEASE4_MISMATCH"))return "服务端没有分配所填的固定 IPv4，请检查是否已占用，或留空自动分配。";
        if(s.equals("RECOVERY_TIMEOUT"))return "自动重连 30 秒未就绪，请检查所选网络后手动连接。";
        if(s.equals("RECOVERY_EXHAUSTED"))return "多次重连仍未找到可用的服务器地址，请检查所选网络与启动 DNS 后重试。";
        if(s.equals("RECOVERY_NETWORK_WATCH_FAILED")||s.equals("COLD_RESTART_REFUSED"))
            return "自动重连未完成，请手动连接。";
        if(s.startsWith("STOP_NOT_CONFIRMED"))return "无法断开，可在设置中恢复网络。";
        if(s.startsWith("STOP_REQUESTED"))return "正在断开";
        if(s.startsWith("RESTORE VERIFIED"))return "已恢复网络";
        if(s.startsWith("RESTORE NOT VERIFIED")||s.startsWith("RESTORE REFUSED"))
            return "网络恢复未完成，可重试。";
        if(s.startsWith("LAN_SELECTED_NETWORK_CHANGED")||s.startsWith("WAITING_FOR_PHYSICAL_NETWORK"))
            return "等待可用网络";
        if(ready)return "已连接";
        if(s.startsWith("AUTHORIZING_ROOT"))return "等待 Root 管理器授权";
        if(pending||active)return "正在连接";
        if(s.startsWith("UI START REJECTED")||s.startsWith("START_REFUSED"))
            return "连接未开始，请检查服务器配置和应用范围。";
        if(s.startsWith("ROOT_OR_NATIVE_FAILURE")||s.contains("接管失败")||
            s.contains("建链前退出")||s.contains("EXIT"))
            return "连接未完成，可重试或导出诊断。";
        return "未连接";
    }
    static String fec(String source){
        String s=source==null?"":source;
        if(s.contains("Normal/off"))return "FEC：关闭";
        if(s.contains("Game4/off")||s.contains("Game2/off"))return "FEC：关闭";
        if(s.contains("fixed")||s.contains("固定"))return "FEC：固定";
        if(s.contains("auto")||s.contains("自动"))return "FEC：自动";
        return "FEC：待连接";
    }
    static String dnsPolicy(String mode){
        if("tunnel".equals(mode))return "隧道解析";
        if("physical".equals(mode))return "直连解析";
        if("cn".equals(mode))return "按域名分流";
        return "跟随系统";
    }
    static String dns(String safeReport,String configured,boolean connected){
        String summary="当前配置："+dnsPolicy(configured);
        if(!connected||safeReport==null)return summary;
        for(String line:safeReport.split("\n")){
            if(line.equals("managed_app_dns=TUNNEL"))return summary+"\n本次连接：隧道解析";
            if(line.equals("managed_app_dns=DIRECT"))return summary+"\n本次连接：直连解析";
            if(line.equals("managed_app_dns=DOMAIN"))return summary+"\n本次连接：按域名分流";
        }
        return safeReport.contains("\nselected_local_dns_route=APPLIED_SELECTED_LOCAL_RULE_ONLY\n")?
            summary+"\n本次连接：局域网 DNS 沿用原网络":summary;
    }
}
