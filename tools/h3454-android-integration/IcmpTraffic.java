package org.wbdnext.icmpwitness;
import android.app.*;
import android.content.*;
import android.net.*;
import android.os.Bundle;
import android.os.SystemClock;
import android.widget.TextView;
import java.io.*;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.util.*;

/** Independent ordinary application; no protected sockets, explicit binding or privileged API. */
public final class IcmpTraffic extends Instrumentation {
    private Bundle args;private Activity foreground;
    public static final class Foreground extends Activity {
        @Override public void onCreate(Bundle s){super.onCreate(s);TextView v=new TextView(this);v.setText("Owned ordinary business witness");setContentView(v);}
    }
    @Override public void onCreate(Bundle s){super.onCreate(s);args=s;start();}
    private int importance(){ActivityManager.RunningAppProcessInfo i=new ActivityManager.RunningAppProcessInfo();ActivityManager.getMyMemoryState(i);return i.importance;}
    private boolean focused(){final boolean[] f={false};if(foreground!=null)runOnMainSync(()->f[0]=foreground.hasWindowFocus());return f[0];}
    private void foreground(Bundle out)throws Exception{
        Intent i=new Intent(getTargetContext(),Foreground.class);i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);foreground=startActivitySync(i);waitForIdleSync();
        long end=SystemClock.elapsedRealtime()+6000;do {if(focused()&&importance()==ActivityManager.RunningAppProcessInfo.IMPORTANCE_FOREGROUND){out.putString("foreground","true");return;}SystemClock.sleep(100);}while(SystemClock.elapsedRealtime()<end);
        throw new IllegalStateException("ordinary foreground witness unavailable");
    }
    static void require(boolean b,String detail){if(!b)throw new IllegalStateException(detail);}
    static byte[] data(int n,int salt){byte[] b=new byte[n];for(int i=0;i<n;i++)b[i]=(byte)(i*17+i/251+salt);return b;}
    static byte[] bytes(String s){return s.getBytes(StandardCharsets.US_ASCII);}
    static String sha(byte[] b)throws Exception{StringBuilder s=new StringBuilder();for(byte x:MessageDigest.getInstance("SHA-256").digest(b))s.append(String.format(Locale.ROOT,"%02x",x&255));return s.toString();}
    private long verifyNetwork(Bundle o,String stage,boolean business,String lease,InetAddress target)throws Exception{
        ConnectivityManager cm=(ConnectivityManager)getTargetContext().getSystemService(Context.CONNECTIVITY_SERVICE);
        Network n=cm.getActiveNetwork();require(n!=null,"ordinary app no active network");NetworkCapabilities cap=cm.getNetworkCapabilities(n);LinkProperties lp=cm.getLinkProperties(n);
        require(cap!=null&&lp!=null,"active network no properties");
        String iface=lp.getInterfaceName();boolean vpn=cap.hasTransport(NetworkCapabilities.TRANSPORT_VPN);
        require(business?vpn:cap.hasTransport(NetworkCapabilities.TRANSPORT_WIFI)&&!vpn,"unexpected active network transport");
        if(business){
            require(args.getString("tun_iface").equals(iface)&&Long.parseLong(args.getString("vpn_handle"))==n.getNetworkHandle(),"actual VPN handle/interface differs from product readback");
        }else require("wlan0".equals(iface),"not owned Wi-Fi control");
        boolean address=false,route=false,defaultV4=false;for(LinkAddress a:lp.getLinkAddresses())if(lease.equals(a.getAddress().getHostAddress())){address=true;if(business)require(a.getPrefixLength()==32,"auth lease link prefix differs");}
        for(RouteInfo r:lp.getRoutes())if(r.getDestination()!=null&&r.getDestination().getAddress() instanceof Inet4Address){
            if(r.getDestination().contains(target))route=true;
            if(r.getDestination().getPrefixLength()==0)defaultV4=true;
        }
        require(address&&route,"actual active link lacks expected lease/source or business route");
        o.putString(stage+"_network_handle",Long.toString(n.getNetworkHandle()));o.putString(stage+"_iface",iface);o.putString(stage+"_lease",lease);
        o.putString(stage+"_transport",vpn?"VPN":"WIFI");o.putString(stage+"_ipv4_default_route",Boolean.toString(defaultV4));o.putString(stage+"_link_mtu",Integer.toString(lp.getMtu()));
        return n.getNetworkHandle();
    }
    private void ping(Bundle o,String tag,String address)throws Exception{
        // Android's real executable from this application process, never adb shell
        // UID, never su, no -I/physical binding, no VpnService.protect().
        String[] argv={"/system/bin/ping","-n","-c","3","-W","2",address};
        Process p=null;
        try{
            p=new ProcessBuilder(argv).redirectErrorStream(true).start();
            o.putString(tag+"_launch","STARTED");
            String child="UNOBSERVED";
            try(BufferedReader rd=new BufferedReader(new FileReader("/proc/"+p.pid()+"/status"))){
                for(String s;(s=rd.readLine())!=null;)if(s.startsWith("Uid:")){
                    String[] u=s.substring(4).trim().split("\\s+");
                    child=String.join(",",u);
                    for(String id:u)require(Integer.parseInt(id)==android.os.Process.myUid(),"ping child UID differs");
                    break;
                }
            }catch(IOException|UnsupportedOperationException unobserved){/* retain explicit UNOBSERVED */}
            o.putString(tag+"_child_uids",child);
            boolean finished=p.waitFor(12,java.util.concurrent.TimeUnit.SECONDS);
            if(!finished){p.destroyForcibly();p.waitFor(2,java.util.concurrent.TimeUnit.SECONDS);}
            o.putString(tag+"_exit",finished?Integer.toString(p.exitValue()):"TIMEOUT");
            if(p.isAlive()){o.putString(tag+"_stdout_b64","");return;}
            ByteArrayOutputStream text=new ByteArrayOutputStream();
            byte[] b=new byte[512];
            try(InputStream in=p.getInputStream()){
                for(int n;(n=in.read(b))!=-1;){if(text.size()+n>8192)break;text.write(b,0,n);}
            }
            o.putString(tag+"_stdout_b64",android.util.Base64.encodeToString(text.toByteArray(),android.util.Base64.NO_WRAP));
        }catch(IOException denied){
            o.putString(tag+"_launch","UNAVAILABLE");
            o.putString(tag+"_stdout_b64",android.util.Base64.encodeToString(denied.toString().getBytes(StandardCharsets.UTF_8),android.util.Base64.NO_WRAP));
        }finally{if(p!=null&&p.isAlive())p.destroyForcibly();}
    }
    @Override public void onStart(){
        Bundle o=new Bundle();String stage="parameters";
        try{
            String lease=args.getString("lease");
            require(lease!=null&&lease.matches("10\\.66\\.0\\.[0-9]{3}")&&Integer.parseInt(lease.substring(lease.lastIndexOf('.')+1))>=128,"auth lease");
            int uid=android.os.Process.myUid();require(uid>=10000,"ordinary app UID required");
            o.putInt("uid",uid);o.putString("socket_path","system-ping-default-unbound");
            InetAddress gateway=InetAddress.getByAddress(new byte[]{10,66,0,1});
            InetAddress origin=InetAddress.getByAddress(new byte[]{(byte)198,19,79,2});
            stage="foreground";foreground(o);
            stage="actual-network-before";long handle=verifyNetwork(o,"before",true,lease,gateway);
            require(handle==verifyNetwork(o,"origin_before",true,lease,origin),"wrong actual origin route");
            stage="ordinary-ping";ping(o,"gateway","10.66.0.1");ping(o,"origin","198.19.79.2");
            stage="actual-network-after";require(handle==verifyNetwork(o,"after",true,lease,gateway),"network changed");
            require(handle==verifyNetwork(o,"origin_after",true,lease,origin)&&focused()&&importance()==ActivityManager.RunningAppProcessInfo.IMPORTANCE_FOREGROUND,"ordinary foreground/network changed");
            o.putString("result","COMPLETE");finishTraffic(Activity.RESULT_OK,o);
        }catch(Throwable e){o.putString("result","FAIL");o.putString("error_stage",stage);o.putString("error",e.toString());finishTraffic(Activity.RESULT_CANCELED,o);}
    }
    void finishTraffic(int code,Bundle o){if(foreground!=null){runOnMainSync(()->foreground.finish());foreground=null;}finish(code,o);}
}
