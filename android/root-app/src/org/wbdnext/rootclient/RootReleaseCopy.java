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
    static String status(String source,boolean ready,boolean active,boolean pending){
        String s=source==null?"":source;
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
    static String dns(String safeReport){
        String summary="解析方式：跟随 Android\n私人 DNS：保持系统设置\n";
        if(safeReport==null)return summary;
        for(String line:safeReport.split("\n")){
            if(line.equals("selected_local_dns_route=APPLIED_SELECTED_LOCAL_RULE_ONLY"))
                return summary+"局域网 DNS：继续使用原网络";
            if(line.equals("selected_local_dns_route=UNAVAILABLE"))
                return summary+"局域网 DNS：本次无可用的直连路径";
        }
        return summary+"局域网 DNS：由系统选择";
    }
}
