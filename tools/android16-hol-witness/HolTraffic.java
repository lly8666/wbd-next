package org.wbdnext.holwitness;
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
public final class HolTraffic extends Instrumentation {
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
    @Override public void onStart(){
        Bundle o=new Bundle();String stage="parameters";
        try{
            String lease=args.getString("lease"),nonce=args.getString("nonce");
            require(nonce!=null&&nonce.matches("[0-9a-f]{32}"),"owned nonce");
            require(lease!=null&&lease.matches("10\\.66\\.0\\.[0-9]{3}")&&Integer.parseInt(lease.substring(lease.lastIndexOf('.')+1))>=128,"auth lease");
            require(android.os.Process.myUid()>=10000,"ordinary app");
            o.putInt("uid",android.os.Process.myUid());o.putString("socket_path","default-unbound");
            byte[] b=new byte[16];for(int i=0;i<16;i++)b[i]=(byte)Integer.parseInt(nonce.substring(2*i,2*i+2),16);
            byte[] a=new byte[1088];for(int i=0;i<a.length;i++)a[i]=b[i%16];
            InetAddress target=InetAddress.getByAddress(new byte[]{(byte)198,19,79,2});
            stage="foreground";foreground(o);
            stage="network-before";long handle=verifyNetwork(o,"before",true,lease,target);
            stage="warm";
            try(Socket c=new Socket();DatagramSocket u=new DatagramSocket()){
                c.connect(new InetSocketAddress(target,46241),10000);c.setSoTimeout(15000);
                u.connect(target,46242);u.setSoTimeout(15000);
                require(lease.equals(c.getLocalAddress().getHostAddress())&&lease.equals(u.getLocalAddress().getHostAddress()),"actual ordinary socket source differs");
                c.setTcpNoDelay(true);c.getOutputStream().write('W');
                require(c.getInputStream().read()=='W',"warm actual echo");
                stage="host-arm";require(c.getInputStream().read()=='G',"host true armed gate");
                stage="markers";long t=SystemClock.elapsedRealtimeNanos();c.getOutputStream().write(a);c.getOutputStream().flush();
                SystemClock.sleep(10);long z=SystemClock.elapsedRealtimeNanos();u.send(new DatagramPacket(b,b.length));
                o.putString("guest_a_send_monotonic_ns",Long.toString(t));o.putString("guest_b_send_monotonic_ns",Long.toString(z));
                require(z>t,"ordinary marker order");o.putString("a_sha256",sha(a));o.putString("b_sha256",sha(b));
                DatagramPacket p=new DatagramPacket(new byte[256],256);u.receive(p);
                require(Arrays.equals(b,Arrays.copyOfRange(p.getData(),p.getOffset(),p.getOffset()+p.getLength())),"B exact echo");
                require(c.getInputStream().read()=='A',"A complete reply");
                o.putString("a_ack","true");o.putString("b_echo","true");
            }
            stage="network-after";require(handle==verifyNetwork(o,"after",true,lease,target),"network changed");
            require(focused()&&importance()==ActivityManager.RunningAppProcessInfo.IMPORTANCE_FOREGROUND,"ordinary foreground lost");
            o.putString("result","PASS");finishTraffic(Activity.RESULT_OK,o);
        }catch(Throwable e){o.putString("result","FAIL");o.putString("error_stage",stage);o.putString("error",e.toString());finishTraffic(Activity.RESULT_CANCELED,o);}
    }
    void finishTraffic(int code,Bundle o){if(foreground!=null){runOnMainSync(()->foreground.finish());foreground=null;}finish(code,o);}
}
