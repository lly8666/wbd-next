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
public final class Probe {
    private final JSONObject out = new JSONObject();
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
        put("mode",active?"isolated_active":"read_only");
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
            boolean connected=dhcp(fd);
            put("dhcp_roundtrip",connected?"PASS_MATCHED_OFFER":"NOT_OBSERVED");
            put("verdict",connected?"LOCAL_VIRTUAL_LINK_PASS_UPSTREAM_UNTESTED":"VIRTUAL_STARTED_LOCAL_ROUNDTRIP_NOT_OBSERVED");
        }catch(Throwable t){put("active_error",describe(t));put("verdict","ACTIVE_PROBE_FAILED");}
        finally {
            if(started)try{stopper.invoke(tether,7);put("stop_request","SENT");}
            catch(Throwable t){put("stop_request",describe(t));}
            if(fd!=null)try{fd.close();put("fd_close","OK");}
            catch(Throwable t){put("fd_close",describe(t));}
            if(name!=null){
                long end=System.nanoTime()+TimeUnit.SECONDS.toNanos(8);
                while(NetworkInterface.getByName(name)!=null && System.nanoTime()<end)Thread.sleep(100);
                put("tap_removed",NetworkInterface.getByName(name)==null);
            }
        }
    }

    // Standard DHCP on a private, system-created test link; no public hosts or WBD traffic.
    private static int u16(byte[] b,int o){return ((b[o]&255)<<8)|(b[o+1]&255);}
    private static void s16(byte[] b,int o,int x){b[o]=(byte)(x>>8);b[o+1]=(byte)x;}
    private static int checksum(byte[] b,int pos,int len){
        long sum=0;for(int i=0;i<len;i+=2)sum+=((b[pos+i]&255)<<8)+(i+1<len?(b[pos+i+1]&255):0);
        while((sum>>>16)!=0)sum=(sum&65535)+(sum>>>16);
        return (int)(~sum)&65535;
    }
    static boolean dhcp(ParcelFileDescriptor fd)throws Exception{
        byte[] mac=new byte[6], xid=new byte[4];SecureRandom rand=new SecureRandom();rand.nextBytes(mac);rand.nextBytes(xid);
        mac[0]=(byte)((mac[0]&0xfc)|2);
        byte[] b=new byte[14+20+8+300];
        Arrays.fill(b,0,6,(byte)255);System.arraycopy(mac,0,b,6,6);s16(b,12,0x0800);
        int ip=14,udp=34,d=42;b[ip]=0x45;s16(b,ip+2,b.length-14);b[ip+8]=64;b[ip+9]=17;
        Arrays.fill(b,ip+16,ip+20,(byte)255);s16(b,ip+10,checksum(b,ip,20));
        s16(b,udp,68);s16(b,udp+2,67);s16(b,udp+4,b.length-udp);
        b[d]=1;b[d+1]=1;b[d+2]=6;System.arraycopy(xid,0,b,d+4,4);s16(b,d+10,0x8000);System.arraycopy(mac,0,b,d+28,6);
        b[d+236]=99;b[d+237]=(byte)130;b[d+238]=83;b[d+239]=99;
        b[d+240]=53;b[d+241]=1;b[d+242]=1;b[d+243]=(byte)255;
        byte[] rx=new byte[4096];StructPollfd poll=new StructPollfd();poll.fd=fd.getFileDescriptor();poll.events=(short)OsConstants.POLLIN;
        long end=System.nanoTime()+TimeUnit.SECONDS.toNanos(12),next=0;
        while(System.nanoTime()<end){
            if(System.nanoTime()>=next){Os.write(fd.getFileDescriptor(),b,0,b.length);next=System.nanoTime()+TimeUnit.SECONDS.toNanos(2);}
            poll.revents=0;if(Os.poll(new StructPollfd[]{poll},400)<=0)continue;
            if((poll.revents&OsConstants.POLLIN)==0)continue;
            int n=Os.read(fd.getFileDescriptor(),rx,0,rx.length);
            if(n<42+240||u16(rx,12)!=0x0800||(rx[23]&255)!=17)continue;
            int u=14+4*(rx[14]&15),r=u+8;
            if(r<42||n<r+240||u16(rx,u)!=67||u16(rx,u+2)!=68||rx[r]!=2)continue;
            if(!Arrays.equals(xid,Arrays.copyOfRange(rx,r+4,r+8))||!Arrays.equals(mac,Arrays.copyOfRange(rx,r+28,r+34)))continue;
            if(u16(rx,r+236)!=0x6382||u16(rx,r+238)!=0x5363)continue;
            for(int i=r+240;i<n;){int code=rx[i++]&255;if(code==255)break;if(code==0)continue;
                if(i>=n)break;int size=rx[i++]&255;if(i+size>n)break;
                if(code==53&&size==1&&(rx[i]&255)==2)return true;i+=size;
            }
        }
        return false;
    }

    /** Isolated, consented local TAP lease. No forwarding test or general network proxy. */
    static final class TapSession {
        private final Probe p=new Probe();
        private ParcelFileDescriptor fd;
        private String name;
        private Object tether;
        private Method stopper;
        private boolean requested;
        ParcelFileDescriptor open() throws Exception {
            p.put("shell_uid",Process.myUid());
            p.put("shell_pid",Process.myPid());
            p.put("shell_selinux",read("/proc/self/attr/current"));
            if(Process.myUid()!=2000)throw new SecurityException("not authorized ADB shell");
            Context ctx=p.shellContext();
            String op=(String)Context.class.getMethod("getOpPackageName").invoke(ctx);
            String[] own=ctx.getPackageManager().getPackagesForUid(Process.myUid());
            if(own==null||!Arrays.asList(own).contains(op))throw new SecurityException("unexpected attribution");
            p.put("op_package",op);
            Object test=ctx.getSystemService("test_network");
            tether=ctx.getSystemService("tethering");
            if(test==null||tether==null)throw new IllegalStateException("services unavailable");
            Class<?> tc=tether.getClass();
            int type=tc.getField("TETHERING_VIRTUAL").getInt(null);
            if(type!=7)throw new IllegalStateException("unexpected virtual type");
            Method existing;
            try{existing=tc.getMethod("getTetheredIfaces");}
            catch(NoSuchMethodException e){existing=tc.getMethod("getTetheredInterfaces");}
            if(!empty(existing.invoke(tether)))throw new IllegalStateException("existing tethering not touched");
            Class<?> builder=Class.forName("android.net.TetheringManager$TetheringRequest$Builder");
            Class<?> req=Class.forName("android.net.TetheringManager$TetheringRequest");
            Class<?> cb=Class.forName("android.net.TetheringManager$StartTetheringCallback");
            Method start=tc.getMethod("startTethering",req,Executor.class,cb);
            stopper=tc.getMethod("stopTethering",int.class);
            Object tap=test.getClass().getMethod("createTapInterface").invoke(test);
            fd=(ParcelFileDescriptor)call(tap,"getFileDescriptor",new Class<?>[]{});
            name=(String)call(tap,"getInterfaceName",new Class<?>[]{});
            p.put("tap_name",name);
            if(fd==null||!fd.getFileDescriptor().valid()||name==null||NetworkInterface.getByName(name)==null)
                throw new IllegalStateException("missing owned TAP");
            p.put("tap","CREATED");
            Object b=builder.getConstructor(int.class).newInstance(type);
            builder.getMethod("setInterfaceName",String.class).invoke(b,name);
            Object request=builder.getMethod("build").invoke(b);
            CountDownLatch latch=new CountDownLatch(1);
            AtomicReference<String> result=new AtomicReference<>("NO_CALLBACK");
            Object callback=Proxy.newProxyInstance(cb.getClassLoader(),new Class<?>[]{cb},(proxy,method,args)->{
                String m=method.getName();
                if(m.equals("onTetheringStarted")){result.set("STARTED");latch.countDown();}
                else if(m.equals("onTetheringFailed")){result.set("FAILED:"+Arrays.toString(args));latch.countDown();}
                else if(m.equals("hashCode"))return System.identityHashCode(proxy);
                else if(m.equals("equals"))return proxy==args[0];
                else if(m.equals("toString"))return "WBD3421Callback";
                return null;
            });
            start.invoke(tether,request,(Executor)Runnable::run,callback);
            requested=true;
            latch.await(15,TimeUnit.SECONDS);
            p.put("virtual_tether",result.get());
            if(!"STARTED".equals(result.get()))throw new IllegalStateException("virtual tether did not start");
            ParcelFileDescriptor transfer=ParcelFileDescriptor.dup(fd.getFileDescriptor());
            p.put("shell_dup","OK");
            return transfer;
        }
        void error(Throwable t){try{p.put("shell_error",describe(t));}catch(Exception ignored){}}
        String close() {
            try {
                if(requested){try{stopper.invoke(tether,7);p.put("stop_request","SENT");}
                    catch(Throwable t){p.put("stop_request",describe(t));}requested=false;}
                if(fd!=null){try{fd.close();p.put("shell_fd_close","OK");}
                    catch(Throwable t){p.put("shell_fd_close",describe(t));}fd=null;}
                if(name!=null){
                    long end=System.nanoTime()+TimeUnit.SECONDS.toNanos(8);
                    while(NetworkInterface.getByName(name)!=null&&System.nanoTime()<end)Thread.sleep(100);
                    p.put("tap_removed",NetworkInterface.getByName(name)==null);
                }
            }catch(Throwable t){error(t);}
            return p.out.toString();
        }
        String info(){return p.out.toString();}
    }

    static JSONObject report(boolean active, Context context) {
        Probe p=new Probe();
        try{p.run(active,context);}
        catch(Throwable t){try{p.put("fatal",describe(t));p.put("verdict","PROBE_ERROR");}catch(Exception ignored){}}
        return p.out;
    }
    public static void main(String[] args) {
        System.out.println("WBD_ROOTLESS_PROBE_JSON="+report(args.length==1&&"--active".equals(args[0]),null).toString());System.out.flush();
        System.exit(0);
    }
}
