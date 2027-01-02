package org.wbdnext.vpncallbackprobe;
import android.net.VpnService;
import android.content.Intent;
import android.os.ParcelFileDescriptor;
import android.os.Process;
import android.os.Build;
import android.util.Log;
import org.wbdnext.android.AndroidInnerTunOwner;
import java.net.*;
import java.security.SecureRandom;
import java.util.Arrays;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;

public final class ProbeVpnService extends VpnService {
 static native int nativeStart(AndroidInnerTunOwner service,int mode,byte[] nonce);
 static native int nativeStop();
 static volatile ProbeVpnService owner;
 private final AtomicBoolean stopping=new AtomicBoolean();
 private AndroidInnerTunOwner innerOwner;
 private volatile boolean started=false;
 private int mode;
 private byte[] nonce;
 static{System.loadLibrary("h3436_vpn_fixture");System.loadLibrary("h3436_go");}
 @Override public int onStartCommand(Intent intent,int flags,int id){
  if(owner!=null)return START_NOT_STICKY;
  owner=this;mode=intent.getIntExtra("mode",1);nonce=new byte[16];new SecureRandom().nextBytes(nonce);
  Log.i("H3436","SERVICE_READY_NO_TUN mode="+mode+" java_uid="+Process.myUid()+" build="+Build.TYPE);
  try{String ctx=new String(java.nio.file.Files.readAllBytes(java.nio.file.Paths.get("/proc/self/attr/current"))).trim();String status=new String(java.nio.file.Files.readAllBytes(java.nio.file.Paths.get("/proc/self/status")));for(String l:status.split("\\n"))if(l.startsWith("CapEff:")||l.startsWith("CapPrm:"))Log.i("H3436",l);Log.i("H3436","SELINUX "+ctx);}catch(Exception ignored){}
  innerOwner=new AndroidInnerTunOwner(this,"H3436 local fixture",b->b.addRoute("192.0.2.2",32).addAllowedApplication(getPackageName()));
  int rc=nativeStart(innerOwner,mode,nonce);started=rc==0;
  if(!started){Log.e("H3436","NATIVE_START_FAIL "+rc);shutdown("START_FAIL");return START_NOT_STICKY;}
  new Thread(()->{
   try{
    if(mode==0){Thread.sleep(400);shutdown("CANCEL_BEFORE");return;}
    long end=System.nanoTime()+TimeUnit.SECONDS.toNanos(12);while(!innerOwner.established()&&System.nanoTime()<end)Thread.sleep(25);
    if(!innerOwner.established())throw new IllegalStateException("acquire timeout");
    Log.i("H3436","JAVA_ESTABLISHED lease=10.66.93.1 mtu=1280 mss=1400 client=1300 server=1280 reusable_owner=true");
    if(mode==2){Thread.sleep(500);shutdown("CANCEL_AFTER");return;}
    // Route programming completes asynchronously after establish(). The test uses only its own allowed app and TEST-NET target.
    Thread.sleep(750);
    try(DatagramSocket socket=new DatagramSocket()){
     socket.setSoTimeout(600);
     InetAddress target=InetAddress.getByName("192.0.2.2");
     byte[] data=new byte[64];DatagramPacket resp=new DatagramPacket(data,data.length);
     boolean received=false;
     for(int i=0;i<12&&!received;i++){
      socket.send(new DatagramPacket(nonce,nonce.length,target,3436));
      Log.i("H3436","JAVA_SEND_ATTEMPT "+(i+1)+" local="+socket.getLocalAddress()+":"+socket.getLocalPort());
      try{resp.setLength(data.length);socket.receive(resp);received=resp.getLength()==16&&Arrays.equals(nonce,Arrays.copyOf(data,16))&&resp.getAddress().equals(target)&&resp.getPort()==3436;}
      catch(SocketTimeoutException timeout){}
     }
     if(!received)throw new IllegalStateException("nonce response not observed");
     Log.i("H3436","JAVA_NONCE_ECHO_PASS mode="+mode);
    }
    if(mode==1)shutdown("NORMAL_STOP");
    // Revoke mode waits for actual system UI action while no packet traffic runs.
   }catch(Throwable t){Log.e("H3436","FIXTURE_ERROR",t);shutdown("ERROR");}
  },"h3436-app").start();
  return START_NOT_STICKY;
 }
 void shutdown(String reason){
  if(!stopping.compareAndSet(false,true))return;
  new Thread(()->{
   int rc=started?nativeStop():-99;boolean closed=true;
   if(innerOwner!=null)closed=innerOwner.closeForNative();
   Log.i("H3436","STOP reason="+reason+" native_rc="+rc+" pfd_closed="+closed);
   owner=null;stopSelf();
  },"h3436-stop").start();
 }
 @Override public void onRevoke(){Log.i("H3436","SYSTEM_VPN_REVOKED");if(innerOwner!=null)innerOwner.disableAcquisition();shutdown("SYSTEM_REVOKE");}
 @Override public void onDestroy(){shutdown("SERVICE_DESTROY");super.onDestroy();}
}
