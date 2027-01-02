package org.wbdnext.rootlessprobe;

import android.content.Context;
import android.os.Build;
import android.os.ParcelFileDescriptor;
import android.os.Process;
import org.json.*;
import java.io.BufferedReader;
import java.io.InputStreamReader;
import java.lang.reflect.*;
import java.net.NetworkInterface;
import java.util.*;
import java.util.concurrent.*;
import java.util.concurrent.atomic.*;

/** Explicitly requested local-only experiment. Never changes provisioning or global forwarding. */
public final class LegacySession {
    private final JSONObject out=new JSONObject();
    private final AtomicBoolean cancel;
    private final Probe inventory=new Probe();
    private Context ctx; private JSONObject permissions;
    private Object eth,tether,test,request;
    private Method include,start,stop,available,activeMethod;
    private Constructor<?> builder;private Class<?> reqClass,cbClass,ethCb;
    private ParcelFileDescriptor fd;private String name;
    private boolean changedFlag,startRequested,requestReleased,stopConfirmed,fdClosed,restoredFlag;
    private boolean cleanupFailed;
    private boolean fixtureCancelOnSelected;
    LegacySession(AtomicBoolean cancel){this.cancel=cancel;}
    private void put(String k,Object v)throws Exception{out.put(k,v==null?JSONObject.NULL:v);}
    private static Throwable cause(Throwable t){while(t instanceof InvocationTargetException&&t.getCause()!=null)t=t.getCause();return t;}
    private static String err(Throwable t){return cause(t).toString();}
    private static Object call(Object o,String method,Class<?>[] t,Object...args)throws Exception{return o.getClass().getMethod(method,t).invoke(o,args);}
    private static Set<String> values(Object o)throws Exception{
        TreeSet<String> result=new TreeSet<>();
        if(o instanceof Collection)for(Object x:(Collection<?>)o)result.add(String.valueOf(x));
        else if(o!=null&&o.getClass().isArray())for(int i=0;i<Array.getLength(o);i++)result.add(String.valueOf(Array.get(o,i)));
        else throw new IllegalStateException("Unexpected inventory response");
        return result;
    }
    private static Set<String> jsonNames(JSONObject j,String key)throws Exception{
        JSONArray a=j.getJSONArray(key);TreeSet<String> names=new TreeSet<>();
        for(int i=0;i<a.length();i++)names.add(a.getString(i));return names;
    }
    private static boolean onlyOwn(Set<String> list,String own){
        return list.isEmpty()||(own!=null&&list.size()==1&&list.contains(own));
    }
    private Set<String> active()throws Exception{return values(activeMethod.invoke(tether));}
    // Only parse the current state block; historical log lines are irrelevant.
    private boolean sharingIdle()throws Exception{
        if(!active().isEmpty())return false;
        java.lang.Process p=new ProcessBuilder("dumpsys","-t","2","tethering").redirectErrorStream(true).start();
        boolean block=false,found=false,wanted=false,current=false,unexpected=false;
        int size=0;
        try(BufferedReader r=new BufferedReader(new InputStreamReader(p.getInputStream()))){
            String l;
            while((l=r.readLine())!=null){
                size+=l.length();if(size>128*1024)throw new IllegalStateException("Tether dump too large");
                String v=l.trim();
                if(v.equals("Tether state:")){block=true;found=true;continue;}
                if(!block)continue;
                if(v.startsWith("Hardware offload:")||v.startsWith("BPF offload:")||v.startsWith("Log:")){block=false;continue;}
                if(v.equals("Upstream wanted: false"))wanted=true;
                else if(v.startsWith("Upstream wanted:"))unexpected=true;
                else if(v.equals("Current upstream interface(s): null"))current=true;
                else if(v.startsWith("Current upstream interface(s):"))unexpected=true;
                else if(v.contains(" - ")&&!v.contains("AvailableState")&&!v.contains("UnavailableState"))unexpected=true;
            }
        }finally{if(!p.waitFor(3,TimeUnit.SECONDS))p.destroy();}
        return found&&wanted&&current&&!unexpected&&!p.isAlive()&&p.exitValue()==0;
    }
    private JSONObject snapshot()throws Exception{return inventory.legacyInventory(ctx,permissions);}
    private boolean cleanSnapshot(JSONObject s,String own,String expectOwner,String requests)throws Exception{
        if(s.has("ethernet_dump_error")||!s.has("dump_filter")||!s.has("dump_test_names")||!s.has("dump_owner")
             ||!s.has("dump_mode")||!s.has("dump_requests"))return false;
        if(!expectOwner.equals(s.optString("dump_owner"))||!requests.equals(s.optString("dump_requests")))return false;
        if(!("1".equals(s.optString("dump_mode"))||"CLIENT".equals(s.optString("dump_mode"))))return false;
        return jsonNames(s,"matching_non_test_interfaces").isEmpty()&&onlyOwn(jsonNames(s,"existing_test_interfaces"),own)
            &&onlyOwn(jsonNames(s,"dump_test_names"),own)&&onlyOwn(jsonNames(s,"ethernet_interfaces"),own);
    }
    private boolean ownNoOthers(JSONObject s,String owner,String requests)throws Exception{
        if(!owner.equals(s.optString("dump_owner"))||!requests.equals(s.optString("dump_requests")))return false;
        return jsonNames(s,"matching_non_test_interfaces").isEmpty()&&onlyOwn(jsonNames(s,"existing_test_interfaces"),name)
            &&onlyOwn(jsonNames(s,"dump_test_names"),name)&&onlyOwn(jsonNames(s,"ethernet_interfaces"),name);
    }
    private String flag(JSONObject s)throws Exception{
        String raw=s.getString("dump_filter");
        java.util.regex.Pattern p=java.util.regex.Pattern.compile(raw);
        if(Build.VERSION.SDK_INT<=33){
            if(!p.matcher("testtap0").matches())return "OBSERVED_OFF";
            if(raw.startsWith("(")&&raw.endsWith("|testtap\\d+)"))return "OBSERVED_ON";
            return "UNKNOWN_OEM_FILTER";
        }
        return p.matcher("testtap0").matches()?"UNKNOWN_PRODUCT_REGEX_MATCHES_TEST":"UNKNOWN_FLAG_NOT_DUMPED";
    }
    private void cancelled()throws Exception{if(cancel.get())throw new CancellationException("user requested stop");}
    private String await(CountDownLatch latch,AtomicReference<String> result,long ms)throws Exception{
        long end=System.nanoTime()+TimeUnit.MILLISECONDS.toNanos(ms);
        while(System.nanoTime()<end){cancelled();if(latch.await(150,TimeUnit.MILLISECONDS))return result.get();}
        return result.get();
    }
    private void run()throws Exception{
        put("schema",3);put("mode","EXPLICIT_LEGACY_LOCAL_DORA");put("uid",Process.myUid());put("sdk",Build.VERSION.SDK_INT);
        put("fingerprint",Build.FINGERPRINT);put("tap","NOT_RUN");put("ethernet_tether","NOT_RUN");
        put("dhcp_roundtrip","NOT_RUN");put("upstream_forwarding","NOT_TESTED_NO_USER_PEER");put("wbd_transport","NOT_TESTED");
        if(Process.myUid()!=2000){put("verdict","NOT_NONROOT_SHELL");return;}
        if(Build.VERSION.SDK_INT<30||Build.VERSION.SDK_INT>35){put("verdict","LEGACY_OPERATION_NOT_APPLICABLE");return;}
        ctx=inventory.shellContext();
        String op=(String)Context.class.getMethod("getOpPackageName").invoke(ctx);
        boolean identity=op!=null&&ctx.getPackageManager().getApplicationInfo(ctx.getPackageName(),0).uid==Process.myUid()
            &&Arrays.asList(ctx.getPackageManager().getPackagesForUid(Process.myUid())).contains(op);
        put("caller_attribution_matches_uid",identity);
        if(!identity){put("verdict","HARNESS_ATTRIBUTION_NOT_VERIFIED");return;}
        permissions=new JSONObject();for(String p:new String[]{"MANAGE_TEST_NETWORKS","NETWORK_SETTINGS","TETHER_PRIVILEGED","NETWORK_STACK","CONNECTIVITY_INTERNAL"})
            permissions.put(p,ctx.checkPermission("android.permission."+p,Process.myPid(),Process.myUid())==0);
        put("permissions",permissions);
        if(!permissions.optBoolean("MANAGE_TEST_NETWORKS")||!permissions.optBoolean("NETWORK_SETTINGS")||!permissions.optBoolean("TETHER_PRIVILEGED")){
            put("verdict","LEGACY_REQUIRED_PERMISSION_UNAVAILABLE");return;
        }
        eth=ctx.getSystemService("ethernet");tether=ctx.getSystemService("tethering");test=ctx.getSystemService("test_network");
        if(eth==null||tether==null||test==null){put("verdict","LEGACY_REQUIRED_SERVICE_UNAVAILABLE");return;}
        include=eth.getClass().getMethod("setIncludeTestInterfaces",boolean.class);
        available=eth.getClass().getMethod("isAvailable",String.class);
        ethCb=Class.forName("android.net.EthernetManager$TetheredInterfaceCallback");
        Class<?> b=Class.forName("android.net.TetheringManager$TetheringRequest$Builder");
        reqClass=Class.forName("android.net.TetheringManager$TetheringRequest");
        cbClass=Class.forName("android.net.TetheringManager$StartTetheringCallback");
        builder=b.getConstructor(int.class);start=tether.getClass().getMethod("startTethering",reqClass,Executor.class,cbClass);
        stop=tether.getClass().getMethod("stopTethering",int.class);
        if(tether.getClass().getField("TETHERING_ETHERNET").getInt(null)!=5){put("verdict","LEGACY_UNEXPECTED_TYPE");return;}
        try{activeMethod=tether.getClass().getMethod("getTetheredIfaces");}catch(NoSuchMethodException e){activeMethod=tether.getClass().getMethod("getTetheredInterfaces");}
        JSONObject baseline=snapshot();put("legacy_before",baseline);
        if(!cleanSnapshot(baseline,null,"null","0")||baseline.optBoolean("dump_existing_test_data")||!sharingIdle()){
            put("verdict","LEGACY_BASELINE_NOT_EMPTY_OR_UNOBSERVABLE");return;
        }
        String original=flag(baseline);put("original_flag",original);
        if(original.equals("UNKNOWN_OEM_FILTER")||original.equals("UNKNOWN_PRODUCT_REGEX_MATCHES_TEST")){
            put("verdict","LEGACY_FLAG_UNKNOWN_PRODUCT_FILTER");return;
        }
        cancelled();
        Object tap=test.getClass().getMethod("createTapInterface").invoke(test);
        fd=(ParcelFileDescriptor)call(tap,"getFileDescriptor",new Class<?>[]{});
        name=(String)call(tap,"getInterfaceName",new Class<?>[]{});
        if(fd==null||!fd.getFileDescriptor().valid()||name==null||!name.matches("testtap\\d+")||NetworkInterface.getByName(name)==null)throw new IllegalStateException("invalid owned TAP");
        put("tap","CREATED");put("tap_name",name);
        JSONObject beforeWrite=snapshot();put("legacy_after_tap",beforeWrite);
        if(original.equals("OBSERVED_OFF")){
            if(!cleanSnapshot(beforeWrite,name,"null","0")||!sharingIdle()||!flag(beforeWrite).equals("OBSERVED_OFF")){
                put("verdict","LEGACY_BASELINE_CHANGED_BEFORE_FLAG_WRITE");return;
            }
            cancelled();changedFlag=true;put("flag_write_requested",true);include.invoke(eth,true);put("flag_write","ON");
        }else if(original.equals("UNKNOWN_FLAG_NOT_DUMPED")){
            // Positive only: getInterfaceList synchronously filters current netd names.
            // Empty can mean RemoteException, so never infer OFF from that result.
            if(!beforeWrite.has("ethernet_filtered_kernel_interfaces")){put("verdict","LEGACY_FILTER_QUERY_UNAVAILABLE");return;}
            if(!jsonNames(beforeWrite,"ethernet_filtered_kernel_interfaces").equals(Collections.singleton(name))){
                put("verdict","LEGACY_FLAG_UNKNOWN_NO_POSITIVE_FILTER_EVIDENCE");return;
            }
            put("original_flag","OBSERVED_ON_OWN_TAP_POSITIVE");
        }
        long until=System.nanoTime()+TimeUnit.SECONDS.toNanos(12);boolean candidate=false;
        while(System.nanoTime()<until){
            cancelled();
            JSONObject now=snapshot();
            if(onlyOwn(jsonNames(now,"existing_test_interfaces"),name)&&jsonNames(now,"matching_non_test_interfaces").isEmpty()
                    &&onlyOwn(jsonNames(now,"dump_test_names"),name)&&"0".equals(now.optString("dump_requests"))
                    &&name.equals(now.optString("dump_owner"))&&cleanSnapshot(now,name,name,"0")&&sharingIdle()){
                candidate=true;put("legacy_own_default",now);break;
            }
            if(!"0".equals(now.optString("dump_requests"))||(!"null".equals(now.optString("dump_owner"))&&!name.equals(now.optString("dump_owner")))){
                put("verdict","LEGACY_OTHER_CANDIDATE_OR_REQUEST_APPEARED");return;
            }
            Thread.sleep(150);
        }
        if(!candidate){put("verdict","OWN_TAP_NOT_CONFIRMED_AS_DEFAULT");return;}
        cancelled();CountDownLatch latch=new CountDownLatch(1);AtomicReference<String> selected=new AtomicReference<>("NO_CALLBACK");
        Object callback=Proxy.newProxyInstance(ethCb.getClassLoader(),new Class<?>[]{ethCb},(o,m,a)->{
            String n=m.getName();if(n.equals("onAvailable")){selected.set(String.valueOf(a[0]));latch.countDown();}
            else if(n.equals("onUnavailable")){selected.set("UNAVAILABLE");latch.countDown();}
            else if(n.equals("hashCode"))return System.identityHashCode(o);
            else if(n.equals("equals"))return o==a[0];
            else if(n.equals("toString"))return "H3439OwnEthernet";
            return null;
        });
        request=eth.getClass().getMethod("requestTetheredInterface",Executor.class,ethCb).invoke(eth,(Executor)Runnable::run,callback);
        String chosen=await(latch,selected,10000);put("selected_interface",chosen);
        JSONObject beforeStart=snapshot();put("legacy_before_start",beforeStart);
        if(!name.equals(chosen)||!ownNoOthers(beforeStart,name,"1")||!sharingIdle()){
            put("verdict","OWN_TAP_RESERVATION_NOT_EXCLUSIVE");return;
        }
        cancelled();
        Object req=builder.getDeclaringClass().getMethod("build").invoke(builder.newInstance(5));
        CountDownLatch started=new CountDownLatch(1);AtomicReference<String> result=new AtomicReference<>("NO_CALLBACK");
        Object scb=Proxy.newProxyInstance(cbClass.getClassLoader(),new Class<?>[]{cbClass},(o,m,a)->{
            String n=m.getName();if(n.equals("onTetheringStarted")){result.set("STARTED");started.countDown();}
            else if(n.equals("onTetheringFailed")){result.set("FAILED:"+Arrays.toString(a));started.countDown();}
            else if(n.equals("hashCode"))return System.identityHashCode(o);
            else if(n.equals("equals"))return o==a[0];
            else if(n.equals("toString"))return "H3439LocalStart";
            return null;
        });
        startRequested=true;start.invoke(tether,req,(Executor)Runnable::run,scb);
        put("ethernet_tether",await(started,result,20000));
        if(!"STARTED".equals(result.get())){put("verdict","LEGACY_START_NOT_CONFIRMED");return;}
        until=System.nanoTime()+TimeUnit.SECONDS.toNanos(12);
        while(System.nanoTime()<until){cancelled();if(active().equals(Collections.singleton(name)))break;Thread.sleep(150);}
        if(!active().equals(Collections.singleton(name))){put("verdict","OWN_TAP_TETHER_NOT_EXCLUSIVE");return;}
        JSONObject afterStart=snapshot();put("legacy_after_start",afterStart);
        // Android Tethering acquires its own internal mEthernetIfaceRequest after type5 start.
        // We require the exact selected own interface and two total reservations, not arbitrary count.
        if(!ownNoOthers(afterStart,name,"2")){put("verdict","LEGACY_INTERNAL_REQUEST_COUNT_UNCONFIRMED");return;}
        put("own_tap_tethered",true);if(fixtureCancelOnSelected)cancel.set(true);cancelled();
        LocalDhcp.Lease lease=new LocalDhcp(out,cancel).dhcpLease(fd);
        cancelled();
        put("verdict",lease!=null?"LEGACY_LOCAL_DORA_PASS_UPSTREAM_UNTESTED":"LEGACY_LOCAL_DORA_NOT_OBSERVED");
    }
    private void cleanup()throws Exception{
        if(startRequested){
            try{
                JSONObject s=snapshot();Set<String> a=active();
                put("legacy_before_stop",s);put("active_before_stop",new JSONArray(a));
                boolean expectedInternal=ownNoOthers(s,name,"2")&&a.equals(Collections.singleton(name));
                boolean pendingOwn=ownNoOthers(s,name,"1")&&a.isEmpty();
                if(name.equals(out.optString("selected_interface"))&&(expectedInternal||pendingOwn)){
                    stop.invoke(tether,5);put("stop_request","SENT");
                    long until=System.nanoTime()+TimeUnit.SECONDS.toNanos(12);
                    JSONObject stopped=snapshot();
                    while(System.nanoTime()<until&&(!active().isEmpty()||!ownNoOthers(stopped,name,"1"))){Thread.sleep(150);stopped=snapshot();}
                    stopConfirmed=active().isEmpty()&&ownNoOthers(stopped,name,"1");
                    put("legacy_after_stop_before_release",stopped);
                }else put("stop_request","NOT_SENT_OTHER_OWNER_OR_STATE_UNKNOWN");
                put("own_tap_untethered",stopConfirmed);
                if(!stopConfirmed)cleanupFailed=true;
            }catch(Throwable t){put("stop_error",err(t));cleanupFailed=true;}
        }
        if(request!=null)try{request.getClass().getMethod("release").invoke(request);requestReleased=true;put("request_release","OK");}
        catch(Throwable t){put("request_release",err(t));cleanupFailed=true;}
        if(fd!=null){
            try{if(name!=null&&available!=null){
                long until=System.nanoTime()+TimeUnit.SECONDS.toNanos(5);
                if(requestReleased)while(!(Boolean)available.invoke(eth,name)&&System.nanoTime()<until)Thread.sleep(100);
                put("tracked_before_fd_close",(Boolean)available.invoke(eth,name));
            }}catch(Throwable t){put("tracked_before_fd_close_error",err(t));}
            try{fd.close();fdClosed=true;put("fd_close","OK");}
            catch(Throwable t){put("fd_close",err(t));cleanupFailed=true;}
        }
        boolean kernelGone=name==null,trackerGone=name==null;
        if(name!=null)try{
            long until=System.nanoTime()+TimeUnit.SECONDS.toNanos(12);
            do{
                kernelGone=NetworkInterface.getByName(name)==null;
                trackerGone=!(Boolean)available.invoke(eth,name);
                if(kernelGone&&trackerGone)break;Thread.sleep(100);
            }while(System.nanoTime()<until);
            put("tap_removed",kernelGone);put("tracked_after_fd_close",!trackerGone);
            if(!kernelGone||!trackerGone)cleanupFailed=true;
        }catch(Throwable t){put("tracker_cleanup_error",err(t));cleanupFailed=true;}
        if(changedFlag)try{
            JSONObject s=snapshot();boolean idle=false;
            long settle=System.nanoTime()+TimeUnit.SECONDS.toNanos(6);
            while(kernelGone&&trackerGone&&System.nanoTime()<settle){
                // Wait only for our own normal stop/release to settle; never take over others.
                if(!onlyOwn(jsonNames(s,"existing_test_interfaces"),name)||!jsonNames(s,"matching_non_test_interfaces").isEmpty())break;
                if(cleanSnapshot(s,name,"null","0")&&sharingIdle()){idle=true;break;}
                Thread.sleep(200);s=snapshot();
            }
            put("legacy_before_flag_restore",s);
            if(kernelGone&&trackerGone&&idle){
                // Only this session changed a proven OFF baseline. No other owner is present.
                if(!flag(s).equals("OBSERVED_OFF"))include.invoke(eth,false);
                long until=System.nanoTime()+TimeUnit.SECONDS.toNanos(5);
                JSONObject after=snapshot();
                while(!flag(after).equals("OBSERVED_OFF")&&System.nanoTime()<until){Thread.sleep(150);after=snapshot();}
                put("legacy_after",after);restoredFlag=flag(after).equals("OBSERVED_OFF")
                    &&cleanSnapshot(after,null,"null","0")&&!after.optBoolean("dump_existing_test_data");
                put("flag_restore",restoredFlag?"OFF_CONFIRMED":"OFF_NOT_CONFIRMED");
            }else put("flag_restore","NOT_SENT_OTHER_OWNER_OR_TRACKER_UNCLEARED");
            if(!restoredFlag)cleanupFailed=true;
        }catch(Throwable t){put("flag_restore_error",err(t));cleanupFailed=true;}
        else put("flag_restore","UNCHANGED");
        if(startRequested&&!stopConfirmed)try{
            if(!active().contains(name)&&kernelGone&&trackerGone){stopConfirmed=true;put("own_tap_untethered_after_release",true);}
        }catch(Throwable ignored){}
        if(request!=null&&!requestReleased)cleanupFailed=true;
        put("owner_cleanup",cleanupFailed?"INCOMPLETE_OR_UNCONFIRMED":name==null&&!changedFlag&&request==null&&!startRequested?"NOT_NEEDED":"PASS");
    }
    static JSONObject report(AtomicBoolean cancel){
        LegacySession s=new LegacySession(cancel);
        try{s.run();}
        catch(CancellationException x){try{s.put("verdict","USER_STOP_REQUESTED");}catch(Exception ignored){}}
        catch(Throwable t){try{s.put("error",err(t));s.put("verdict","LEGACY_PROBE_ERROR");}catch(Exception ignored){}}
        finally{try{s.cleanup();}catch(Throwable t){try{s.put("owner_cleanup","INCOMPLETE_OR_UNCONFIRMED");s.put("cleanup_error",err(t));}catch(Exception ignored){}}}
        return s.out;
    }
    public static void main(String[] args){
        if(args.length<1||!"--isolated-avd".equals(args[0])||!Build.FINGERPRINT.toLowerCase(Locale.ROOT).contains("sdk_")){System.out.println("ISOLATED_AVD_ONLY");return;}
        AtomicBoolean stop=new AtomicBoolean();
        LegacySession s=new LegacySession(stop);
        s.fixtureCancelOnSelected=args.length==2&&"--cancel-on-selected".equals(args[1]);
        try{s.run();}catch(CancellationException x){try{s.put("verdict","USER_STOP_REQUESTED");}catch(Exception ignored){}}
        catch(Throwable t){try{s.put("error",err(t));s.put("verdict","LEGACY_PROBE_ERROR");}catch(Exception ignored){}}
        finally{try{s.cleanup();}catch(Throwable t){try{s.put("owner_cleanup","INCOMPLETE_OR_UNCONFIRMED");s.put("cleanup_error",err(t));}catch(Exception ignored){}}}
        System.out.println("H3439_LEGACY_JSON="+s.out);System.out.flush();System.exit(0);
    }
}
