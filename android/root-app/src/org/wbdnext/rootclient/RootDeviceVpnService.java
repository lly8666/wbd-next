package org.wbdnext.rootclient;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.content.Intent;
import android.net.LocalSocket;
import android.net.LocalSocketAddress;
import android.net.VpnService;
import android.os.ParcelFileDescriptor;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.util.concurrent.atomic.AtomicReference;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/** Optional device routing; the ordinary Root App scope is untouched. */
public final class RootDeviceVpnService extends VpnService {
    static final String SESSION = "device_vpn_session";
    private static final Pattern NAME=Pattern.compile("wbd-vpnfd-[0-9a-f]{24}");
    private static final Pattern OFFER=Pattern.compile("WBDVPN1 ((?:[0-9]{1,3}[.]){3}[0-9]{1,3})/32 ([0-9]{3,4})");
    private final AtomicReference<LocalSocket> active=new AtomicReference<>();

    static boolean valid(String name){return name!=null&&NAME.matcher(name).matches();}

    @Override public int onStartCommand(Intent intent,int flags,int id){
        String name=intent==null?null:intent.getStringExtra(SESSION);
        if(!valid(name)||prepare(this)!=null){stopSelf(id);return START_NOT_STICKY;}
        LocalSocket socket=new LocalSocket(LocalSocket.SOCKET_SEQPACKET);
        if(!active.compareAndSet(null,socket)){close(socket);return START_NOT_STICKY;}
        NotificationManager manager=getSystemService(NotificationManager.class);
        manager.createNotificationChannel(new NotificationChannel("wbd-device-vpn","WBD VPN",NotificationManager.IMPORTANCE_LOW));
        startForeground(5402,new Notification.Builder(this,"wbd-device-vpn")
                .setSmallIcon(android.R.drawable.stat_sys_download_done).setContentTitle("WBD VPN").build());
        new Thread(()->runSocket(socket,name,id),"wbd-device-vpn").start();
        return START_NOT_STICKY;
    }

    private void runSocket(LocalSocket socket,String name,int id){
        try(LocalSocket owned=socket){
            socket.connect(new LocalSocketAddress(name,LocalSocketAddress.Namespace.ABSTRACT));
            if(socket.getPeerCredentials().getUid()!=0)throw new IOException("wrong VPN carrier owner");
            socket.setSoTimeout(20000);
            byte[] data=new byte[128];
            int n=socket.getInputStream().read(data);
            Matcher m=OFFER.matcher(new String(data,0,Math.max(n,0),StandardCharsets.US_ASCII));
            if(n==data.length||!m.matches()||prepare(this)!=null||active.get()!=socket)
                throw new IOException("VPN offer not authorized");
            int mtu=Integer.parseInt(m.group(2));
            if(mtu<576||mtu>1500)throw new IOException("VPN MTU outside lease budget");
            try(ParcelFileDescriptor tun=new Builder().setSession("WBD Device VPN")
                 .setMtu(mtu).addAddress(m.group(1),32).addRoute("0.0.0.0",0).establish()){
                if(tun==null)throw new IOException("Android VPN unavailable");
                socket.setFileDescriptorsForSend(new java.io.FileDescriptor[]{tun.getFileDescriptor()});
                try{socket.getOutputStream().write('T');}finally{socket.setFileDescriptorsForSend(null);}
                if(socket.getInputStream().read()!='A')throw new IOException("VPN TUN not accepted");
                socket.setSoTimeout(0);
                socket.getInputStream().read();
            }
        }catch(Exception e){android.util.Log.i("WBD_DEVICE_VPN","Session stopped: "+e.getClass().getSimpleName());}
        finally{if(active.compareAndSet(socket,null))stopSelf(id);}
    }
    private static void close(LocalSocket socket){if(socket!=null)try{socket.close();}catch(IOException ignored){}}
    @Override public void onRevoke(){close(active.getAndSet(null));super.onRevoke();stopSelf();}
    @Override public void onDestroy(){close(active.getAndSet(null));super.onDestroy();}
}
