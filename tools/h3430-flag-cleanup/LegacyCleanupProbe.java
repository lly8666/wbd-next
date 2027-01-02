package org.wbdnext.rootlessprobe;
import android.content.Context;
import android.os.Build;
import android.os.Process;
import android.os.ParcelFileDescriptor;
import org.json.*;
import java.lang.reflect.*;
import java.net.NetworkInterface;
import java.util.*;
import java.util.concurrent.*;
import java.util.concurrent.atomic.AtomicReference;

/** Isolated emulator-only reproduction of Android's Ethernet tethering test APIs. */
public final class LegacyCleanupProbe {
    private final JSONObject out=new JSONObject();
    private void put(String k,Object v)throws Exception{out.put(k,v==null?JSONObject.NULL:v);}
    private static Throwable cause(Throwable t){while(t instanceof InvocationTargetException&&t.getCause()!=null)t=t.getCause();return t;}
    private static String err(Throwable t){t=cause(t);return t.getClass().getName()+": "+String.valueOf(t.getMessage());}
    private static Object invoke(Object x,String name,Class<?>[] types,Object...a)throws Exception{return x.getClass().getMethod(name,types).invoke(x,a);}
    private static JSONArray array(Object x)throws Exception{
        JSONArray a=new JSONArray();if(x==null)return a;
        if(x instanceof Collection){for(Object o:(Collection<?>)x)a.put(String.valueOf(o));}
        else if(x.getClass().isArray())for(int i=0;i<Array.getLength(x);i++)a.put(String.valueOf(Array.get(x,i)));
        else throw new IllegalStateException("unexpected interface inventory type "+x.getClass());
        return a;
    }
    private static boolean contains(JSONArray a,String name){for(int i=0;i<a.length();i++)if(name.equals(a.optString(i)))return true;return false;}
    private static Method getExisting(Object tether)throws Exception{
        try{return tether.getClass().getMethod("getTetheredIfaces");}
        catch(NoSuchMethodException e){return tether.getClass().getMethod("getTetheredInterfaces");}
    }
    private static Context context()throws Exception{
        Probe p=new Probe();
        Method m=Probe.class.getDeclaredMethod("shellContext");m.setAccessible(true);
        return (Context)m.invoke(p);
    }
    private static boolean dhcp(ParcelFileDescriptor fd)throws Exception{
        Method m=Probe.class.getDeclaredMethod("dhcp",ParcelFileDescriptor.class);m.setAccessible(true);
        return (Boolean)m.invoke(null,fd);
    }
    private static final class EthernetRequest {
        final Object request;final AtomicReference<String> result; final CountDownLatch latch;
        EthernetRequest(Object request,AtomicReference<String> result,CountDownLatch latch){this.request=request;this.result=result;this.latch=latch;}
        String waitFor(long ms)throws Exception{latch.await(ms,TimeUnit.MILLISECONDS);return result.get();}
        void release()throws Exception{request.getClass().getMethod("release").invoke(request);}
    }
    private static EthernetRequest requestEthernet(Object eth)throws Exception{
        Class<?> callback=Class.forName("android.net.EthernetManager$TetheredInterfaceCallback");
        CountDownLatch latch=new CountDownLatch(1);
        AtomicReference<String> result=new AtomicReference<>("NO_CALLBACK");
        Object cb=Proxy.newProxyInstance(callback.getClassLoader(),new Class<?>[]{callback},(proxy,m,a)->{
            String n=m.getName();
            if(n.equals("onAvailable")){result.set(String.valueOf(a[0]));latch.countDown();}
            else if(n.equals("onUnavailable")){result.set("UNAVAILABLE");latch.countDown();}
            else if(n.equals("hashCode"))return System.identityHashCode(proxy);
            else if(n.equals("equals"))return proxy==a[0];
            else if(n.equals("toString"))return "H3419EthernetRequest";
            return null;
        });
        Object request=eth.getClass().getMethod("requestTetheredInterface",Executor.class,callback)
            .invoke(eth,(Executor)Runnable::run,cb);
        return new EthernetRequest(request,result,latch);
    }
    private void run()throws Exception{
        put("schema",1);put("api",Build.VERSION.SDK_INT);put("type",Build.TYPE);put("fingerprint",Build.FINGERPRINT);put("uid",Process.myUid());
        put("scope","ISOLATED_AVD_CTS_STYLE");put("tap","NOT_RUN");put("ethernet_mode","NOT_RUN");put("ethernet_tether","NOT_RUN");
        put("dhcp_roundtrip","NOT_RUN");put("upstream_forwarding","NOT_TESTED");put("wbd_transport","NOT_TESTED");
        if(Process.myUid()!=2000){put("verdict","NOT_NONROOT_SHELL");return;}
        Context ctx;
        try{ctx=context();}catch(Throwable t){put("context_error",err(t));put("verdict","CONTEXT_UNAVAILABLE");return;}
        String opPkg=(String)Context.class.getMethod("getOpPackageName").invoke(ctx);
        String[] owned=ctx.getPackageManager().getPackagesForUid(Process.myUid());
        boolean id=owned!=null&&Arrays.asList(owned).contains(opPkg);
        put("op_package",opPkg);put("identity_matches",id);
        JSONObject perms=new JSONObject();
        for(String p:new String[]{"MANAGE_TEST_NETWORKS","NETWORK_SETTINGS","TETHER_PRIVILEGED","NETWORK_STACK","CONNECTIVITY_INTERNAL"})
            perms.put(p,ctx.checkPermission("android.permission."+p,Process.myPid(),Process.myUid())==0);
        put("permissions",perms);
        if(!id){put("verdict","HARNESS_ATTRIBUTION_NOT_VERIFIED");return;}
        Object test=ctx.getSystemService("test_network"), eth=ctx.getSystemService("ethernet"), tether=ctx.getSystemService("tethering");
        put("test_service",test!=null);put("ethernet_service",eth!=null);put("tethering_service",tether!=null);
        Method create=null, include=null, reqMethod=null, starter=null, stopper=null, getExisting=null;
        Constructor<?> builder=null;Class<?> cbType=null,builderType=null,reqType=null; int ethType=-1;
        if(test!=null)try{create=test.getClass().getMethod("createTapInterface");put("tap_api","AVAILABLE");}catch(Throwable t){put("tap_api",err(t));}
        if(eth!=null)try{
            include=eth.getClass().getMethod("setIncludeTestInterfaces",boolean.class);
            Class<?> callback=Class.forName("android.net.EthernetManager$TetheredInterfaceCallback");
            reqMethod=eth.getClass().getMethod("requestTetheredInterface",Executor.class,callback);
            put("ethernet_test_api","AVAILABLE");
        }catch(Throwable t){put("ethernet_test_api",err(t));}
        if(tether!=null)try{
            ethType=tether.getClass().getField("TETHERING_ETHERNET").getInt(null);put("ethernet_type",ethType);
            builderType=Class.forName("android.net.TetheringManager$TetheringRequest$Builder");reqType=Class.forName("android.net.TetheringManager$TetheringRequest");cbType=Class.forName("android.net.TetheringManager$StartTetheringCallback");
            builder=builderType.getConstructor(int.class);starter=tether.getClass().getMethod("startTethering",reqType,Executor.class,cbType);
            stopper=tether.getClass().getMethod("stopTethering",int.class);getExisting=getExisting(tether);
            put("ethernet_tether_api","AVAILABLE");
        }catch(Throwable t){put("ethernet_tether_api",err(t));}
        if(create==null||!perms.optBoolean("MANAGE_TEST_NETWORKS")){put("verdict","TAP_UNAVAILABLE");return;}
        ParcelFileDescriptor fd=null;String name=null;EthernetRequest request=null;boolean includeSet=false, started=false;
        try{
            Object tap=create.invoke(test);
            fd=(ParcelFileDescriptor)invoke(tap,"getFileDescriptor",new Class<?>[]{});
            name=(String)invoke(tap,"getInterfaceName",new Class<?>[]{});
            if(fd==null||!fd.getFileDescriptor().valid()||name==null||NetworkInterface.getByName(name)==null)throw new IllegalStateException("TAP interface not present");
            put("tap","CREATED");put("tap_name",name);
            if(include==null||reqMethod==null||starter==null||stopper==null||getExisting==null||builder==null||ethType!=5){
                put("verdict","TAP_ONLY_NO_ETHERNET_TETHER_API");return;
            }
            if(!perms.optBoolean("NETWORK_SETTINGS")||!perms.optBoolean("TETHER_PRIVILEGED")){
                put("verdict","TAP_ONLY_PERMISSION_UNAVAILABLE");return;
            }
            JSONArray activeBefore=array(getExisting.invoke(tether));put("active_tethering_before",activeBefore);
            if(activeBefore.length()!=0){put("verdict","EXISTING_TETHERING_NOT_TOUCHED");return;}
            // AOSP CTS precheck: do not choose a real Ethernet interface. Isolated emulator only.
            try{
                request=requestEthernet(eth);
                String candidate=request.waitFor(1500);put("non_test_candidate",candidate);
                request.release();request=null;
                if(!candidate.equals("NO_CALLBACK")&&!candidate.equals("UNAVAILABLE")){
                    put("verdict","EXISTING_ETHERNET_CANDIDATE_NOT_USED");return;
                }
            }catch(Throwable t){
                put("ethernet_request_error",err(t));put("verdict","ETHERNET_REQUEST_DENIED_OR_UNAVAILABLE");return;
            }
            include.invoke(eth,true);includeSet=true;put("include_test_interfaces","ON");
            request=requestEthernet(eth);
            String selected=request.waitFor(10000);put("selected_interface",selected);
            if(!name.equals(selected)){put("verdict","OWN_TAP_NOT_SELECTED");return;}
            put("ethernet_mode","OWN_TAP_SELECTED");
            Object b=builder.newInstance(ethType);
            Object requestTether=builderType.getMethod("build").invoke(b);
            CountDownLatch latch=new CountDownLatch(1);AtomicReference<String> result=new AtomicReference<>("NO_CALLBACK");
            Object callback=Proxy.newProxyInstance(cbType.getClassLoader(),new Class<?>[]{cbType},(proxy,m,a)->{
                String n=m.getName();
                if(n.equals("onTetheringStarted")){result.set("STARTED");latch.countDown();}
                else if(n.equals("onTetheringFailed")){result.set("FAILED:"+Arrays.toString(a));latch.countDown();}
                else if(n.equals("hashCode"))return System.identityHashCode(proxy);
                else if(n.equals("equals"))return proxy==a[0];
                else if(n.equals("toString"))return "H3419TetherCallback";
                return null;
            });
            // Preserve normal tethering provisioning/entitlement checks.
            starter.invoke(tether,requestTether,(Executor)Runnable::run,callback);started=true;
            latch.await(20,TimeUnit.SECONDS);put("ethernet_tether",result.get());
            if(!"STARTED".equals(result.get())){put("verdict","ETHERNET_TETHER_NOT_STARTED");return;}
            long until=System.nanoTime()+TimeUnit.SECONDS.toNanos(15);boolean active=false;
            while(System.nanoTime()<until){
                JSONArray list=array(getExisting.invoke(tether));
                if(contains(list,name)){active=true;put("active_tethering",list);break;}
                Thread.sleep(200);
            }
            put("own_tap_tethered",active);
            if(!active){put("verdict","ETHERNET_START_CALLBACK_WITHOUT_OWN_TAP");return;}
            boolean ok=dhcp(fd);if(!ok&&Build.VERSION.SDK_INT<=31)ok=dhcp(fd);
            put("dhcp_roundtrip",ok?"PASS_MATCHED_OFFER":"NOT_OBSERVED");
            put("verdict",ok?"LEGACY_ETHERNET_LOCAL_LINK_PASS_UPSTREAM_UNTESTED":"LEGACY_ETHERNET_LOCAL_LINK_NO_DHCP");
        }catch(Throwable t){put("active_error",err(t));put("verdict","ACTIVE_PROBE_ERROR");}
        finally{
            if(started)try{
                stopper.invoke(tether,ethType);put("stop_request","SENT");
                long until=System.nanoTime()+TimeUnit.SECONDS.toNanos(12);boolean stopped=false;
                while(System.nanoTime()<until){if(!contains(array(getExisting.invoke(tether)),name)){stopped=true;break;}Thread.sleep(200);}
                put("own_tap_untethered",stopped);
            }catch(Throwable t){put("stop_request",err(t));}
            if(request!=null)try{request.release();put("request_release","OK");}catch(Throwable t){put("request_release",err(t));}
            if(includeSet&&name!=null)try{
                Method available=eth.getClass().getMethod("isAvailable",String.class);
                long until=System.nanoTime()+TimeUnit.SECONDS.toNanos(6);
                while(!(Boolean)available.invoke(eth,name)&&System.nanoTime()<until)Thread.sleep(100);
                put("tracked_before_close",(Boolean)available.invoke(eth,name));
            }catch(Throwable t){put("tracked_before_close_error",err(t));}
            if(fd!=null)try{fd.close();put("fd_close","OK");}catch(Throwable t){put("fd_close",err(t));}
            if(name!=null){
                long until=System.nanoTime()+TimeUnit.SECONDS.toNanos(8);
                while(NetworkInterface.getByName(name)!=null&&System.nanoTime()<until)Thread.sleep(100);
                put("tap_removed",NetworkInterface.getByName(name)==null);
            }
            if(includeSet)try{
                Method available=eth.getClass().getMethod("isAvailable",String.class);
                long until=System.nanoTime()+TimeUnit.SECONDS.toNanos(10);
                while((Boolean)available.invoke(eth,name)&&System.nanoTime()<until)Thread.sleep(100);
                boolean tracked=(Boolean)available.invoke(eth,name);
                put("tracked_after_fd_close_while_on",tracked);
                if(tracked){put("include_test_interfaces_restored","SKIPPED_TRACKER_RECORD_REMAINS");}
                else{include.invoke(eth,false);put("include_test_interfaces_restored","OFF");}
            }catch(Throwable t){put("include_test_interfaces_restored",err(t));}
        }
    }
    public static void main(String[] args){
        LegacyCleanupProbe p=new LegacyCleanupProbe();
        try{if(args.length!=1||!"--isolated-avd".equals(args[0])){p.put("verdict","ISOLATED_AVD_ONLY");}else p.run();}
        catch(Throwable t){try{p.put("fatal",err(t));p.put("verdict","PROBE_ERROR");}catch(Throwable ignored){}}
        System.out.println("WBD_LEGACY_ETHERNET_JSON="+p.out);System.out.flush();System.exit(0);
    }
}
