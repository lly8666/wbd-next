package org.wbdnext.android.rootless;
import android.app.*;
import android.content.*;
import android.content.pm.PackageManager;
import android.net.*;
import android.os.*;
import android.util.Log;
import org.json.JSONObject;
import java.io.File;
import java.util.concurrent.*;
import java.util.concurrent.atomic.AtomicBoolean;
import org.wbdnext.android.AndroidInnerTunOwner;
import org.wbdnext.android.outer.*;
import org.wbdnext.rootclient.RootlessCompat;
import rikka.shizuku.Shizuku;

/** Owner host shell. GoNativeProductPort must be the actual frozen JNI adapter; no fallback. */
public final class RootlessVpnService extends VpnService {
    public static final String START="org.wbdnext.android.rootless.START";
    private static RootlessProfile pending;
    private static volatile RootlessVpnService current;
    private static volatile String state="IDLE";
    public static synchronized boolean offerProfile(RootlessProfile p){if(current!=null||pending!=null)return false;pending=p;state="WAIT_SERVICE";return true;}
    public static synchronized void cancelPending(){if(pending!=null){pending.close();pending=null;}state="IDLE";}
    public static synchronized boolean isOwned(){return current!=null||pending!=null;}
    public static String status(){return state;}
    public static void stopCurrent(){RootlessVpnService s=current;if(s!=null)s.stopRequested();}
    private static synchronized RootlessProfile take(){RootlessProfile p=pending;pending=null;return p;}
    private final Handler main=new Handler(Looper.getMainLooper());
    private final ExecutorService worker=Executors.newSingleThreadExecutor();
    private final AtomicBoolean stopping=new AtomicBoolean();
    private final OwnershipState ledger=new OwnershipState();
    private volatile AndroidInnerTunOwner inner;
    private volatile NativeProductPort.Prepared prepared;
    private volatile OuterCarrierAppOwner outer;
    private RootlessProfile profile;
    private Shizuku.UserServiceArgs args;private volatile boolean bound;
    private volatile NativeProductPort.AuthReceipt auth;
    private volatile boolean detached;
    private volatile NativeProductPort.TerminalReceipt drainedForShell;
    private final AtomicBoolean shellRetryQueued=new AtomicBoolean();
    private final ServiceConnection connection=new ServiceConnection(){
        @Override public void onServiceConnected(ComponentName name,IBinder binder){bound=true;worker.execute(()->open(IOuterCarrierControl.Stub.asInterface(binder)));}
        @Override public void onServiceDisconnected(ComponentName name){bound=false;ledger.ownershipUncertain();state="STOP_INCOMPLETE_BINDER_LOST";stopRequested();}
    };
    @Override public int onStartCommand(Intent i,int flags,int id){
        if(i==null||!START.equals(i.getAction())){stopSelf();return START_NOT_STICKY;}
        synchronized(RootlessVpnService.class){if(current!=null&&current!=this)return START_NOT_STICKY;current=this;}
        if(profile!=null)return START_NOT_STICKY;profile=take();
        NotificationManager nm=getSystemService(NotificationManager.class);nm.createNotificationChannel(new NotificationChannel("fixture","WBD Rootless",NotificationManager.IMPORTANCE_LOW));
        startForeground(3456,new Notification.Builder(this,"fixture").setContentTitle("WBD Rootless").setContentText("Authorized IPv4 VPN").setSmallIcon(android.R.drawable.stat_sys_warning).build());
        if(profile==null||VpnService.prepare(this)!=null||!Shizuku.pingBinder()||Shizuku.getUid()!=2000||Shizuku.checkSelfPermission()!=PackageManager.PERMISSION_GRANTED){finishNoOwner();return START_NOT_STICKY;}
        try{
            args=new Shizuku.UserServiceArgs(new ComponentName(getPackageName(),OuterCarrierService.class.getName())).daemon(false).processNameSuffix("outer").version(3456).debuggable(false);
            state="BINDING_ACTUAL_SHIZUKU";Shizuku.bindUserService(args,connection);
        }catch(Throwable t){finishNoOwner();}
        return START_NOT_STICKY;
    }
    private void open(IOuterCarrierControl control){
        try{
            if(stopping.get()||VpnService.prepare(this)!=null||!Shizuku.pingBinder()||Shizuku.getUid()!=2000||Shizuku.checkSelfPermission()!=PackageManager.PERMISSION_GRANTED){finishNoOwner();return;}
            // Still before any owned TUN. Normal selected Android Network A lookup,
            // not Go physical/raw DNS. Actual virtual guest comes from DHCP later.
            try{profile.resolve(this);}catch(Exception bad){state="CONFIG_OR_NETWORK_REJECTED";finishNoOwner();return;}
            if(stopping.get()||!RootlessCompat.sameDefault(this,profile.coldNetwork)){finishNoOwner();return;}
            inner=new AndroidInnerTunOwner(this,"WBD Rootless IPv4",builder->builder.addRoute("0.0.0.0",0));
            NativeProductPort port=new GoNativeProductPort(); // final real adapter required; no mock or native stub.
            prepared=port.prepare(profile,new File(getFilesDir(),"wbd-installation-id"),inner,observer);
            ledger.prepared(prepared.ticket(),true,true);
            if(stopping.get()||!RootlessCompat.sameDefault(this,profile.coldNetwork)){onTerminal(prepared.abortBeforeSubmission());return;}
            outer=new OuterCarrierAppOwner(control);OuterCarrierLease lease=outer.lease();
            if(lease==null||!lease.hasData()||!OuterCarrierLease.VIRTUAL_7.equals(lease.kind)||lease.interfaceName==null||!lease.interfaceName.matches("testtap[0-9]+")){
                onTerminal(prepared.abortBeforeSubmission());return;
            }
            ledger.outerHeld();Log.i("H3456Host","H3456_OUTER_ACQUIRED session="+lease.sessionId+" iface="+lease.interfaceName+" kind="+lease.kind);
            if(stopping.get()||!RootlessCompat.sameDefault(this,profile.coldNetwork)){onTerminal(prepared.abortBeforeSubmission());return;}
            int fd=outer.detachForNative();detached=true;ledger.submitted();state="NATIVE_SUBMITTED";
            prepared.submitOwnedOuterFd(fd,lease.interfaceName,lease.kind);
        }catch(Throwable e){
            if(detached){ledger.ownershipUncertain();state="STOP_INCOMPLETE_NATIVE_SUBMISSION";return;}
            if(prepared!=null)try{onTerminal(prepared.abortBeforeSubmission());}catch(Throwable x){ledger.ownershipUncertain();state="STOP_INCOMPLETE_PREPARED";}
            else if(outer==null)finishNoOwner();else{ledger.ownershipUncertain();state="STOP_INCOMPLETE_OUTER_OWNER";}
        }
    }
    private final NativeProductPort.Observer observer=new NativeProductPort.Observer(){
        @Override public void authenticated(NativeProductPort.AuthReceipt r){main.post(()->{try{if(ledger.authenticated(r)){auth=r;state="AUTH_LEASE_CONFIRMED";}}catch(IllegalStateException e){Log.i("H3456Host","H3456_NATIVE_RECEIPT_ERROR stage=AUTH_LEDGER");stopRequested();}});}
        @Override public void ready(NativeProductPort.ReadyReceipt r){main.post(()->pollReady(r,SystemClock.elapsedRealtime()+8000));}
        @Override public void terminal(NativeProductPort.TerminalReceipt r){worker.execute(()->onTerminal(r));}
    };
    private void pollReady(NativeProductPort.ReadyReceipt r,long deadline){
        if(stopping.get()||ledger.phase()==OwnershipState.Phase.NATIVE_DRAINED||ledger.phase()==OwnershipState.Phase.STOPPED||ledger.phase()==OwnershipState.Phase.STOP_INCOMPLETE)return;
        try{
            NativeProductPort.AuthReceipt a=auth;if(a!=null&&inner!=null&&inner.established()){
                ConnectivityManager cm=getSystemService(ConnectivityManager.class);Network n=cm.getActiveNetwork();
                NetworkCapabilities c=n==null?null:cm.getNetworkCapabilities(n);LinkProperties lp=n==null?null:cm.getLinkProperties(n);
                String prefix=a.lease.endsWith("/32")?a.lease:a.lease+"/32";
                String real=inner.readbackForNative(a.iface);
                if(c!=null&&c.hasTransport(NetworkCapabilities.TRANSPORT_VPN)&&lp!=null&&a.iface.equals(lp.getInterfaceName())&&(prefix+" "+a.appliedMtu).equals(real)){
                    if(ledger.ready(r,true)){Log.i("H3456Host","H3456_OS_VPN_READBACK lease="+prefix+" iface="+a.iface+" handle="+n.getNetworkHandle()+" mtu="+a.appliedMtu);state="READY";}return;
                }
            }
        }catch(Throwable e){stopRequested();return;}
        if(SystemClock.elapsedRealtime()<deadline)main.postDelayed(()->pollReady(r,deadline),100);
        else stopRequested();
    }
    private void stopRequested(){
        if(drainedForShell!=null){retryOwnedShellStop();return;}
        if(!stopping.compareAndSet(false,true))return;
        if(inner!=null)inner.disableAcquisition();ledger.requestStop();state="STOP_REQUESTED";
        worker.execute(()->{NativeProductPort.Prepared p=prepared;if(p!=null)try{p.requestStop();}catch(Throwable t){ledger.ownershipUncertain();state="STOP_INCOMPLETE_CANCEL";}});
    }
    @Override public void onRevoke(){stopRequested();}
    private void onTerminal(NativeProductPort.TerminalReceipt r){
        Log.i("H3456Host","H3456_NATIVE_TERMINAL state="+(r.mayStopOuter()?"DRAINED":"STOP_INCOMPLETE")+" adopted="+bit(r.adoptedByRun)+" closed="+bit(r.closedByRun)+" worker_joined="+bit(r.workerJoined)+" outer_fd_closed="+bit(r.outerFdClosed)+" inner_owner_closed="+bit(r.innerOwnerClosed)+" registry_released="+bit(r.registryReleased));
        if(!ledger.nativeTerminal(r)||inner!=null&&inner.established()){Log.i("H3456Host","H3456_OUTER_CLEANUP_EXCEPTION type=NativeLedgerOrInnerStillOwned");ledger.ownershipUncertain();state="STOP_INCOMPLETE_NATIVE";return;}
        drainedForShell=r;stopping.set(true);
        retryOwnedShellStop();
    }
    private void retryOwnedShellStop(){
        if(drainedForShell==null||!shellRetryQueued.compareAndSet(false,true))return;
        worker.execute(()->{
            try{stopOwnedShell();}
            finally{shellRetryQueued.set(false);}
        });
    }
    private void stopOwnedShell(){
        NativeProductPort.TerminalReceipt r=drainedForShell;
        if(r==null||!r.mayStopOuter()||ledger.phase()!=OwnershipState.Phase.NATIVE_DRAINED)return;
        try{
            if(outer!=null){
                if(!bound){state="STOP_INCOMPLETE_BINDER_LOST";return;}
                OuterCarrierLease l=outer.lease();
                String raw=outer.stopAfterNativeDrain(r.outerFdClosed);JSONObject j=new JSONObject(raw);
                boolean clean="PASS".equals(j.optString("owner_cleanup"))&&j.optBoolean("tap_removed");
                if(l!=null&&l.sessionId==null)clean=false;
                Log.i("H3456Host","H3456_OUTER_CLEANUP owner_cleanup="+(clean?"PASS":"INCOMPLETE_OR_UNCONFIRMED")+" tap_removed="+j.optBoolean("tap_removed"));
                ledger.outerTerminal(clean,j.optBoolean("tap_removed"));if(!clean){state="STOP_INCOMPLETE_SHELL";return;}
            }else ledger.outerTerminal(true,true);
            drainedForShell=null;finishNoOwner();
        }catch(Throwable e){Log.i("H3456Host","H3456_OUTER_CLEANUP_EXCEPTION type="+e.getClass().getSimpleName());state="STOP_INCOMPLETE_SHELL";}
    }
    private static int bit(boolean b){return b?1:0;}
    private void finishNoOwner(){main.post(()->{
        if(args!=null)try{Shizuku.unbindUserService(args,connection,true);}catch(Throwable t){state="STOP_INCOMPLETE_BINDER_RELEASE";return;}
        args=null;bound=false;if(profile!=null){profile.close();profile=null;}
        synchronized(RootlessVpnService.class){if(current==this)current=null;}
        if(!"CONFIG_OR_NETWORK_REJECTED".equals(state))state="STOPPED";stopForeground(true);stopSelf();
    });}
    @Override public void onDestroy(){if(current==this){stopRequested();state="STOP_INCOMPLETE_SERVICE_DESTROYED";}else worker.shutdown();super.onDestroy();}
}
