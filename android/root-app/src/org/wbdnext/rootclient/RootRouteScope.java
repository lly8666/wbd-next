package org.wbdnext.rootclient;

/** A cold UI choice; it does not itself authorize or install a route. */
enum RootRouteScope {
    ALL_APPS("root-all", "全局 APP"),
    SELECTED_APPS("root-selected", "仅选定 APP"),
    DEVICE_VPN("system-vpn", "全局系统（预览）");

    final String key,label;
    RootRouteScope(String key,String label){this.key=key;this.label=label;}

    static RootRouteScope legacyAppScope(boolean allApps){
        return allApps?ALL_APPS:SELECTED_APPS;
    }

    static RootRouteScope saved(String value,boolean allApps){
        // Only an explicit new-format choice enters the Android VPN path.
        // Keep all_apps as the original App scope and rollback representation.
        return DEVICE_VPN.key.equals(value)?DEVICE_VPN:legacyAppScope(allApps);
    }

    static RootRouteScope launched(boolean allApps,boolean deviceVpn){
        return deviceVpn?DEVICE_VPN:legacyAppScope(allApps);
    }

    boolean requiresVpnConsent(){return this==DEVICE_VPN;}
    boolean usesAllAppCarrier(){return this!=SELECTED_APPS;}

    static String deviceConfigIssue(boolean verifiedTls,String mode,int rotationMinutes){
        if(!verifiedTls)return "全局系统模式需要开启 TLS 证书验证。";
        if(mode.startsWith("game"))return "全局系统模式请使用 Normal，不支持 Game。";
        if(rotationMinutes!=0)return "全局系统模式请先关闭定时重连。";
        return "";
    }
}
