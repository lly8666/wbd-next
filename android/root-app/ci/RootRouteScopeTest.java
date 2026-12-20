package org.wbdnext.rootclient;

import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.util.Collections;
import java.util.Map;
import java.util.Properties;

public final class RootRouteScopeTest {
    private static void check(boolean value,String message){
        if(!value)throw new AssertionError(message);
    }

    private static RootConnectionSettings read(Properties p)throws Exception{
        ByteArrayOutputStream out=new ByteArrayOutputStream();
        p.store(out,null);
        RootConnectionSettings settings=RootConnectionSettings.read(new ByteArrayInputStream(out.toByteArray()));
        check(settings!=null,"read legacy settings");
        return settings;
    }

    private static void verifyProfile(boolean allApps)throws Exception{
        Map<String,Integer> app=Collections.singletonMap("org.example.test",10101);
        RootConnectionSettings initial=new RootConnectionSettings("203.0.113.12","example.test","fixture",
            443,1350,500,"chacha20-poly1305","off","normal",1,true,true,false,false,
            allApps,allApps?Collections.emptyMap():app,"198.51.100.0/24");
        ByteArrayOutputStream out=new ByteArrayOutputStream();
        initial.write(out);
        Properties old=new Properties();
        old.load(new ByteArrayInputStream(out.toByteArray()));
        old.remove(RootConnectionSettings.ROUTE_SCOPE);
        RootRouteScope prior=allApps?RootRouteScope.ALL_APPS:RootRouteScope.SELECTED_APPS;
        check(read(old).routeScope()==prior,"old boolean migrated without authorizing VPN");
        old.setProperty(RootConnectionSettings.ROUTE_SCOPE,"unknown");
        check(read(old).routeScope()==prior,"unknown setting preserves legacy scope");
        old.setProperty(RootConnectionSettings.ROUTE_SCOPE,RootRouteScope.DEVICE_VPN.key);
        check(read(old).routeScope()==prior,"hidden VPN preview must not silently enter the wider system TUN");
        old.setProperty(RootConnectionSettings.ROUTE_SCOPE,RootRouteScope.ROOT_SYSTEM_TUN.key);
        RootConnectionSettings system=read(old);
        out.reset();
        new RootConnectionProfile("owned fixture",system).write(out);
        RootConnectionProfile roundTrip=RootConnectionProfile.read(new ByteArrayInputStream(out.toByteArray()));
        check(roundTrip!=null&&roundTrip.settings.routeScope()==RootRouteScope.ROOT_SYSTEM_TUN,
            "explicit Root system scope retained by named profile");
        check(roundTrip.settings.allApps==allApps&&roundTrip.settings.selected.equals(initial.selected)&&
            roundTrip.settings.directCIDRs.equals(initial.directCIDRs)&&roundTrip.settings.tunnelDNS,
            "dormant app settings preserved");
        check(RootRouteScope.saved("",roundTrip.settings.allApps)==prior,"old APK fallback unchanged");
    }

    public static void main(String[] args)throws Exception{
        verifyProfile(true);
        verifyProfile(false);
        for(RootRouteScope scope:RootRouteScope.values()){
            boolean system=scope==RootRouteScope.DEVICE_VPN;
            check(scope.requiresVpnConsent()==system,"only system owner requests OS consent");
            check(scope.visibleInSettings()!=system,"Android VPN preview stays hidden");
            check(RootRouteScope.launched(scope.usesAllAppCarrier(),system,scope.usesRootSystemTun())==scope,
                "diagnostic matches dispatched owner");
        }
        for(String mode:new String[]{"normal","fec-fixed","fec-auto"})
            check(RootRouteScope.deviceConfigIssue(true,mode,0).isEmpty(),"existing Normal profiles allowed");
        check(!RootRouteScope.deviceConfigIssue(false,"normal",0).isEmpty(),"existing TLS verification requirement");
        check(!RootRouteScope.deviceConfigIssue(true,"game4",0).isEmpty(),"existing Game restriction");
        check(!RootRouteScope.deviceConfigIssue(true,"normal",15).isEmpty(),"existing rotation restriction");
        System.out.println("ROOT_ROUTE_SCOPE_LEGACY_PROFILE_AND_DISPATCH_PASS");
    }
}
