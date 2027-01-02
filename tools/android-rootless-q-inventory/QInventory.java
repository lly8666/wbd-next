package org.wbdnext.rootlessprobe;

import android.content.Context;
import android.os.Build;
import android.os.Process;
import android.os.IBinder;
import android.os.ParcelFileDescriptor;
import org.json.*;
import java.lang.reflect.*;
import java.net.NetworkInterface;
import java.util.*;

public final class QInventory {
    private final JSONObject out=new JSONObject();
    private void put(String k,Object v)throws Exception{out.put(k,v==null?JSONObject.NULL:v);}
    private static Throwable cause(Throwable t){while(t instanceof InvocationTargetException&&t.getCause()!=null)t=t.getCause();return t;}
    private static String error(Throwable t){t=cause(t);return t.getClass().getName()+": "+String.valueOf(t.getMessage());}
    private static Context context()throws Exception{
        Method m=Probe.class.getDeclaredMethod("shellContext");m.setAccessible(true);return (Context)m.invoke(new Probe());
    }
    private static JSONObject query(Object service,Class<?> api,String name,Class<?>[] types,Object...args){
        JSONObject o=new JSONObject();
        try{
            Object value=api.getMethod(name,types).invoke(service,args);
            o.put("status","OK");
            if(value instanceof String[])o.put("value",new JSONArray(Arrays.asList((String[])value)));
            else o.put("value",value==null?JSONObject.NULL:String.valueOf(value));
        }catch(Throwable t){try{o.put("status","ERROR");o.put("error",error(t));}catch(Exception ignored){}}
        return o;
    }
    private void run()throws Exception{
        put("schema",1);put("api",Build.VERSION.SDK_INT);put("fingerprint",Build.FINGERPRINT);put("build_type",Build.TYPE);put("uid",Process.myUid());
        put("scope","READ_ONLY_NETWORK_MANAGEMENT_INVENTORY_WITH_TEMPORARY_TAP");
        if(Process.myUid()!=2000){put("verdict","NOT_SHELL_UID");return;}
        Context ctx=context();String op=(String)Context.class.getMethod("getOpPackageName").invoke(ctx);
        String[] owned=ctx.getPackageManager().getPackagesForUid(Process.myUid());
        boolean matches=owned!=null&&Arrays.asList(owned).contains(op);put("op_package",op);put("identity_matches",matches);
        if(!matches){put("verdict","HARNESS_IDENTITY_MISMATCH");return;}
        JSONObject p=new JSONObject();
        for(String name:new String[]{"CONNECTIVITY_INTERNAL","NETWORK_SETTINGS","MANAGE_TEST_NETWORKS","TETHER_PRIVILEGED","NETWORK_STACK"})
            p.put(name,ctx.checkPermission("android.permission."+name,Process.myPid(),Process.myUid())==0);
        put("permissions",p);
        put("feature_ethernet",ctx.getPackageManager().hasSystemFeature("android.hardware.ethernet"));
        put("feature_usb_host",ctx.getPackageManager().hasSystemFeature("android.hardware.usb.host"));
        Class<?> manager=Class.forName("android.os.ServiceManager");
        Method get=manager.getMethod("getService",String.class);
        Map<String,IBinder> services=new LinkedHashMap<>();
        for(String n:new String[]{"network_management","connectivity","ethernet","tethering","test_network"}){
            try{IBinder b=(IBinder)get.invoke(null,n);services.put(n,b);put(n+"_binder",b!=null);}
            catch(Throwable t){put(n+"_binder",error(t));}
        }
        IBinder b=services.get("network_management");
        if(b==null){put("verdict","NO_NETWORK_MANAGEMENT_BINDER");return;}
        Class<?> api=Class.forName("android.os.INetworkManagementService");
        Class<?> stub=Class.forName("android.os.INetworkManagementService$Stub");
        Object service=stub.getMethod("asInterface",IBinder.class).invoke(null,b);
        JSONObject q=new JSONObject();
        q.put("forwarding_state",query(service,api,"getIpForwardingEnabled",new Class<?>[]{}));
        q.put("sharing_state",query(service,api,"isTetheringStarted",new Class<?>[]{}));
        q.put("shared_interfaces",query(service,api,"listTetheredInterfaces",new Class<?>[]{}));
        // Read state before/after the temporary test FD; no forwarding, routing,
        // address, NAT, permission, or tethering configuration is ever changed here.
        Object test=ctx.getSystemService("test_network");ParcelFileDescriptor fd=null;String name=null;
        if(test!=null)try{
            Object t=test.getClass().getMethod("createTapInterface").invoke(test);
            fd=(ParcelFileDescriptor)t.getClass().getMethod("getFileDescriptor").invoke(t);
            name=(String)t.getClass().getMethod("getInterfaceName").invoke(t);
            put("tap_name",name);put("tap_valid",fd!=null&&fd.getFileDescriptor().valid()&&NetworkInterface.getByName(name)!=null);
            q.put("owned_interface_readback",query(service,api,"getInterfaceConfig",new Class<?>[]{String.class},name));
        }catch(Throwable t){put("tap_error",error(t));}
        finally{
            if(fd!=null){fd.close();put("tap_fd_close","OK");}
            if(name!=null){for(int i=0;i<50&&NetworkInterface.getByName(name)!=null;i++)Thread.sleep(100);put("tap_removed",NetworkInterface.getByName(name)==null);}
        }
        q.put("forwarding_after",query(service,api,"getIpForwardingEnabled",new Class<?>[]{}));
        q.put("sharing_after",query(service,api,"isTetheringStarted",new Class<?>[]{}));
        q.put("interfaces_after",query(service,api,"listTetheredInterfaces",new Class<?>[]{}));
        put("read_only",q);put("verdict","INVENTORY_FINISHED_NO_FORWARDING_OR_NAT_TEST");
    }
    public static void main(String[] args){
        QInventory p=new QInventory();
        try{p.run();}catch(Throwable t){try{p.put("fatal",error(t));p.put("verdict","PROBE_ERROR");}catch(Exception ignored){}}
        System.out.println("WBD_Q_INVENTORY_JSON="+p.out);System.out.flush();System.exit(0);
    }
}
