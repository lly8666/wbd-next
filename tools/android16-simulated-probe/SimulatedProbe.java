package org.wbdnext.rootlessprobe;

import android.content.Context;
import android.os.Build;
import android.os.Looper;
import android.os.ParcelFileDescriptor;
import android.os.Process;
import android.system.Os;
import android.system.OsConstants;
import android.system.StructPollfd;
import org.json.JSONObject;
import java.io.BufferedReader;
import java.io.FileReader;
import java.lang.reflect.*;
import java.net.NetworkInterface;
import java.security.SecureRandom;
import java.util.Arrays;
import java.util.Collection;
import java.util.concurrent.*;
import java.util.concurrent.atomic.AtomicReference;

/** Non-root shell capability diagnostic. Never changes hidden-API policy or tether entitlement. */
public final class SimulatedProbe {
    private final JSONObject out = new JSONObject();
    private String token;
    private TestUpstream upstream;
    private static final byte[] TARGET={(byte)198,51,100,2}; private static final byte[] TEST_ADDR={(byte)198,51,100,1}; private static final int PORT=34320;
    private static final String[] PERMS = {"MANAGE_TEST_NETWORKS","NETWORK_SETTINGS","TETHER_PRIVILEGED","NETWORK_STACK"};

    private void put(String k, Object v) throws Exception { out.put(k, v == null ? JSONObject.NULL : v); }
    private static Throwable cause(Throwable t) {
        while (t instanceof InvocationTargetException && ((InvocationTargetException)t).getCause()!=null) t=t.getCause();
        return t;
    }
    private static String describe(Throwable t) { t=cause(t); return t.getClass().getName()+": "+String.valueOf(t.getMessage()); }
    private static Object call(Object obj,String method,Class<?>[] types,Object... args) throws Exception {
        return obj.getClass().getMethod(method,types).invoke(obj,args);
    }
    private static String read(String file) {
        try(BufferedReader r = new BufferedReader(new FileReader(file))) {
            StringBuilder s=new StringBuilder(); String x;
            while((x=r.readLine())!=null) s.append(x).append('\n');
            return s.toString().trim();
        } catch(Exception e) {return describe(e);}
    }
    private Context shellContext() throws Exception {
        Class<?> at=Class.forName("android.app.ActivityThread");
        if(Looper.getMainLooper()==null) Looper.prepareMainLooper();
        Object thread=at.getMethod("currentActivityThread").invoke(null);
        if(thread==null) thread=at.getMethod("systemMain").invoke(null);
        Context system=(Context)at.getMethod("getSystemContext").invoke(thread);
        // Build the framework's ordinary application context for our own real package.
        // No UID, AppOps grant, hidden-api policy, entitlement, or privilege is modified.
        Context original=system.createPackageContext("com.android.shell",0);
        android.content.pm.ApplicationInfo own=system.getPackageManager().getApplicationInfo("com.android.shell",0);
        if(own.uid!=Process.myUid()) throw new SecurityException("shell package not owned by this UID");
        try {
            Class<?> compatibility=Class.forName("android.content.res.CompatibilityInfo");
            Object defaultCompatibility=compatibility.getField("DEFAULT_COMPATIBILITY_INFO").get(null);
            Object loaded=at.getMethod("getPackageInfo",android.content.pm.ApplicationInfo.class,compatibility,int.class)
                .invoke(thread,own,defaultCompatibility,0);
            Class<?> loadedApk=Class.forName("android.app.LoadedApk");
            Class<?> impl=Class.forName("android.app.ContextImpl");
            Method factory=impl.getDeclaredMethod("createAppContext",at,loadedApk);
            factory.setAccessible(true);
            Context context=(Context)factory.invoke(null,thread,loaded);
            put("context_factory","OWN_UID_APP_CONTEXT");
            return context;
        } catch(Throwable unavailable) {
            put("context_factory","ORIGINAL_DERIVED_CONTEXT");
            put("context_factory_detail",describe(unavailable));
            return original;
        }
    }
    private static boolean empty(Object o) {
        if(o instanceof Collection) return ((Collection<?>)o).isEmpty();
        return o!=null && o.getClass().isArray() && Array.getLength(o)==0;
    }

