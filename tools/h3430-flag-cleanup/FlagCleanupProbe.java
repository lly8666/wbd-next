package org.wbdnext.rootlessprobe;

import android.content.Context;
import android.os.Build;
import android.os.ParcelFileDescriptor;
import android.os.Process;
import java.lang.reflect.Method;
import java.net.NetworkInterface;
import java.util.Collection;
import java.util.TreeSet;
import java.util.concurrent.TimeUnit;
import org.json.JSONArray;
import org.json.JSONObject;

/** H3430 isolated AVD flag observation. Never reserves or starts tethering. */
public final class FlagCleanupProbe {
    private static TreeSet<String> listing(Object eth)throws Exception {
        Object value=eth.getClass().getMethod("getInterfaceList").invoke(eth);
        if(!(value instanceof Collection))throw new IllegalStateException("unexpected filtered list");
        TreeSet<String> list=new TreeSet<>();
        for(Object item:(Collection<?>)value)list.add(String.valueOf(item));
        return list;
    }
    private static boolean activeTethering(Object tether)throws Exception {
        Method get;
        try{get=tether.getClass().getMethod("getTetheredIfaces");}
        catch(NoSuchMethodException e){get=tether.getClass().getMethod("getTetheredInterfaces");}
        Object v=get.invoke(tether);
        if(v instanceof Collection)return !((Collection<?>)v).isEmpty();
        if(v!=null&&v.getClass().isArray())return java.lang.reflect.Array.getLength(v)!=0;
        throw new IllegalStateException("unknown tether inventory");
    }
    private static TreeSet<String> waitList(Object eth,TreeSet<String> sentinel,String name,boolean included)throws Exception {
        long until=System.nanoTime()+TimeUnit.SECONDS.toNanos(5);
        do{
            TreeSet<String> x=listing(eth);
            if(x.containsAll(sentinel)&&x.contains(name)==included)return x;
            Thread.sleep(100);
        }while(System.nanoTime()<until);
        return listing(eth);
    }
    public static void main(String[] args) {
        JSONObject j=new JSONObject(); ParcelFileDescriptor fd=null; Object eth=null; Method include=null;
        String name=null; boolean changed=false;
        try {
            j.put("scope","ISOLATED_AVD_ONLY");j.put("uid",Process.myUid());j.put("sdk",Build.VERSION.SDK_INT);
            j.put("fingerprint",Build.FINGERPRINT);j.put("tethering","NOT_STARTED");
            if(args.length!=1||!"--isolated-avd".equals(args[0])||Process.myUid()!=2000)throw new IllegalStateException("isolated shell fixture only");
            Method cm=Probe.class.getDeclaredMethod("shellContext"); cm.setAccessible(true);
            Context ctx=(Context)cm.invoke(new Probe());
            if(ctx.getPackageManager().getApplicationInfo(ctx.getPackageName(),0).uid!=Process.myUid())throw new SecurityException("attribution");
            eth=ctx.getSystemService("ethernet");Object test=ctx.getSystemService("test_network"),tether=ctx.getSystemService("tethering");
            if(eth==null||test==null||tether==null||activeTethering(tether))throw new IllegalStateException("required idle fixture services absent");
            include=eth.getClass().getMethod("setIncludeTestInterfaces",boolean.class);
            TreeSet<String> sentinel=listing(eth);j.put("initial_filter_list",new JSONArray(sentinel));
            if(sentinel.isEmpty())throw new IllegalStateException("no read-only sentinel");
            for(String n:sentinel)if(n.startsWith("testtap")||NetworkInterface.getByName(n)==null)throw new IllegalStateException("invalid sentinel");
            java.util.Enumeration<NetworkInterface> nets=NetworkInterface.getNetworkInterfaces();
            while(nets.hasMoreElements())if(nets.nextElement().getName().startsWith("testtap"))throw new IllegalStateException("unexpected preexisting testtap");
            Object tap=test.getClass().getMethod("createTapInterface").invoke(test);
            fd=(ParcelFileDescriptor)tap.getClass().getMethod("getFileDescriptor").invoke(tap);
            name=(String)tap.getClass().getMethod("getInterfaceName").invoke(tap);j.put("own_tap",name);
            if(fd==null||!fd.getFileDescriptor().valid()||NetworkInterface.getByName(name)==null||!name.startsWith("testtap"))throw new IllegalStateException("invalid owned TAP");
            TreeSet<String> off=listing(eth);j.put("off_list",new JSONArray(off));
            if(!off.equals(sentinel))throw new IllegalStateException("baseline not OFF or query failed; do not change flag");
            include.invoke(eth,true);changed=true;
            TreeSet<String> on=waitList(eth,sentinel,name,true);j.put("on_list",new JSONArray(on));
            TreeSet<String> expected=new TreeSet<>(sentinel);expected.add(name);
            if(!on.equals(expected))throw new IllegalStateException("ON not distinguished");
            include.invoke(eth,false);
            TreeSet<String> restored=waitList(eth,sentinel,name,false);j.put("off_restored_list",new JSONArray(restored));
            j.put("own_tap_still_exists_at_off",NetworkInterface.getByName(name)!=null);
            if(!restored.equals(sentinel)||NetworkInterface.getByName(name)==null||activeTethering(tether))throw new IllegalStateException("OFF not distinguished");
            // The first OFF observation deliberately keeps our TAP alive; turn ON again
            // so RTM_DELLINK is processed before the final restore.
            include.invoke(eth,true);
            TreeSet<String> again=waitList(eth,sentinel,name,true);j.put("on_before_close",new JSONArray(again));
            Method available=eth.getClass().getMethod("isAvailable",String.class);
            long before=System.nanoTime()+TimeUnit.SECONDS.toNanos(5);
            while(!(Boolean)available.invoke(eth,name)&&System.nanoTime()<before)Thread.sleep(100);
            boolean trackedBefore=(Boolean)available.invoke(eth,name);j.put("tracked_before_close",trackedBefore);
            if(!again.equals(expected)||!trackedBefore)throw new IllegalStateException("owned tap not tracked while ON");
            fd.close();fd=null;j.put("fd_close","OK");
            long until=System.nanoTime()+TimeUnit.SECONDS.toNanos(10);
            while((NetworkInterface.getByName(name)!=null||(Boolean)available.invoke(eth,name))&&System.nanoTime()<until)Thread.sleep(100);
            boolean removed=NetworkInterface.getByName(name)==null;
            boolean tracked=(Boolean)available.invoke(eth,name);
            j.put("tap_removed_while_on",removed);j.put("tracked_after_close_while_on",tracked);
            if(!removed||tracked)throw new IllegalStateException("actual tracker removal not observed");
            include.invoke(eth,false);
            TreeSet<String> finalOff=waitList(eth,sentinel,name,false);
            j.put("final_off",new JSONArray(finalOff));
            if(!finalOff.equals(sentinel)||activeTethering(tether))throw new IllegalStateException("final state not restored");
            changed=false;j.put("verdict","FLAG_FILTER_AND_TRACKER_CLEANUP_PASS");
        }catch(Throwable t){try{j.put("verdict","FLAG_FILTER_UNQUALIFIED");j.put("error",t.toString());}catch(Exception ignored){}}
        finally{
            try{if(changed&&include!=null&&eth!=null){
                include.invoke(eth,true);
                Method available=eth.getClass().getMethod("isAvailable",String.class);
                if(fd!=null){fd.close();fd=null;j.put("fd_close","OK");}
                long until=System.nanoTime()+TimeUnit.SECONDS.toNanos(10);
                while(name!=null&&(NetworkInterface.getByName(name)!=null||(Boolean)available.invoke(eth,name))&&System.nanoTime()<until)Thread.sleep(100);
                if(name==null||(NetworkInterface.getByName(name)==null&&!(Boolean)available.invoke(eth,name))){include.invoke(eth,false);j.put("restore_requested",true);}
                else j.put("restore_error","tracker removal not observed; no premature OFF");
            }}catch(Exception e){try{j.put("restore_error",e.toString());}catch(Exception ignored){}}
            try{if(fd!=null){fd.close();j.put("fd_close","OK");}
                if(name!=null){long until=System.nanoTime()+TimeUnit.SECONDS.toNanos(8);
                    while(NetworkInterface.getByName(name)!=null&&System.nanoTime()<until)Thread.sleep(100);
                    j.put("tap_removed",NetworkInterface.getByName(name)==null);}
                if(eth!=null)j.put("final_filter_list",new JSONArray(listing(eth)));
            }catch(Exception e){try{j.put("cleanup_error",e.toString());}catch(Exception ignored){}}
            System.out.println("WBD_FLAG_JSON="+j);System.out.flush();System.exit(0);
        }
    }
}
