package org.wbdnext.rootlessprobe;
import android.net.VpnService;
import android.content.Intent;
import android.os.ParcelFileDescriptor;
import java.util.concurrent.CompletableFuture;

public final class BoundaryVpnService extends VpnService {
    static volatile CompletableFuture<ParcelFileDescriptor> ready=new CompletableFuture<>();
    static volatile CompletableFuture<Boolean> ended=new CompletableFuture<>();
    static synchronized void reset(){ready=new CompletableFuture<>();ended=new CompletableFuture<>();}
    private ParcelFileDescriptor inner;
    @Override public int onStartCommand(Intent intent,int flags,int id){
        try{
            if(inner!=null)throw new IllegalStateException("diagnostic already running");
            inner=new Builder().setSession("WBD isolated FD diagnostic")
                .setMtu(1280).addAddress("192.0.2.1",32).addRoute("192.0.2.2",32)
                .addAllowedApplication(getPackageName()).establish();
            if(inner==null)throw new IllegalStateException("VPN permission revoked");
            ready.complete(inner);
        }catch(Throwable t){ready.completeExceptionally(t);stopSelf();}
        return START_NOT_STICKY;
    }
    @Override public void onDestroy(){
        if(inner!=null)try{inner.close();}catch(Exception ignored){}
        inner=null;ended.complete(true);super.onDestroy();
    }
    @Override public void onRevoke(){stopSelf();}
}