    private void run(boolean active, Context suppliedContext) throws Exception {
        put("schema",1); put("uid",Process.myUid()); put("pid",Process.myPid()); put("execution",suppliedContext==null?"SHELL_UID":"AUTHORIZED_INSTRUMENTATION");
        put("sdk",Build.VERSION.SDK_INT); put("release",Build.VERSION.RELEASE); put("type",Build.TYPE);
        put("fingerprint",Build.FINGERPRINT); put("model",Build.MODEL);
        put("selinux_context",read("/proc/self/attr/current"));
        for(String line:read("/proc/self/status").split("\n"))
            if(line.startsWith("CapEff:")||line.startsWith("CapPrm:")||line.startsWith("CapBnd:"))
                put(line.substring(0,line.indexOf(':')),line.substring(line.indexOf(':')+1).trim());
        put("mode",active?"ISOLATED_AVD_CTS_TEST_UPSTREAM":"read_only");
        if(!active || !Build.FINGERPRINT.contains("google/sdk_gphone")) {put("verdict","AVD_ONLY");return;}
        put("upstream_forwarding","NOT_TESTED"); put("wbd_transport","NOT_TESTED");
        put("dhcp_roundtrip","NOT_RUN"); put("tap","NOT_RUN"); put("virtual_tether","NOT_RUN");
        if(suppliedContext==null && Process.myUid()!=2000) {put("verdict","NOT_NONROOT_SHELL"); return;}
        if(suppliedContext!=null && Process.myUid()<10000) {put("verdict","NOT_NORMAL_APP_UID");return;}
        Context ctx;
        try {ctx=suppliedContext==null?shellContext():suppliedContext; put("context","OK");}
        catch(Throwable t) {put("context",describe(t));put("verdict","CONTEXT_UNAVAILABLE");return;}
        JSONObject p=new JSONObject();
        String pkg=ctx.getPackageName();
        put("context_package",pkg);
        String[] ownPackages=ctx.getPackageManager().getPackagesForUid(Process.myUid());
        put("uid_packages",ownPackages==null?JSONObject.NULL:new org.json.JSONArray(Arrays.asList(ownPackages)));
        String opPkg=null;
        try {opPkg=(String)Context.class.getMethod("getOpPackageName").invoke(ctx);}
        catch(Throwable t){put("op_package_error",describe(t));}
        if(opPkg==null && Build.VERSION.SDK_INT>=31)
            try {opPkg=ctx.getAttributionSource().getPackageName();}catch(Throwable t){put("attribution_error",describe(t));}
        put("op_package",opPkg);
        boolean identityMatches=ownPackages!=null&&opPkg!=null&&Arrays.asList(ownPackages).contains(opPkg);
        put("caller_attribution_matches_uid",identityMatches);
        try {
            int uid=ctx.getPackageManager().getApplicationInfo(pkg,0).uid;
            put("context_package_uid",uid);
        }catch(Throwable t){put("context_uid_error",describe(t));}
        
        for(String name:PERMS) p.put(name,ctx.checkPermission("android.permission."+name,Process.myPid(),Process.myUid())==0);
        put("permissions",p);
        if(!identityMatches){put("verdict","HARNESS_ATTRIBUTION_NOT_VERIFIED");return;}
        android.net.ConnectivityManager cm=(android.net.ConnectivityManager)ctx.getSystemService(Context.CONNECTIVITY_SERVICE);
        try {android.net.Network n=cm.getActiveNetwork();put("default_network",String.valueOf(n));put("default_link_properties",String.valueOf(cm.getLinkProperties(n)));
            put("default_capabilities",String.valueOf(cm.getNetworkCapabilities(n)));} catch(Throwable t){put("default_network_error",describe(t));}
        
        Object test=null,tether=null;
        try {test=ctx.getSystemService("test_network"); put("test_network",test!=null?"AVAILABLE":"ABSENT");}
        catch(Throwable t){put("test_network",describe(t));}
        try {tether=ctx.getSystemService("tethering");put("tethering",tether!=null?"AVAILABLE":"ABSENT");}
        catch(Throwable t){put("tethering",describe(t));}
        Method create=null, ifaceSetter=null, starter=null, stopper=null, existing=null;
        Constructor<?> builderCtor=null;
        Class<?> builder=null, req=null, cb=null;
        if(test!=null) try {create=test.getClass().getMethod("createTapInterface");put("tap_api","AVAILABLE");}
        catch(Throwable t){put("tap_api",describe(t));}
        if(tether!=null) try {
            Class<?> manager=tether.getClass();
            int virtualType=manager.getField("TETHERING_VIRTUAL").getInt(null);
            put("virtual_type",virtualType);
            builder=Class.forName("android.net.TetheringManager$TetheringRequest$Builder");
            req=Class.forName("android.net.TetheringManager$TetheringRequest");
            cb=Class.forName("android.net.TetheringManager$StartTetheringCallback");
            builderCtor=builder.getConstructor(int.class);
            ifaceSetter=builder.getMethod("setInterfaceName",String.class);
            starter=manager.getMethod("startTethering",req,Executor.class,cb);
            stopper=manager.getMethod("stopTethering",int.class);
            try {existing=manager.getMethod("getTetheredIfaces");}
            catch(NoSuchMethodException e){existing=manager.getMethod("getTetheredInterfaces");}
            if(virtualType!=7) throw new IllegalStateException("unexpected virtual tether type");
            put("virtual_api","AVAILABLE");
        }catch(Throwable t){put("virtual_api",describe(t));}
        if(!active){put("verdict","INVENTORY_ONLY");return;}
        if(create==null || !p.optBoolean("MANAGE_TEST_NETWORKS")) {put("verdict","TAP_API_OR_PERMISSION_UNAVAILABLE");return;}
        ParcelFileDescriptor fd=null; String name=null; boolean started=false;
        try {
            Object tap=create.invoke(test);
            fd=(ParcelFileDescriptor)call(tap,"getFileDescriptor",new Class<?>[]{});
            name=(String)call(tap,"getInterfaceName",new Class<?>[]{});
            put("tap_name",name);
            if(fd==null||!fd.getFileDescriptor().valid()||name==null||NetworkInterface.getByName(name)==null)
                throw new IllegalStateException("TAP FD/interface not present");
            put("tap","CREATED");
            if(ifaceSetter==null||starter==null||stopper==null||existing==null||builderCtor==null||cb==null
               ||!p.optBoolean("NETWORK_SETTINGS")||!p.optBoolean("TETHER_PRIVILEGED")){
                put("verdict","TAP_ONLY_VIRTUAL_API_OR_PERMISSION_UNAVAILABLE");return;
            }
            if(!identityMatches) {put("verdict","HARNESS_ATTRIBUTION_NOT_VERIFIED");return;}
            if(!empty(existing.invoke(tether))) {put("verdict","EXISTING_TETHERING_ACTIVE_NOT_TOUCHED");return;}
            upstream=new TestUpstream(ctx,cm,test,tether);
            upstream.setup();
            Object b=builderCtor.newInstance(7);
            ifaceSetter.invoke(b,name);
            Object request=builder.getMethod("build").invoke(b);
            CountDownLatch latch=new CountDownLatch(1);
            AtomicReference<String> result=new AtomicReference<>("NO_CALLBACK");
            Object callback=Proxy.newProxyInstance(cb.getClassLoader(),new Class<?>[]{cb},(proxy,method,args)->{
                String m=method.getName();
                if(m.equals("onTetheringStarted")){result.set("STARTED");latch.countDown();}
                else if(m.equals("onTetheringFailed")){result.set("FAILED:"+Arrays.toString(args));latch.countDown();}
                else if(m.equals("hashCode"))return System.identityHashCode(proxy);
                else if(m.equals("equals"))return proxy==args[0];
                else if(m.equals("toString"))return "WBDRootlessProbeCallback";
                return null;
            });
            // Default provisioning/entitlement checks are deliberately left in place.
            starter.invoke(tether,request,(Executor)Runnable::run,callback);
            started=true;
            latch.await(15,TimeUnit.SECONDS);
            put("virtual_tether",result.get());
            if(!"STARTED".equals(result.get())) {put("verdict","VIRTUAL_TETHER_NOT_STARTED");return;}
            if(!upstream.awaitSelected()){put("verdict","TEST_UPSTREAM_NOT_SELECTED");return;}
            Lease lease=dhcpLease(fd);
            if(lease==null){put("verdict","DHCP_LEASE_NOT_OBSERVED");return;}
            byte[] gatewayMac=arp(fd,lease);
            if(gatewayMac==null){put("verdict","LEASE_OK_GATEWAY_ARP_FAILED");return;}
            put("gateway_mac",hex(gatewayMac));
            upstream.startEcho();
            int count=udpProbe(fd,lease,gatewayMac);
            upstream.finishEcho();
            put("udp_echoes",count);
            put("upstream_forwarding",count==3?"PASS_3_TEST_TUN_UDP_ECHOES":"NOT_PROVEN");
            put("verdict",count==3?"SIMULATED_CTS_UPSTREAM_UDP_PASS":"SIMULATED_CTS_UPSTREAM_UDP_NOT_PROVEN");
        }catch(Throwable t){put("active_error",describe(t));put("verdict","ACTIVE_PROBE_FAILED");}
        finally {
            if(started)try{
                stopper.invoke(tether,7);put("stop_request","SENT");
                long end=now()+10000;boolean absent=false;
                while(now()<end){if(empty(existing.invoke(tether))){absent=true;break;}Thread.sleep(150);}
                put("stop_confirmed_no_tethered_iface",absent);Thread.sleep(1200);
                put("tap_present_after_stop_before_close",name!=null&&NetworkInterface.getByName(name)!=null);
            }
            catch(Throwable t){put("stop_request",describe(t));}
            if(upstream!=null)upstream.cleanup();
            if(fd!=null)try{fd.close();put("fd_close","OK");}
            catch(Throwable t){put("fd_close",describe(t));}
            if(name!=null){
                long end=System.nanoTime()+TimeUnit.SECONDS.toNanos(8);
                while(NetworkInterface.getByName(name)!=null && System.nanoTime()<end)Thread.sleep(100);
                put("tap_removed",NetworkInterface.getByName(name)==null);
            }
        }
    }


