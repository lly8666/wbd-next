package org.wbdnext.ordinarybusiness;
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
public final class BusinessTraffic extends Instrumentation {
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
            String mode=args.getString("mode"),lease=args.getString("lease"),nonce=args.getString("nonce");
            boolean business="business".equals(mode);
            require(business||"control".equals(mode),"invalid fixture mode");
            require(nonce!=null&&nonce.matches("[0-9a-f]{32}"),"owned nonce required");
            int salt=Integer.parseInt(args.getString("salt")),mtu=Integer.parseInt(args.getString("udp_mtu"));
            require(salt>=0&&salt<192&&mtu>=1010&&mtu<=1432,"size or salt scope invalid");
            if(business){
                require(lease!=null&&lease.matches("10\\.66\\.0\\.[0-9]{3}"),"owned lease required");
                int last=Integer.parseInt(lease.substring(lease.lastIndexOf('.')+1));require(last>=128&&last<255,"not owned auth lease pool");
                require(args.getString("tun_iface")!=null&&args.getString("tun_iface").matches("tun[0-9]+")&&args.getString("vpn_handle")!=null,"no real VPN entry readback");
            }else require("10.248.79.3".equals(lease),"wrong control source");
            int uid=android.os.Process.myUid();require(uid>=10000,"ordinary app UID required");o.putInt("uid",uid);o.putString("mode",mode);o.putString("socket_path","default-unbound");
            InetAddress target=InetAddress.getByAddress(business?new byte[]{(byte)198,19,79,2}:new byte[]{10,(byte)248,79,2});
            int udp=business?45911:45913,tcp=business?45912:45914;
            stage="foreground";foreground(o);
            stage="active-network-before";long handle=verifyNetwork(o,"before",business,lease,target);
            ByteArrayOutputStream up=new ByteArrayOutputStream(),down=new ByteArrayOutputStream();
            stage="original-udp";
            try(DatagramSocket s=new DatagramSocket()){
                s.setSoTimeout(9000);s.connect(target,udp);String source=s.getLocalAddress().getHostAddress();require(lease.equals(source),"unexpected UDP source");
                o.putString("udp_source",source);o.putInt("udp_local_port",s.getLocalPort());int k=0;
                for(int n:new int[]{47,512,987,mtu}){byte[] b=data(n,salt+k);s.send(new DatagramPacket(b,b.length));up.write(b);
                    DatagramPacket packet=new DatagramPacket(new byte[2048],2048);s.receive(packet);
                    byte[] v=Arrays.copyOfRange(packet.getData(),packet.getOffset(),packet.getOffset()+packet.getLength());require(Arrays.equals(v,data(n,salt+32+k)),"original UDP mismatch");down.write(v);o.putInt("udp_echoes_completed",++k);}
            }
            o.putString("udp_up",sha(up.toByteArray()));o.putString("udp_down",sha(down.toByteArray()));o.putString("udp_datagrams","4");
            stage="original-tcp";
            try(Socket s=new Socket()){
                s.connect(new InetSocketAddress(target,tcp),9000);String source=s.getLocalAddress().getHostAddress();require(lease.equals(source),"unexpected TCP source");
                o.putString("tcp_source",source);o.putInt("tcp_local_port",s.getLocalPort());s.setSoTimeout(12000);
                byte[] request=data(65573,salt+64);s.getOutputStream().write(request);s.shutdownOutput();
                ByteArrayOutputStream resp=new ByteArrayOutputStream();byte[] chunk=new byte[32768];
                for(int n;(n=s.getInputStream().read(chunk))!=-1;){resp.write(chunk,0,n);require(resp.size()<=131101,"TCP oversized response");}
                require(Arrays.equals(resp.toByteArray(),data(131101,salt+96)),"original TCP mismatch");
                o.putString("tcp_up",sha(request));o.putString("tcp_down",sha(resp.toByteArray()));o.putString("tcp_eof","true");o.putString("tcp_bytes","65573,131101");
            }
            stage="nonce-udp";ArrayList<String> ids=new ArrayList<>();
            try(DatagramSocket s=new DatagramSocket()){
                s.setSoTimeout(4000);s.connect(target,45921);require(lease.equals(s.getLocalAddress().getHostAddress()),"unexpected nonce UDP source");o.putString("nonce_udp_source",s.getLocalAddress().getHostAddress());o.putInt("nonce_udp_local_port",s.getLocalPort());
                for(int k=0;k<3;k++){String token="owned/"+nonce+"/"+k;byte[] b=bytes(token);long sent=System.currentTimeMillis();s.send(new DatagramPacket(b,b.length));
                    DatagramPacket packet=new DatagramPacket(new byte[256],256);s.receive(packet);long got=System.currentTimeMillis();
                    require(Arrays.equals(Arrays.copyOfRange(packet.getData(),packet.getOffset(),packet.getOffset()+packet.getLength()),bytes("reply/"+token)),"nonce UDP echo mismatch");
                    ids.add(Integer.toString(k));o.putString("nonce_"+k+"_epoch_ms",sent+","+got);}
            }
            o.putString("nonce_ids",String.join(",",ids));
            if(!business&&"true".equals(args.getString("wire_control"))){
                stage="standard-wire-tcp-control";
                try(Socket s=new Socket()){
                    s.connect(new InetSocketAddress(target,443),8000);
                    require(lease.equals(s.getLocalAddress().getHostAddress()),"standard wire control source");
                    s.setSoTimeout(8000);byte[] b=bytes("wire/"+nonce);
                    long sent=System.currentTimeMillis();s.getOutputStream().write(b);s.shutdownOutput();
                    ByteArrayOutputStream r=new ByteArrayOutputStream();byte[] chunk=new byte[128];
                    for(int n;(n=s.getInputStream().read(chunk))!=-1;){r.write(chunk,0,n);require(r.size()<=80,"oversize wire control echo");}
                    require(Arrays.equals(r.toByteArray(),bytes("reply/wire/"+nonce)),"standard wire control mismatch");
                    o.putString("standard_wire_control","PASS_NOT_WBD");o.putString("standard_wire_epoch_ms",sent+","+System.currentTimeMillis());
                }
            }
            stage="active-network-after";require(handle==verifyNetwork(o,"after",business,lease,target),"active network changed during fixture");
            require(focused()&&importance()==ActivityManager.RunningAppProcessInfo.IMPORTANCE_FOREGROUND,"ordinary app lost foreground");
            o.putString("result","PASS");
            finishTraffic(Activity.RESULT_OK,o);
        }catch(Throwable e){o.putString("result","FAIL");o.putString("error_stage",stage);o.putString("error",e.toString());finishTraffic(Activity.RESULT_CANCELED,o);}
    }
    void finishTraffic(int code,Bundle o){if(foreground!=null){runOnMainSync(()->foreground.finish());foreground=null;}finish(code,o);}
}