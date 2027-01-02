package org.wbdnext.android.outer;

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

/** Named type7 control lease. The Shell retains only its original PFD, never reads/writes it. */
final class VirtualCarrierSession implements CarrierSession {
    private final OuterCarrierInventory inventory=new OuterCarrierInventory();
    private final JSONObject out=new JSONObject();
    private Object tether;
    private Method stop,existing;
    private ParcelFileDescriptor control;
    private String name;
    private boolean requested,stopConfirmed,controlClosed,tapGoneConfirmed,cleanupComplete;
    private void put(String k,Object v)throws Exception{out.put(k,v==null?JSONObject.NULL:v);}
    private Set<String> active()throws Exception{return OuterCarrierInventory.values(existing.invoke(tether));}

    @Override public void open()throws Exception{
        put("schema",1);put("kind","VIRTUAL_7");put("mode","NAMED_VIRTUAL_OUTER_CONTROL_ONLY");
        put("uid",Process.myUid());put("sdk",Build.VERSION.SDK_INT);put("shell_packet_io",false);
        if(Process.myUid()!=2000)throw new SecurityException("requires authorized ADB Shell");
        Context ctx=inventory.shellContext();
        if(!OuterCarrierInventory.ownAttribution(ctx))throw new SecurityException("shell attribution not verified");
        JSONObject p=OuterCarrierInventory.permissions(ctx);put("permissions",p);
        if(!OuterCarrierInventory.authorized(p))throw new SecurityException("required permission absent");
        JSONObject cap=OuterCarrierInventory.namedVirtual(ctx);put("capability",cap);
        if(!"AVAILABLE".equals(cap.optString("named_virtual")))throw new IllegalStateException("NAMED_VIRTUAL_UNAVAILABLE");
        tether=ctx.getSystemService("tethering");
        Object test=ctx.getSystemService("test_network");
        existing=OuterCarrierInventory.activeMethod(tether);
        if(!OuterCarrierInventory.sharingIdle(active()))throw new IllegalStateException("EXISTING_SHARING_OR_UNOBSERVABLE_BASELINE");
        Class<?> b=Class.forName("android.net.TetheringManager$TetheringRequest$Builder");
        Class<?> req=Class.forName("android.net.TetheringManager$TetheringRequest");
        Class<?> cb=Class.forName("android.net.TetheringManager$StartTetheringCallback");
        Method start=tether.getClass().getMethod("startTethering",req,Executor.class,cb);
        stop=tether.getClass().getMethod("stopTethering",int.class);
        Object tap=test.getClass().getMethod("createTapInterface").invoke(test);
        control=(ParcelFileDescriptor)tap.getClass().getMethod("getFileDescriptor").invoke(tap);
        name=(String)tap.getClass().getMethod("getInterfaceName").invoke(tap);put("tap_name",name);
        if(control==null||!control.getFileDescriptor().valid()||name==null||!name.matches("testtap\\d+")||NetworkInterface.getByName(name)==null)
            throw new IllegalStateException("owned TAP not present");
        put("tap","CREATED");
        // Do not begin a type7 request if another sharing session appeared in the meantime.
        if(!OuterCarrierInventory.sharingIdle(active()))throw new IllegalStateException("EXISTING_SHARING_NOT_TOUCHED");
        Object builder=b.getConstructor(int.class).newInstance(7);
        b.getMethod("setInterfaceName",String.class).invoke(builder,name);
        Object request=b.getMethod("build").invoke(builder);
        CountDownLatch latch=new CountDownLatch(1);AtomicReference<String> result=new AtomicReference<>("NO_CALLBACK");
        Object callback=Proxy.newProxyInstance(cb.getClassLoader(),new Class<?>[]{cb},(o,m,a)->{
            String n=m.getName();
            if(n.equals("onTetheringStarted")){result.set("STARTED");latch.countDown();}
            else if(n.equals("onTetheringFailed")){result.set("FAILED:"+Arrays.toString(a));latch.countDown();}
            else if(n.equals("hashCode"))return System.identityHashCode(o);
            else if(n.equals("equals"))return o==a[0];
            else if(n.equals("toString"))return "WBDOuterCarrier7";
            return null;
        });
        requested=true; // stop only our named request on any incomplete acquisition
        start.invoke(tether,request,(Executor)Runnable::run,callback);
        latch.await(20,TimeUnit.SECONDS);put("virtual_tether",result.get());
        if(!"STARTED".equals(result.get()))throw new IllegalStateException("VIRTUAL_START_NOT_CONFIRMED");
        long until=System.nanoTime()+TimeUnit.SECONDS.toNanos(12);
        Set<String> now=active();
        while(now.isEmpty()&&System.nanoTime()<until){Thread.sleep(150);now=active();}
        put("active_tethering",new JSONArray(now));
        if(!now.equals(Collections.singleton(name)))throw new IllegalStateException("OWN_VIRTUAL_TAP_NOT_EXCLUSIVE");
        put("own_tap_tethered",true);put("verdict","OUTER_CARRIER_READY");
    }
    @Override public ParcelFileDescriptor duplicateForApp()throws Exception{
        if(!"OUTER_CARRIER_READY".equals(out.optString("verdict"))||control==null||!control.getFileDescriptor().valid())throw new IllegalStateException("owned control FD not ready");
        ParcelFileDescriptor result=ParcelFileDescriptor.dup(control.getFileDescriptor());
        put("shell_control_fd_retained",true);put("data_fd_dup","OK");return result;
    }
    @Override public String name(){return name;}
    @Override public String kind(){return "VIRTUAL_7";}
    @Override public JSONObject status(){return out;}
    @Override public JSONObject close(){
        if(cleanupComplete)return out;
        try{
            if(requested&&!stopConfirmed){
                Set<String> before=active();put("active_before_stop",new JSONArray(before));
                boolean localOwned=control!=null&&control.getFileDescriptor().valid()&&name!=null;
                if(localOwned&&before.equals(Collections.singleton(name))){
                    stop.invoke(tether,7);put("stop_request","SENT");
                    long until=System.nanoTime()+TimeUnit.SECONDS.toNanos(12);
                    Set<String> now=active();
                    while(System.nanoTime()<until&&(!now.isEmpty()||!OuterCarrierInventory.sharingIdle(now))){Thread.sleep(150);now=active();}
                    stopConfirmed=now.isEmpty()&&OuterCarrierInventory.sharingIdle(now);
                    put("stop_confirmed_no_downstream",stopConfirmed);
                    put("tap_present_after_stop_before_control_close",NetworkInterface.getByName(name)!=null);
                }else if(before.isEmpty()&&OuterCarrierInventory.sharingIdle(before)){
                    // Observable absence needs no second type-level Stop.
                    stopConfirmed=true;put("stop_request","NOT_NEEDED_IDLE_CONFIRMED");
                    put("stop_confirmed_no_downstream",true);
                    put("tap_present_after_stop_before_control_close",name!=null&&NetworkInterface.getByName(name)!=null);
                }else{
                    // An empty-but-not-idle or foreign state is not positive ownership evidence.
                    put("stop_request","NOT_SENT_OTHER_OWNER_OR_STATE_UNKNOWN");
                    put("stop_confirmed_no_downstream",false);
                }
            }
        }catch(Throwable t){try{put("stop_error",t.toString());}catch(Exception ignored){}}
        // Keep our actual control FD until the owned request is stopped or service destruction closes it.
        // A retry must not lose the only local ownership evidence.
        if((!requested||stopConfirmed)&&control!=null&&!controlClosed)try{
            if(control.getFileDescriptor().valid())control.close();
            controlClosed=true;put("shell_control_fd_close","OK");
        }catch(Throwable t){try{put("shell_control_fd_close",t.toString());}catch(Exception ignored){}}
        if(name!=null&&!tapGoneConfirmed&&(!requested||stopConfirmed))try{
            long until=System.nanoTime()+TimeUnit.SECONDS.toNanos(10);
            while(NetworkInterface.getByName(name)!=null&&System.nanoTime()<until)Thread.sleep(100);
            tapGoneConfirmed=NetworkInterface.getByName(name)==null;put("tap_removed",tapGoneConfirmed);
        }catch(Throwable t){try{put("tap_cleanup_error",t.toString());}catch(Exception ignored){}}
        cleanupComplete=(!requested||stopConfirmed)&&(control==null||controlClosed)&&(name==null||tapGoneConfirmed);
        try{put("owner_cleanup",cleanupComplete?(name==null&&!requested?"NOT_NEEDED":"PASS"):"INCOMPLETE_OR_UNCONFIRMED");}
        catch(Exception ignored){}
        return out;
    }
}
