package org.wbdnext.fullvpn;
import android.app.*;
import android.content.*;
import android.net.*;
import android.os.*;
import android.system.*;
import android.util.Log;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;
import java.util.concurrent.atomic.AtomicBoolean;

public final class LabVpn extends VpnService {
    static final String TAG="H3451VPN"; static final int PORT=34320;
    static final byte[] TARGET={10,0,2,2};static final byte[] INNER={(byte)192,0,2,10};
    private static volatile LabVpn instance;
    final AtomicBoolean running=new AtomicBoolean(),closed=new AtomicBoolean();ParcelFileDescriptor fd;Thread receiver,sender;String nonce;volatile DatagramSocket appSocket;
    static int u16(byte[] b,int i){return (b[i]&255)*256+(b[i+1]&255);}
    static void s16(byte[] b,int i,int v){b[i]=(byte)(v>>8);b[i+1]=(byte)v;}
    static int checksum(byte[] b,int off,int len){int sum=0;for(int i=0;i<len;i+=2)sum+=((b[off+i]&255)<<8)+(i+1<len?(b[off+i+1]&255):0);while((sum>>>16)!=0)sum=(sum&65535)+(sum>>>16);return ~sum&65535;}
    static boolean eq(byte[] b,int o,byte[] v){return o+v.length<=b.length&&Arrays.equals(Arrays.copyOfRange(b,o,o+v.length),v);}
    static byte[] utf(String s){return s.getBytes(StandardCharsets.US_ASCII);}
    static byte[] reply(byte[] b,int u,byte[] body){
        byte[] r=new byte[28+body.length];r[0]=0x45;s16(r,2,r.length);r[8]=64;r[9]=17;
        System.arraycopy(b,16,r,12,4);System.arraycopy(b,12,r,16,4);s16(r,10,checksum(r,0,20));
        s16(r,20,u16(b,u+2));s16(r,22,u16(b,u));s16(r,24,8+body.length);System.arraycopy(body,0,r,28,body.length);return r;
    }
    @Override public int onStartCommand(Intent i,int flags,int id){
        if(i==null||running.get())return START_NOT_STICKY;
        nonce=i.getStringExtra("nonce");
        if(!Build.FINGERPRINT.toLowerCase(java.util.Locale.ROOT).contains("google/sdk_gcar_")||Build.VERSION.SDK_INT!=30||!"user".equals(Build.TYPE)||nonce==null||!nonce.matches("[0-9a-f]{32}")){stopSelf();return START_NOT_STICKY;}
        NotificationManager nm=getSystemService(NotificationManager.class);nm.createNotificationChannel(new NotificationChannel("lab","Isolated VPN lab",NotificationManager.IMPORTANCE_LOW));
        startForeground(1,new Notification.Builder(this,"lab").setContentTitle("Isolated H3451 VPN lab").setSmallIcon(android.R.drawable.stat_sys_warning).build());
        try{
            Builder b=new Builder().setSession("H3451 isolated all-app IPv4").addAddress("192.0.2.10",32).addRoute("0.0.0.0",0).setBlocking(false);
            fd=b.establish();if(fd==null)throw new IllegalStateException("VPN consent lost");
            instance=this;running.set(true);Log.i(TAG,"VPN_ESTABLISHED uid="+android.os.Process.myUid()+" nonce="+nonce+" route=0.0.0.0/0 apps=ALL_IPV4");
            receiver=new Thread(this::receive,"lab-tun");sender=new Thread(this::sendApp,"lab-app");
            receiver.start();sender.start();
        }catch(Throwable t){Log.e(TAG,"VPN_FAILURE",t);shutdown();}
        return START_NOT_STICKY;
    }
    private void receive(){
        try{
            while(running.get()){
                StructPollfd p=new StructPollfd();p.fd=fd.getFileDescriptor();p.events=(short)OsConstants.POLLIN;
                if(Os.poll(new StructPollfd[]{p},300)<=0||(p.revents&OsConstants.POLLIN)==0)continue;
                byte[] b=new byte[65536];int n=Os.read(fd.getFileDescriptor(),b,0,b.length);
                if(n<28||(b[0]>>>4&15)!=4||b[9]!=17||!eq(b,16,TARGET))continue;
                int u=(b[0]&15)*4;if(u<20||u+8>n||u16(b,u+2)!=PORT||(u16(b,6)&0x3fff)!=0)continue;
                int len=u16(b,u+4);if(len<8||u+len>n)continue;
                // Only this private runner endpoint is eligible for owned test token checks.
                // Unrelated packets: no payload conversion, logging, persistence or forwarding.
                boolean outer=false;
                for(int k=0;k<3;k++){byte[] wanted=utf("h3420/"+nonce+"/"+k);
                    if(len==8+wanted.length&&eq(b,u+8,wanted)){Log.e(TAG,"OUTER_CAPTURED id="+k);outer=true;break;}}
                if(outer)continue;
                int src=u16(b,u);String role=src==34321?"A":src==34322?"B":null;
                if(role==null)continue;
                String matched=null;
                for(int k=0;k<120;k++){String token="fullvpn/"+nonce+"/"+role+"/"+k;byte[] wanted=utf(token);
                    if(len==8+wanted.length&&eq(b,u+8,wanted)){matched=token;break;}}
                if(matched==null)continue;
                // Only exact owned synthetic nonce reaches this logging point; no unrelated packet metadata.
                String srcAddr=InetAddress.getByAddress(Arrays.copyOfRange(b,12,16)).getHostAddress();
                String dstAddr=InetAddress.getByAddress(Arrays.copyOfRange(b,16,20)).getHostAddress();
                Log.i(TAG,"TUN_OWN_TOKEN "+matched+" src="+srcAddr+" dst="+dstAddr+" sport="+src+" dport="+u16(b,u+2));
                if(!eq(b,12,INNER)){Log.w(TAG,"TUN_OWN_SOURCE_MISMATCH "+matched+" src="+srcAddr);continue;}
                Log.i(TAG,"TUN_RX "+matched);
                byte[] r=reply(b,u,utf("vpn-reply/"+matched));if(Os.write(fd.getFileDescriptor(),r,0,r.length)!=r.length)throw new IllegalStateException("short reply");
            }
        }catch(Throwable t){if(running.get())Log.e(TAG,"TUN_FAILURE",t);}
    }
    private void sendApp(){
        try{
            ConnectivityManager cm=getSystemService(ConnectivityManager.class);
            long deadline=SystemClock.elapsedRealtime()+15000,seen=0;
            while(running.get()&&SystemClock.elapsedRealtime()<deadline){
                Network n=cm.getActiveNetwork();NetworkCapabilities c=n==null?null:cm.getNetworkCapabilities(n);
                if(c!=null&&c.hasTransport(NetworkCapabilities.TRANSPORT_VPN)){seen=SystemClock.elapsedRealtime();LinkProperties lp=cm.getLinkProperties(n);Log.i(TAG,"APP_VPN_NETWORK "+n+" iface="+(lp==null?"null":lp.getInterfaceName()));break;}
                Thread.sleep(200);
            }
            if(seen==0){Log.e(TAG,"NO_APP_VPN_NETWORK");return;}
            long[] startTimes={0,1000,2000,5000};int readyEchoes=0;
            // Every owned nonce gets a fresh ordinary unprotected socket. No network binding, no protect().
            for(int i=0;running.get()&&i<120;i++){
                long want=seen+(i<startTimes.length?startTimes[i]:5500L+(i-startTimes.length)*500L);
                while(running.get()&&SystemClock.elapsedRealtime()<want)Thread.sleep(50);
                if(!running.get())break;
                try(DatagramSocket socket=new DatagramSocket(34321)){
                    appSocket=socket;socket.setSoTimeout(900);socket.connect(InetAddress.getByAddress(TARGET),PORT);
                    String msg="fullvpn/"+nonce+"/A/"+i;byte[] data=utf(msg);
                    Network n=cm.getActiveNetwork();LinkProperties lp=n==null?null:cm.getLinkProperties(n);
                    boolean default4=false;if(lp!=null)for(RouteInfo route:lp.getRoutes())if(route.isDefaultRoute()&&route.getDestination().getAddress() instanceof Inet4Address)default4=true;
                    Log.i(TAG,"FRESH_SOCKET "+msg+" elapsed="+(SystemClock.elapsedRealtime()-seen)+" local="+socket.getLocalAddress().getHostAddress()+":"+socket.getLocalPort()+" net="+n+" iface="+(lp==null?"null":lp.getInterfaceName())+" default4="+default4);
                    socket.send(new DatagramPacket(data,data.length));
                    try{byte[] recv=new byte[256];DatagramPacket packet=new DatagramPacket(recv,recv.length);socket.receive(packet);
                        if(Arrays.equals(Arrays.copyOfRange(recv,packet.getOffset(),packet.getOffset()+packet.getLength()),utf("vpn-reply/"+msg))){Log.i(TAG,"APP_ECHO "+msg);if(++readyEchoes==3)Log.i(TAG,"FRESH_READY_AFTER_3 "+msg);}
                    }catch(SocketTimeoutException e){Log.w(TAG,"APP_TIMEOUT "+msg);}
                }finally{appSocket=null;}
            }
        }catch(Throwable t){if(running.get())Log.e(TAG,"APP_FAILURE",t);}
        finally{if(running.get()){Log.i(TAG,"SENDER_DONE_SELF_STOP");new Handler(Looper.getMainLooper()).post(this::shutdown);}}
    }
    static boolean requestOwnStop(){LabVpn v=instance;if(v==null)return false;v.shutdown();return true;}
    private void shutdown(){
        if(!closed.compareAndSet(false,true))return;
        running.set(false);
        if(appSocket!=null)appSocket.close();
        try{if(sender!=null&&sender!=Thread.currentThread())sender.join(2000);}catch(InterruptedException ex){Thread.currentThread().interrupt();}
        // The only owned VPN descriptor is the establish() result; no dup or streams.
        try{if(fd!=null)fd.close();Log.i(TAG,"VPN_CLOSED");}catch(Exception e){Log.e(TAG,"CLOSE_FAILURE",e);}
        if(instance==this)instance=null;
        stopForeground(true);stopSelf();
    }
    @Override public void onDestroy(){shutdown();super.onDestroy();}
    @Override public void onRevoke(){new Handler(Looper.getMainLooper()).post(this::shutdown);}
}