    // Isolated standard Ethernet/IPv4 link client. Target is AVD's own host loopback alias only.
    private static int u16(byte[] b,int o){return ((b[o]&255)<<8)|(b[o+1]&255);}
    private static void s16(byte[] b,int o,int x){b[o]=(byte)(x>>8);b[o+1]=(byte)x;}
    private static int checksum(byte[] b,int pos,int len){
        long sum=0; for(int i=0;i<len;i+=2)sum+=((b[pos+i]&255)<<8)+(i+1<len?(b[pos+i+1]&255):0);
        while((sum>>>16)!=0)sum=(sum&65535)+(sum>>>16);return (int)(~sum)&65535;
    }
    private static String ip(byte[] a){return (a[0]&255)+"."+(a[1]&255)+"."+(a[2]&255)+"."+(a[3]&255);}
    private static String hex(byte[] a){StringBuilder x=new StringBuilder();for(byte b:a)x.append(String.format("%02x",b&255));return x.toString();}
    private static byte[] at(byte[] a,int off,int count){return Arrays.copyOfRange(a,off,off+count);}
    private static boolean is(byte[] a,int off,byte[] want){return a.length>=off+want.length&&Arrays.equals(at(a,off,want.length),want);}
    private static void copy(byte[] a,byte[] b,int off){System.arraycopy(a,0,b,off,a.length);}
    private static byte[] broadcast(int n){byte[] a=new byte[n];Arrays.fill(a,(byte)255);return a;}
    private static byte[] bytes(String s){return s.getBytes(java.nio.charset.StandardCharsets.US_ASCII);}
    private static long now(){return System.nanoTime()/1000000;}
    private static byte[] readFrame(ParcelFileDescriptor fd,int ms)throws Exception{
        StructPollfd p=new StructPollfd();p.fd=fd.getFileDescriptor();p.events=(short)OsConstants.POLLIN;
        if(Os.poll(new StructPollfd[]{p},ms)<=0||(p.revents&OsConstants.POLLIN)==0)return null;
        byte[] b=new byte[4096];int n=Os.read(fd.getFileDescriptor(),b,0,b.length);return n>0?at(b,0,n):null;
    }
    private static void send(ParcelFileDescriptor fd,byte[] b)throws Exception{if(Os.write(fd.getFileDescriptor(),b,0,b.length)!=b.length)throw new IllegalStateException("short TAP write");}
    private static byte[] udp(byte[] srcMac,byte[] dstMac,byte[] src,byte[] dst,int sport,int dport,byte[] payload){
        byte[] b=new byte[42+payload.length];copy(dstMac,b,0);copy(srcMac,b,6);s16(b,12,0x0800);
        b[14]=0x45;s16(b,16,b.length-14);b[22]=64;b[23]=17;copy(src,b,26);copy(dst,b,30);s16(b,24,checksum(b,14,20));
        s16(b,34,sport);s16(b,36,dport);s16(b,38,payload.length+8);copy(payload,b,42);return b;
    }
    private static int udpOffset(byte[] b){
        if(b==null||b.length<42||u16(b,12)!=0x0800||(b[14]>>>4&15)!=4||(b[23]&255)!=17)return -1;
        int h=(b[14]&15)*4;int u=14+h;
        if(h<20||b.length<u+8)return -1;
        int n=u16(b,u+4);return n>=8&&u+n<=b.length?u:-1;
    }
    private static final class Lease {byte[] mac,xid,addr,server,router,mask;}
    private static byte[] dhcpRequest(Lease l,int type){
        byte[] p=new byte[300];p[0]=1;p[1]=1;p[2]=6;copy(l.xid,p,4);s16(p,10,0x8000);copy(l.mac,p,28);
        p[236]=99;p[237]=(byte)130;p[238]=83;p[239]=99;
        int i=240;p[i++]=53;p[i++]=1;p[i++]=(byte)type;
        p[i++]=61;p[i++]=7;p[i++]=1;copy(l.mac,p,i);i+=6;
        if(type==3){p[i++]=50;p[i++]=4;copy(l.addr,p,i);i+=4;p[i++]=54;p[i++]=4;copy(l.server,p,i);i+=4;}
        p[i++]=55;p[i++]=4;p[i++]=1;p[i++]=3;p[i++]=6;p[i++]=51;p[i++]=(byte)255;
        return udp(l.mac,broadcast(6),new byte[4],broadcast(4),68,67,p);
    }
    private static java.util.Map<Integer,byte[]> options(byte[] p,int d,int end){
        java.util.Map<Integer,byte[]> m=new java.util.HashMap<>();
        for(int i=d+240;i<end;){int c=p[i++]&255;if(c==255)break;if(c==0)continue;if(i>=end)break;
            int n=p[i++]&255;if(i+n>end)break;m.put(c,at(p,i,n));i+=n;}
        return m;
    }
    private static byte[] opt4(java.util.Map<Integer,byte[]> m,int c){byte[] a=m.get(c);return a!=null&&a.length>=4?at(a,0,4):null;}
    private boolean dhcpStage(ParcelFileDescriptor fd,Lease l,int request,int expected)throws Exception{
        long finish=now()+18000,next=0;
        while(now()<finish){
            if(now()>=next){send(fd,dhcpRequest(l,request));next=now()+2000;}
            byte[] b=readFrame(fd,350);int u=udpOffset(b);if(u<0)continue;
            int d=u+8,e=u+u16(b,u+4);
            if(e<d+240||u16(b,u)!=67||u16(b,u+2)!=68||b[d]!=2||!is(b,d+4,l.xid)||!is(b,d+28,l.mac)
                ||u16(b,d+236)!=0x6382||u16(b,d+238)!=0x5363)continue;
            java.util.Map<Integer,byte[]> m=options(b,d,e);byte[] t=m.get(53);
            if(t==null||t.length!=1)continue;
            if((t[0]&255)==6){put("dhcp_nak",true);return false;}
            if((t[0]&255)!=expected)continue;
            byte[] yi=at(b,d+16,4),server=opt4(m,54),router=opt4(m,3),mask=opt4(m,1);
            if(Arrays.equals(yi,new byte[4])||server==null)continue;
            if(expected==2){l.addr=yi;l.server=server;l.router=router;l.mask=mask;put("dhcp_offer",ip(yi));return true;}
            if(!Arrays.equals(yi,l.addr)||!Arrays.equals(server,l.server))continue;
            if(router!=null)l.router=router;if(mask!=null)l.mask=mask;
            put("dhcp_ack",ip(yi));byte[] seconds=m.get(51);
            if(seconds!=null&&seconds.length==4)put("lease_seconds",java.nio.ByteBuffer.wrap(seconds).getInt()&0xffffffffL);
            return true;
        }return false;
    }
    private Lease dhcpLease(ParcelFileDescriptor fd)throws Exception{
        Lease l=new Lease();l.mac=new byte[6];l.xid=new byte[4];SecureRandom r=new SecureRandom();r.nextBytes(l.mac);r.nextBytes(l.xid);
        l.mac[0]=(byte)((l.mac[0]&0xfc)|2);put("client_mac",hex(l.mac));put("dhcp_xid",hex(l.xid));
        if(!dhcpStage(fd,l,1,2)){put("dhcp_roundtrip","NO_MATCHED_OFFER");return null;}
        if(!dhcpStage(fd,l,3,5)){put("dhcp_roundtrip","OFFER_BUT_NO_MATCHED_ACK");return null;}
        put("dhcp_roundtrip","PASS_DORA_MATCHED_ACK");put("lease_address",ip(l.addr));put("dhcp_server",ip(l.server));
        put("router",l.router==null?null:ip(l.router));put("subnet_mask",l.mask==null?null:ip(l.mask));
        if(l.router==null||l.mask==null)return null;return l;
    }
    private static byte[] arpPacket(Lease l,byte[] dstMac,byte[] targetMac,byte[] targetIp,int op){
        byte[] b=new byte[42];copy(dstMac,b,0);copy(l.mac,b,6);s16(b,12,0x0806);s16(b,14,1);s16(b,16,0x0800);b[18]=6;b[19]=4;s16(b,20,op);
        copy(l.mac,b,22);copy(l.addr,b,28);copy(targetMac,b,32);copy(targetIp,b,38);return b;
    }
    private static boolean validArp(byte[] b){return b!=null&&b.length>=42&&u16(b,12)==0x0806&&u16(b,14)==1&&u16(b,16)==0x0800&&b[18]==6&&b[19]==4;}
    private static void answerArp(ParcelFileDescriptor fd,Lease l,byte[] b)throws Exception{
        if(validArp(b)&&u16(b,20)==1&&is(b,38,l.addr))send(fd,arpPacket(l,at(b,22,6),at(b,22,6),at(b,28,4),2));
    }
    private byte[] arp(ParcelFileDescriptor fd,Lease l)throws Exception{
        long finish=now()+10000,next=0;
        while(now()<finish){if(now()>=next){send(fd,arpPacket(l,broadcast(6),new byte[6],l.router,1));next=now()+1000;}
            byte[] b=readFrame(fd,350);answerArp(fd,l,b);
            if(validArp(b)&&u16(b,20)==2&&is(b,28,l.router)&&is(b,38,l.addr)&&is(b,32,l.mac))return at(b,22,6);
        }return null;
    }

