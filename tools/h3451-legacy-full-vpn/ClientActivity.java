package org.wbdnext.fullvpnclient;
import android.app.Activity;
import android.net.*;
import android.os.*;
import android.util.Log;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;
import java.util.concurrent.atomic.AtomicBoolean;
public final class ClientActivity extends Activity {
    static final String TAG="H3451CLIENT";
    static final AtomicBoolean running=new AtomicBoolean();
    static volatile DatagramSocket socket;static volatile Thread worker;
    @Override public void onCreate(Bundle state){
        super.onCreate(state);
        String nonce=getIntent().getStringExtra("nonce");
        if(!Build.FINGERPRINT.toLowerCase(java.util.Locale.ROOT).contains("google/sdk_gcar_")||Build.VERSION.SDK_INT!=30||!"user".equals(Build.TYPE)||nonce==null||!nonce.matches("[0-9a-f]{32}")||!running.compareAndSet(false,true)){finish();return;}
        worker=new Thread(()->runClient(nonce),"second-uid-owned-test");worker.start();
    }
    private void runClient(String nonce){
        try{
            ConnectivityManager cm=getSystemService(ConnectivityManager.class);
            long deadline=SystemClock.elapsedRealtime()+15000;boolean ready=false;
            while(running.get()&&SystemClock.elapsedRealtime()<deadline){
                Network n=cm.getActiveNetwork();NetworkCapabilities c=n==null?null:cm.getNetworkCapabilities(n);
                if(c!=null&&c.hasTransport(NetworkCapabilities.TRANSPORT_VPN)){
                    LinkProperties lp=cm.getLinkProperties(n);Log.i(TAG,"CLIENT_VPN_NETWORK "+n+" iface="+(lp==null?"null":lp.getInterfaceName())+" uid="+android.os.Process.myUid());ready=true;break;
                }
                Thread.sleep(200);
            }
            if(!ready)return;
            try(DatagramSocket s=new DatagramSocket(34322)){
                socket=s;s.setSoTimeout(1000);s.connect(InetAddress.getByAddress(new byte[]{10,0,2,2}),34320);
                for(int i=0;running.get()&&i<120;i++){
                    String msg="fullvpn/"+nonce+"/B/"+i;byte[] data=msg.getBytes(StandardCharsets.US_ASCII);
                    s.send(new DatagramPacket(data,data.length));
                    try{
                        byte[] buf=new byte[256];DatagramPacket p=new DatagramPacket(buf,buf.length);s.receive(p);
                        if(Arrays.equals(Arrays.copyOfRange(buf,p.getOffset(),p.getOffset()+p.getLength()),("vpn-reply/"+msg).getBytes(StandardCharsets.US_ASCII)))Log.i(TAG,"CLIENT_ECHO "+msg);
                    }catch(SocketTimeoutException e){Log.w(TAG,"CLIENT_TIMEOUT "+i);}
                    Thread.sleep(500);
                }
            }
        }catch(Throwable t){if(running.get())Log.e(TAG,"CLIENT_FAILURE",t);}
        finally{running.set(false);Log.i(TAG,"CLIENT_STOPPED");}
    }
    static void stopOwned(){
        running.set(false);if(socket!=null)socket.close();
        try{Thread w=worker;if(w!=null)w.join(2000);}catch(InterruptedException e){Thread.currentThread().interrupt();}
    }
}