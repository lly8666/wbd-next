package org.wbdnext.android.outer;
import android.content.Context;
import android.os.Build;
import android.os.Looper;
import android.os.Process;
import org.json.*;
import java.io.*;
import java.lang.reflect.*;
import java.net.NetworkInterface;
import java.util.*;
import java.util.concurrent.*;

/** Shared read-only context and legacy baseline inventory, extracted from H3439. */
final class OuterCarrierInventory {
    private final JSONObject out=new JSONObject();
    private void put(String k,Object v)throws Exception{out.put(k,v==null?JSONObject.NULL:v);}
    private static String describe(Throwable t){while(t instanceof InvocationTargetException&&t.getCause()!=null)t=t.getCause();return t.toString();}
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

    JSONObject legacyInventory(Context ctx, JSONObject permissions) throws Exception {
        JSONObject j=new JSONObject();
        j.put("scope","READ_ONLY");j.put("active_probe","NOT_RUN");
        j.put("feature_ethernet",ctx.getPackageManager().hasSystemFeature("android.hardware.ethernet"));
        j.put("feature_usb_host",ctx.getPackageManager().hasSystemFeature("android.hardware.usb.host"));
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


    static JSONObject permissions(Context ctx)throws Exception{
        JSONObject p=new JSONObject();
        for(String n:new String[]{"MANAGE_TEST_NETWORKS","NETWORK_SETTINGS","TETHER_PRIVILEGED","NETWORK_STACK","CONNECTIVITY_INTERNAL"})
            p.put(n,ctx.checkPermission("android.permission."+n,Process.myPid(),Process.myUid())==0);
        return p;
    }
    static boolean ownAttribution(Context ctx)throws Exception{
        String op=(String)Context.class.getMethod("getOpPackageName").invoke(ctx);
        String[] owned=ctx.getPackageManager().getPackagesForUid(Process.myUid());
        return op!=null&&owned!=null&&Arrays.asList(owned).contains(op)
            &&ctx.getPackageManager().getApplicationInfo(ctx.getPackageName(),0).uid==Process.myUid();
    }
    static boolean authorized(JSONObject p){
        return p.optBoolean("MANAGE_TEST_NETWORKS")&&p.optBoolean("NETWORK_SETTINGS")&&p.optBoolean("TETHER_PRIVILEGED");
    }
    static JSONObject namedVirtual(Context ctx)throws Exception{
        JSONObject j=new JSONObject();
        try{
            Object t=ctx.getSystemService("tethering"),test=ctx.getSystemService("test_network");
            if(t==null||test==null)throw new IllegalStateException("services unavailable");
            test.getClass().getMethod("createTapInterface");
            int type=t.getClass().getField("TETHERING_VIRTUAL").getInt(null);
            if(type!=7)throw new IllegalStateException("unexpected virtual type");j.put("virtual_type",type);
            Class<?> b=Class.forName("android.net.TetheringManager$TetheringRequest$Builder");
            Class<?> r=Class.forName("android.net.TetheringManager$TetheringRequest");
            Class<?> cb=Class.forName("android.net.TetheringManager$StartTetheringCallback");
            b.getConstructor(int.class);b.getMethod("setInterfaceName",String.class);
            t.getClass().getMethod("startTethering",r,Executor.class,cb);t.getClass().getMethod("stopTethering",int.class);
            activeMethod(t);j.put("named_virtual","AVAILABLE");
        }catch(Throwable t){j.put("named_virtual",describe(t));}
        return j;
    }
    static Method activeMethod(Object tether)throws Exception{
        try{return tether.getClass().getMethod("getTetheredIfaces");}
        catch(NoSuchMethodException e){return tether.getClass().getMethod("getTetheredInterfaces");}
    }
    static Set<String> values(Object o)throws Exception{
        TreeSet<String> result=new TreeSet<>();
        if(o instanceof Collection)for(Object x:(Collection<?>)o)result.add(String.valueOf(x));
        else if(o!=null&&o.getClass().isArray())for(int i=0;i<Array.getLength(o);i++)result.add(String.valueOf(Array.get(o,i)));
        else throw new IllegalStateException("Unexpected inventory response");
        return result;
    }
    static boolean onlyOwn(Set<String> list,String own){return list.isEmpty()||(own!=null&&list.size()==1&&list.contains(own));}
    static boolean sharingIdle(Set<String> active)throws Exception{
        if(!active.isEmpty())return false;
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

}
