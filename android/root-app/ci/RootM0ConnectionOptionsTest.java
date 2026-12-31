package org.wbdnext.rootclient;

import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.util.Properties;

public final class RootM0ConnectionOptionsTest {
    private static void check(boolean yes, String what) {
        if (!yes) throw new AssertionError(what);
    }
    private static void expectBad(Runnable r) {
        try { r.run(); } catch (IllegalArgumentException expected) { return; }
        throw new AssertionError("invalid configuration accepted");
    }
    private static Properties profile(String peer) {
        Properties p = new Properties();
        p.setProperty("peer", peer);
        p.setProperty("sni", "server.example.test");
        return p;
    }
    private static RootConnectionSettings savedRoute(String selection,String direct,boolean legacyDNS) throws Exception {
        return savedRoute(selection,direct,legacyDNS?"tunnel_dns":"",false,false,false);
    }
    private static RootConnectionSettings savedRoute(String selection,String direct,String managed,
            boolean appTcp,boolean system,boolean system6) throws Exception {
        Properties p=profile("test.example");
        p.setProperty("version","1"); p.setProperty("selected_count","0"); p.setProperty("account","fixture");
        p.setProperty("port","443");p.setProperty("outer_mtu","1350");
        p.setProperty("tun_queue","500");p.setProperty("cipher","chacha20-poly1305");
        p.setProperty("padding","off");p.setProperty("fec_mode","normal");p.setProperty("fec_profile","1");
        p.setProperty("tls_verify","false");p.setProperty("tunnel_dns",Boolean.toString("tunnel_dns".equals(managed)));
        p.setProperty("physical_dns",Boolean.toString("physical_dns".equals(managed)));
        p.setProperty("cn_split_dns",Boolean.toString("cn_split_dns".equals(managed)));p.setProperty("all_apps","true");
        p.setProperty("app_tcp_dns",Boolean.toString(appTcp));p.setProperty("system_dns",Boolean.toString(system));
        p.setProperty("system_dns6",Boolean.toString(system6));
        p.setProperty("physical_dns_upstream","192.0.2.53");p.setProperty("tunnel_dns_upstream","198.51.100.53");
        p.setProperty("direct_cidrs",direct);p.setProperty(RootConnectionSettings.ROUTE_SELECTION,selection);
        ByteArrayOutputStream input=new ByteArrayOutputStream();p.store(input,null);
        RootConnectionSettings s=RootConnectionSettings.read(new ByteArrayInputStream(input.toByteArray()));
        check(s!=null,"load prior UI profile");
        ByteArrayOutputStream output=new ByteArrayOutputStream();s.write(output);
        return RootConnectionSettings.read(new ByteArrayInputStream(output.toByteArray()));
    }
    public static void main(String[] argv) throws Exception {
        java.util.List<String> rotationBase=java.util.Arrays.asList("--auto-ip","--mode","normal");
        check(RootColdRotation.withNativeInterval(rotationBase,0)==rotationBase,"default zero adds no native rotation flag");
        for(int minutes:new int[]{5,15,30}){
            java.util.List<String> rotated=RootColdRotation.withNativeInterval(rotationBase,minutes);
            check(rotated.size()==rotationBase.size()+1&&rotated.subList(0,rotationBase.size()).equals(rotationBase)&&
                rotated.get(rotated.size()-1).equals("--rotation-interval="+minutes+"m"),"existing configured profile minutes pass exact native duration");
        }
        expectBad(()->RootColdRotation.withNativeInterval(rotationBase,-1));
        expectBad(()->RootColdRotation.withNativeInterval(rotationBase,2));
        java.util.List<String> v6=OriginalGoCommandArgs.build("wlan0", 0x1234cafed00dL, "",
            "2001:db8::443",443,44100,"server.example.test","fixture",
            "/data/local/tmp/wbd-test/password","/data/local/tmp/wbd-test/route-key",
            "/data/local/tmp/wbd-test/install",null,null,true,new int[]{10123,10124},
            "/data/local/tmp/wbd-test/cert",true,false,false,false,1350,
            "chacha20-poly1305",500,"off","normal",1,"","192.0.2.53",15,false);
        java.util.List<String> fixed=OriginalGoCommandArgs.withExpectedLease4(v6," 10.67.0.42/32 ");
        int fixedOption=fixed.indexOf("--request-lease4");
        check(fixedOption>=0&&"10.67.0.42".equals(fixed.get(fixedOption+1))&&fixed.contains("--auto-ip")&&
            !fixed.contains("--tun-ipv4")&&!v6.contains("--request-lease4"),"optional IPv4 is included in the authenticated auto request, never installed locally");
        check(OriginalGoCommandArgs.withExpectedLease4(v6," ").equals(v6),"blank leaves argv untouched");
        for(String invalid:new String[]{"10.67.0.42/24","10.067.0.42","10.66.0.42","10.67.255.255","2001:db8::1","203.0.113.1","private-lan.test"})
            expectBad(()->OriginalGoCommandArgs.withExpectedLease4(v6,invalid));
        RootConnectionSettings previous=savedRoute("full","",false);
        check(previous.m0Options().getProperty(RootM0ConnectionOptions.EXPECTED_LEASE4)==null,"old preset still automatic");
        check("0".equals(previous.m0Options().getProperty(RootReconnectPolicy.PROPERTY)),"old preset defaults to unlimited reconnect");
        for(String value:new String[]{"0","7","2147483647"}){
            Properties options=previous.m0Options();
            options.setProperty(RootReconnectPolicy.PROPERTY,value);
            previous.withM0Options(options);
            ByteArrayOutputStream bytes=new ByteArrayOutputStream();
            new RootConnectionProfile("reconnect",previous).write(bytes);
            RootConnectionProfile roundtrip=RootConnectionProfile.read(new ByteArrayInputStream(bytes.toByteArray()));
            check(roundtrip!=null&&value.equals(roundtrip.settings.m0Options().getProperty(RootReconnectPolicy.PROPERTY)),
                "reconnect max attempts survives full named profile: "+value);
        }
        for(String bad:new String[]{"-1","1.5","abc","2147483648","999999999999999999999999"}){
            expectBad(()->RootReconnectPolicy.parse(bad));
            ByteArrayOutputStream valid=new ByteArrayOutputStream();previous.write(valid);
            Properties corrupted=new Properties();corrupted.load(new ByteArrayInputStream(valid.toByteArray()));
            corrupted.setProperty(RootReconnectPolicy.PROPERTY,bad);
            ByteArrayOutputStream badBytes=new ByteArrayOutputStream();corrupted.store(badBytes,null);
            check(RootConnectionSettings.read(new ByteArrayInputStream(badBytes.toByteArray()))==null,
                "invalid reconnect max attempts refused on profile import: "+bad);
        }
        Properties resetReconnect=previous.m0Options();
        resetReconnect.setProperty(RootReconnectPolicy.PROPERTY,"0");
        previous.withM0Options(resetReconnect);
        Properties fixedPreset=previous.m0Options();
        RootM0ConnectionOptions.writeExpectedLease4(fixedPreset,"10.67.0.42/32");
        fixedPreset.setProperty("private-peer-tcp","true"); // retired from stored profiles
        previous.withM0Options(fixedPreset);
        ByteArrayOutputStream fixedBytes=new ByteArrayOutputStream();
        new RootConnectionProfile("fixture",previous).write(fixedBytes);
        RootConnectionProfile restored=RootConnectionProfile.read(new ByteArrayInputStream(fixedBytes.toByteArray()));
        check(restored!=null&&"10.67.0.42".equals(restored.settings.m0Options().getProperty(RootM0ConnectionOptions.EXPECTED_LEASE4)),
            "fixed IPv4 survives saved Android profile");
        check(!restored.settings.m0Options().containsKey("private-peer-tcp"),
            "old private TCP checkbox is ignored; Go owns the native default");
        RootM0ConnectionOptions.writeExpectedLease4(fixedPreset,"");
        restored.settings.withM0Options(fixedPreset);
        check(!restored.settings.m0Options().containsKey(RootM0ConnectionOptions.EXPECTED_LEASE4),"clearing restores automatic assignment");
        check(RootReleaseCopy.status("EXPECTED_LEASE4_MISMATCH",false,false,false).contains("没有分配"),
            "address mismatch is explained in the UI");
        check(!v6.contains("--local-ip"),"IPv6 app launch must let the selected Network resolve the native source");
        check(v6.get(v6.indexOf("--peer-ip")+1).equals("2001:db8::443") &&
            v6.get(v6.indexOf("--android-network-handle")+1).equals(Long.toUnsignedString(0x1234cafed00dL)),
            "exact bare literal and unsigned Network handle survive Java argv");
        check(v6.contains("--tls-verify-server")&&v6.contains("--tls-ca-pem")&&
            v6.get(v6.indexOf("--server-name")+1).equals("server.example.test"),
            "the peer's address family never alters TLS identity or validation");
        check(OriginalGoCommandArgs.shellQuote(v6.get(v6.indexOf("--peer-ip")+1)).equals("'2001:db8::443'"),
            "literal stays a single shell argument");
        check(RootPhysicalDNSUpstream.savedValue("192.0.2.53","1.1.1.1",true,false)
            .equals("192.0.2.53"),"saving another mode preserves dormant custom tunnel IPv4");
        check(RootPhysicalDNSUpstream.savedValue("broken","192.0.2.53",true,false)
            .equals("192.0.2.53"),"inactive malformed edit does not prevent save or discard previous IPv4");
        expectBad(()->RootPhysicalDNSUpstream.savedValue("broken","192.0.2.53",true,true));
        for(String mode:new String[]{"tunnel_dns","physical_dns","cn_split_dns"}){
            RootConnectionSettings prior=savedRoute("split","203.0.113.0/24",mode,true,true,false);
            check(prior.canNormalizeManagedDnsPair(true)&&!prior.requiresSupportedSettingsConfirmation(false,true),
                "paired IPv4 markers normalize on capable package: "+mode);
            check(prior.requiresSupportedSettingsConfirmation(false,false)&&!prior.canNormalizeManagedDnsPair(false),
                "no normalization without native capability");
            check(prior.physicalDNSUpstream.equals("192.0.2.53")&&prior.tunnelDNSUpstream.equals("198.51.100.53")
                &&prior.directCIDRs.equals("203.0.113.0/24"),"prior egress intent remains intact");
            check(savedRoute("","",mode,true,false,false).requiresSupportedSettingsConfirmation(false,true),
                "app mark alone needs confirmation");
            check(savedRoute("","",mode,false,true,false).requiresSupportedSettingsConfirmation(false,true),
                "system mark alone needs confirmation");
            check(savedRoute("","",mode,true,true,true).requiresSupportedSettingsConfirmation(false,true),
                "IPv6 legacy owner needs confirmation");
        }
        check(savedRoute("","", "",true,true,false).requiresSupportedSettingsConfirmation(false,true),
            "pair without a managed mode needs confirmation");
        check(!savedRoute("full","",false).splitRouteSelected(),"full remains default off");
        check(savedRoute("split","",false).splitRouteSelected(),"explicit split editor choice survives reload");
        check(savedRoute("full","192.0.2.0/24",false).splitRouteSelected(),"existing effective IPv4 bypass preserved");
        RootConnectionSettings legacyRoute=savedRoute("","198.51.100.0/24",true);
        check(legacyRoute.requiresSupportedSettingsConfirmation()&&legacyRoute.splitRouteSelected()
            &&legacyRoute.directCIDRs.equals("198.51.100.0/24"),"legacy DNS needs confirmation not loss of existing route");
        check(!savedRoute("","",false).requiresSupportedSettingsConfirmation(),"plain settings need no confirmation");
        check(!legacyRoute.requiresSupportedSettingsConfirmation(false,true)&&legacyRoute.tunnelDNS,
            "supported DNS profile loads without rewriting requested mode");
        check(legacyRoute.requiresSupportedSettingsConfirmation(true,false),
            "CN address-route capability never enables managed DNS");
        check(ServerAddress.valid("192.0.2.2") && ServerAddress.valid("test.example")
            && ServerAddress.valid("2001:db8::1") && ServerAddress.valid("2001:db8::192.0.2.2"), "IPv4/domain/IPv6");
        check(ServerAddress.canonical("[2001:DB8::1]").equals("2001:DB8::1"), "editor strips IPv6 brackets");
        for (String bad : new String[]{"::ffff:192.0.2.3","::ffff:c000:203","2001:::1","fe80::1%wlan0",
            "2001:db8::1%4","1:2:3:4:5:6:7:8:9","1:2:3:4:5:6:7","192.0.02.3","https://example.com"}) {
            expectBad(() -> ServerAddress.canonical(bad));
        }
        check(RootSystemLocalDNS.allowsPlain(null,false,null),"stock unconfigured plain DNS may qualify");
        check(RootSystemLocalDNS.unsetMode("")&&RootSystemLocalDNS.unsetMode(null)&&
            !RootSystemLocalDNS.unsetMode(" ")&&!RootSystemLocalDNS.unsetMode("hostname"),
            "only null/empty user mode delegates to defaults");
        check(RootSystemLocalDNS.allowsPlain("",false,null),"both unset/empty defaults may qualify");
        check(!RootSystemLocalDNS.allowsPlain("",true,null),"empty mode never overrides LinkProperties");
        check(!RootSystemLocalDNS.allowsPlain("hostname",false,null),"strict Private DNS pending still excluded");
        check(!RootSystemLocalDNS.allowsPlain("opportunistic",true,null),"active Private DNS excluded");
        check(!RootSystemLocalDNS.allowsPlain("off",false,"dns.example"),"configured name excluded");
        check(!RootSystemLocalDNS.allowsPlain("unknown",false,null),"unknown resolver policy excluded");
        java.net.InetAddress localPrefix=java.net.InetAddress.getByAddress(new byte[]{(byte)192,(byte)168,1,13});
        java.net.InetAddress near=java.net.InetAddress.getByAddress(new byte[]{(byte)192,(byte)168,1,10});
        java.net.InetAddress other=java.net.InetAddress.getByAddress(new byte[]{(byte)192,(byte)168,1,(byte)129});
        check(RootSystemLocalDNS.sameIPv4Prefix(localPrefix,near,25)&&
            !RootSystemLocalDNS.sameIPv4Prefix(localPrefix,other,25),"non-octet subnet stays exact");
        check(RootSystemLocalDNS.sameIPv4Prefix(localPrefix,localPrefix,32)&&
            !RootSystemLocalDNS.sameIPv4Prefix(localPrefix,near,32)&&
            !RootSystemLocalDNS.sameIPv4Prefix(localPrefix,near,0),"host prefix exact, default never considered local");
        check(!RootSystemLocalDNS.sameIPv4Prefix(localPrefix,java.net.InetAddress.getByAddress(new byte[16]),24),
            "no IPv6 substitution for local IPv4 resolver");
        check(RootSystemLocalDNS.onLinkGateway(null)&&RootSystemLocalDNS.onLinkGateway(
            java.net.InetAddress.getByAddress(new byte[4]))&&!RootSystemLocalDNS.onLinkGateway(near),"routed DNS is not on-link");
        java.util.List<String> base=java.util.Collections.singletonList("--dns.direct=1.1.1.1");
        check(OriginalGoCommandArgs.withLocalSystemDNS(base,"")==base,"none adds no argv flag");
        java.util.List<String> local=OriginalGoCommandArgs.withLocalSystemDNS(base,
            "172.19.32.53,172.19.32.53");
        check(local.size()==2&&local.get(0).equals(base.get(0))&&
            local.get(1).equals("--android-system-local-dns=172.19.32.53"),"independent exact local exception");
        expectBad(()->OriginalGoCommandArgs.withLocalSystemDNS(base,"2001:db8::53"));
        expectBad(()->OriginalGoCommandArgs.withLocalSystemDNS(base,"172.19.32.53,broken"));
        expectBad(()->OriginalGoCommandArgs.withLocalSystemDNS(base,
            "172.19.32.1,172.19.32.2,172.19.32.3,172.19.32.4,172.19.32.5"));
        Properties old = profile("test.example");
        old.setProperty("physical_dns_upstream", "223.5.5.5");
        RootM0ConnectionOptions legacy = RootM0ConnectionOptions.from(old);
        check(legacy.port == 443 && legacy.outerMtu == 1350 && legacy.admissionPriority() == 0
            && legacy.admissionScheduler() == 0 && legacy.bootstrapDns.isEmpty(), "old profile defaults");
        old.setProperty("outer_mtu","1460");
        check(RootM0ConnectionOptions.from(old).outerMtu==1460,"selected previous MTU remains");
        check(PhysicalUnderlayPolicy.defaultRank(true,false,true,false,true,false)==0,"Wi-Fi first");
        check(PhysicalUnderlayPolicy.defaultRank(true,false,false,true,true,false)==2,"IPv6 Wi-Fi cannot serve IPv4 literal");
        check(PhysicalUnderlayPolicy.defaultRank(false,true,true,true,false,false)==1,"native IPv4 cellular fallback");
        check(PhysicalUnderlayPolicy.defaultRank(false,true,false,true,false,false)==1,"native IPv6 cellular DNS candidate");
        check(PhysicalUnderlayPolicy.defaultRank(false,true,true,true,false,true)==1,"native cellular IPv6 for an explicit v6 literal");
        check(PhysicalUnderlayPolicy.defaultRank(false,true,true,false,false,true)==2,"IPv4-only cellular cannot serve a v6 literal");
        check(PhysicalUnderlayPolicy.defaultRank(false,true,false,true,false,true)==1,"IPv6-only cellular can serve a v6 literal");
        Properties p = profile("[2001:db8::2]");
        p.setProperty("outer_mtu", "1279");
        expectBad(() -> RootM0ConnectionOptions.from(p));
        p.setProperty("outer_mtu", "1280");
        p.setProperty("fec_mode", "game4-fixed");
        p.setProperty("fec_profile", "6");
        p.setProperty("physical_dns_upstream", "223.5.5.5");
        RootM0ConnectionOptions.writeAdvanced(p, "[2606:4700:4700::1111]", "high", "small-strict");
        RootM0ConnectionOptions first = RootM0ConnectionOptions.from(p);
        first.writeTo(p);
        ByteArrayOutputStream io = new ByteArrayOutputStream();
        p.store(io, null);
        Properties reloaded = new Properties();
        reloaded.load(new ByteArrayInputStream(io.toByteArray()));
        RootM0ConnectionOptions second = RootM0ConnectionOptions.from(reloaded);
        check(second.peer.equals("2001:db8::2") && second.sni.equals("server.example.test")
            && second.lanes() == 4 && second.nativeMode().equals("game4")
            && second.nativeGameFec().equals("fixed6") && second.fecProfile == 6 && second.outerMtu == 1280, "payload geometry and FEC");
        check(second.admissionPriority() == 2 && second.admissionScheduler() == 1
            && second.bootstrapDns.equals("2606:4700:4700::1111"), "explicit options survive persisted reload");
        check(reloaded.getProperty("physical_dns_upstream").equals("223.5.5.5")
            && reloaded.getProperty("full-cone") == null, "leave legacy forwarding DNS and server policy independent");
        expectBad(() -> RootM0ConnectionOptions.writeAdvanced(reloaded,"dns.example","low","flow-fair"));
        expectBad(() -> RootM0ConnectionOptions.writeAdvanced(reloaded,"1.1.1.1","bad","flow-fair"));
        expectBad(() -> RootM0ConnectionOptions.writeAdvanced(reloaded,"1.1.1.1","low","bad"));
        check(RootM0ConnectionOptions.from(reloaded).admissionPriority() == 2, "no partial update on invalid input");
        for (String mode : new String[]{"normal","fec-fixed","fec-auto","game2","game4","game2-fixed","game4-fixed"}) {
            reloaded.setProperty("fec_mode", mode);
            RootM0ConnectionOptions.writeAdvanced(reloaded, "", "low", "flow-fair");
            RootM0ConnectionOptions o = RootM0ConnectionOptions.from(reloaded);
            check(o.admissionPriority() == 1 && o.admissionScheduler() == 0 && o.bootstrapDns.isEmpty(),
                "mode-independent QoS and clear DNS");
        }
        System.out.println("ROOT_M0_PROFILE_IPV6_FEC_QOS_ROUNDTRIP_PASS");
    }
}
