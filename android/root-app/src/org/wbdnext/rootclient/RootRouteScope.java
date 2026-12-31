package org.wbdnext.rootclient;

/** A cold UI choice; it does not itself authorize or install a route. */
enum RootRouteScope {
    ALL_APPS("root-all", "全局 APP"),
    SELECTED_APPS("root-selected", "仅选定 APP"),
    ROOT_SYSTEM_TUN("root-system-tun", "全系统 TUN"),
    DEVICE_VPN("system-vpn", "全局系统（预览）");

    final String key,label;
    RootRouteScope(String key,String label){this.key=key;this.label=label;}

    static RootRouteScope legacyAppScope(boolean allApps){
        return allApps?ALL_APPS:SELECTED_APPS;
    }

    static RootRouteScope saved(String value,boolean allApps){
        // The dormant VPN preview is not upgraded to a wider Root capture.
        // Legacy and unknown options fall back to their saved app scope.
        return ROOT_SYSTEM_TUN.key.equals(value)?ROOT_SYSTEM_TUN:legacyAppScope(allApps);
    }

    static RootRouteScope launched(boolean allApps,boolean deviceVpn,boolean systemTun){
        return deviceVpn?DEVICE_VPN:systemTun?ROOT_SYSTEM_TUN:legacyAppScope(allApps);
    }

    boolean visibleInSettings(){return this!=DEVICE_VPN;}
    boolean usesRootSystemTun(){return this==ROOT_SYSTEM_TUN;}

    boolean requiresVpnConsent(){return this==DEVICE_VPN;}
    boolean usesAllAppCarrier(){return this!=SELECTED_APPS;}

    static String deviceConfigIssue(boolean verifiedTls,String mode,int rotationMinutes){
        if(!verifiedTls)return "全局系统模式需要开启 TLS 证书验证。";
        if(mode.startsWith("game"))return "全局系统模式请使用 Normal，不支持 Game。";
        if(rotationMinutes!=0)return "全局系统预览模式请先关闭定时链路轮换。";
        return "";
    }
}
