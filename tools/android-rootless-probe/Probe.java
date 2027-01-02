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
    private java.util.concurrent.atomic.AtomicBoolean cancel=new java.util.concurrent.atomic.AtomicBoolean();
    private static final String[] PERMS = {"MANAGE_TEST_NETWORKS","NETWORK_SETTINGS","TETHER_PRIVILEGED","NETWORK_STACK","CONNECTIVITY_INTERNAL","MAINLINE_NETWORK_STACK"};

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
    Context shellContext() throws Exception {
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


    // H3430: inventory only for historical system services. Do not invoke NMS
    // mutators or reserve Ethernet; the legacy test flag is global, not owned.
    JSONObject legacyInventory(Context ctx, JSONObject permissions) throws Exception {
        JSONObject j=new JSONObject();
        j.put("scope","READ_ONLY");j.put("active_probe","NOT_RUN");
        j.put("nms_policy",Build.VERSION.SDK_INT==29?"API29_LEGACY_GLOBAL_NO_OWNER":
            Build.VERSION.SDK_INT>=35?"NMS_TETHER_OPERATIONS_UNSUPPORTED_V_PLUS":"NETWORK_STACK_ONLY");
        j.put("feature_ethernet",ctx.getPackageManager().hasSystemFeature("android.hardware.ethernet"));
        j.put("feature_usb_host",ctx.getPackageManager().hasSystemFeature("android.hardware.usb.host"));
        try {
            Class<?> sm=Class.forName("android.os.ServiceManager");
            Method check=sm.getMethod("checkService",String.class);
            j.put("nms_service",check.invoke(null,"network_management")!=null?"AVAILABLE":"ABSENT");
            j.put("netd_service",check.invoke(null,"netd")!=null?"AVAILABLE":"ABSENT");
            Class<?> nms=Class.forName("android.os.INetworkManagementService");
            boolean present=false;
            for(Method m:nms.getMethods())if(m.getName().equals("startTethering"))present=true;
            j.put("nms_legacy_method_present",present);
        } catch(Throwable t){j.put("nms_inventory_error",describe(t));}
        Object eth=null;
        try {eth=ctx.getSystemService("ethernet");j.put("ethernet_service",eth!=null?"AVAILABLE":"ABSENT");}
        catch(Throwable t){j.put("ethernet_service",describe(t));}
        if(eth!=null) {
            try{
                eth.getClass().getMethod("setIncludeTestInterfaces",boolean.class);
                Class<?> cb=Class.forName("android.net.EthernetManager$TetheredInterfaceCallback");
                eth.getClass().getMethod("requestTetheredInterface",Executor.class,cb);
                j.put("ethernet_test_api","AVAILABLE");
            }catch(Throwable t){j.put("ethernet_test_api",describe(t));}
            try{
                Object ifaces=eth.getClass().getMethod("getAvailableInterfaces").invoke(eth);
                org.json.JSONArray list=new org.json.JSONArray();
                if(ifaces instanceof Collection)for(Object x:(Collection<?>)ifaces)list.put(String.valueOf(x));
                else if(ifaces!=null&&ifaces.getClass().isArray())for(int i=0;i<Array.getLength(ifaces);i++)list.put(String.valueOf(Array.get(ifaces,i)));
                else throw new IllegalStateException("Unknown inventory result");
                j.put("ethernet_interfaces",list);
            }catch(Throwable t){j.put("ethernet_interfaces_error",describe(t));}
        }
        try{
            Object tether=ctx.getSystemService("tethering");
            if(tether!=null){
                int type=tether.getClass().getField("TETHERING_ETHERNET").getInt(null);
                Class<?> b=Class.forName("android.net.TetheringManager$TetheringRequest$Builder");
                Class<?> req=Class.forName("android.net.TetheringManager$TetheringRequest");
                Class<?> cb=Class.forName("android.net.TetheringManager$StartTetheringCallback");
                b.getConstructor(int.class);tether.getClass().getMethod("startTethering",req,Executor.class,cb);
                tether.getClass().getMethod("stopTethering",int.class);
                j.put("ethernet_type",type);
                j.put("ethernet_tether_api",type==5?"AVAILABLE":"UNEXPECTED_TYPE");
            }
        }catch(Throwable t){j.put("ethernet_tether_api",describe(t));}

        if(eth!=null){
            try {
                Object filtered=eth.getClass().getMethod("getInterfaceList").invoke(eth);
                if(!(filtered instanceof Collection))throw new IllegalStateException("Unknown interface list type");
                j.put("ethernet_filtered_kernel_interfaces",new org.json.JSONArray((Collection<?>)filtered));
                j.put("ethernet_filter_flag_observation","NO_OWN_TEST_TAP_FLAG_UNKNOWN");
            }catch(Throwable t){j.put("ethernet_filtered_kernel_interfaces_error",describe(t));}
        }
        if(eth!=null) {
            // Read-only framework diagnostics. The 14+ tracker deliberately no
            // longer exposes the include-test flag in this dump.
            java.lang.Process dump=null;
            try {
                dump=new ProcessBuilder("dumpsys","-t","2","ethernet").redirectErrorStream(true).start();
                String filter=null,owner=null,mode=null,requests=null;
                boolean existingTestData=false;int size=0;
                java.util.TreeSet<String> testNames=new java.util.TreeSet<>();
                try(BufferedReader br=new BufferedReader(new java.io.InputStreamReader(dump.getInputStream()))) {
                    String line;
                    while((line=br.readLine())!=null) {
                        size+=line.length();
                        if(size>128*1024)throw new java.io.IOException("Ethernet dump too large");
                        String v=line.trim();
                        if(v.contains("testtap")&&!v.startsWith("Ethernet interface name filter:")){
                            existingTestData=true;
                            java.util.regex.Matcher names=java.util.regex.Pattern.compile("\\btesttap\\d+\\b").matcher(v);
                            while(names.find())testNames.add(names.group());
                        }
                        if(v.startsWith("Ethernet interface name filter:"))filter=v.substring(v.indexOf(':')+1).trim();
                        if(v.startsWith("Default interface:")||v.startsWith("Interface used for tethering:"))owner=v.substring(v.indexOf(':')+1).trim();
                        if(v.startsWith("Default interface mode:")||v.startsWith("Tethering interface mode:"))mode=v.substring(v.indexOf(':')+1).trim();
                        if(v.startsWith("Tethered interface requests:"))requests=v.substring(v.indexOf(':')+1).trim();
                    }
                }
                if(!dump.waitFor(3,TimeUnit.SECONDS)||dump.exitValue()!=0)throw new java.io.IOException("Ethernet dump unavailable");
                j.put("dump_filter",filter==null?JSONObject.NULL:filter);
                j.put("dump_owner",owner==null?JSONObject.NULL:owner);
                j.put("dump_mode",mode==null?JSONObject.NULL:mode);
                j.put("dump_requests",requests==null?JSONObject.NULL:requests);
                j.put("dump_existing_test_data",existingTestData);
                j.put("dump_test_names",new org.json.JSONArray(testNames));
                String matchState="UNKNOWN";
                org.json.JSONArray physical=new org.json.JSONArray(), tests=new org.json.JSONArray();
                if(filter!=null&&!filter.isEmpty()){
                    java.util.regex.Pattern pattern=java.util.regex.Pattern.compile(filter);
                    java.util.Enumeration<NetworkInterface> nets=NetworkInterface.getNetworkInterfaces();
                    if(nets!=null)while(nets.hasMoreElements()){
                        String n=nets.nextElement().getName();
                        if(n.startsWith("testtap"))tests.put(n);
                        else if(pattern.matcher(n).matches())physical.put(n);
                    }
                    if(Build.VERSION.SDK_INT>=30&&Build.VERSION.SDK_INT<=33)
                        matchState=pattern.matcher("testtap0").matches()?"MATCHES_TEST_TAP":"DOES_NOT_MATCH_TEST_TAP";
                }
                j.put("dump_filter_test_match",matchState);
                j.put("matching_non_test_interfaces",physical);
                j.put("existing_test_interfaces",tests);
                j.put("legacy_empty_baseline_observed",Build.VERSION.SDK_INT>=30&&Build.VERSION.SDK_INT<=33
                    &&"DOES_NOT_MATCH_TEST_TAP".equals(matchState)&&"null".equals(owner)&&("1".equals(mode)||"CLIENT".equals(mode))&&"0".equals(requests)
                    &&!existingTestData&&physical.length()==0&&tests.length()==0);
            }catch(Throwable t){j.put("ethernet_dump_error",describe(t));}
            finally{if(dump!=null)dump.destroy();}
        }

        boolean candidate=Build.VERSION.SDK_INT>=30&&"AVAILABLE".equals(j.optString("ethernet_test_api"))
            &&"AVAILABLE".equals(j.optString("ethernet_tether_api"))
            &&permissions.optBoolean("MANAGE_TEST_NETWORKS")&&permissions.optBoolean("NETWORK_SETTINGS")
            &&permissions.optBoolean("TETHER_PRIVILEGED");
        j.put("legacy_candidate",candidate);
        j.put("legacy_verdict",Build.VERSION.SDK_INT==29?"NO_VERIFIED_MANAGED_LEGACY_PATH":
            candidate?"CANDIDATE_ISOLATED_FIXTURE_REQUIRED":"LEGACY_API_OR_PERMISSION_UNAVAILABLE");
        return j;
    }

    private void run(boolean active, Context suppliedContext) throws Exception {
        put("schema",2); put("uid",Process.myUid()); put("pid",Process.myPid()); put("execution",suppliedContext==null?"SHELL_UID":"AUTHORIZED_INSTRUMENTATION");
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
        JSONObject legacy=legacyInventory(ctx,p); put("legacy",legacy);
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
        if(cancel.get()){put("verdict","CANCELLED_BEFORE_ACTIVE");return;}
        if(Build.VERSION.SDK_INT<=29){put("verdict","API29_INVENTORY_ONLY");return;}
        if(!identityMatches){put("verdict","HARNESS_ATTRIBUTION_NOT_VERIFIED");return;}
        if(!"AVAILABLE".equals(out.optString("virtual_api"))||!p.optBoolean("MANAGE_TEST_NETWORKS")||!p.optBoolean("NETWORK_SETTINGS")||!p.optBoolean("TETHER_PRIVILEGED")) {
            put("verdict",legacy.optBoolean("legacy_candidate")?"LEGACY_CANDIDATE_ISOLATED_FIXTURE_REQUIRED":"NO_NAMED_VIRTUAL_INVENTORY_ONLY");return;
        }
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
            if(cancel.get()){put("verdict","CANCELLED_BEFORE_START");return;}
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
            long startEnd=System.nanoTime()+TimeUnit.SECONDS.toNanos(15);
            while(!cancel.get()&&System.nanoTime()<startEnd&&!latch.await(200,TimeUnit.MILLISECONDS)){}
            if(cancel.get()){put("verdict","CANCELLED_ACTIVE");return;}
            put("virtual_tether",result.get());
            if(!"STARTED".equals(result.get())) {put("verdict","VIRTUAL_TETHER_NOT_STARTED");return;}
            boolean connected=dhcp(fd,cancel);
            if(cancel.get()){put("verdict","CANCELLED_ACTIVE");return;}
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
    private static boolean dhcp(ParcelFileDescriptor fd)throws Exception{return dhcp(fd,new java.util.concurrent.atomic.AtomicBoolean());}
    private static boolean dhcp(ParcelFileDescriptor fd,java.util.concurrent.atomic.AtomicBoolean stop)throws Exception{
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
        while(!stop.get()&&System.nanoTime()<end){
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
    static JSONObject report(boolean active, Context context) {return report(active,context,new java.util.concurrent.atomic.AtomicBoolean());}
    static JSONObject report(boolean active, Context context, java.util.concurrent.atomic.AtomicBoolean cancel) {
        Probe p=new Probe();p.cancel=cancel;
        try{p.run(active,context);}
        catch(Throwable t){try{p.put("fatal",describe(t));p.put("verdict","PROBE_ERROR");}catch(Exception ignored){}}
        return p.out;
    }
    public static void main(String[] args) {
        System.out.println("WBD_ROOTLESS_PROBE_JSON="+report(args.length==1&&"--active".equals(args[0]),null).toString());System.out.flush();
        System.exit(0);
    }
}