    // AOSP TestNetworkTracker-style synthetic upstream; fresh Google Play emulator only.
    // Explicitly requested test transport and wait for exact tethering upstream callback.
    // No internet, no production device, and no direct system route modification.
    private final class TestUpstream {
        final Context ctx;final android.net.ConnectivityManager cm;final Object test,tether;
        ParcelFileDescriptor tun;String name;android.net.Network network;android.net.ConnectivityManager.NetworkCallback cb;
        final android.os.Binder owner=new android.os.Binder();
        final AtomicReference<android.net.Network> observed=new AtomicReference<>();
        boolean preferred=false,cbRegistered=false;Object event;Class<?> eventType;Thread echoThread;
        final java.util.concurrent.atomic.AtomicBoolean echoStop=new java.util.concurrent.atomic.AtomicBoolean();
        final org.json.JSONArray receipts=new org.json.JSONArray();
        TestUpstream(Context c,android.net.ConnectivityManager cm,Object test,Object tether){ctx=c;this.cm=cm;this.test=test;this.tether=tether;}
        void setup()throws Exception {
            // Fresh AVD must have no preexisting test network; use permission-checked CTS APIs.
            int transport=android.net.NetworkCapabilities.class.getField("TRANSPORT_TEST").getInt(null);
            for(android.net.Network n:cm.getAllNetworks()){
                android.net.NetworkCapabilities cap=cm.getNetworkCapabilities(n);
                if(cap!=null&&cap.hasTransport(transport))throw new IllegalStateException("existing test network not touched");
            }
            android.net.LinkAddress addr=android.net.LinkAddress.class.getConstructor(String.class).newInstance("198.51.100.1/24");
            java.util.List<android.net.LinkAddress> addrs=java.util.Collections.singletonList(addr);
            Object iface;
            try {iface=test.getClass().getMethod("createTunInterface",Collection.class).invoke(test,addrs);put("test_tun_api","COLLECTION");}
            catch(NoSuchMethodException e){iface=test.getClass().getMethod("createTunInterface",android.net.LinkAddress[].class).invoke(test,(Object)new android.net.LinkAddress[]{addr});put("test_tun_api","ARRAY");}
            tun=(ParcelFileDescriptor)call(iface,"getFileDescriptor",new Class<?>[]{});
            name=(String)call(iface,"getInterfaceName",new Class<?>[]{});
            put("upstream_test_iface",name);put("upstream_test_addr","198.51.100.1/24");
            android.net.LinkProperties lp=new android.net.LinkProperties();
            lp.getClass().getMethod("setInterfaceName",String.class).invoke(lp,name);
            lp.getClass().getMethod("setLinkAddresses",Collection.class).invoke(lp,addrs);
            Class<?> specClass=Class.forName("android.net.TestNetworkSpecifier");
            android.net.NetworkSpecifier spec=(android.net.NetworkSpecifier)specClass.getConstructor(String.class).newInstance(name);
            android.net.NetworkRequest request=new android.net.NetworkRequest.Builder().addTransportType(transport)
                .removeCapability(android.net.NetworkCapabilities.NET_CAPABILITY_NOT_VPN)
                .removeCapability(android.net.NetworkCapabilities.NET_CAPABILITY_TRUSTED)
                .setNetworkSpecifier(spec).build();
            CompletableFuture<android.net.Network> ready=new CompletableFuture<>();
            cb=new android.net.ConnectivityManager.NetworkCallback(){@Override public void onAvailable(android.net.Network n){ready.complete(n);}};
            cm.requestNetwork(request,cb);cbRegistered=true;
            test.getClass().getMethod("setupTestNetwork",android.net.LinkProperties.class,boolean.class,android.os.IBinder.class)
                .invoke(test,lp,true,owner);
            network=ready.get(30,TimeUnit.SECONDS);
            put("upstream_test_network",network.toString());put("upstream_test_link_properties",cm.getLinkProperties(network).toString());
            tether.getClass().getMethod("setPreferTestNetworks",boolean.class).invoke(tether,true);preferred=true;
            eventType=Class.forName("android.net.TetheringManager$TetheringEventCallback");
            event=Proxy.newProxyInstance(eventType.getClassLoader(),new Class<?>[]{eventType},(o,m,args)->{
                String n=m.getName();
                if(n.equals("onUpstreamChanged")){observed.set((android.net.Network)args[0]);}
                else if(n.equals("hashCode"))return System.identityHashCode(o);
                else if(n.equals("equals"))return o==args[0];
                else if(n.equals("toString"))return "H3420TestUpstream";
                return null;
            });
            tether.getClass().getMethod("registerTetheringEventCallback",Executor.class,eventType).invoke(tether,(Executor)Runnable::run,event);
        }
        boolean selected(){return network!=null&&network.equals(observed.get());}
        boolean awaitSelected()throws Exception{
            long end=now()+25000;
            while(now()<end&&!selected())Thread.sleep(100);
            put("tethering_upstream_callback",String.valueOf(observed.get()));put("exact_test_upstream_selected",selected());return selected();
        }
        void startEcho(){
            echoThread=new Thread(()->{
                try{
                    while(!echoStop.get()){
                        byte[] b=readFrame(tun,300);if(b==null||b.length<28||(b[0]>>>4&15)!=4||(b[9]&255)!=17)continue;
                        int u=(b[0]&15)*4;if(u<20||u+8>b.length||u16(b,u+2)!=PORT||!is(b,16,TARGET)||!is(b,12,TEST_ADDR))continue;
                        int len=u16(b,u+4);if(len<8||u+len>b.length)continue;
                        byte[] payload=at(b,u+8,len-8);String p=new String(payload,java.nio.charset.StandardCharsets.US_ASCII);
                        boolean valid=false;
                        for(int i=0;i<3;i++)if(p.equals("h3420/"+token+"/"+i))valid=true;
                        if(!valid)continue;
                        byte[] src=at(b,12,4);int sport=u16(b,u);byte[] response=udp(new byte[6],new byte[6],TARGET,src,PORT,sport,bytes("reply/"+p));
                        send(tun,at(response,14,response.length-14));
                        JSONObject receipt=new JSONObject();receipt.put("payload",p);receipt.put("src",ip(src));receipt.put("src_port",sport);receipt.put("dst",ip(TARGET));receipt.put("dst_port",PORT);receipt.put("ttl",b[8]&255);receipt.put("reply",true);
                        synchronized(receipts){receipts.put(receipt);}
                    }
                }catch(Throwable t){try{put("test_endpoint_error",describe(t));}catch(Exception ignored){}}
            },"test-tun-echo");echoThread.start();
        }
        void finishEcho()throws Exception{echoStop.set(true);if(echoThread!=null)echoThread.join(1500);synchronized(receipts){put("test_tun_receipts",receipts);}}
        void cleanup()throws Exception{
            finishEcho();
            if(event!=null)try{tether.getClass().getMethod("unregisterTetheringEventCallback",eventType).invoke(tether,event);}catch(Throwable x){put("event_unregister_error",describe(x));}
            if(preferred)try{tether.getClass().getMethod("setPreferTestNetworks",boolean.class).invoke(tether,false);put("test_preference_restored",true);}catch(Throwable t){put("test_preference_restore_error",describe(t));}
            if(cbRegistered)try{cm.unregisterNetworkCallback(cb);}catch(Throwable x){put("test_unregister_error",describe(x));}
            if(network!=null)try{test.getClass().getMethod("teardownTestNetwork",android.net.Network.class).invoke(test,network);put("test_network_teardown","SENT");}catch(Throwable t){put("test_network_teardown_error",describe(t));}
            if(tun!=null)try{tun.close();put("test_tun_close","OK");}catch(Throwable t){put("test_tun_close_error",describe(t));}
            if(name!=null){long end=now()+8000;while(NetworkInterface.getByName(name)!=null&&now()<end)Thread.sleep(100);put("test_tun_removed",NetworkInterface.getByName(name)==null);}
        }
    }
    private int udpProbe(ParcelFileDescriptor fd,Lease l,byte[] gw)throws Exception{
        int sport=38320,count=0;org.json.JSONArray received=new org.json.JSONArray();put("udp_target",ip(TARGET)+":"+PORT);put("udp_client_port",sport);
        for(int i=0;i<3;i++){
            byte[] p=bytes("h3420/"+token+"/"+i),want=bytes("reply/h3420/"+token+"/"+i);
            long finish=now()+5000,next=0;
            while(now()<finish){
                if(!upstream.selected())throw new IllegalStateException("test upstream lost; no new send");
                if(now()>=next){send(fd,udp(l.mac,gw,l.addr,TARGET,sport,PORT,p));next=now()+1200;}
                byte[] b=readFrame(fd,350);answerArp(fd,l,b);int u=udpOffset(b);if(u<0)continue;
                if(!is(b,26,TARGET)||!is(b,30,l.addr)||u16(b,u)!=PORT||u16(b,u+2)!=sport)continue;
                if(!Arrays.equals(at(b,u+8,u16(b,u+4)-8),want))continue;
                received.put(i);count++;break;
            }
        }
        put("udp_reply_ids",received);return count;
    }
    static JSONObject report(String token) {
        SimulatedProbe p=new SimulatedProbe();
        try{if(!token.matches("[0-9a-f]{32}"))throw new IllegalArgumentException("runner nonce required");p.token=token;p.run(true,null);}
        catch(Throwable t){try{p.put("fatal",describe(t));p.put("verdict","PROBE_ERROR");}catch(Exception ignored){}}
        return p.out;
    }
    public static void main(String[] args) {
        System.out.println("H3420_SIM_JSON="+report(args.length==1?args[0]:"").toString());System.out.flush();
        System.exit(0);
    }
}
