package org.wbdnext.rootlessprobe;
import android.content.Context;
import android.net.*;
import android.os.*;
import android.system.*;
import java.io.*;
import java.lang.reflect.*;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.util.*;
import java.util.concurrent.*;
import org.json.*;

/** NMS pair diagnostic: only a disposable stock Q instance with no external host uplink. */
public final class QPair {
    final JSONObject out=new JSONObject();
    final String nonce;final boolean uiConfirmed;
    Context ctx;ConnectivityManager cm;Object nms,test;Class<?> api;
    final ArrayList<Owned> owned=new ArrayList<>();
    final ArrayList<String[]> pairs=new ArrayList<>();
    boolean flagAttempt=false,baselineKnown=false;
    Map<String,String> pre,prePair;
    String preRoute,routeBeforePair;
    static final byte[] A={(byte)198,18,70,2},B={(byte)198,18,71,2};
    QPair(String n,boolean u){nonce=n;uiConfirmed=u;}
    static String err(Throwable x){while(x instanceof InvocationTargetException&&x.getCause()!=null)x=x.getCause();return x.getClass().getName()+": "+String.valueOf(x.getMessage());}
    static String read(String path)throws Exception{try(BufferedReader r=new BufferedReader(new FileReader(path))){StringBuilder b=new StringBuilder();for(String s;(s=r.readLine())!=null;)b.append(s).append("\n");return b.toString().trim();}}
    static String command(String...args)throws Exception{
        java.lang.Process p=new ProcessBuilder(args).redirectErrorStream(true).start();
        StringBuilder b=new StringBuilder();try(BufferedReader r=new BufferedReader(new InputStreamReader(p.getInputStream()))){for(String s;(s=r.readLine())!=null;)b.append(s).append("\n");}
        if(p.waitFor()!=0)throw new IOException("readback failed: "+b);
        String[] a=b.toString().trim().split("\n");Arrays.sort(a);return String.join("\n",a);
    }
    void put(String k,Object v)throws Exception{out.put(k,v==null?JSONObject.NULL:v);}
    void need(boolean ok,String msg)throws Exception{if(!ok)throw new IllegalStateException(msg);}
    Object call(String name,Class<?>[] types,Object...args)throws Exception{return api.getMethod(name,types).invoke(nms,args);}
    boolean forwarding()throws Exception{return (Boolean)call("getIpForwardingEnabled",new Class<?>[]{});}
    boolean sharing()throws Exception{return (Boolean)call("isTetheringStarted",new Class<?>[]{});}
    String[] shared()throws Exception{return (String[])call("listTetheredInterfaces",new Class<?>[]{});}
    boolean idle()throws Exception{return !sharing()&&shared().length==0;}
    void inventory(String phase)throws Exception{put(phase+"_requester_nonempty",forwarding());put(phase+"_sharing",sharing());put(phase+"_shared_interfaces",new JSONArray(Arrays.asList(shared())));put(phase+"_default_network",cm.getActiveNetwork()==null?"NONE":"PRESENT");}
    static Map<String,String> sysctl()throws Exception{
        TreeMap<String,String> m=new TreeMap<>();
        m.put("ipv4/ip_forward",read("/proc/sys/net/ipv4/ip_forward"));
        for(String family:new String[]{"ipv4","ipv6"}){
            File f=new File("/proc/sys/net/"+family+"/conf");
            String[] names=f.list();if(names==null||names.length==0)throw new IOException("cannot enumerate "+f);
            for(String name:names){
                if(!name.matches("[A-Za-z0-9_.-]+"))throw new IOException("unknown conf name");
                String base=family+"/conf/"+name;
                for(String field:new String[]{"forwarding","accept_redirects"})m.put(base+"/"+field,read("/proc/sys/net/"+base+"/"+field));
                if(family.equals("ipv4"))m.put(base+"/send_redirects",read("/proc/sys/net/"+base+"/send_redirects"));
            }
        }
        for(String value:m.values())if(!value.matches("[01]"))throw new IOException("nonboolean readback");
        return m;
    }
    static boolean off(Map<String,String> m){return "0".equals(m.get("ipv4/ip_forward"))&&"0".equals(m.get("ipv6/conf/all/forwarding"));}
    static boolean on(Map<String,String> m){return "1".equals(m.get("ipv4/ip_forward"))&&"1".equals(m.get("ipv6/conf/all/forwarding"));}
    static boolean redirectsAtBaseline(Map<String,String> m){for(Map.Entry<String,String> e:m.entrySet())if(e.getKey().endsWith("/accept_redirects")&&!"0".equals(e.getValue()))return false;return true;}
    static String routes()throws Exception{return command("/system/bin/ip","-4","rule","show")+"\n"+command("/system/bin/ip","-6","rule","show")+"\n"+command("/system/bin/ip","-4","route","show","table","all")+"\n"+command("/system/bin/ip","-6","route","show","table","all");}
    static class Owned {
        String name;ParcelFileDescriptor fd;Network network;ConnectivityManager.NetworkCallback cb;Binder owner;
    }
    Owned make(String addr)throws Exception{
        Object ti=test.getClass().getMethod("createTunInterface",LinkAddress[].class).invoke(test,(Object)new LinkAddress[]{LinkAddress.class.getConstructor(String.class).newInstance(addr)});
        Owned o=new Owned();o.fd=(ParcelFileDescriptor)ti.getClass().getMethod("getFileDescriptor").invoke(ti);o.name=(String)ti.getClass().getMethod("getInterfaceName").invoke(ti);
        owned.add(o);need(o.name.startsWith("testtun")&&o.fd.getFileDescriptor().valid(),"unexpected interface/FD");
        o.owner=new Binder();final ArrayBlockingQueue<Network> q=new ArrayBlockingQueue<>(1);
        o.cb=new ConnectivityManager.NetworkCallback(){@Override public void onAvailable(Network n){q.offer(n);}};
        NetworkRequest.Builder rb=new NetworkRequest.Builder();NetworkRequest.Builder.class.getMethod("clearCapabilities").invoke(rb);
        NetworkRequest request=rb.addTransportType(7).setNetworkSpecifier(o.name).build();
        cm.requestNetwork(request,o.cb);
        test.getClass().getMethod("setupTestNetwork",String.class,IBinder.class).invoke(test,o.name,o.owner);
        o.network=q.poll(12,TimeUnit.SECONDS);need(o.network!=null,"no owned test network callback");
        long stop=SystemClock.elapsedRealtime()+5000;LinkProperties lp=null;NetworkCapabilities cap=null;
        while(SystemClock.elapsedRealtime()<stop){
            lp=cm.getLinkProperties(o.network);cap=cm.getNetworkCapabilities(o.network);
            if(lp!=null&&o.name.equals(lp.getInterfaceName())&&cap!=null)break;Thread.sleep(100);
        }
        need(lp!=null&&o.name.equals(lp.getInterfaceName())&&cap!=null&&cap.hasTransport(7)&&!cap.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)&&cm.getActiveNetwork()==null,"test network not isolated");
        JSONObject r=new JSONObject();r.put("interface",o.name);r.put("network",o.network.toString());r.put("link",lp.toString());r.put("capabilities",cap.toString());out.accumulate("owned_networks",r);
        return o;
    }
    void pair(Owned a,Owned b)throws Exception{need(a!=b&&owned.contains(a)&&owned.contains(b),"unowned pair");call("startInterfaceForwarding",new Class<?>[]{String.class,String.class},a.name,b.name);pairs.add(new String[]{a.name,b.name});}
    static int u16(byte[] b,int i){return ((b[i]&255)<<8)+(b[i+1]&255);}
    static void s16(byte[] b,int i,int n){b[i]=(byte)(n>>8);b[i+1]=(byte)n;}
    static int check(byte[] b,int len){int n=0;for(int i=0;i<len;i+=2)n+=u16(b,i);while((n>>>16)!=0)n=(n&65535)+(n>>>16);return (~n)&65535;}
    static byte[] packet(byte[] src,byte[] dst,int sp,int dp,byte[] data){
        byte[] b=new byte[28+data.length];b[0]=0x45;s16(b,2,b.length);b[8]=64;b[9]=17;
        System.arraycopy(src,0,b,12,4);System.arraycopy(dst,0,b,16,4);s16(b,10,check(b,20));s16(b,20,sp);s16(b,22,dp);s16(b,24,data.length+8);System.arraycopy(data,0,b,28,data.length);return b;
    }
    static byte[] utf(String s){return s.getBytes(StandardCharsets.US_ASCII);}
    static void send(Owned o,byte[] b)throws Exception{needStatic(Os.write(o.fd.getFileDescriptor(),b,0,b.length)==b.length,"short TUN write");}
    static void needStatic(boolean good,String msg)throws Exception{if(!good)throw new IOException(msg);}
    static int await(Owned o,byte[] src,byte[] dst,int sp,int dp,byte[] data,long duration)throws Exception{
        long end=SystemClock.elapsedRealtime()+duration;
        while(SystemClock.elapsedRealtime()<end){
            StructPollfd p=new StructPollfd();p.fd=o.fd.getFileDescriptor();p.events=(short)OsConstants.POLLIN;
            if(Os.poll(new StructPollfd[]{p},200)<=0||(p.revents&OsConstants.POLLIN)==0)continue;
            byte[] b=new byte[2048];int n=Os.read(o.fd.getFileDescriptor(),b,0,b.length);
            if(n!=28+data.length||b[0]!=0x45||b[9]!=17||u16(b,20)!=sp||u16(b,22)!=dp||u16(b,24)!=8+data.length)continue;
            if(!Arrays.equals(Arrays.copyOfRange(b,12,16),src)||!Arrays.equals(Arrays.copyOfRange(b,16,20),dst)||!Arrays.equals(Arrays.copyOfRange(b,28,n),data))continue;
            return b[8]&255;
        }return -1;
    }
    void execute()throws Exception{
        put("scope","DISPOSABLE_ISOLATED_API29_TEST_NETWORKS_ONLY");put("uid",android.os.Process.myUid());put("sdk",Build.VERSION.SDK_INT);put("fingerprint",Build.FINGERPRINT);put("type",Build.TYPE);put("CapPrm",read("/proc/self/status").replaceAll("(?s).*CapPrm:\\s*([0-9a-f]+).*","$1"));put("CapEff",read("/proc/self/status").replaceAll("(?s).*CapEff:\\s*([0-9a-f]+).*","$1"));
        need(Build.VERSION.SDK_INT==29&&"user".equals(Build.TYPE)&&Build.FINGERPRINT.contains("google/sdk_gphone")&&Build.FINGERPRINT.endsWith("user/release-keys")&&android.os.Process.myUid()==2000&&"0000000000000000".equals(out.getString("CapPrm"))&&"0000000000000000".equals(out.getString("CapEff"))&&nonce.matches("[0-9a-f]{32}"),"not qualified stock shell");
        Method context=Probe.class.getDeclaredMethod("shellContext");context.setAccessible(true);ctx=(Context)context.invoke(new Probe());
        String op=(String)Context.class.getMethod("getOpPackageName").invoke(ctx);put("op_package",op);
        need("com.android.shell".equals(op)&&Arrays.asList(ctx.getPackageManager().getPackagesForUid(android.os.Process.myUid())).contains(op),"shell attribution mismatch");
        JSONObject perms=new JSONObject();for(String p:new String[]{"MANAGE_TEST_NETWORKS","CONNECTIVITY_INTERNAL","NETWORK_STACK","TETHER_PRIVILEGED"})perms.put(p,ctx.checkPermission("android.permission."+p,android.os.Process.myPid(),android.os.Process.myUid())==0);put("permissions",perms);
        need(perms.getBoolean("MANAGE_TEST_NETWORKS")&&perms.getBoolean("CONNECTIVITY_INTERNAL")&&!perms.getBoolean("NETWORK_STACK"),"permissions differ");
        cm=(ConnectivityManager)ctx.getSystemService(Context.CONNECTIVITY_SERVICE);test=ctx.getSystemService("test_network");
        IBinder b=(IBinder)Class.forName("android.os.ServiceManager").getMethod("getService",String.class).invoke(null,"network_management");
        api=Class.forName("android.os.INetworkManagementService");nms=Class.forName("android.os.INetworkManagementService$Stub").getMethod("asInterface",IBinder.class).invoke(null,b);
        inventory("before");int airplane=android.provider.Settings.Global.getInt(ctx.getContentResolver(),android.provider.Settings.Global.AIRPLANE_MODE_ON,0);put("airplane_mode_ui_confirmed",uiConfirmed);put("airplane_mode_readback",airplane);need(uiConfirmed&&airplane==1,"ordinary airplane mode UI not confirmed");need(!forwarding()&&idle()&&cm.getActiveNetwork()==null,"existing forwarding/sharing/default network");
        pre=sysctl();put("before_sysctl",new JSONObject(pre));need(off(pre)&&redirectsAtBaseline(pre),"initial forward/redirect state not suitable");
        preRoute=routes();put("before_routes",preRoute);baselineKnown=true;
        Owned a=make("198.18.70.1/24"),z=make("198.18.71.1/24");need(!a.name.equals(z.name)&&!a.network.equals(z.network),"same owned network");
        prePair=sysctl();put("pre_pair_sysctl",new JSONObject(prePair));need(off(prePair)&&redirectsAtBaseline(prePair)&&!forwarding()&&idle()&&cm.getActiveNetwork()==null,"prepair state changed");
        routeBeforePair=routes();put("pre_pair_routes",routeBeforePair);
        pair(a,z);pair(z,a);String routeWithPair=routes();put("pair_routes",routeWithPair);put("pair_added",!routeBeforePair.equals(routeWithPair));
        need(routeWithPair.contains("iif "+a.name)&&routeWithPair.contains("iif "+z.name)&&!routeBeforePair.equals(routeWithPair),"no pair rule readback");
        byte[] offToken=utf("off/"+nonce);send(a,packet(A,B,34321,34322,offToken));int offResult=await(z,A,B,34321,34322,offToken,1800);put("off_negative_ttl",offResult);need(offResult==-1,"OFF unexpectedly forwarded");
        need(!forwarding()&&idle()&&cm.getActiveNetwork()==null,"owner changed before enabling");
        flagAttempt=true;call("setIpForwardingEnabled",new Class<?>[]{boolean.class},true);
        inventory("on");Map<String,String> active=sysctl();put("on_sysctl",new JSONObject(active));need(forwarding()&&on(active)&&idle()&&cm.getActiveNetwork()==null,"forward state not confirmed or unrelated owner present");
        JSONArray proofs=new JSONArray();
        for(int i=0;i<3;i++){
            byte[] token=utf("test/"+nonce+"/"+i),reply=utf("reply/"+nonce+"/"+i);
            send(a,packet(A,B,34321,34322,token));int forward=await(z,A,B,34321,34322,token,1400);int ret=-1;
            if(forward==63){send(z,packet(B,A,34322,34321,reply));ret=await(a,B,A,34322,34321,reply,1400);}
            JSONObject item=new JSONObject();item.put("id",i);item.put("B_ttl",forward);item.put("A_reply_ttl",ret);proofs.put(item);
        }put("owned_udp_proofs",proofs);boolean good=true;for(int i=0;i<proofs.length();i++){JSONObject q=proofs.getJSONObject(i);good &= q.getInt("B_ttl")==63&&q.getInt("A_reply_ttl")==63;}put("forwarding_verdict",good?"PASS_PRIVATE_PAIR_STD_UDP":"NO_COMPLETE_FORWARD_WITH_EXISTING_SYSTEM_RULES");
    }
    void cleanup()throws Exception{
        if(nms==null||cm==null)return;
        JSONArray errors=new JSONArray();boolean stateOK=true;
        if(flagAttempt){
            try{if(!idle()||cm.getActiveNetwork()!=null)throw new IllegalStateException("unrelated owner/default appeared; do not change shared flag");call("setIpForwardingEnabled",new Class<?>[]{boolean.class},false);put("flag_stop","OK");}
            catch(Throwable t){stateOK=false;errors.put(err(t));}
        }
        for(int i=pairs.size()-1;i>=0;i--)try{String[] p=pairs.get(i);call("stopInterfaceForwarding",new Class<?>[]{String.class,String.class},p[0],p[1]);}catch(Throwable t){stateOK=false;errors.put(err(t));}
        if(routeBeforePair!=null)try{String r=routes();put("after_pair_routes",r);boolean same=routeBeforePair.equals(r);put("pair_routes_restored_before_fd_close",same);stateOK&=same;}catch(Throwable t){stateOK=false;errors.put(err(t));}
        if(prePair!=null)try{Map<String,String> m=sysctl();put("after_pair_sysctl",new JSONObject(m));boolean eq=prePair.equals(m);put("pair_sysctl_restored",eq);stateOK&=eq;}catch(Throwable t){stateOK=false;errors.put(err(t));}
        for(Owned o:owned){
            try{if(o.network!=null)test.getClass().getMethod("teardownTestNetwork",Network.class).invoke(test,o.network);}catch(Throwable t){stateOK=false;errors.put(err(t));}
            try{if(o.cb!=null)cm.unregisterNetworkCallback(o.cb);}catch(Throwable t){stateOK=false;errors.put(err(t));}
            try{if(o.fd!=null)o.fd.close();}catch(Throwable t){stateOK=false;errors.put(err(t));}
        }
        for(int k=0;k<30;k++){boolean all=true;for(Owned o:owned)if(NetworkInterface.getByName(o.name)!=null)all=false;if(all)break;Thread.sleep(100);}
        boolean removed=true;for(Owned o:owned)removed &= NetworkInterface.getByName(o.name)==null;put("test_interfaces_removed",removed);stateOK &= removed;
        inventory("after");
        if(baselineKnown){try{Map<String,String> now=sysctl();String rr=routes();put("after_sysctl",new JSONObject(now));put("after_routes",rr);put("initial_sysctl_restored",pre.equals(now));put("initial_routes_restored",preRoute.equals(rr));stateOK &= pre.equals(now)&&preRoute.equals(rr)&&!forwarding()&&idle()&&cm.getActiveNetwork()==null;}catch(Throwable t){stateOK=false;errors.put(err(t));}}
        put("cleanup_errors",errors);put("resource_state_restored",stateOK&&baselineKnown);
    }
    public static void main(String[] args){QPair q=new QPair(args.length>0?args[0]:"",args.length==2&&"CONFIRMED".equals(args[1]));try{q.execute();}catch(Throwable t){try{q.put("gate_or_trial_error",err(t));}catch(Exception ignored){}}finally{try{q.cleanup();}catch(Throwable t){try{q.put("cleanup_error",err(t));}catch(Exception ignored){}}}System.out.println("H3442_JSON="+q.out);System.out.flush();System.exit(0);}
}