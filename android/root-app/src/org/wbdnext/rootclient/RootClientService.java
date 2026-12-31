package org.wbdnext.rootclient;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.IntentFilter;
import android.net.Uri;
import android.net.ConnectivityManager;
import android.net.LinkProperties;
import android.net.Network;
import android.net.NetworkCapabilities;
import android.net.NetworkRequest;
import android.content.Intent;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.util.Log;
import java.io.BufferedReader;
import java.io.InputStreamReader;
import java.io.File;
import java.security.SecureRandom;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.atomic.AtomicBoolean;

// The foreground APP supervises one root Go OS process. Neither this
// Service nor Java owns/authenticates/forges any data packet or VPN route.
// Go/Rust's true TLS/lease/M4, kernel rule journal and joined Stop own it.
public final class RootClientService extends Service {
    static final String START="org.wbdnext.rootclient.START";
    static final String STOP="org.wbdnext.rootclient.STOP";
    static final String RESTORE="org.wbdnext.rootclient.RESTORE";
    private static final String ROOT="/data/local/tmp/wbd-next-root";
    private static final String CHANNEL="wbd-root-native";
    public static volatile String status="NOT_RUNNING (actual device NOT_QUALIFIED)";
    // Actual original Go -> Rust M3/M4 mode revision; separate from
    // generic Root/TUN readiness and never evidence of phone E2E.
    public static volatile String fecStatus="FEC: 尚无本会话原生状态";
    // Read-only UI lifecycle. Explicit cold Network reselect must NOT
    // overwrite still-active native credential files or start another Root.
    static volatile boolean sessionOwnerActive=false;
    // Presentation only: readiness is published from actual M4+UID receipt,
    // not the Activity's draft settings or process existence.
    static volatile boolean sessionUiReady=false;
    static volatile String activeUiServer="";
    static volatile RootRouteScope activeUiScope;
    static volatile String liveTraffic="";
    static volatile RootOuterQuality.Snapshot outerQuality;
    private static final Object OUTER_QUALITY_LOCK=new Object();
    private static void clearOuterQuality(){
        synchronized(OUTER_QUALITY_LOCK){outerQuality=null;}
    }
    private void publishOuterQuality(String generation,RootOuterQuality.Snapshot next){
        if(next==null)return;
        synchronized(OUTER_QUALITY_LOCK){
            if(generation.equals(ownerToken)&&!stopping.get()&&next.newerThan(outerQuality))outerQuality=next;
        }
    }
    static final AtomicBoolean startDispatchPending=new AtomicBoolean(false);
    static volatile boolean previousOwnerStopConfirmed=false;
    private boolean networkStopRequested;
    private final AtomicBoolean running=new AtomicBoolean(false);
    private final AtomicBoolean stopping=new AtomicBoolean(false);
    private final AtomicBoolean stopSignalDispatched=new AtomicBoolean(false);
    private final AtomicBoolean restoring=new AtomicBoolean(false);
    private final Object ownerLaunchLock=new Object();
    private final Handler networkEvents=new Handler(Looper.getMainLooper());
    // A snapshot only authorizes the existing physical-Network recovery.
    // Planned native lane turns need neither a Java timer nor saved secrets.
    private static final class RecoverySnapshot {
        final Intent request;
        final String password,route,ca;
        final boolean recoverNetwork;
        RecoverySnapshot(Intent request,String password,String route,String ca,boolean recover){
            this.request=new Intent(request);
            this.password=password;this.route=route;this.ca=ca;
            this.recoverNetwork=recover;
        }
    }
    private volatile RecoverySnapshot recoverySnapshot;
    private boolean recoveryWaiting,recovering;
    private volatile RootReconnectPolicy.Budget reconnectBudget;
    private volatile RootNetworkRecoveryPlan recoveryAttempt;
    private RootNetworkRecoveryPlan inFlightRecovery;
    private PhysicalNetwork recoveryCandidate;
    private Runnable recoveryRetry;
    private long recoveryPreferredHandle;
    private long recoveryExcludedHandle;
    private ConnectivityManager recoveryManager;
    private ConnectivityManager.NetworkCallback recoveryCallback,recoveryDefaultCallback;
    private int ownerStartId;
    private volatile Process root;
    private android.os.PowerManager.WakeLock ownerWakeLock;
    private volatile PhysicalNetwork selection;
    private volatile String ownerToken;
    private volatile RootTetherSnapshot automaticTether;
    private volatile boolean tetherPacketWitness;
    static volatile String tetherStatus="",tetherConeStatus="";
    private static RootClientService current;
    // Both Activity and Service are in this process. User clicks update
    // only the current all-app owner; no carrier restart or new Root grant.
    static void updateAllAppTether(boolean enabled){
        RootClientService service=current;
        if(service==null||activeUiScope!=RootRouteScope.ALL_APPS)return;
        RootTetherSnapshot snapshot=service.automaticTether;
        if(snapshot==null)return;
        try{
            snapshot.setEnabled(enabled);
            if(service.recoverySnapshot!=null)service.recoverySnapshot.request.putExtra("tether_sharing",enabled);
        }catch(Exception failure){
            service.trace(RootDiagnosticReceipt.Event.TETHER_AUTO_UNAVAILABLE);
            tetherStatus="共享设置未应用；原共享状态保持不变";
        }
    }
    static boolean updateSharingCone(boolean enabled){
        RootClientService service=current;
        if(service==null||service.automaticTether==null)return true; // next session
        try{
            service.automaticTether.setFullCone(enabled);
            if(service.recoverySnapshot!=null)service.recoverySnapshot.request.putExtra("tether_full_cone",enabled);
            tetherConeStatus=enabled?"等待共享路径确认…":"正在关闭共享 UDP 映射…";
            return true;
        }catch(Exception failure){
            tetherConeStatus="共享 Full Cone 设置未应用。";
            return false;
        }
    }
    private void startAutomaticTether(String generation,PhysicalNetwork upstream,boolean enabled,boolean fullCone,RootTetherScope compatibility){
        RootTetherSnapshot snapshot=new RootTetherSnapshot(getFilesDir(),generation,enabled,fullCone,compatibility);
        automaticTether=snapshot;
        try{
            if(!snapshot.watch(this,upstream.interfaceName,()->trace(RootDiagnosticReceipt.Event.TETHER_AUTO_UNAVAILABLE))){
                trace(RootDiagnosticReceipt.Event.TETHER_AUTO_CALLBACK_FALLBACK);
                tetherStatus="共享接口改由 Root 识别；确认前客户机暂走 Android 原网络";
            }
        }catch(Exception unavailable){
            automaticTether=null;snapshot.close();
            trace(RootDiagnosticReceipt.Event.TETHER_AUTO_UNAVAILABLE);
            tetherStatus="共享未接管：系统共享接口不可观察";
        }
    }
    private volatile String ownerExecutable="wbd-v4-client-arm64";
    private ConnectivityManager watchedManager;
    private ConnectivityManager.NetworkCallback watchedCallback,watchedDefaultCallback;
    private NetworkScopeGate watchedGate;
    private BroadcastReceiver installedPackageWatch;
    // Fixed-enum stage events plus A47 strictly typed numeric original
    // Rust RAW header snapshots (numeric IP/ports permitted by user).
    // Never persist credentials, TLS transcript, or arbitrary native stdout.
    private RootDiagnosticReceipt diagnostics;
    @Override public void onCreate(){
        super.onCreate();
        current=this;
        diagnostics=new RootDiagnosticReceipt(
            new File(getFilesDir(),"wbd-root-diagnostic.txt"));
    }
    private void trace(RootDiagnosticReceipt.Event event){
        if(diagnostics!=null)diagnostics.record(event);
        RootAppTrace.ownerEvent(event.name());
        Log.i("WBD_ROOT_DIAG",event.name());
    }

    private static String newOwnerToken(){
        byte[] bytes=new byte[16];
        new SecureRandom().nextBytes(bytes);
        StringBuilder out=new StringBuilder(32);
        for(byte b:bytes){
            int v=b&0xff;
            out.append(Character.forDigit(v>>>4,16));
            out.append(Character.forDigit(v&15,16));
        }
        return out.toString();
    }
    private void watchPhysicalNetwork(final PhysicalNetwork chosen){
        ConnectivityManager cm=getSystemService(ConnectivityManager.class);
        if(cm==null)throw new IllegalStateException("ConnectivityManager unavailable");
        Network appDefault=cm.getActiveNetwork();
        final NetworkScopeGate gate=new NetworkScopeGate(chosen.handle,
            appDefault==null?0:appDefault.getNetworkHandle());
        ConnectivityManager.NetworkCallback callback=new ConnectivityManager.NetworkCallback(){
            @Override public void onLost(Network network){
                if(gate.lost(network.getNetworkHandle()))
                    requestStop("PHYSICAL_NETWORK_LOST — withdrawing UID policy");
            }
            @Override public void onCapabilitiesChanged(Network network,NetworkCapabilities caps){
                boolean valid=PhysicalNetwork.physicalUnderlay(caps);
                if(gate.changed(network.getNetworkHandle(),valid))
                    requestStop("PHYSICAL_NETWORK_CAPABILITIES_CHANGED");
            }
            @Override public void onLinkPropertiesChanged(Network network,LinkProperties link){
                if(gate.selected(network.getNetworkHandle())&&
                   gate.changed(network.getNetworkHandle(),chosen.matchesLinkProperties(link)))
                    requestStop("PHYSICAL_NETWORK_LINK_CHANGED");
            }
            @Override public void onBlockedStatusChanged(Network network,boolean blocked){
                if(gate.blocked(network.getNetworkHandle(),blocked))
                    requestStop("PHYSICAL_NETWORK_BLOCKED");
            }
        };
        // Listen to the exact selected physical Network, including a
        // manually selected Wi-Fi/Ethernet LAN without INTERNET.
        NetworkRequest request=new NetworkRequest.Builder()
            .addTransportType(NetworkCapabilities.TRANSPORT_WIFI)
            .addTransportType(NetworkCapabilities.TRANSPORT_CELLULAR)
            .addTransportType(NetworkCapabilities.TRANSPORT_ETHERNET)
            .build();
        cm.registerNetworkCallback(request,callback,networkEvents);
        synchronized(this){
            watchedManager=cm;
            watchedCallback=callback;
            watchedGate=gate;
        }
    }
    // Both UI choices observe the same real default Network when automatic
    // selection is enabled. A retained user-selected physical link is sticky.
    private synchronized void watchAutomaticDefaultNetwork(){
        final ConnectivityManager cm=watchedManager;
        final NetworkScopeGate gate=watchedGate;
        if(cm==null||gate==null||watchedDefaultCallback!=null)return;
        ConnectivityManager.NetworkCallback cb=new ConnectivityManager.NetworkCallback(){
            private void changed(Network network){
                final long handle=network.getNetworkHandle();
                networkEvents.post(()->{
                    if(watchedGate==gate)checkAutomaticDefault(handle);
                });
            }
            @Override public void onAvailable(Network network){changed(network);}
            @Override public void onCapabilitiesChanged(Network network,NetworkCapabilities caps){
                if(caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED)&&PhysicalNetwork.physicalUnderlay(caps))
                    changed(network);
            }
            @Override public void onLinkPropertiesChanged(Network network,LinkProperties link){changed(network);}
        };
        try{
            cm.registerDefaultNetworkCallback(cb,networkEvents);
            watchedDefaultCallback=cb;
        }catch(RuntimeException failure){
            Log.w("WBD_ROOT","Default network observation unavailable: "+failure.getClass().getSimpleName());
        }
    }
    private void checkAutomaticDefault(long candidate){
        final RecoverySnapshot snapshot=recoverySnapshot;
        final ConnectivityManager cm=watchedManager;
        final NetworkScopeGate gate=watchedGate;
        if(cm==null||gate==null||snapshot==null||!sessionUiReady||stopping.get()||
            !snapshot.recoverNetwork||
            !snapshot.request.getBooleanExtra("auto_underlay",false))return;
        Network active=cm.getActiveNetwork();
        if(active==null||(candidate!=0&&candidate!=active.getNetworkHandle()))return;
        final long handle=active.getNetworkHandle();
        PhysicalNetwork next=PhysicalNetwork.recoveryTarget(this,0,snapshot.request.getStringExtra("peer"));
        if(next!=null&&next.handle==handle&&gate.newDefault(handle,handle,next.validatedByAndroid)){
            recovering=true;
            observeRecovery(next,android.os.SystemClock.elapsedRealtime());
            requestStop("PHYSICAL_NETWORK_DEFAULT_CHANGED");
        }
    }
    private void stopWatchingPhysicalNetwork(){
        RootTetherSnapshot oldAuto=automaticTether;automaticTether=null;
        if(oldAuto!=null)oldAuto.close();
        tetherStatus="";tetherConeStatus="";
        ConnectivityManager cm;
        ConnectivityManager.NetworkCallback cb,defaultCb;
        synchronized(this){
            cm=watchedManager;cb=watchedCallback;defaultCb=watchedDefaultCallback;
            if(watchedGate!=null)watchedGate.close();
            watchedManager=null;watchedCallback=null;watchedDefaultCallback=null;watchedGate=null;
        }
        if(cm!=null){
            if(cb!=null)try{cm.unregisterNetworkCallback(cb);}catch(IllegalArgumentException ignored){}
            if(defaultCb!=null)try{cm.unregisterNetworkCallback(defaultCb);}catch(IllegalArgumentException ignored){}
        }
    }
    // Package removal/replacement is a protected Android system broadcast.
    // This is event-driven: a re-used UID must not remain routed to WBD.
    private void watchSelectedPackages(final String[] selectedPackages){
        final String generation=ownerToken;
        final String[] owned=selectedPackages.clone();
        IntentFilter filter=new IntentFilter();
        filter.addAction(Intent.ACTION_PACKAGE_REMOVED);
        filter.addAction(Intent.ACTION_PACKAGE_CHANGED);
        filter.addAction(Intent.ACTION_PACKAGE_REPLACED);
        filter.addDataScheme("package");
        BroadcastReceiver receiver=new BroadcastReceiver(){
            @Override public void onReceive(Context ctx,Intent event){
                Uri changed=event==null?null:event.getData();
                if(changed==null||generation==null||
                   !generation.equals(ownerToken))return;
                String actual=changed.getSchemeSpecificPart();
                for(String target:owned){
                    if(target.equals(actual)){
                        requestStop("SELECTED_APPLICATION_CHANGED — withdrawing all owned UID rules");
                        return;
                    }
                }
            }
        };
        // Events from Android itself, no periodic package enumeration.
        registerReceiver(receiver,filter);
        installedPackageWatch=receiver;
    }
    private static String[] watchedAllAppPackages(String[] manager,String[] bypass){
        if(manager==null||bypass==null)throw new IllegalArgumentException("unknown Root app scope");
        String[] out=new String[manager.length+bypass.length];
        System.arraycopy(manager,0,out,0,manager.length);
        System.arraycopy(bypass,0,out,manager.length,bypass.length);
        return out;
    }
    private void stopWatchingSelectedPackage(){
        BroadcastReceiver receiver=installedPackageWatch;
        installedPackageWatch=null;
        if(receiver!=null){
            try{unregisterReceiver(receiver);}
            catch(IllegalArgumentException ignored){/* already unregistered */}
        }
    }
    @Override public IBinder onBind(Intent i){return null;}
    private static String q(String s){
        // The host JVM tests this exact POSIX escaping implementation.
        return OriginalGoCommandArgs.shellQuote(s);
    }
    private void notification(){
        NotificationManager nm=getSystemService(NotificationManager.class);
        nm.createNotificationChannel(new NotificationChannel(
            CHANNEL,"WBD Root original Go/Rust",
            NotificationManager.IMPORTANCE_LOW));
        startForeground(5402,connectionNotification("正在连接原Go/Rust"));
    }
    // An FGS keeps the app eligible to run but does not prevent CPU suspend.
    // The active user-authorized native owner (including a joined recovery
    // wait) needs CPU for its Health, socket and exact cleanup lifecycle.
    // This is local to the app; Android/Doze restrictions are not overridden.
    // Default Android Network DNS happens before su/Go exists; the Go
    // bootstrap retry handles only the explicit physical DNS route.
    // Retry this disjoint pre-owner operation only for DNS failure on the
    // same authorized Network. A recovery-window attempt already has its
    // own bounded policy, and never acquires another Java retry loop.
    private String coldPeerWithStartupDnsRetry(PhysicalNetwork net,String peer,
            boolean ipv4Only,boolean automatic,RootNetworkRecoveryPlan attempt,RootReconnectPolicy.Budget budget)throws Exception{
        while(true){
            if(stopping.get())throw new java.io.InterruptedIOException("startup DNS withdrawn");
            if(PhysicalNetwork.exact(this,net.handle,net.interfaceName,net.ifindex,net.mtu,net.address)==null||
                (automatic&&net.handle!=PhysicalNetwork.defaultHandle(this)))
                throw new PhysicalNetwork.ColdException(PhysicalNetwork.ColdFailure.NETWORK_CHANGED);
            try{return PhysicalNetwork.coldPeer(this,net,peer,ipv4Only);}
            catch(PhysicalNetwork.ColdException failure){
                if(!RootNetworkRecoveryPlan.startupDnsRetry(failure.reason.name(),attempt!=null,stopping.get())||!budget.canReserve())throw failure;
                long delay=budget.retryDelay();
                status="所选物理网络 DNS 暂未就绪 · 正在重试（STOP 可取消）";
                updateNotification("等待物理 DNS · STOP 可取消");
                long deadline=android.os.SystemClock.elapsedRealtime()+delay;
                while(!stopping.get()&&android.os.SystemClock.elapsedRealtime()<deadline){
                    long left=deadline-android.os.SystemClock.elapsedRealtime();
                    if(left>0)Thread.sleep(Math.min(250L,left));
                }
                if(stopping.get())throw new java.io.InterruptedIOException("startup DNS withdrawn");
                if(PhysicalNetwork.exact(this,net.handle,net.interfaceName,net.ifindex,net.mtu,net.address)==null||
                    (automatic&&net.handle!=PhysicalNetwork.defaultHandle(this)))
                    throw new PhysicalNetwork.ColdException(PhysicalNetwork.ColdFailure.NETWORK_CHANGED);
                // The same consumed count is handed to native Go.
                if(budget.reserve()<0)throw failure;
            }
        }
    }
    private synchronized void acquireOwnerWakeLock(){
        if(ownerWakeLock!=null&&ownerWakeLock.isHeld())return;
        try{
            android.os.PowerManager pm=getSystemService(android.os.PowerManager.class);
            if(pm==null)return;
            android.os.PowerManager.WakeLock lock=pm.newWakeLock(
                android.os.PowerManager.PARTIAL_WAKE_LOCK,getPackageName()+":native-owner");
            lock.setReferenceCounted(false);
            lock.acquire();
            ownerWakeLock=lock;
            Log.i("WBD_ROOT_POWER","OWNER_WAKE_LOCK_ACQUIRED");
        }catch(RuntimeException denied){
            ownerWakeLock=null;
            Log.w("WBD_ROOT_POWER","OWNER_WAKE_LOCK_UNAVAILABLE");
        }
    }
    private synchronized void releaseOwnerWakeLock(){
        android.os.PowerManager.WakeLock lock=ownerWakeLock;
        ownerWakeLock=null;
        if(lock!=null){
            try{
                if(lock.isHeld())lock.release();
                Log.i("WBD_ROOT_POWER","OWNER_WAKE_LOCK_RELEASED");
            }catch(RuntimeException ignored){
                Log.w("WBD_ROOT_POWER","OWNER_WAKE_LOCK_RELEASE_UNAVAILABLE");
            }
        }
    }
    private Notification connectionNotification(String description){
        PendingIntent open=PendingIntent.getActivity(this,5401,
            new Intent(this,RootClientActivity.class)
                .addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP|Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_IMMUTABLE|PendingIntent.FLAG_UPDATE_CURRENT);
        PendingIntent stop=PendingIntent.getService(this,5403,
            new Intent(this,RootClientService.class).setAction(STOP),
            PendingIntent.FLAG_IMMUTABLE|PendingIntent.FLAG_UPDATE_CURRENT);
        return new Notification.Builder(this,CHANNEL)
            .setSmallIcon(android.R.drawable.stat_sys_download_done)
            .setContentTitle("WBD Root Native")
            .setContentText(description)
            .setOnlyAlertOnce(true)
            .setContentIntent(open)
            .addAction(new Notification.Action.Builder(
                android.R.drawable.ic_menu_close_clear_cancel,"STOP",stop).build())
            .setOngoing(true).build();
    }
    private void updateNotification(String description){
        NotificationManager nm=getSystemService(NotificationManager.class);
        if(nm!=null)nm.notify(5402,connectionNotification(description));
    }
    @Override public int onStartCommand(Intent intent,int flags,int startId){
        if(intent==null){requestStop("Android restarted without original cold authorization");return START_NOT_STICKY;}
        if(STOP.equals(intent.getAction())){
            networkStopRequested=false;
            requestStop("USER_REQUESTED");
            if(!running.get()&&!restoring.get()){
                sessionOwnerActive=false;
                releaseOwnerWakeLock();
                stopForeground(true);
                stopSelf(startId);
            }
            return START_NOT_STICKY;
        }
        if(RESTORE.equals(intent.getAction())){
            networkStopRequested=false;
            if(restoring.compareAndSet(false,true)){
                notification();
                trace(RootDiagnosticReceipt.Event.ROOT_RESTORE_REQUESTED);
                requestStop("USER_RESTORE_OWNED_KERNEL");
                new Thread(this::restoreOwnedRootNetwork,"wbd-root-restore").start();
            }
            return START_NOT_STICKY;
        }
        return startOriginalOwner(intent,startId);
    }
    static final String ROOT_SYSTEM_TUN="root_system_tun";
    private volatile String deviceVpnSession;
    private int startOriginalOwner(Intent intent,int startId){
        return startOriginalOwner(intent,startId,null);
    }
    private int startOriginalOwner(Intent intent,int startId,RootNetworkRecoveryPlan attempt){
        if(!START.equals(intent.getAction())||restoring.get()||
           !running.compareAndSet(false,true)){
            if(START.equals(intent.getAction()))startDispatchPending.set(false);
            return START_NOT_STICKY;
        }
        activeUiScope=RootRouteScope.launched(intent.getBooleanExtra("all_apps",false),
            intent.hasExtra(RootDeviceVpnService.SESSION),intent.getBooleanExtra(ROOT_SYSTEM_TUN,false));
        sessionOwnerActive=true;
        sessionUiReady=false;activeUiServer="";liveTraffic="";clearOuterQuality();
        ownerStartId=startId;
        if(attempt==null)cancelRecoveryAuthorization();
        else {clearRecoveryRetry();recoveryWaiting=false;inFlightRecovery=attempt;}
        // The active native owner now supersedes the Activity's short
        // asynchronous START reservation; the new Root is not READY yet.
        startDispatchPending.set(false);
        previousOwnerStopConfirmed=false;
        networkStopRequested=false;
        stopping.set(false);
        stopSignalDispatched.set(false);
        trace(RootDiagnosticReceipt.Event.START_REQUESTED);
        trace(RootDiagnosticReceipt.Event.START_DIAGNOSTIC_STAGES_V2);
        try{
            final int reconnectLimit=RootReconnectPolicy.validate(intent.getIntExtra(RootReconnectPolicy.EXTRA,0));
            if(attempt==null)reconnectBudget=new RootReconnectPolicy.Budget(reconnectLimit);
            final RootReconnectPolicy.Budget budget=reconnectBudget;
            if(budget==null||budget.limit!=reconnectLimit)throw new IllegalStateException("invalid reconnect episode");
            notification();
            acquireOwnerWakeLock();
            deviceVpnSession=intent.getStringExtra(RootDeviceVpnService.SESSION);
            if(deviceVpnSession!=null&&(!RootDeviceVpnService.valid(deviceVpnSession)||
                android.net.VpnService.prepare(this)!=null))
                throw new IllegalStateException("Device VPN consent is missing");
            long handle=intent.getLongExtra("handle",0);
            String iface=intent.getStringExtra("iface");
            int index=intent.getIntExtra("index",0);
            int mtu=intent.getIntExtra("mtu",0);
            String local=intent.getStringExtra("local");
            if(iface==null||local==null)throw new IllegalStateException("Missing actual Network");
            final boolean automaticUnderlay=intent.getBooleanExtra("auto_underlay",false);
            // The explicit switch-reconnect authorization covers the initial
            // START race too. Retain the original request and its private
            // credentials before touching a possibly disappearing Network.
            // restartOn still performs all actual Network/UID/config checks.
            if(attempt==null&&deviceVpnSession==null&&intent.getBooleanExtra("network_recovery",false)){
                boolean hasCA=intent.getBooleanExtra("has_ca",false);
                RootPrivateCredentialFiles.verifyAtStart(this,hasCA);
                recoverySnapshot=new RecoverySnapshot(intent,
                    RootPrivateCredentialFiles.readForColdRestart(this,RootPrivateCredentialFiles.PASSWORD),
                    RootPrivateCredentialFiles.readForColdRestart(this,RootPrivateCredentialFiles.ROUTE),
                    hasCA?RootPrivateCredentialFiles.readForColdRestart(this,RootPrivateCredentialFiles.CA):null,true);
            }
            PhysicalNetwork chosen=PhysicalNetwork.exact(this,handle,iface,index,mtu,local);
            if(chosen==null||(automaticUnderlay&&
               (handle!=PhysicalNetwork.defaultHandle(this)||!chosen.hasInternetCapability))){
                trace(RootDiagnosticReceipt.Event.START_FAILED_EXACT_NETWORK);
                throw new PhysicalNetwork.ColdException(PhysicalNetwork.ColdFailure.NETWORK_CHANGED);
            }
            trace(RootDiagnosticReceipt.Event.NETWORK_SCOPE_VERIFIED);
            String peer=intent.getStringExtra("peer");
            activeUiServer=peer==null?"":peer;
            String directCIDRs=RootDirectIPv4.canonicalCSV(intent.getStringExtra("direct_cidrs"));
            if(intent.getBooleanExtra("direct_lan_auto",false)){
                // Cold original selected-Network route source must remain
                // identical to App START. No per-packet check or new FIB owner.
                String localSubnet=PhysicalNetwork.selectedConnectedIPv4Subnet(this,chosen);
                if(!localSubnet.isEmpty()&&!RootDirectIPv4.includes(directCIDRs,localSubnet))
                    throw new IllegalArgumentException("实体Network直连子网已变化，请重新START");
            }
            String physicalDnsIPv4=RootPhysicalDNSUpstream.canonical(
                intent.getStringExtra("physical_dns_upstream"));
            if(intent.getBooleanExtra("physical_dns_follow_network",false)){
                String liveDNS;
                try{liveDNS=PhysicalNetwork.selectedDNSIPv4(this,chosen);}
                catch(IllegalArgumentException unavailable){
                    if(attempt!=null)throw new PhysicalNetwork.ColdException(PhysicalNetwork.ColdFailure.DNS_RESOLUTION_FAILED);
                    throw unavailable;
                }
                if(!physicalDnsIPv4.equals(liveDNS)){
                    if(attempt!=null)throw new PhysicalNetwork.ColdException(PhysicalNetwork.ColdFailure.NETWORK_CHANGED);
                    throw new IllegalArgumentException("选定Network DNS发生变化，请重新START");
                }
            }
            String sni=intent.getStringExtra("sni");
            String user=intent.getStringExtra("user");
            final String expectedLease4=RootM0ConnectionOptions.canonicalExpectedLease4(intent.getStringExtra(RootM0ConnectionOptions.EXPECTED_LEASE4));
            String cipherExtra=intent.getStringExtra("record_cipher");
            final String recordCipher=cipherExtra==null?"chacha20-poly1305":cipherExtra;
            String paddingExtra=intent.getStringExtra("startup_padding");
            final String paddingMode=paddingExtra==null?"off":paddingExtra;
            final String game4CopySchedule=RootConnectionSettings.game4CopySchedule(intent.getStringExtra("game4_copy_schedule"));
            String modeExtra=intent.getStringExtra("fec_mode");
            final String fecMode=modeExtra==null?"normal":modeExtra;
            final int fecProfile=intent.getIntExtra("fec_profile",1);
            final int nativeHealthSeconds=intent.getIntExtra("native_health_seconds",15);
            final int healthMinimum=intent.getIntExtra("native_health_min_seconds",0);
            final int healthMaximum=intent.getIntExtra("native_health_max_seconds",0);
            RootKeepaliveRange.validateMode(fecMode,healthMinimum,healthMaximum);
            if(nativeHealthSeconds!=15&&nativeHealthSeconds!=30)
                throw new IllegalArgumentException("unsupported original Rust Health interval");
            if((!"normal".equals(fecMode)&&!"fec-fixed".equals(fecMode)&&
                !"fec-auto".equals(fecMode)&&!"game2".equals(fecMode)&&
                !"game4".equals(fecMode)&&!"game2-fixed".equals(fecMode)&&
                !"game4-fixed".equals(fecMode))||
               fecProfile<0||fecProfile>6)
                throw new IllegalArgumentException("unsupported original Normal/Fixed/Auto/Game2/Game4 fixed/off selection");
            switch(fecMode){
            case "normal": trace(RootDiagnosticReceipt.Event.REQUEST_MODE_NORMAL_OFF);break;
            case "fec-fixed": trace(RootDiagnosticReceipt.Event.REQUEST_MODE_NORMAL_FIXED);break;
            case "fec-auto": trace(RootDiagnosticReceipt.Event.REQUEST_MODE_NORMAL_AUTO);break;
            case "game2": trace(RootDiagnosticReceipt.Event.REQUEST_MODE_GAME2_OFF);break;
            case "game2-fixed": trace(RootDiagnosticReceipt.Event.REQUEST_MODE_GAME2_FIXED);break;
            case "game4": trace(RootDiagnosticReceipt.Event.REQUEST_MODE_GAME4_OFF);break;
            case "game4-fixed": trace(RootDiagnosticReceipt.Event.REQUEST_MODE_GAME4_FIXED);break;
            }
            fecStatus="normal".equals(fecMode)
                ?"FEC: Normal/off（默认；无FEC修复）"
                :("game2".equals(fecMode)||"game4".equals(fecMode))
                    ?("game4".equals(fecMode)
                        ?"Game4/off: 4原Go TLS → 单Rust M4宽错峰；等待设备真实运行"
                        :"Game2/off: 双原Go TLS → 单Rust M4；等待设备真实运行")
                    :("game2-fixed".equals(fecMode)||"game4-fixed".equals(fecMode))
                        ?("Game固定FEC：档位"+fecProfile+" 已选择；等待原Rust真实parity及TUN计数")
                        :"FEC: "+fecMode+" 已选择，等待原Go/Rust的真实版本读回";
            if(!"off".equals(paddingMode)&&!"tls".equals(paddingMode)&&
               !"flows".equals(paddingMode))
                throw new IllegalArgumentException("unsupported original Normal startup padding");
            int port=intent.getIntExtra("port",0);
            int requestedOuterMTU=intent.getIntExtra("outer_mtu",RootM0ConnectionOptions.DEFAULT_OUTER_MTU);
            int requestedTunQueue=RootM0ConnectionOptions.ROOT_TUN_TX_QUEUE;
            boolean allApps=intent.getBooleanExtra("all_apps",false);
            boolean rootSystemTun=intent.getBooleanExtra(ROOT_SYSTEM_TUN,false);
            if(rootSystemTun&&(!allApps||deviceVpnSession!=null))
                throw new IllegalArgumentException("全系统 TUN 需要 Root 接管，不能同时使用系统 VPN。");
            int[] targetUids=intent.getIntArrayExtra("target_uids");
            String[] targetPackages=intent.getStringArrayExtra("target_packages");
            int[] excludedAppIDs=intent.getIntArrayExtra("exclude_appids");
            String[] managerPackages=intent.getStringArrayExtra("manager_packages");
            String[] rawBypassPackages=intent.getStringArrayExtra("bypass_packages");
            int[] rawBypassUIDs=intent.getIntArrayExtra("bypass_uids");
            final String[] bypassPackages=rawBypassPackages==null&&rawBypassUIDs==null
                ?new String[0]:rawBypassPackages;
            final int[] bypassUIDs=rawBypassPackages==null&&rawBypassUIDs==null
                ?new int[0]:rawBypassUIDs;
            boolean hasCA=intent.getBooleanExtra("has_ca",false);
            boolean verifyTLS=intent.getBooleanExtra("tls_verify_server",false);
            boolean tunnelDNS=intent.getBooleanExtra("tunnel_dns",false);
            boolean physicalDNS=intent.getBooleanExtra("physical_dns",false);
            boolean cnSplitDNS=intent.getBooleanExtra("cn_dns_split",false);
            final boolean cnIPDirect=intent.getBooleanExtra("cn_ip_direct",false);
            final boolean outerRepair=intent.getBooleanExtra("outer_repair",RootM0ConnectionOptions.DEFAULT_OUTER_REPAIR);
            final String priority=pick(intent.getStringExtra("client-priority"),"normal","low","high");
            final String scheduler=pick(intent.getStringExtra("packet-scheduler"),"flow-fair","small-strict");
            final String directDns=intent.getStringExtra("dns.direct")==null?"":intent.getStringExtra("dns.direct");
            if(!directDns.isEmpty()&&!ServerAddress.isIPv4Literal(directDns)&&!ServerAddress.isIPv6Literal(directDns))
                throw new IllegalArgumentException("直连 DNS 需要单个 IPv4 或 IPv6 地址");
            final boolean appTcpDNS=intent.getBooleanExtra("app_tcp_dns",false);
            final boolean systemDNS=intent.getBooleanExtra("system_dns",false);
            final boolean systemDNS6=intent.getBooleanExtra("system_dns6",false);
            final String ipv6Gateway=RootConnectionSettings.ipv6Gateway(intent.getStringExtra("ipv6_gateway"));
            final String ipv6DirectCIDRs=RootConnectionSettings.ipv6DirectCIDRs(intent.getStringExtra("ipv6_direct_cidrs"));
            final boolean ipv6AutoDirect=intent.getBooleanExtra("direct_lan_auto",false);
            final String tunnelDnsIPv4=RootPhysicalDNSUpstream.tunnel(intent.getStringExtra("tunnel_dns_upstream"));
            final boolean tetherEnabled=intent.getBooleanExtra("tether_sharing",false);
            tetherPacketWitness=intent.getBooleanExtra("tether_packet_witness",false);
            if(hasCA&&!verifyTLS)throw new IllegalArgumentException("CA requires strict TLS verification");
            int appDnsChoices=(physicalDNS?1:0)+(tunnelDNS?1:0)+(cnSplitDNS?1:0);
            if(appDnsChoices>1||(appDnsChoices==1&&!NativePayload.hasManagedDNS(this)))
                throw new IllegalArgumentException("请选择当前安装包支持的一种 DNS 方式。");
            if(appDnsChoices==1&&!PhysicalNetwork.plainDNSAvailable(this,chosen))
                throw new IllegalArgumentException("Android 私人 DNS 正在运行。托管模式仅处理明文 DNS；请保留私人 DNS 并选择跟随系统。");
            if(nativeHealthSeconds!=15||appTcpDNS||systemDNS||systemDNS6||!ipv6Gateway.isEmpty())
                throw new IllegalArgumentException("所选设置不适用于当前连接，请核对应用和网络设置。");
            if(cnIPDirect&&!NativePayload.hasPackagedCNIPv4(this))
                throw new IllegalArgumentException("当前安装包没有中国 IPv4 地址库。");
            if(ServerAddress.isIPv6Literal(peer)&&requestedOuterMTU<1280)
                throw new IllegalArgumentException("IPv6 外层 MTU 需要 1280–1500");
            boolean validatedScope=allApps
                ? targetUids==null&&targetPackages==null&&
                  AllAppRouteScope.same(this,excludedAppIDs,managerPackages,
                       bypassPackages,bypassUIDs)
                : excludedAppIDs==null&&managerPackages==null&&
                  rawBypassPackages==null&&rawBypassUIDs==null&&
                  InstalledAppCatalog.stillSameGroup(this,targetPackages,targetUids);
            if(!validatedScope)trace(RootDiagnosticReceipt.Event.START_FAILED_UID_SCOPE);
            if(peer==null||sni==null||user==null||
                !ServerAddress.valid(peer)||
                sni.length()==0||user.length()==0||
                port<1||port>65535||requestedOuterMTU<576||requestedOuterMTU>1500||
                 (requestedTunQueue!=500&&requestedTunQueue!=2048)||!validatedScope){
                throw new IllegalArgumentException("Verified full-app or selected-app scope changed");
            }
            trace(RootDiagnosticReceipt.Event.APP_UID_GROUP_VERIFIED);
            trace(deviceVpnSession!=null?RootDiagnosticReceipt.Event.ROUTE_SCOPE_SYSTEM_VPN_IPV4:
                rootSystemTun?RootDiagnosticReceipt.Event.ROUTE_SCOPE_ROOT_SYSTEM_TUN_IPV4:
                allApps?RootDiagnosticReceipt.Event.ROUTE_SCOPE_ALL_ORDINARY_APPS_IPV4:
                RootDiagnosticReceipt.Event.ROUTE_SCOPE_SELECTED_APPS_IPV4);
            selection=chosen;
            ownerToken=newOwnerToken();
            watchPhysicalNetwork(chosen);
            if(deviceVpnSession==null&&allApps){
                RootTetherScope compat=null;
                String selected=intent.getStringExtra("tether_compat_iface");
                if(selected!=null&&(rootSystemTun||tetherEnabled)){
                    RootTetherScope found=RootTetherScope.read(selected);
                    if(found!=null&&!found.iface.equals(chosen.interfaceName)&&
                        found.index==intent.getIntExtra("tether_compat_index",0)&&
                        found.subnet.equals(intent.getStringExtra("tether_compat_subnet")))compat=found;
                }
                startAutomaticTether(ownerToken,chosen,rootSystemTun||tetherEnabled,intent.getBooleanExtra("tether_full_cone",false),compat);
            }
            watchSelectedPackages(allApps
                ?watchedAllAppPackages(managerPackages,bypassPackages):targetPackages);
            if(PhysicalNetwork.exact(this,chosen.handle,chosen.interfaceName,
                chosen.ifindex,chosen.mtu,chosen.address)==null)
                throw new PhysicalNetwork.ColdException(PhysicalNetwork.ColdFailure.NETWORK_CHANGED);
            final int rotationMinutes=RootColdRotation.validateMinutes(
                intent.getIntExtra("cold_rotation_minutes",0));
            if(deviceVpnSession!=null&&rotationMinutes!=0)
                throw new IllegalArgumentException("Device VPN preview does not support native lane rotation");
            boolean recover=deviceVpnSession==null&&intent.getBooleanExtra("network_recovery",false);
            if(recover){
                RootPrivateCredentialFiles.verifyAtStart(this,hasCA);
                recoverySnapshot=new RecoverySnapshot(intent,
                    RootPrivateCredentialFiles.readForColdRestart(this,RootPrivateCredentialFiles.PASSWORD),
                    RootPrivateCredentialFiles.readForColdRestart(this,RootPrivateCredentialFiles.ROUTE),
                    hasCA?RootPrivateCredentialFiles.readForColdRestart(this,RootPrivateCredentialFiles.CA):null,
                    recover);
            }
            trace(RootDiagnosticReceipt.Event.ROOT_STAGE_REQUESTED);
            status="AUTHORIZING_ROOT — native credentials not yet verified";
            Thread owner=new Thread(()->runRoot(chosen,peer,sni,user,
                port,requestedOuterMTU,recordCipher,requestedTunQueue,paddingMode,fecMode,fecProfile,targetUids,targetPackages,allApps,excludedAppIDs,
                managerPackages,bypassPackages,bypassUIDs,rootSystemTun,
                hasCA,verifyTLS,tunnelDNS,physicalDNS,cnSplitDNS,directCIDRs,physicalDnsIPv4,nativeHealthSeconds,healthMinimum,healthMaximum,appTcpDNS,systemDNS,systemDNS6,ipv6Gateway,ipv6DirectCIDRs,ipv6AutoDirect,tunnelDnsIPv4,game4CopySchedule,cnIPDirect,outerRepair,priority,scheduler,directDns,expectedLease4,automaticUnderlay,rotationMinutes,attempt,budget),"wbd-native-root-owner");
            owner.start();
        }catch(Exception e){
            trace(RootDiagnosticReceipt.Event.START_REFUSED);
            status="START_REFUSED: "+e.getMessage();
            running.set(false);
            stopWatchingPhysicalNetwork();
            stopWatchingSelectedPackage();
            selection=null;
            ownerToken=null;
            new File(getFilesDir(),"wbd-pass.secret").delete();
            new File(getFilesDir(),"wbd-route.secret").delete();
            inFlightRecovery=null;
            if(e instanceof PhysicalNetwork.ColdException&&RootNetworkRecoveryPlan.platformColdRetry(((PhysicalNetwork.ColdException)e).reason.name())){
                if(attempt!=null&&retryRecovery(attempt))return START_NOT_STICKY;
                if(attempt==null&&beginInitialRecovery())return START_NOT_STICKY;
            }
            releaseStoppedOwner();
        }
        return START_NOT_STICKY;
    }
    private static String pick(String value,String first,String... rest){
        if(value==null||first.equals(value))return first;
        for(String option:rest)if(option.equals(value))return value;
        throw new IllegalArgumentException("无效的 M0 QoS 配置");
    }
    private String launchCommand(NativePayload nativeCode,
                                 PhysicalNetwork net,String peer,String sni,
                                 String user,int peerPort,int requestedOuterMTU,String recordCipher,int requestedTunQueue,String paddingMode,String fecMode,int fecProfile,int[] targetUids,
                                 boolean allApps,int[] excludedAppIDs,boolean rootSystemTun,
                                 boolean hasCA,boolean verifyTLS,boolean tunnelDNS,boolean physicalDNS,boolean cnSplitDNS,String token,String directCIDRs,String physicalDnsIPv4,int nativeHealthSeconds,int healthMinimum,int healthMaximum,boolean appTcpDNS,boolean systemDNS,boolean systemDNS6,String ipv6Gateway,String ipv6DirectCIDRs,boolean ipv6AutoDirect,String tunnelDnsIPv4,String game4CopySchedule,boolean cnIPDirect,boolean outerRepair,String priority,String scheduler,String directDns,String localSource,String localSystemDns,String expectedLease4,int rotationMinutes,RootReconnectPolicy.Budget budget){
        // The host-tested argv is also the exact argv passed to original Go.
        // Secret *values* never appear here, only app-private file paths.
        List<String> args=OriginalGoCommandArgs.build(
            net.interfaceName,net.handle,localSource,peer,peerPort,
            40000+new SecureRandom().nextInt(20000),sni,user,
            new File(getFilesDir(),"wbd-pass.secret").getAbsolutePath(),
            new File(getFilesDir(),"wbd-route.secret").getAbsolutePath(),
            new File(getFilesDir(),"wbd-installation-id").getAbsolutePath(),
            nativeCode.cnGeosite==null?null:nativeCode.cnGeosite.getAbsolutePath(),targetUids,allApps,
            excludedAppIDs,
            hasCA?new File(getFilesDir(),"wbd-server-ca.pem").getAbsolutePath():null,
            verifyTLS,false,false,false,requestedOuterMTU,recordCipher,requestedTunQueue,paddingMode,fecMode,fecProfile,directCIDRs,physicalDnsIPv4,nativeHealthSeconds,outerRepair);
        args=OriginalGoCommandArgs.withExpectedLease4(args,expectedLease4);
        args=RootColdRotation.withNativeInterval(args,rotationMinutes);
        args=RootReconnectPolicy.argv(args,budget.limit,budget.used());
        if(healthMaximum!=0){
            args=new ArrayList<>(args);
            args.add("--health.keepalive_min_seconds="+healthMinimum);
            args.add("--health.keepalive_max_seconds="+healthMaximum);
        }
        boolean managedDns=tunnelDNS||physicalDNS||cnSplitDNS;
        if(deviceVpnSession!=null){
            if(managedDns||!verifyTLS||!directCIDRs.isEmpty()||cnIPDirect)
                throw new IllegalStateException("Unsupported Device VPN preview settings");
            args=new ArrayList<>(args);
            for(int i=0;i<args.size();i++){
                String arg=args.get(i);
                if(arg.equals("--android-route-all-apps")){args.remove(i--);continue;}
                if(arg.equals("--android-route-uid")||arg.equals("--android-route-uids")||arg.equals("--android-route-exclude-appids")){
                    args.remove(i);args.remove(i--);
                }
            }
            args.add("--dev-android-vpn-session");args.add(deviceVpnSession);
            args.add("--dev-android-vpn-app-uid");args.add(Integer.toString(android.os.Process.myUid()));
        }else if(rootSystemTun){
            args=new ArrayList<>(args);
            args.add("--android-root-system-tun");
        }else if(!managedDns)args=OriginalGoCommandArgs.withLocalSystemDNS(args,localSystemDns);
        List<String> quotedArgs=new ArrayList<>();
        for(String a:args)quotedArgs.add(q(a));
        quotedArgs.add(q("--client-priority="+priority));
        quotedArgs.add(q("--packet-scheduler="+scheduler));
        if(!directDns.isEmpty())quotedArgs.add(q("--dns.direct="+directDns));
        if("game4".equals(fecMode)||"game4-fixed".equals(fecMode))quotedArgs.add(q("--game4-copy-schedule="+game4CopySchedule));
        if(cnIPDirect)quotedArgs.add(q("--android-cn-ipv4-file="+nativeCode.cnIPv4.getAbsolutePath()));
        if(managedDns){
            quotedArgs.add(q("--android-system-dns-managed"));
            String stockDNS=PhysicalNetwork.selectedStockDNSIPv4(this,net);
            if(!stockDNS.isEmpty())quotedArgs.add(q("--android-stock-tether-dns-ipv4="+stockDNS));
            quotedArgs.add(q("--android-app-dns-mode="+(cnSplitDNS?"cn":physicalDNS?"physical":"tunnel")));
            quotedArgs.add(q("--android-app-dns-user="+(android.os.Process.myUid()/100000)));
            if(physicalDNS||cnSplitDNS)quotedArgs.add(q("--android-app-dns-physical="+physicalDnsIPv4));
            if(tunnelDNS||cnSplitDNS)quotedArgs.add(q("--android-app-dns-tunnel="+tunnelDnsIPv4));
            if(cnSplitDNS)quotedArgs.add(q("--android-app-dns-cn-rules="+nativeCode.cnGeosite.getAbsolutePath()));
        }
        if(!ipv6Gateway.isEmpty()){
            quotedArgs.add(q("--android-ipv6-gateway="+ipv6Gateway));
            if(!ipv6DirectCIDRs.isEmpty())quotedArgs.add(q("--android-ipv6-direct-cidrs="+ipv6DirectCIDRs));
            if(ipv6AutoDirect)quotedArgs.add(q("--android-ipv6-direct-lan"));
        }
        RootTetherSnapshot automatic=automaticTether;
        if(automatic!=null)quotedArgs.add(q("--android-tether-snapshot="+automatic.path()));
        StringBuilder shell=new StringBuilder("set -eu; umask 077; ");
        shell.append("echo WBD_PUBLIC_ROOT_SHELL_ENTERED; ");
        // Fail closed even if a su provider returned an unprivileged shell:
        // this is a stage check, NOT proof of Root Manager identity.
        shell.append("test \"$(id -u)\" = 0; ");
        shell.append("echo WBD_PUBLIC_ROOT_UID_VERIFIED; ");
        shell.append("p=").append(q(ROOT)).append("; ");
        // /data/local/tmp may be writable to shell/other actors.
        // A pre-existing symlink or non-root directory must NEVER be
        // chmod'ed, followed, or used for root binary installation.
        shell.append("test ! -L \"$p\"; ");
        shell.append("if [ ! -e \"$p\" ]; then mkdir -m 700 \"$p\"; fi; ");
        shell.append("test -d \"$p\" && test ! -L \"$p\"; ");
        shell.append("test \"$(stat -c %u \"$p\")\" = 0; ");
        shell.append("test \"$(stat -c %a \"$p\")\" = 700; ");
        shell.append("echo WBD_PUBLIC_ROOT_PRIVATE_DIR_VERIFIED; ");
        // Verify prior root PID is not still live BEFORE replacing a
        // previous owner's lockless cold stage or installing a second TUN.
        shell.append("if [ -f \"$p/owner.pid\" ]; then ");
        shell.append("read oldpid oldstart oldgeneration < \"$p/owner.pid\"; ");
        shell.append("case \"$oldpid\" in ''|*[!0-9]*) exit 43;; esac; ");
        shell.append("if [ -r \"/proc/$oldpid/stat\" ]; then ");
        shell.append("set -- $(cat \"/proc/$oldpid/stat\"); ");
        shell.append("if [ \"${22}\" = \"$oldstart\" ]; then exit 44; fi; ");
        shell.append("fi; fi; ");
        shell.append("echo WBD_PUBLIC_ROOT_OWNER_GUARD_PASSED; ");
        // Every verified asset goes via a root-owned private directory:
        // Android 10+ disallows execution from writable app-private data.
        shell.append("cp ").append(q(nativeCode.client.getAbsolutePath()))
            .append(" \"$p/.client.tmp\"; ");
        shell.append("cp ").append(q(nativeCode.engine.getAbsolutePath()))
            .append(" \"$p/.engine.tmp\"; ");
        shell.append("chmod 700 \"$p/.client.tmp\"; chmod 600 \"$p/.engine.tmp\"; ");
        shell.append("mv -f \"$p/.client.tmp\" \"$p/").append(nativeCode.executableName).append("\"; ");
        shell.append("mv -f \"$p/.engine.tmp\" \"$p/libwbd_engine.so\"; ");
        shell.append("echo WBD_PUBLIC_ROOT_NATIVE_FILES_STAGED; ");
        // Shell exec preserves $$ + proc stat starttime as real native
        // Go process PID; Stop checks the same exact process, not pkill -f.
        shell.append("set -- $(cat /proc/$$/stat); native_start=${22}; ");
        shell.append("printf '%s %s %s\\n' \"$$\" \"$native_start\" ").append(q(token)).append(" > \"$p/owner.pid\"; ");
        shell.append("chmod 600 \"$p/owner.pid\"; ");
        shell.append("echo WBD_PUBLIC_ROOT_OWNER_PID_WRITTEN; ");
        shell.append("LD_LIBRARY_PATH=\"$p\"; export LD_LIBRARY_PATH; ");
        // Explicitly labelled diagnostic APK. Regular variants carry no
        // active packet witness and incur no additional packet work.
        if(automatic!=null&&(tetherPacketWitness||getPackageName().equals("org.wbdnext.rootclient.h3100tether")))
            shell.append("WBD_ANDROID_TETHER_PACKET_WITNESS=1; export WBD_ANDROID_TETHER_PACKET_WITNESS; ");
        shell.append("echo WBD_PUBLIC_ROOT_EXEC_ATTEMPTED; ");
        shell.append("exec \"$p/").append(nativeCode.executableName).append("\" ");
        shell.append(String.join(" ",quotedArgs));
        return shell.toString();
    }
    private void runRoot(PhysicalNetwork net,String peer,String sni,String user,
                         int port,int requestedOuterMTU,String recordCipher,int requestedTunQueue,String paddingMode,String fecMode,int fecProfile,int[] targetUids,String[] targetPackages,
                         boolean allApps,int[] excludedAppIDs,String[] managerPackages,
                         String[] bypassPackages,int[] bypassUIDs,boolean rootSystemTun,
                         boolean hasCA,boolean verifyTLS,boolean tunnelDNS,boolean physicalDNS,boolean cnSplitDNS,String directCIDRs,String physicalDnsIPv4,int nativeHealthSeconds,int healthMinimum,int healthMaximum,boolean appTcpDNS,boolean systemDNS,boolean systemDNS6,String ipv6Gateway,String ipv6DirectCIDRs,boolean ipv6AutoDirect,String tunnelDnsIPv4,String game4CopySchedule,boolean cnIPDirect,boolean outerRepair,String priority,String scheduler,String directDns,String expectedLease4,boolean automaticUnderlay,int rotationMinutes,RootNetworkRecoveryPlan attempt,RootReconnectPolicy.Budget budget){
        boolean nativeReady=false,uidReady=false,readyRecorded=false;
        boolean nativeStopSeen=false,routeStopSeen=false,gameStopSeen=false;
        boolean nativePhysicalLossDrained=false,nativeStarted=false,tunAttempted=false,retryableStartup=false,nativeRetryExhausted=false;
        boolean startupDrained=false;
        boolean tunConfigured=false,rawReady=false,synackSeen=false,leaseReadback=false;
        String tetherFailure=null;
        String coldFailure=null;
        String routeFailure=null;
        String launchFailure=null;
        boolean coldSynTxRecorded=false,coldUntrustedRSTSeen=false,expectedLeaseRejected=false;
        String leaseFailureStatus="EXPECTED_LEASE4_MISMATCH";
        int modeLanes=RootGameSessionStatus.expectedLanes(fecMode);
        final String modeReadback="V4_PUBLIC_ANDROID_MODE_READBACK role=client mode="+fecMode+
            " profile="+(fecMode.endsWith("-fixed")?fecProfile:-1)+
            " lanes="+(modeLanes==0?1:modeLanes);
        final String generation=ownerToken;
        try{
            // The app-private Android file mode is checked BEFORE asking su
            // to exec the real Go ELF. No secret bytes enter receipts.
            try{
                RootPrivateCredentialFiles.verifyAtStart(this,hasCA);
                trace(RootDiagnosticReceipt.Event.APP_PRIVATE_CREDENTIALS_0600_VERIFIED);
            }catch(Exception privateFileFailure){
                trace(RootDiagnosticReceipt.Event.APP_PRIVATE_CREDENTIALS_UNSAFE);
                throw privateFileFailure;
            }
            NativePayload code=NativePayload.stage(this,cnIPDirect,cnSplitDNS);
            ownerExecutable=code.executableName;
            trace(RootDiagnosticReceipt.Event.NATIVE_SOURCE_VERIFIED);
            if(PhysicalNetwork.exact(this,net.handle,net.interfaceName,net.ifindex,
                  net.mtu,net.address)==null||(automaticUnderlay&&net.handle!=PhysicalNetwork.defaultHandle(this))){
                throw new PhysicalNetwork.ColdException(PhysicalNetwork.ColdFailure.NETWORK_CHANGED);
            }
            // Resolve a default-DNS hostname on the SELECTED physical
            // Network (public or LAN), off UI before Root; never change SNI.
            // The original Go FakeTCP/TLS gets a literal --peer-ip;
            // its protected SessionID SNI, credentials, M3/PN unchanged.
            // Only the explicit bootstrap resolver overrides the selected
            // Android Network's resolver. Connected-app DNS settings are
            // independent and cannot affect this cold lookup.
            final boolean hostname=!ServerAddress.isIPv4Literal(peer)&&!ServerAddress.isIPv6Literal(peer);
            trace(hostname?RootDiagnosticReceipt.Event.SERVER_COLD_INPUT_HOSTNAME:
                ServerAddress.isIPv6Literal(peer)?RootDiagnosticReceipt.Event.SERVER_COLD_INPUT_IPV6_LITERAL:
                    RootDiagnosticReceipt.Event.SERVER_COLD_INPUT_IPV4_LITERAL);
            trace(net.clat?RootDiagnosticReceipt.Event.SERVER_COLD_NETWORK_CLAT:
                net.wifi?RootDiagnosticReceipt.Event.SERVER_COLD_NETWORK_WIFI:
                    net.cellular?RootDiagnosticReceipt.Event.SERVER_COLD_NETWORK_CELLULAR:
                        RootDiagnosticReceipt.Event.SERVER_COLD_NETWORK_ETHERNET);
            // A process killed before Stop may have left only its durable
            // DNS journal. Withdraw that exact stale owner before using the
            // original physical bootstrap. Never stop another live owner.
            if(hostname&&deviceVpnSession==null){
                String recovery=RootRecoveryCommand.staleDNS(code.executableName,
                    code.client.getAbsolutePath(),code.engine.getAbsolutePath());
                Process preflight=new ProcessBuilder("su","-c",recovery)
                    .redirectErrorStream(true).start();
                try{
                    if(!preflight.waitFor(12,java.util.concurrent.TimeUnit.SECONDS)||preflight.exitValue()!=0)
                        throw new IllegalStateException("无法复核之前的 DNS 接管；请使用诊断页的恢复按钮。");
                }finally{
                    if(preflight.isAlive())preflight.destroy();
                }
            }
            final String bootstrapDns=hostname?directDns:"";
            // Wi-Fi first; native cellular preserves A-first for dual-stack
            // names, but an AAAA-only name can use an eligible native source.
            final boolean ipv4Only=automaticUnderlay&&net.cellular&&!net.wifi&&net.nativeIPv4&&!net.nativeIPv6;
            final String peerForGo=hostname&&!bootstrapDns.isEmpty()?peer:
                coldPeerWithStartupDnsRetry(net,peer,ipv4Only,automaticUnderlay,attempt,budget);
            final String preflight=hostname&&ipv4Only?net.address:PhysicalNetwork.selectedSource(this,net,peerForGo);
            final String localSource=PhysicalNetwork.nativeLocalSource(preflight,peerForGo);
            trace(ServerAddress.isIPv6Literal(peerForGo)
                ?RootDiagnosticReceipt.Event.SERVER_COLD_PEER_IPV6
                :ServerAddress.isIPv4Literal(peerForGo)
                    ?RootDiagnosticReceipt.Event.SERVER_COLD_PEER_IPV4
                    :RootDiagnosticReceipt.Event.SERVER_COLD_PEER_NATIVE_DNS_PENDING);
            if(!ServerAddress.isIPv4Literal(peer)&&ServerAddress.isIPv4Literal(peerForGo))
                trace(RootDiagnosticReceipt.Event.SERVER_BOOTSTRAP_SELECTED_NETWORK_IPV4);
            RootAppTrace.ownerSelected(net,fecMode+"/"+fecProfile,
                tunnelDNS?"tunnel":physicalDNS?"direct":cnSplitDNS?"split":"system",targetUids,excludedAppIDs,peerForGo);
            status="ROOT_STARTING — exact native SOURCE "+code.source.substring(0,12);
            Process p;
            synchronized(ownerLaunchLock){
                if(stopping.get()||(attempt!=null&&!validRecovery(attempt)))
                    throw new IllegalStateException("Root launch withdrawn before native start");
                if(!(allApps
                   ? AllAppRouteScope.same(this,excludedAppIDs,managerPackages,
                       bypassPackages,bypassUIDs)
                   : InstalledAppCatalog.stillSameGroup(this,targetPackages,targetUids)))
                    throw new IllegalStateException("Verified Android UID scope changed before Root grant");
                final String command;
                try{
                    String localSystemDns=rootSystemTun||tunnelDNS||physicalDNS||cnSplitDNS?"":
                        PhysicalNetwork.selectedSystemLocalDNS(this,net);
                    command=launchCommand(code,net,peerForGo,sni,user,port,requestedOuterMTU,recordCipher,requestedTunQueue,paddingMode,fecMode,fecProfile,targetUids,allApps,excludedAppIDs,rootSystemTun,hasCA,verifyTLS,tunnelDNS,physicalDNS,cnSplitDNS,ownerToken,directCIDRs,physicalDnsIPv4,nativeHealthSeconds,healthMinimum,healthMaximum,appTcpDNS,systemDNS,systemDNS6,ipv6Gateway,ipv6DirectCIDRs,ipv6AutoDirect,tunnelDnsIPv4,game4CopySchedule,cnIPDirect,outerRepair,priority,scheduler,bootstrapDns,localSource,localSystemDns,expectedLease4,rotationMinutes,budget);
                }catch(RuntimeException badArgv){
                    launchFailure="ROOT_ARGV_BUILD_FAILED";
                    trace(RootDiagnosticReceipt.Event.ROOT_ARGV_BUILD_FAILED);
                    throw badArgv;
                }
                trace(RootDiagnosticReceipt.Event.ROOT_GRANT_REQUESTED);
                try{
                    p=new ProcessBuilder("su","-c",command).redirectErrorStream(true).start();
                }catch(java.io.IOException unavailable){
                    String detail=unavailable.getMessage();
                    if(detail!=null&&(detail.contains("error=13,")||detail.contains("error=13 ")||detail.contains("Permission denied")))
                        launchFailure="ROOT_SU_EXEC_PERMISSION_DENIED";
                    else if(detail!=null&&(detail.contains("error=2,")||detail.contains("error=2 ")||detail.contains("No such file")))
                        launchFailure="ROOT_SU_EXEC_NOT_FOUND";
                    else launchFailure="ROOT_SU_EXEC_IO_FAILED";
                    trace(RootDiagnosticReceipt.Event.valueOf(launchFailure));
                    throw unavailable;
                }catch(SecurityException denied){
                    launchFailure="ROOT_SU_EXEC_PERMISSION_DENIED";
                    trace(RootDiagnosticReceipt.Event.ROOT_SU_EXEC_PERMISSION_DENIED);
                    throw denied;
                }
                root=p;nativeStarted=true;
                trace(RootDiagnosticReceipt.Event.ROOT_PROCESS_LAUNCHED);
            }
            if(stopping.get())signalRootStopIfStarted();
            try(BufferedReader lines=new BufferedReader(
                new InputStreamReader(p.getInputStream()))){
                String line;
                boolean recoveredTunSeen=false,gameRecoveredCandidateSeen=false;
                while((line=lines.readLine())!=null){
                    if(diagnostics!=null){
                        diagnostics.recordPostauthStage(line);
                        diagnostics.recordCold6Sample(line);
                        diagnostics.recordNormalNativeReadback(line);
                    }
                    RootAppTrace.ownerLine(line);
                    if(RootOuterQuality.isReceipt(line))
                        publishOuterQuality(generation,RootOuterQuality.fromNative(line,
                            android.os.SystemClock.elapsedRealtime()));
                    String live=RootM4TrafficBrief.fromNative(line);
                    if(live!=null&&generation.equals(ownerToken)&&!stopping.get())liveTraffic=live;
                    if(line.length()<128){
                        String body=OriginalGoMilestones.goTimePrefix(line)?line.substring(20):line;
                        switch(body){
                            case "V4_PUBLIC_ANDROID_APP_FAMILY_READY":trace(RootDiagnosticReceipt.Event.APP_FAMILY_READY);break;
                            case "V4_PUBLIC_ANDROID_APP_FAMILY_FALLBACK":trace(RootDiagnosticReceipt.Event.APP_FAMILY_FALLBACK);break;
                            case "V4_PUBLIC_ANDROID_SYSTEM_TUN_READY":trace(RootDiagnosticReceipt.Event.SYSTEM_TUN_READY);break;
                            case "V4_PUBLIC_ANDROID_SYSTEM_DNS_READY":trace(RootDiagnosticReceipt.Event.SYSTEM_DNS_READY);break;
                            case "V4_PUBLIC_ANDROID_SYSTEM_DNS_PRIVATE_BIND_FAILED":trace(RootDiagnosticReceipt.Event.SYSTEM_DNS_PRIVATE_BIND_FAILED);break;
                            case "V4_PUBLIC_ANDROID_SYSTEM_DNS_KERNEL_HOOK_FAILED":trace(RootDiagnosticReceipt.Event.SYSTEM_DNS_KERNEL_HOOK_FAILED);break;
                            case "V4_PUBLIC_ANDROID_TETHER_CONE_ACTIVE":tetherConeStatus="共享 Full Cone 已启用，仅限已建立的 UDP 映射。";trace(RootDiagnosticReceipt.Event.TETHER_CONE_ACTIVE);break;
                            case "V4_PUBLIC_ANDROID_TETHER_CONE_WAITING":tetherConeStatus="等待接管热点或 USB。";break;
                            case "V4_PUBLIC_ANDROID_TETHER_CONE_OFF":tetherConeStatus="";trace(RootDiagnosticReceipt.Event.TETHER_CONE_OFF);break;
                            case "V4_PUBLIC_ANDROID_TETHER_CONE_UNAVAILABLE":tetherConeStatus="此设备的内核暂不支持共享 Full Cone，继续使用普通 NAT。";trace(RootDiagnosticReceipt.Event.TETHER_CONE_UNAVAILABLE);break;
                            case "V4_PUBLIC_ANDROID_TETHER_CONE_CLEANUP_PENDING":tetherConeStatus="共享 Full Cone 清理未确认，请断开后检查诊断。";trace(RootDiagnosticReceipt.Event.TETHER_CONE_CLEANUP_PENDING);break;
                            case "V4_PUBLIC_ANDROID_TETHER_AUTO_OFF":tetherStatus="";trace(RootDiagnosticReceipt.Event.TETHER_AUTO_OFF);break;
                            case "V4_PUBLIC_ANDROID_TETHER_AUTO_SNAPSHOT_UNAVAILABLE":tetherStatus="共享未接管：无法读取 Wi-Fi／USB 状态";trace(RootDiagnosticReceipt.Event.TETHER_AUTO_SNAPSHOT_UNAVAILABLE);break;
                            case "V4_PUBLIC_ANDROID_TETHER_AUTO_OBSERVATION_UNAVAILABLE":tetherStatus="共享未接管：无法确认系统共享状态，客户机仍用 Android 原网络。";trace(RootDiagnosticReceipt.Event.TETHER_AUTO_OBSERVATION_UNAVAILABLE);break;
                            case "V4_PUBLIC_ANDROID_TETHER_AUTO_HARDWARE_ACTIVE":
                            case "V4_PUBLIC_ANDROID_TETHER_AUTO_HARDWARE_RESTART_WAIT":
                                tetherStatus="共享暂走 Android 原网络：硬件加速尚未确认停止。可保持隧道连接，关闭热点／USB 后再开一次。";
                                trace((body).equals("V4_PUBLIC_ANDROID_TETHER_AUTO_HARDWARE_ACTIVE")
                                    ?RootDiagnosticReceipt.Event.TETHER_AUTO_HARDWARE_ACTIVE:RootDiagnosticReceipt.Event.TETHER_AUTO_HARDWARE_RESTART_WAIT);break;
                            case "V4_PUBLIC_ANDROID_TETHER_AUTO_HARDWARE_UNOBSERVED":tetherStatus="共享未接管：系统未提供可确认的加速状态；本机不受影响";trace(RootDiagnosticReceipt.Event.TETHER_AUTO_HARDWARE_UNOBSERVED);break;
                            case "V4_PUBLIC_ANDROID_TETHER_AUTO_HARDWARE_PREFERENCE_UNAVAILABLE":tetherStatus="共享未接管：读回网络共享硬件加速设置失败；本机不受影响";trace(RootDiagnosticReceipt.Event.TETHER_AUTO_HARDWARE_PREFERENCE_UNAVAILABLE);break;
                            case "V4_PUBLIC_ANDROID_TETHER_AUTO_BPF_UNAVAILABLE":tetherStatus="共享未接管或不完整：无法确认共享口的软件转发；本机不受影响";trace(RootDiagnosticReceipt.Event.TETHER_AUTO_BPF_UNAVAILABLE);break;
                            case "V4_PUBLIC_ANDROID_TETHER_AUTO_DNS_BIND_UNAVAILABLE":tetherStatus="共享未接管或不完整：共享 DNS 监听启动失败，未绕过 DNS 设置";trace(RootDiagnosticReceipt.Event.TETHER_AUTO_DNS_BIND_UNAVAILABLE);break;
                            case "V4_PUBLIC_ANDROID_TETHER_AUTO_OFFLOAD_UNAVAILABLE":tetherStatus="共享未接管：关掉已开启的热点／USB 后再开一次；本机不受影响";trace(RootDiagnosticReceipt.Event.TETHER_AUTO_OFFLOAD_UNAVAILABLE);break;
                            case "V4_PUBLIC_ANDROID_TETHER_AUTO_FORWARD_UNAVAILABLE":tetherStatus="共享未接管或不完整：转发安装未通过；本机不受影响";trace(RootDiagnosticReceipt.Event.TETHER_AUTO_FORWARD_UNAVAILABLE);break;
                            case "V4_PUBLIC_ANDROID_TETHER_AUTO_ROOT_DISCOVERED":trace(RootDiagnosticReceipt.Event.TETHER_AUTO_ROOT_DISCOVERED);break;
                            case "V4_PUBLIC_ANDROID_TETHER_AUTO_WAITING":tetherStatus="共享尚未接管：客户机暂走 Android 原网络，识别就绪后自动切入";trace(RootDiagnosticReceipt.Event.TETHER_AUTO_WAITING);break;
                            case "V4_PUBLIC_ANDROID_TETHER_AUTO_UNAVAILABLE":tetherStatus="共享未接管或不完整；本机连接独立";trace(RootDiagnosticReceipt.Event.TETHER_AUTO_UNAVAILABLE);break;
                            case "V4_PUBLIC_ANDROID_TETHER_LEGACY_PRIORITY_APPLIED":trace(RootDiagnosticReceipt.Event.TETHER_LEGACY_PRIORITY_APPLIED);break;
                            case "V4_PUBLIC_ANDROID_TETHER_V4_FIB_TUN":trace(RootDiagnosticReceipt.Event.TETHER_V4_FIB_TUN);break;
                            case "V4_PUBLIC_ANDROID_TETHER_V4_FIB_OTHER":trace(RootDiagnosticReceipt.Event.TETHER_V4_FIB_OTHER);break;
                            case "V4_PUBLIC_ANDROID_TETHER_V4_FIB_UNAVAILABLE":trace(RootDiagnosticReceipt.Event.TETHER_V4_FIB_UNAVAILABLE);break;
                            case "V4_PUBLIC_ANDROID_TETHER_V4_FWD_NONE":trace(RootDiagnosticReceipt.Event.TETHER_V4_FWD_NONE);break;
                            case "V4_PUBLIC_ANDROID_TETHER_V4_FWD_OUT_ONLY":trace(RootDiagnosticReceipt.Event.TETHER_V4_FWD_OUT_ONLY);break;
                            case "V4_PUBLIC_ANDROID_TETHER_V4_FWD_IN_ONLY":trace(RootDiagnosticReceipt.Event.TETHER_V4_FWD_IN_ONLY);break;
                            case "V4_PUBLIC_ANDROID_TETHER_V4_FWD_BOTH":trace(RootDiagnosticReceipt.Event.TETHER_V4_FWD_BOTH);break;
                            case "V4_PUBLIC_ANDROID_TETHER_V4_FWD_UNAVAILABLE":trace(RootDiagnosticReceipt.Event.TETHER_V4_FWD_UNAVAILABLE);break;
                            case "V4_PUBLIC_ANDROID_TETHER_V4_SNAT_SEEN":trace(RootDiagnosticReceipt.Event.TETHER_V4_SNAT_SEEN);break;
                            case "V4_PUBLIC_ANDROID_TETHER_V4_SNAT_ZERO":trace(RootDiagnosticReceipt.Event.TETHER_V4_SNAT_ZERO);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_ARMED":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_ARMED);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_UNAVAILABLE":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_UNAVAILABLE);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_COUNTERS_UNAVAILABLE":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_COUNTERS_UNAVAILABLE);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_CLEANUP_UNAVAILABLE":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_CLEANUP_UNAVAILABLE);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_ICMP_MARK_DNSBIT":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_ICMP_MARK_DNSBIT);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_ICMP_MARK_ZERO":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_ICMP_MARK_ZERO);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_ICMP_MARK_OTHER":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_ICMP_MARK_OTHER);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_ICMP_MARK_MIXED_OR_UNAVAILABLE":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_ICMP_MARK_MIXED_OR_UNAVAILABLE);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_ICMP_MARK_FIB_UNAVAILABLE":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_ICMP_MARK_FIB_UNAVAILABLE);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_ICMP_MARK_FIB_LOCAL":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_ICMP_MARK_FIB_LOCAL);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_ICMP_MARK_FIB_TUN":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_ICMP_MARK_FIB_TUN);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_ICMP_MARK_FIB_OTHER":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_ICMP_MARK_FIB_OTHER);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_ICMP_NO_RAW":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_ICMP_NO_RAW);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_ICMP_RAW":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_ICMP_RAW);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_ICMP_RAW_END":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_ICMP_RAW_END);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_ICMP_PRE":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_ICMP_PRE);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_ICMP_PRE_END":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_ICMP_PRE_END);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_ICMP_DNS_PRE":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_ICMP_DNS_PRE);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_ICMP_DNS_END":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_ICMP_DNS_END);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_ICMP_NONZERO_END":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_ICMP_NONZERO_END);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_ICMP_INPUT":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_ICMP_INPUT);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_ICMP_INPUT_ORIG":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_ICMP_INPUT_ORIG);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_ICMP_INPUT_DNS":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_ICMP_INPUT_DNS);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_ICMP_FORWARD":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_ICMP_FORWARD);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_ICMP_FORWARD_TUN":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_ICMP_FORWARD_TUN);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_ICMP_FORWARD_ORIG":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_ICMP_FORWARD_ORIG);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_ICMP_FORWARD_TUN_ORIG":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_ICMP_FORWARD_TUN_ORIG);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_TCP_NO_RAW":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_TCP_NO_RAW);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_TCP_RAW":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_TCP_RAW);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_TCP_RAW_END":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_TCP_RAW_END);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_TCP_PRE":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_TCP_PRE);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_TCP_PRE_END":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_TCP_PRE_END);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_TCP_DNS_PRE":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_TCP_DNS_PRE);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_TCP_DNS_END":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_TCP_DNS_END);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_TCP_NONZERO_END":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_TCP_NONZERO_END);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_TCP_INPUT":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_TCP_INPUT);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_TCP_INPUT_ORIG":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_TCP_INPUT_ORIG);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_TCP_INPUT_DNS":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_TCP_INPUT_DNS);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_TCP_FORWARD":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_TCP_FORWARD);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_TCP_FORWARD_TUN":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_TCP_FORWARD_TUN);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_TCP_FORWARD_ORIG":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_TCP_FORWARD_ORIG);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_TCP_FORWARD_TUN_ORIG":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_TCP_FORWARD_TUN_ORIG);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_UDP_NO_RAW":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_UDP_NO_RAW);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_UDP_RAW":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_UDP_RAW);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_UDP_RAW_END":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_UDP_RAW_END);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_UDP_PRE":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_UDP_PRE);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_UDP_PRE_END":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_UDP_PRE_END);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_UDP_DNS_PRE":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_UDP_DNS_PRE);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_UDP_DNS_END":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_UDP_DNS_END);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_UDP_NONZERO_END":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_UDP_NONZERO_END);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_UDP_INPUT":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_UDP_INPUT);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_UDP_INPUT_ORIG":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_UDP_INPUT_ORIG);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_UDP_INPUT_DNS":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_UDP_INPUT_DNS);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_UDP_FORWARD":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_UDP_FORWARD);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_UDP_FORWARD_TUN":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_UDP_FORWARD_TUN);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_UDP_FORWARD_ORIG":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_UDP_FORWARD_ORIG);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_UDP_FORWARD_TUN_ORIG":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_UDP_FORWARD_TUN_ORIG);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_SHARED_IP_HEADER_DELTA":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_SHARED_IP_HEADER_DELTA);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_SHARED_IP_ADDRESS_DELTA":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_SHARED_IP_ADDRESS_DELTA);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_SHARED_NO_ROUTE_DELTA":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_SHARED_NO_ROUTE_DELTA);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_SHARED_RPF_DELTA":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_SHARED_RPF_DELTA);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_SHARED_PLATFORM_POLICY_IN_DELTA":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_SHARED_PLATFORM_POLICY_IN_DELTA);break;
                            case "V4_PUBLIC_ANDROID_TETHER_STAGE_SHARED_PLATFORM_POLICY_OUT_DELTA":trace(RootDiagnosticReceipt.Event.TETHER_STAGE_SHARED_PLATFORM_POLICY_OUT_DELTA);break;
                            case "V4_PUBLIC_ANDROID_TETHER_PATH_ARMED":trace(RootDiagnosticReceipt.Event.TETHER_PATH_ARMED);break;
                            case "V4_PUBLIC_ANDROID_TETHER_PATH_SELECTED_SEEN":trace(RootDiagnosticReceipt.Event.TETHER_PATH_SELECTED_SEEN);break;
                            case "V4_PUBLIC_ANDROID_TETHER_PATH_SELECTED_NONE":trace(RootDiagnosticReceipt.Event.TETHER_PATH_SELECTED_NONE);break;
                            case "V4_PUBLIC_ANDROID_TETHER_PATH_SELECTED_UNAVAILABLE":trace(RootDiagnosticReceipt.Event.TETHER_PATH_SELECTED_UNAVAILABLE);break;
                            case "V4_PUBLIC_ANDROID_TETHER_PATH_MEMBER_SEEN":trace(RootDiagnosticReceipt.Event.TETHER_PATH_MEMBER_SEEN);break;
                            case "V4_PUBLIC_ANDROID_TETHER_PATH_MEMBER_NONE":trace(RootDiagnosticReceipt.Event.TETHER_PATH_MEMBER_NONE);break;
                            case "V4_PUBLIC_ANDROID_TETHER_PATH_MEMBER_UNAVAILABLE":trace(RootDiagnosticReceipt.Event.TETHER_PATH_MEMBER_UNAVAILABLE);break;
                            case "V4_PUBLIC_ANDROID_TETHER_PATH_SOURCE_OTHER_SUBNET":trace(RootDiagnosticReceipt.Event.TETHER_PATH_SOURCE_OTHER_SUBNET);break;
                            case "V4_PUBLIC_ANDROID_TETHER_PATH_COUNTERS_UNAVAILABLE":trace(RootDiagnosticReceipt.Event.TETHER_PATH_COUNTERS_UNAVAILABLE);break;
                            case "V4_PUBLIC_ANDROID_TETHER_PATH_RAW_NONE":trace(RootDiagnosticReceipt.Event.TETHER_PATH_RAW_NONE);break;
                            case "V4_PUBLIC_ANDROID_TETHER_PATH_RAW_OTHER_IF":trace(RootDiagnosticReceipt.Event.TETHER_PATH_RAW_OTHER_IF);break;
                            case "V4_PUBLIC_ANDROID_TETHER_PATH_RAW_SELECTED":trace(RootDiagnosticReceipt.Event.TETHER_PATH_RAW_SELECTED);break;
                            case "V4_PUBLIC_ANDROID_TETHER_PATH_FORWARD_NONE":trace(RootDiagnosticReceipt.Event.TETHER_PATH_FORWARD_NONE);break;
                            case "V4_PUBLIC_ANDROID_TETHER_PATH_FORWARD_OTHER":trace(RootDiagnosticReceipt.Event.TETHER_PATH_FORWARD_OTHER);break;
                            case "V4_PUBLIC_ANDROID_TETHER_PATH_FORWARD_TUN":trace(RootDiagnosticReceipt.Event.TETHER_PATH_FORWARD_TUN);break;
                            case "V4_PUBLIC_ANDROID_TETHER_PATH_REAL_FIB_TUN":trace(RootDiagnosticReceipt.Event.TETHER_PATH_REAL_FIB_TUN);break;
                            case "V4_PUBLIC_ANDROID_TETHER_PATH_REAL_FIB_OTHER":trace(RootDiagnosticReceipt.Event.TETHER_PATH_REAL_FIB_OTHER);break;
                            case "V4_PUBLIC_ANDROID_TETHER_PATH_REAL_FIB_UNAVAILABLE":trace(RootDiagnosticReceipt.Event.TETHER_PATH_REAL_FIB_UNAVAILABLE);break;
                            case "V4_PUBLIC_ANDROID_TETHER_PATH_FORWARDING_DISABLED":trace(RootDiagnosticReceipt.Event.TETHER_PATH_FORWARDING_DISABLED);break;
                            case "V4_PUBLIC_ANDROID_TETHER_PATH_RPF_STRICT":trace(RootDiagnosticReceipt.Event.TETHER_PATH_RPF_STRICT);break;
                            case "V4_PUBLIC_ANDROID_TETHER_PATH_CLEANUP_UNAVAILABLE":trace(RootDiagnosticReceipt.Event.TETHER_PATH_CLEANUP_UNAVAILABLE);break;
                            case "V4_PUBLIC_ANDROID_TETHER_PLATFORM_NETD_READY":trace(RootDiagnosticReceipt.Event.TETHER_PLATFORM_NETD_READY);break;
                            case "V4_PUBLIC_ANDROID_TETHER_PLATFORM_NETD_UNAVAILABLE":trace(RootDiagnosticReceipt.Event.TETHER_PLATFORM_NETD_UNAVAILABLE);break;
                            case "V4_PUBLIC_ANDROID_TETHER_PLATFORM_PREPARED":trace(RootDiagnosticReceipt.Event.TETHER_PLATFORM_PREPARED);break;
                            case "V4_PUBLIC_ANDROID_TETHER_PLATFORM_CHAIN_READY":trace(RootDiagnosticReceipt.Event.TETHER_PLATFORM_CHAIN_READY);break;
                            case "V4_PUBLIC_ANDROID_TETHER_DNS_PORT_QUALIFIED":trace(RootDiagnosticReceipt.Event.TETHER_DNS_PORT_QUALIFIED);break;
                            case "V4_PUBLIC_ANDROID_TETHER_PLATFORM_CHAIN_FALLBACK":trace(RootDiagnosticReceipt.Event.TETHER_PLATFORM_CHAIN_FALLBACK);break;
                            case "V4_PUBLIC_ANDROID_TETHER_AUTO_READY":tetherStatus="共享路由已安装 · 客机仅 IPv4";trace(RootDiagnosticReceipt.Event.TETHER_AUTO_READY);break;
                            case "V4_PUBLIC_ANDROID_SYSTEM_DNS_CACHE_FLUSHED":trace(RootDiagnosticReceipt.Event.SYSTEM_DNS_CACHE_FLUSHED);break;
                            case "V4_PUBLIC_ANDROID_SYSTEM_DNS_CACHE_UNVERIFIED":trace(RootDiagnosticReceipt.Event.SYSTEM_DNS_CACHE_UNVERIFIED);break;
                            case "V4_PUBLIC_ANDROID_DNS6_READY":trace(RootDiagnosticReceipt.Event.DNS6_READY);break;
                            case "V4_PUBLIC_ANDROID_DNS6_UNAVAILABLE":trace(RootDiagnosticReceipt.Event.DNS6_UNAVAILABLE);break;
                            case "V4_PUBLIC_ANDROID_DNS4_A_REPLY":trace(RootDiagnosticReceipt.Event.DNS4_A_REPLY);break;
                            case "V4_PUBLIC_ANDROID_DNS4_AAAA_EMPTY":trace(RootDiagnosticReceipt.Event.DNS4_AAAA_EMPTY);break;
                            case "V4_PUBLIC_ANDROID_DNS4_ERROR_REPLY":trace(RootDiagnosticReceipt.Event.DNS4_ERROR_REPLY);break;
                            case "V4_PUBLIC_ANDROID_DNS6_A_REPLY":trace(RootDiagnosticReceipt.Event.DNS6_A_REPLY);break;
                            case "V4_PUBLIC_ANDROID_DNS6_AAAA_EMPTY":trace(RootDiagnosticReceipt.Event.DNS6_AAAA_EMPTY);break;
                            case "V4_PUBLIC_ANDROID_DNS6_ERROR_REPLY":trace(RootDiagnosticReceipt.Event.DNS6_ERROR_REPLY);break;
                            case "V4_PUBLIC_ANDROID_ADMISSION_RETURNED role=client class=timeout":trace(RootDiagnosticReceipt.Event.ADMISSION_RETURNED_TIMEOUT);break;
                            case "V4_PUBLIC_ANDROID_ADMISSION_RETURNED role=client class=cancelled":trace(RootDiagnosticReceipt.Event.ADMISSION_RETURNED_CANCELLED);break;
                            case "V4_PUBLIC_ANDROID_ADMISSION_RETURNED role=client class=eof":trace(RootDiagnosticReceipt.Event.ADMISSION_RETURNED_EOF);break;
                            case "V4_PUBLIC_ANDROID_ADMISSION_RETURNED role=client class=other":trace(RootDiagnosticReceipt.Event.ADMISSION_RETURNED_OTHER);break;
                        }
                    }
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_MANAGED_DNS_READY family=ipv4 mode=tunnel"))
                        trace(RootDiagnosticReceipt.Event.MANAGED_DNS_TUNNEL_READY);
                    else if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_MANAGED_DNS_READY family=ipv4 mode=physical"))
                        trace(RootDiagnosticReceipt.Event.MANAGED_DNS_DIRECT_READY);
                    else if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_MANAGED_DNS_READY family=ipv4 mode=cn"))
                        trace(RootDiagnosticReceipt.Event.MANAGED_DNS_DOMAIN_READY);
                    else if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_MANAGED_DNS_REMOVED"))
                        trace(RootDiagnosticReceipt.Event.MANAGED_DNS_REMOVED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_IPV6_EGRESS_GUARD_READY"))
                        trace(RootDiagnosticReceipt.Event.IPV6_APP_EGRESS_GUARD_READY);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_IPV6_EGRESS_GUARD_REMOVED"))
                        trace(RootDiagnosticReceipt.Event.IPV6_APP_EGRESS_GUARD_REMOVED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_LOCAL_DNS_ROUTE_APPLIED"))
                        trace(RootDiagnosticReceipt.Event.LOCAL_DNS_ROUTE_APPLIED);
                    else if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_LOCAL_DNS_ROUTE_REMOVED"))
                        trace(RootDiagnosticReceipt.Event.LOCAL_DNS_ROUTE_REMOVED);
                    else if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_LOCAL_DNS_ROUTE_UNAVAILABLE"))
                        trace(RootDiagnosticReceipt.Event.LOCAL_DNS_ROUTE_UNAVAILABLE);
                    if(line.length()>4096)line=line.substring(0,4096);
                    // Go owns all native repeats; Java only observes this
                    // exact child's typed retry/ready receipts.
                    if(OriginalGoMilestones.matches(line,"WBD_RECONNECT_RETRY"))budget.observeNativeRetry(line);
                    if(OriginalGoMilestones.matches(line,"WBD_RECONNECT_READY")){
                        budget.reset();
                        nativeRetryExhausted=false;
                    }
                    if(OriginalGoMilestones.matches(line,"WBD_RECONNECT_EXHAUSTED")&&budget.observeNativeExhausted(line))nativeRetryExhausted=true;
                    // B20: native FEC revision is read from the same
                    // original Go session, not the user's UI selection.
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_BOOTSTRAP_DNS_RETRY role=client")&&!readyRecorded&&!stopping.get()){
                        status="物理 DNS 暂时不可用 · 正在重试（STOP 可取消）";
                        updateNotification("等待物理 DNS · STOP 可取消");
                    }
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_PHYSICAL_LOSS_DRAINED role=client")){
                        nativePhysicalLossDrained=true;
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_NATIVE_PHYSICAL_LOSS_DRAINED);
                    }
                    // Android's native FEC counter ABI is separate from the
                    // Linux diagnostic tag. Forward only this typed final snapshot.
                    String fixedMarker="V4_PUBLIC_ANDROID_FIXED_M4_FINAL role=client ";
                    int fixedAt=line.indexOf(fixedMarker);
                    if(fixedAt>=0&&OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_FIXED_M4_FINAL role=client")){
                        String counts=line.substring(fixedAt+fixedMarker.length());
                        if(counts.matches("source_raw=[0-9]{1,20} parity_raw=[0-9]{1,20} source_tun=[0-9]{1,20} recovered_tun=[0-9]{1,20} unique=[0-9]{1,20} reports=[0-9]{1,20} signals=[0-9]{1,20} mature=[0-9]{1,20} applied=[0-9]{1,20}")){
                            Log.i("WBD_ROOT_DIAG","ORIGINAL_ANDROID_FIXED_M4_FINAL "+counts);
                            if(!recoveredTunSeen&&counts.matches(".* recovered_tun=[1-9][0-9]* .*")){
                                recoveredTunSeen=true;
                                trace(RootDiagnosticReceipt.Event.ORIGINAL_FEC_RECOVERED_TUN_OBSERVED);
                            }
                        }
                    }
                    // Original native counters are emitted by Go; expose only
                    // fixed observations, not raw stdout or payloads.
                    if(!recoveredTunSeen&&OriginalGoMilestones.matches(line,"V4_PUBLIC_FEC2_RX_PROOF role=client")&&
                       line.matches(".* recovered_tun=[1-9][0-9]* .*")){
                        recoveredTunSeen=true;
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_FEC_RECOVERED_TUN_OBSERVED);
                    }
                    if(!gameRecoveredCandidateSeen&&OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_GAME_FEC_COUNTERS role=client")&&
                       line.matches(".* recovered=[1-9][0-9]* .*")){
                        gameRecoveredCandidateSeen=true;
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GAME_FEC_RECOVERED_CANDIDATE_OBSERVED);
                    }
                    String fecBrief=RootFecStateBrief.fromGoLine(line);
                    if(fecBrief!=null)fecStatus=fecBrief;
                    // Fixed allowlisted shell/Go entry markers expose only
                    // proven pre-TUN boundaries, never stderr, argv or keys.
                    if(OriginalGoMilestones.matches(line,"WBD_PUBLIC_ROOT_SHELL_ENTERED"))
                        trace(RootDiagnosticReceipt.Event.ROOT_SHELL_ENTERED);
                    if(OriginalGoMilestones.matches(line,"WBD_PUBLIC_ROOT_UID_VERIFIED"))
                        trace(RootDiagnosticReceipt.Event.ROOT_SHELL_ROOT_UID_VERIFIED);
                    if(OriginalGoMilestones.matches(line,"WBD_PUBLIC_ROOT_PRIVATE_DIR_VERIFIED"))
                        trace(RootDiagnosticReceipt.Event.ROOT_SHELL_PRIVATE_DIR_VERIFIED);
                    if(OriginalGoMilestones.matches(line,"WBD_PUBLIC_ROOT_OWNER_GUARD_PASSED"))
                        trace(RootDiagnosticReceipt.Event.ROOT_SHELL_OWNER_GUARD_PASSED);
                    if(OriginalGoMilestones.matches(line,"WBD_PUBLIC_ROOT_NATIVE_FILES_STAGED"))
                        trace(RootDiagnosticReceipt.Event.ROOT_SHELL_NATIVE_FILES_STAGED);
                    if(OriginalGoMilestones.matches(line,"WBD_PUBLIC_ROOT_OWNER_PID_WRITTEN"))
                        trace(RootDiagnosticReceipt.Event.ROOT_SHELL_OWNER_PID_WRITTEN);
                    if(OriginalGoMilestones.matches(line,"WBD_PUBLIC_ROOT_EXEC_ATTEMPTED"))
                        trace(RootDiagnosticReceipt.Event.ROOT_SHELL_EXEC_ATTEMPTED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_GO_ENTRY role=client"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_ENTRY);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_GO_ARGS_REJECTED role=client"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_ARGS_REJECTED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_GO_ARGS_REJECTED role=client class=FLAG_SYNTAX"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_PARSE_FLAG_SYNTAX);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_GO_ARGS_REJECTED role=client class=PASSWORD_FILE"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_PARSE_PASSWORD_FILE);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_GO_ARGS_REJECTED role=client class=ROUTE_KEY_FILE"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_PARSE_ROUTE_KEY_FILE);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_GO_ARGS_REJECTED role=client class=ROUTE_KEY_VALUE"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_PARSE_ROUTE_KEY_VALUE);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_GO_ARGS_REJECTED role=client class=INSTALLATION_ID"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_PARSE_INSTALLATION_ID);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_GO_ARGS_REJECTED role=client class=CN_GEOSITE_FILE"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_PARSE_CN_GEOSITE_FILE);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_GO_ARGS_REJECTED role=client class=TLS_CA_FILE"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_PARSE_TLS_CA_FILE);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_GO_ARGS_REJECTED role=client class=ALL_APP_EXCLUSIONS"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_PARSE_ALL_APP_EXCLUSIONS);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_GO_ARGS_REJECTED role=client class=ANDROID_NETWORK_SCOPE"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_PARSE_ANDROID_NETWORK_SCOPE);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_GO_ARGS_REJECTED role=client class=PEER_ADDRESS"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_PARSE_PEER_ADDRESS);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_GO_ARGS_REJECTED role=client class=REQUIRED_COLD_SETTINGS"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_PARSE_REQUIRED_COLD_SETTINGS);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_GO_ARGS_REJECTED role=client class=POLICY"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_PARSE_POLICY);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_GO_ARGS_REJECTED role=client class=OTHER"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_PARSE_OTHER);
                    if(OriginalGoMilestones.exact(line,"V4_PUBLIC_ANDROID_GO_ARGS_REJECTED role=client class=MTU"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_PARSE_MTU);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_GO_ARGS_ACCEPTED role=client"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_ARGS_ACCEPTED);
                    if(OriginalGoMilestones.matches(line,modeReadback)&&line.endsWith(modeReadback))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_MODE_READBACK_MATCHED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_GO_INTERFACE_FOUND role=client"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_INTERFACE_FOUND);
                    if(OriginalGoMilestones.exact(line,"V4_PUBLIC_ANDROID_GO_MARKED_ROUTE_VERIFIED role=client"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_MARKED_ROUTE_VERIFIED);
                    if(OriginalGoMilestones.exact(line,"V4_PUBLIC_ANDROID_GO_MTU_READY role=client"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_MTU_READY);
                    if(line.contains("V4_PUBLIC_ANDROID_PRE_TUN_FAILED role=client class=")){
                        String stage=OriginalGoMilestones.startupFailure(line);
                        if(!stage.isEmpty()){
                            coldFailure=stage;
                            trace(RootDiagnosticReceipt.Event.valueOf("ORIGINAL_GO_PRE_TUN_FAILED_"+stage));
                        }
                    }
                    if(line.contains("V4_PUBLIC_ANDROID_COLD_IPV6_")){
                        String coldPath=OriginalGoMilestones.coldIPv6Class(line,"COLD_IPV6_PATH",
                            OriginalGoMilestones.COLD_IPV6_PATH);
                        if(!coldPath.isEmpty())trace(RootDiagnosticReceipt.Event.valueOf("ORIGINAL_GO_COLD_IPV6_PATH_"+coldPath));
                        String familyLink=OriginalGoMilestones.coldIPv6Class(line,"COLD_IPV6_LINK",
                            OriginalGoMilestones.COLD_IPV6_LINKS);
                        if(!familyLink.isEmpty())trace(RootDiagnosticReceipt.Event.valueOf("ORIGINAL_GO_COLD_IPV6_LINK_"+familyLink));
                        String outcome=OriginalGoMilestones.coldIPv6Class(line,"COLD_IPV6_OPEN_FAILED",
                            OriginalGoMilestones.COLD_IPV6_FAILURES);
                        if(!outcome.isEmpty())trace(RootDiagnosticReceipt.Event.valueOf("ORIGINAL_GO_COLD_IPV6_OPEN_FAILED_"+outcome));
                        if(OriginalGoMilestones.exact(line,"V4_PUBLIC_ANDROID_COLD_IPV6_OPEN_READY role=client"))
                            trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_COLD_IPV6_OPEN_READY);
                    }
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_GO_TUN_OPEN_ATTEMPTED role=client")){
                        tunAttempted=true;
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_TUN_OPEN_ATTEMPTED);
                    }
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_GO_TUN_OPENED role=client"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_TUN_OPENED);
                    // ORIGINAL-Go emits these only AFTER true TLS lease
                    // kernel readback, Rust M4 handoff or successful joined
                    // cleanup. We record no variable part of native stdout.
                    if(!tunConfigured&&OriginalGoMilestones.matches(
                        line,"V4_PUBLIC_TUN_TXQLEN role=client")){
                        tunConfigured=true;
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_TUN_KERNEL_CONFIGURED);
                    }
                    if(!rawReady&&OriginalGoMilestones.matches(
                        line,"V4_PUBLIC_RAW_AF_PACKET_READY role=client")){
                        rawReady=true;
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_RAW_SOCKET_READY);
                    }
                    // Fixed categories emitted from the unchanged original
                    // ClientAssociation.Start()/Sendto path: NEVER raw stderr,
                    // IP, UID, route key, TLS transcript or credential bytes.
                    if(!coldSynTxRecorded){
                        RootDiagnosticReceipt.Event synEvent=null;
                        if(OriginalGoMilestones.matches(line,
                            "V4_PUBLIC_ANDROID_COLD_SYN_TX_OK role=client")){
                            synEvent=RootDiagnosticReceipt.Event.ORIGINAL_GO_COLD_SYN_TX_OK;
                        }else if(OriginalGoMilestones.matches(line,
                            "V4_PUBLIC_ANDROID_COLD_SYN_TX_FAILED role=client class=permission_denied")){
                            synEvent=RootDiagnosticReceipt.Event.ORIGINAL_GO_COLD_SYN_TX_PERMISSION_DENIED;
                        }else if(OriginalGoMilestones.matches(line,
                            "V4_PUBLIC_ANDROID_COLD_SYN_TX_FAILED role=client class=network_unreachable")){
                            synEvent=RootDiagnosticReceipt.Event.ORIGINAL_GO_COLD_SYN_TX_NETWORK_UNREACHABLE;
                        }else if(OriginalGoMilestones.matches(line,
                            "V4_PUBLIC_ANDROID_COLD_SYN_TX_FAILED role=client class=invalid_argument")){
                            synEvent=RootDiagnosticReceipt.Event.ORIGINAL_GO_COLD_SYN_TX_INVALID_ARGUMENT;
                        }else if(OriginalGoMilestones.matches(line,
                            "V4_PUBLIC_ANDROID_COLD_SYN_TX_FAILED role=client class=source_unavailable")){
                            synEvent=RootDiagnosticReceipt.Event.ORIGINAL_GO_COLD_SYN_TX_SOURCE_UNAVAILABLE;
                        }else if(OriginalGoMilestones.matches(line,
                            "V4_PUBLIC_ANDROID_COLD_SYN_TX_FAILED role=client class=buffer_pressure")){
                            synEvent=RootDiagnosticReceipt.Event.ORIGINAL_GO_COLD_SYN_TX_BUFFER_PRESSURE;
                        }else if(OriginalGoMilestones.matches(line,
                            "V4_PUBLIC_ANDROID_COLD_SYN_TX_FAILED role=client class=other")){
                            synEvent=RootDiagnosticReceipt.Event.ORIGINAL_GO_COLD_SYN_TX_OTHER_FAILURE;
                        }
                        if(synEvent!=null){
                            coldSynTxRecorded=true;
                            trace(synEvent);
                        }
                    }
                    if(!coldUntrustedRSTSeen&&OriginalGoMilestones.matches(
                        line,"V4_PUBLIC_ANDROID_COLD_UNAUTH_RST_RX role=client")){
                        coldUntrustedRSTSeen=true;
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_COLD_UNAUTH_RST_RX);
                    }
                    if(!synackSeen&&OriginalGoMilestones.matches(
                        line,"V4_PUBLIC_ACTUAL_PEER_SYNACK_MSS_V1 side=client")){
                        synackSeen=true;
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_TCP_SYNACK_SEEN);
                    }
                    // A33: ORIGINAL Go emits each marker at its actual cold
                    // boundary. The Java Service never performs TLS itself.
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_ORIGINAL_ASSOC_ESTABLISHED role=client"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_ASSOC_ESTABLISHED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_COLD_PRODUCT_FAILED role=client"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_COLD_PRODUCT_FAILED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_COLD_PRODUCT_PREPARED role=client"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_COLD_PRODUCT_PREPARED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_TLS_HANDSHAKE_ATTEMPTED role=client"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_TLS_HANDSHAKE_ATTEMPTED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_TLS_HANDSHAKE_FAILED role=client class=TIMEOUT"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_TLS_HANDSHAKE_FAILED_TIMEOUT);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_TLS_HANDSHAKE_FAILED role=client class=CERTIFICATE"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_TLS_HANDSHAKE_FAILED_CERTIFICATE);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_TLS_CERT_REASON role=client class=UNKNOWN_AUTHORITY"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_TLS_CERT_REASON_UNKNOWN_AUTHORITY);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_TLS_CERT_REASON role=client class=HOSTNAME_MISMATCH"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_TLS_CERT_REASON_HOSTNAME_MISMATCH);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_TLS_CERT_REASON role=client class=EXPIRED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_TLS_CERT_REASON_EXPIRED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_TLS_CERT_REASON role=client class=NOT_YET_VALID"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_TLS_CERT_REASON_NOT_YET_VALID);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_TLS_CERT_REASON role=client class=INCOMPATIBLE_USAGE"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_TLS_CERT_REASON_INCOMPATIBLE_USAGE);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_TLS_CERT_REASON role=client class=INVALID_CERTIFICATE"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_TLS_CERT_REASON_INVALID_CERTIFICATE);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_TLS_CERT_REASON role=client class=OTHER_CERTIFICATE"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_TLS_CERT_REASON_OTHER_CERTIFICATE);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_TLS_CERT_VERIFY_MODE role=client class=DISABLED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_TLS_CERT_VERIFY_DISABLED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_TLS_CERT_VERIFY_MODE role=client class=ENABLED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_TLS_CERT_VERIFY_ENABLED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_TLS_CERT_VERIFY_EFFECTIVE role=client class=DISABLED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_TLS_CERT_VERIFY_EFFECTIVE_DISABLED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_TLS_CERT_VERIFY_EFFECTIVE role=client class=ENABLED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_TLS_CERT_VERIFY_EFFECTIVE_ENABLED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_TLS_TRUST_SOURCE role=client class=OS_STORE"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_TLS_TRUST_SOURCE_OS_STORE);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_TLS_TRUST_SOURCE role=client class=APP_PEM"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_TLS_TRUST_SOURCE_APP_PEM);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_TLS_HANDSHAKE_FAILED role=client class=PEER_CLOSED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_TLS_HANDSHAKE_FAILED_PEER_CLOSED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_TLS_HANDSHAKE_FAILED role=client class=OTHER"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_TLS_HANDSHAKE_FAILED_OTHER);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_COLD_BOOTSTRAP_PAYLOAD_TX_OK role=client"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_COLD_BOOTSTRAP_PAYLOAD_TX_OK);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_COLD_RAW_PEER_PAYLOAD_RX role=client"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_COLD_RAW_PEER_PAYLOAD_RX);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_COLD_BOOTSTRAP_PAYLOAD_TX_NOT_OBSERVED role=client"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_COLD_BOOTSTRAP_PAYLOAD_TX_NOT_OBSERVED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_COLD_RAW_PEER_PAYLOAD_RX_NOT_OBSERVED role=client"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_COLD_RAW_PEER_PAYLOAD_RX_NOT_OBSERVED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_COLD_BOOTSTRAP_RTO_OBSERVED role=client"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_COLD_BOOTSTRAP_RTO_OBSERVED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_TLS_HANDSHAKE_FAILED role=client class=DEADLINE_ELAPSED_OTHER"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_TLS_HANDSHAKE_FAILED_DEADLINE_ELAPSED_OTHER);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_TLS_HANDSHAKE_FAILED role=client class=CANCELLED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_TLS_HANDSHAKE_FAILED_CANCELLED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_TLS_HANDSHAKE_FAILED role=client class=BOOTSTRAP_CLOSED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_TLS_HANDSHAKE_FAILED_BOOTSTRAP_CLOSED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_COLD_RST_GUARD_READY role=client"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_COLD_RST_GUARD_READY);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_COLD_RST_GUARD_RECOVERED role=client"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_COLD_RST_GUARD_RECOVERED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_COLD_RST_GUARD_MATCHED_RST_DROP role=client"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_COLD_RST_GUARD_MATCHED_RST_DROP);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_COLD_RST_GUARD_NO_RST_DROP role=client"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_COLD_RST_GUARD_NO_RST_DROP);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_COLD_RST_GUARD_COUNTER_UNAVAILABLE role=client"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_COLD_RST_GUARD_COUNTER_UNAVAILABLE);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_COLD_RST_GUARD_STOP_CLEARED role=client"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_COLD_RST_GUARD_STOP_CLEARED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_COLD_RST_GUARD_STOP_UNVERIFIED role=client"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_COLD_RST_GUARD_STOP_UNVERIFIED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_COLD_RST_GUARD_FAILED role=client class=SCOPE_CONFLICT"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_COLD_RST_GUARD_FAILED_SCOPE_CONFLICT);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_COLD_RST_GUARD_FAILED role=client class=OWNER_LOCKED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_COLD_RST_GUARD_FAILED_OWNER_LOCKED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_COLD_RST_GUARD_FAILED role=client class=JOURNAL_UNSAFE"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_COLD_RST_GUARD_FAILED_JOURNAL_UNSAFE);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_COLD_RST_GUARD_FAILED role=client class=READBACK_MISMATCH"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_COLD_RST_GUARD_FAILED_READBACK_MISMATCH);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_COLD_RST_GUARD_FAILED role=client class=CLEANUP_UNVERIFIED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_COLD_RST_GUARD_FAILED_CLEANUP_UNVERIFIED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_COLD_RST_GUARD_FAILED role=client class=IPTABLES_UNAVAILABLE"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_COLD_RST_GUARD_FAILED_IPTABLES_UNAVAILABLE);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_TLS_HANDSHAKE_VERIFIED role=client"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_TLS_HANDSHAKE_VERIFIED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_PROTECTED_REQUEST_WRITE_FAILED role=client"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_PROTECTED_REQUEST_WRITE_FAILED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_PROTECTED_REQUEST_WRITE_OK role=client"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_PROTECTED_REQUEST_WRITE_OK);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_PROTECTED_REPLY_FAILED role=client class=TIMEOUT"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_PROTECTED_REPLY_FAILED_TIMEOUT);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_PROTECTED_REPLY_FAILED role=client class=AUTH_REJECTED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_PROTECTED_REPLY_FAILED_AUTH_REJECTED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_PROTECTED_REPLY_FAILED role=client class=VERSION_REJECTED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_PROTECTED_REPLY_FAILED_VERSION_REJECTED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_PROTECTED_REPLY_FAILED role=client class=PEER_CLOSED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_PROTECTED_REPLY_FAILED_PEER_CLOSED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_PROTECTED_REPLY_FAILED role=client class=POLICY_REJECTED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_PROTECTED_REPLY_FAILED_POLICY_REJECTED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_PROTECTED_REPLY_FAILED role=client class=OTHER"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_PROTECTED_REPLY_FAILED_OTHER);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_PROTECTED_REPLY_PARSED role=client"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_PROTECTED_REPLY_PARSED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_ADMISSION_VERIFIED role=client"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_ADMISSION_VERIFIED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_POSTAUTH role=client class=COLD_OK"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_POSTAUTH_COLD_OK);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_POSTAUTH role=client class=DETACH_OK"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_POSTAUTH_DETACH_OK);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_POSTAUTH role=client class=NATIVE_COMMIT_OK"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_POSTAUTH_NATIVE_COMMIT_OK);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_EXPECTED_LEASE4_MISMATCH role=client"))
                        expectedLeaseRejected=true;
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_PROTECTED_REPLY_FAILED role=client class=LEASE4_ADDRESS_IN_USE")){
                        expectedLeaseRejected=true;
                        leaseFailureStatus="REQUESTED_LEASE4_IN_USE";
                    }
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_PROTECTED_REPLY_FAILED role=client class=LEASE4_STOP_PREVIOUS")){
                        expectedLeaseRejected=true;
                        leaseFailureStatus="REQUESTED_LEASE4_STOP_PREVIOUS";
                    }
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_POSTAUTH role=client class=LEASE_FIELD_OK"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_POSTAUTH_LEASE_FIELD_OK);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_POSTAUTH role=client class=LEASE_OS_OK"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_POSTAUTH_LEASE_OS_OK);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_POSTAUTH role=client class=NATIVE_IP_BOUND"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_POSTAUTH_NATIVE_IP_BOUND);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_POSTAUTH role=client class=UNDERLAY_OK"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_POSTAUTH_UNDERLAY_OK);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_POSTAUTH role=client class=RAW_ATTACHED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_POSTAUTH_RAW_ATTACHED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_POSTAUTH role=client class=TUN_ATTACHED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_POSTAUTH_TUN_ATTACHED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_POSTAUTH role=client class=TUNNEL_DNS_ENABLED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_POSTAUTH_TUNNEL_DNS_ENABLED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_POSTAUTH role=client class=TUNNEL_DNS_FAILED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_POSTAUTH_TUNNEL_DNS_FAILED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_POSTAUTH role=client class=PHYSICAL_DNS_ENABLED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_POSTAUTH_PHYSICAL_DNS_ENABLED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_POSTAUTH role=client class=PHYSICAL_DNS_FAILED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_POSTAUTH_PHYSICAL_DNS_FAILED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_POSTAUTH role=client class=CN_DNS_SPLIT_ENABLED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_POSTAUTH_CN_DNS_SPLIT_ENABLED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_POSTAUTH role=client class=CN_DNS_SPLIT_FAILED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_POSTAUTH_CN_DNS_SPLIT_FAILED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_POSTAUTH role=client class=M4_STARTED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_POSTAUTH_M4_STARTED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_POSTAUTH role=client class=COLD_RTO_STOP_FAILED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_POSTAUTH_COLD_RTO_STOP_FAILED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_POSTAUTH role=client class=DETACH_STATE_FAILED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_POSTAUTH_DETACH_STATE_FAILED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_POSTAUTH role=client class=GO_RX_FILTER_FAILED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_POSTAUTH_GO_RX_FILTER_FAILED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_POSTAUTH role=client class=GO_RX_FILTER_OK"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_POSTAUTH_GO_RX_FILTER_OK);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_POSTAUTH role=client class=GO_RX_HANDOFF_OK"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_POSTAUTH_GO_RX_HANDOFF_OK);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_POSTAUTH role=client class=UID_ROUTE_ENTERED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_POSTAUTH_UID_ROUTE_ENTERED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_POSTAUTH role=client class=COLD_FAILED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_POSTAUTH_COLD_FAILED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_POSTAUTH role=client class=DETACH_FAILED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_POSTAUTH_DETACH_FAILED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_POSTAUTH role=client class=NATIVE_PREPARE_FAILED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_POSTAUTH_NATIVE_PREPARE_FAILED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_POSTAUTH role=client class=NATIVE_COMMIT_FAILED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_POSTAUTH_NATIVE_COMMIT_FAILED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_POSTAUTH role=client class=NATIVE_OTHER_FAILED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_POSTAUTH_NATIVE_OTHER_FAILED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_POSTAUTH role=client class=LEASE_FIELD_FAILED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_POSTAUTH_LEASE_FIELD_FAILED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_POSTAUTH role=client class=LEASE_ADD_FAILED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_POSTAUTH_LEASE_ADD_FAILED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_POSTAUTH role=client class=LEASE_DEL_FAILED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_POSTAUTH_LEASE_DEL_FAILED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_POSTAUTH role=client class=LEASE_READBACK_FAILED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_POSTAUTH_LEASE_READBACK_FAILED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_POSTAUTH role=client class=LEASE_MISMATCH"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_POSTAUTH_LEASE_MISMATCH);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_POSTAUTH role=client class=LEASE_OS_FAILED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_POSTAUTH_LEASE_OS_FAILED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_POSTAUTH role=client class=NATIVE_IP_BIND_FAILED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_POSTAUTH_NATIVE_IP_BIND_FAILED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_POSTAUTH role=client class=MTU_FAILED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_POSTAUTH_MTU_FAILED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_POSTAUTH role=client class=UNDERLAY_FAILED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_POSTAUTH_UNDERLAY_FAILED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_POSTAUTH role=client class=RAW_FAILED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_POSTAUTH_RAW_FAILED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_POSTAUTH role=client class=TUN_FAILED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_POSTAUTH_TUN_FAILED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_POSTAUTH role=client class=HEALTH_FAILED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_POSTAUTH_HEALTH_FAILED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_POSTAUTH role=client class=M4_START_FAILED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_POSTAUTH_M4_START_FAILED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_POSTAUTH role=client class=UID_ROUTE_FAILED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_POSTAUTH_UID_ROUTE_FAILED);
                    if(line.contains("V4_PUBLIC_ANDROID_POSTAUTH_ROUTE_FAILED role=client class=")){
                        for(String stage:new String[]{"SCOPE","RECOVER_IPV6","RECOVER_TETHER","RECOVER_DNS6","RECOVER_DNS4","RECOVER_DNS_RELAY","UID_IPV4","DNS_RELAY","DNS_RELAY_ROUTE","DNS4","DNS6","TETHER","IPV6"}){
                            if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_POSTAUTH_ROUTE_FAILED role=client class="+stage)&&line.endsWith("class="+stage)){
                                routeFailure=stage;
                                trace(RootDiagnosticReceipt.Event.valueOf("ORIGINAL_GO_POSTAUTH_ROUTE_FAILED_"+stage));
                            }
                        }
                    }
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_SYSTEM_DNS_IPV4_READY role=client"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_POSTAUTH_DNS4_READY);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_TETHER_RA_SUPPRESSED role=client"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_TETHER_RA_SUPPRESSED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_SYSTEM_DNS_IPV6_READY role=client"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_POSTAUTH_DNS6_READY);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_IPV6_ENTRY_DROP_READY role=client"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_POSTAUTH_IPV6_DROP_READY);
                    if(!leaseReadback&&OriginalGoMilestones.matches(
                        line,"V4_PUBLIC_LEASE_APPLIED role=client")){
                        leaseReadback=true;
                        trace(RootDiagnosticReceipt.Event.AUTHENTICATED_LEASE_OS_READBACK);
                    }
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_GO_RX_HANDOFF role=client"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_RUST_HANDOFF);
                    if(RootGameSessionStatus.uidRouteWithdrawn(line)){
                        routeStopSeen=true;
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_UID_ROUTE_STOP_DRAINED);
                    }
                    if(RootGameSessionStatus.nativeStopped(line)){
                        nativeStopSeen=true;
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_RUST_STOP_JOINED);
                    }
                    if(RootGameSessionStatus.gameGroupStopped(fecMode,line)){
                        gameStopSeen=true;
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_GAME_GROUP_STOP_JOINED);
                    }
                    if(OriginalGoMilestones.matches(line,
                        "V4_PUBLIC_ANDROID_PEER_THROW_ROUTE_READBACK role=client")){
                        trace(RootDiagnosticReceipt.Event.SERVER_PEER_THROW_PRIVATE_FIB_READBACK);
                    }
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_BUSINESS role=client class=TUN_IPV4_SEEN"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_RUST_TUN_IPV4_SEEN);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_BUSINESS role=client class=TUN_IPV4_REJECTED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_RUST_TUN_IPV4_REJECTED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_BUSINESS role=client class=APP_RAW_TX_COPIED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_RUST_APP_RAW_TX_COPIED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_BUSINESS role=client class=APP_REVERSE_TUN_WRITTEN"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_RUST_APP_REVERSE_TUN_WRITTEN);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_BUSINESS role=client class=DNS_UDP53_TUN_SEEN"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_RUST_DNS_UDP53_TUN_SEEN);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_BUSINESS role=client class=DNS_TCP53_TUN_SEEN"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_RUST_DNS_TCP53_TUN_SEEN);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_BUSINESS role=client class=DNS_TUNNEL_RAW_COPIED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_RUST_DNS_TUNNEL_RAW_COPIED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_BUSINESS role=client class=DNS_TUNNEL_REVERSE_TUN_WRITTEN"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_RUST_DNS_TUNNEL_REVERSE_TUN_WRITTEN);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_BUSINESS role=client class=DNS_PHYSICAL_UDP_COPIED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_RUST_DNS_PHYSICAL_UDP_COPIED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_BUSINESS role=client class=DNS_PHYSICAL_REVERSE_TUN_WRITTEN"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_RUST_DNS_PHYSICAL_REVERSE_TUN_WRITTEN);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_BUSINESS role=client class=DNS_PHYSICAL_ERROR"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_RUST_DNS_PHYSICAL_ERROR);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_BUSINESS role=client class=DNS_CN_PHYSICAL_SENT"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_RUST_DNS_CN_PHYSICAL_SENT);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_BUSINESS role=client class=DNS_NONCN_TUNNEL_RAW_COPIED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_RUST_DNS_NONCN_TUNNEL_RAW_COPIED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_BUSINESS role=client class=DNS_TCP53_ORIGINAL_RAW_COPIED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_RUST_DNS_TCP53_ORIGINAL_RAW_COPIED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_BUSINESS role=client class=DNS_PHYSICAL_TC_REPLY_TUN_WRITTEN"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_RUST_DNS_PHYSICAL_TC_REPLY_TUN_WRITTEN);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_UID_ROUTE_GET role=client class=MATCHED_TUN"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_UID_ROUTE_GET_MATCHED_TUN);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_UID_ROUTE_GET role=client class=MISMATCH"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_UID_ROUTE_GET_MISMATCH);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_UID_ROUTE_GET role=client class=UNAVAILABLE"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_UID_ROUTE_GET_UNAVAILABLE);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_BUSINESS role=client class=RAW_SOCKET_READABLE"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_RUST_RAW_SOCKET_READABLE);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_BUSINESS role=client class=RAW_PARSE_FAILED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_RUST_RAW_PARSE_FAILED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_BUSINESS role=client class=RAW_PARSED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_RUST_RAW_PARSED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_BUSINESS role=client class=RAW_AUTHENTICATED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_RUST_RAW_AUTHENTICATED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_BUSINESS role=client class=RAW_AUTH_REJECTED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_RUST_RAW_AUTH_REJECTED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_BUSINESS role=client class=REVERSE_TUN_WRITE_FAILED"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_RUST_REVERSE_TUN_WRITE_FAILED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_BUSINESS role=client class=TUN_ICMP_SEEN"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_RUST_TUN_ICMP_SEEN);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_BUSINESS role=client class=TUN_TCP_SEEN"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_RUST_TUN_TCP_SEEN);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_BUSINESS role=client class=TUN_UDP_SEEN"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_RUST_TUN_UDP_SEEN);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_TETHER_FAILED role=client class=DOWNSTREAM")){
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_TETHER_FAILED_DOWNSTREAM);
                        if(tetherFailure==null)tetherFailure="热点/USB下游已变化、地址冲突或不可用，请重新选择活动共享接口";
                    }
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_TETHER_FAILED role=client class=FORWARDING")){
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_TETHER_FAILED_FORWARDING);
                        if(tetherFailure==null)tetherFailure="请先开启系统热点或USB网络共享";
                    }
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_TETHER_FAILED role=client class=HARDWARE_OFFLOAD")){
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_TETHER_FAILED_HARDWARE_OFFLOAD);
                        if(tetherFailure==null)tetherFailure="硬件加速仍运行、状态不明或设置失败；请先停用共享，关闭开发者选项中的网络共享硬件加速，再开启共享";
                    }
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_TETHER_BPF_PAUSED role=client"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_TETHER_BPF_PAUSED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_TETHER_BPF_RESTORED role=client"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_TETHER_BPF_RESTORED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_TETHER_FAILED role=client class=BPF_PAUSE")){
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_TETHER_FAILED_BPF_PAUSE);
                        if(tetherFailure==null)tetherFailure="无法临时暂停热点BPF实际转发挂钩；请导出新版诊断";
                    }
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_TETHER_FAILED role=client class=BPF_RESTORE")){
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_TETHER_FAILED_BPF_RESTORE);
                        if(tetherFailure==null)tetherFailure="热点BPF原转发挂钩尚未恢复，请先执行恢复网络";
                    }
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_TETHER_FAILED role=client class=BPF_ENABLED")){
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_TETHER_FAILED_BPF_ENABLED);
                        if(tetherFailure==null)tetherFailure="Android热点BPF转发仍启用；与硬件加速开关独立，当前软件共享路径尚不支持";
                    }
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_TETHER_FAILED role=client class=BPF_UNKNOWN")){
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_TETHER_FAILED_BPF_UNKNOWN);
                        if(tetherFailure==null)tetherFailure="无法确认Android热点BPF转发状态；未修改系统加速设置";
                    }
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_TETHER_FAILED role=client class=HARDWARE_RESTORE")){
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_TETHER_FAILED_HARDWARE_RESTORE);
                        if(tetherFailure==null)tetherFailure="硬件加速原设置尚未恢复，请先执行恢复网络";
                    }
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_TETHER_HARDWARE_DISABLED role=client"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_TETHER_HARDWARE_DISABLED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_TETHER_HARDWARE_RESTORED role=client"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_TETHER_HARDWARE_RESTORED);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_TETHER_FAILED role=client class=BPF_OFFLOAD")){
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_TETHER_FAILED_BPF_OFFLOAD);
                        if(tetherFailure==null)tetherFailure="此设备的热点BPF加速仍启用或无法确认软件转发；当前版本不支持该共享路径";
                    }
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_TETHER_FAILED role=client class=DNS_BIND")){
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_TETHER_FAILED_DNS_BIND);
                        if(tetherFailure==null)tetherFailure="热点DNS监听启动失败";
                    }
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_TETHER_FAILED role=client class=KERNEL_RULES")){
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_TETHER_FAILED_KERNEL_RULES);
                        if(tetherFailure==null)tetherFailure="热点转发路由/NAT安装或读回失败";
                    }
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_TETHER_FAILED role=client class=POSTAUTH_ROUTE")){
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_TETHER_FAILED_POSTAUTH_ROUTE);
                        if(tetherFailure==null)tetherFailure="热点连接认证后路由配置失败";
                    }
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_TETHER_PREFLIGHT_READY role=client"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_TETHER_PREFLIGHT_READY);
                    if(OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_TETHER_READY role=client"))
                        trace(RootDiagnosticReceipt.Event.ORIGINAL_TETHER_READY);
                    if(deviceVpnSession!=null&&OriginalGoMilestones.matches(line,"WBD_ANDROID_SYSTEM_VPN_PEER_READY")){
                        startForegroundService(new Intent(this,RootDeviceVpnService.class)
                            .putExtra(RootDeviceVpnService.SESSION,deviceVpnSession));
                    }
                    if(!uidReady&&deviceVpnSession!=null&&OriginalGoMilestones.matches(line,
                         "V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client"))uidReady=true;
                    if(!uidReady&&OriginalGoMilestones.matches(line,"V4_PUBLIC_ANDROID_UID_ROUTE_INSTALLED")){
                        uidReady=true;
                        trace(RootDiagnosticReceipt.Event.UID_ROUTE_RECEIPT);
                    }
                    if(!nativeReady&&(
                        OriginalGoMilestones.matches(line,
                            "V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client")||
                        RootGameSessionStatus.gameReady(fecMode,line))){
                        nativeReady=true;
                        trace(RootDiagnosticReceipt.Event.NATIVE_M4_RECEIPT);
                        if(RootGameSessionStatus.expectedLanes(fecMode)!=0)
                            trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_GAME_NATIVE_READY);
                    }
                    if(uidReady&&nativeReady&&!stopping.get()&&!readyRecorded){
                        if(attempt!=null&&!validRecovery(attempt)){
                            networkEvents.post(()->{
                                if(inFlightRecovery==attempt&&!stopping.get())
                                    requestStop("RECOVERY_STALE_START");
                            });
                            continue;
                        }
                        readyRecorded=true;
                        sessionUiReady=true;
                        trace(RootDiagnosticReceipt.Event.NATIVE_M4_AND_UID_READY);
                        String gameBrief=deviceVpnSession!=null?"Device VPN connected":RootGameSessionStatus.readyBrief(fecMode);
                        status=gameBrief!=null?gameBrief:
                            "NATIVE_M4_READY + VERIFIED_UID_ROUTE_READBACK; real Android traffic unverified";
                        networkEvents.post(()->onOwnerReady(generation));
                    }
                    // Deliberately don't echo username, auth errors, route
                    // key, password, TLS transcript or full native stdout.
                }
            }
            int exit=p.waitFor();
            startupDrained=!tunAttempted||exit==0&&((!leaseReadback&&!uidReady)||
                RootGameSessionStatus.confirmedPreviousOwnerStop(fecMode,gameStopSeen,nativeStopSeen,routeStopSeen,true,uidReady));
            // Native already owns repeated transient cold attempts.
            // A native exit must never acquire a second Java retry loop.
            retryableStartup=false;
            sessionUiReady=false;clearOuterQuality();
            trace(exit==0?RootDiagnosticReceipt.Event.ROOT_PROCESS_EXIT_ZERO:
                RootDiagnosticReceipt.Event.ROOT_PROCESS_EXIT_NONZERO);
            if(exit==1)trace(RootDiagnosticReceipt.Event.ROOT_PROCESS_EXIT_1);
            if(exit==139)trace(RootDiagnosticReceipt.Event.ROOT_PROCESS_EXIT_139);
            if(exit==132)trace(RootDiagnosticReceipt.Event.ROOT_PROCESS_EXIT_132);
            if(exit!=0&&!rawReady)
                trace(RootDiagnosticReceipt.Event.ROOT_EXIT_BEFORE_GO_RAW);
            if(exit!=0&&coldSynTxRecorded&&!synackSeen&&!leaseReadback)
                trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_EXIT_BEFORE_PEER_SYNACK);
            // Only the LAST observed genuine original-Go stage. Never
            // imply that missing TLS, app packets or joined Stop passed.
            String lastStage=readyRecorded?"NATIVE_UID_READY":
                leaseReadback?"LEASE_OS_READBACK":
                synackSeen?"SYNACK_PRE_AUTH":
                rawReady?"RAW_PRE_SYNACK":
                tunConfigured?"TUN_PRE_RAW":"PRE_TUN";
            previousOwnerStopConfirmed=readyRecorded&&
                RootGameSessionStatus.confirmedPreviousOwnerStop(
                    fecMode,gameStopSeen,nativeStopSeen,routeStopSeen,exit==0,uidReady);
            if(previousOwnerStopConfirmed){
                trace(RootDiagnosticReceipt.Event.ORIGINAL_GO_COLD_RESELECT_STOP_CONFIRMED);
                status="OWNED_STOP_VERIFIED — 原Go/Rust与UID路由已归还；可手动重选Network并START（业务未验）";
            }else if(expectedLeaseRejected){
                status=leaseFailureStatus;
            }else if(coldFailure!=null){
                status="本机 Go 建链前退出："+coldFailure+"（尚未发送 SYN）；请导出诊断。";
            }else if(routeFailure!=null){
                status="服务器认证成功，本地路由接管失败："+routeFailure+"；请导出诊断。";
            }else if(tetherFailure!=null){
                status="热点/USB共享未启动："+tetherFailure+"。若仅需本机联网，请取消共享后连接。";
            }else{
                status=exit==0
                    ?"ORIGINAL_NATIVE_EXITED_ZERO — 完整Stop收据未确认；请核查后手动START"
                    :"ROOT_OR_NATIVE_EXIT_"+exit+" after "+lastStage+
                     " — inspect fixed receipt; Android data unverified";
            }
        }catch(Exception e){
            trace(RootDiagnosticReceipt.Event.ROOT_LAUNCH_FAILED);
            if(e instanceof PhysicalNetwork.ColdException){
                PhysicalNetwork.ColdFailure failure=((PhysicalNetwork.ColdException)e).reason;
                retryableStartup=!nativeStarted&&RootNetworkRecoveryPlan.platformColdRetry(failure.name());
                trace(RootDiagnosticReceipt.Event.valueOf("SERVER_COLD_"+failure.name()));
                status=budget.limit!=0&&!budget.canReserve()&&RootNetworkRecoveryPlan.platformColdRetry(failure.name())
                    ?"RECOVERY_EXHAUSTED":"SERVER_COLD_"+failure.name()+"|"+failure.notice;
            }else if(launchFailure!=null){
                status=launchFailure.equals("ROOT_ARGV_BUILD_FAILED")
                    ?"原Go启动参数构造失败（未执行su）"
                    :launchFailure+" — 请在设备已有的 Root 管理器确认本应用授权；尚未启动Go";
            }else if(e instanceof java.net.UnknownHostException){
                status="LAN_SELECTED_NETWORK_CHANGED — 请检查同链路可达"+
                    "的服务器IPv4，并单独设置TLS SNI；未发起Root/TLS";
            }else{
                status="ROOT_OR_NATIVE_FAILURE: "+e.getClass().getSimpleName()+
                    " (no claimed native readiness)";
            }
        }finally{
            // Original Go parses and retains secrets only in its own
            // authenticated process. Never persist plaintext user password
            // or route key after that process has exited.
            new File(getFilesDir(),"wbd-pass.secret").delete();
            new File(getFilesDir(),"wbd-route.secret").delete();
            root=null;
            selection=null;
            ownerToken=null;
            clearOuterQuality();
            RootAppTrace.ownerEnded();
            fecStatus="会话已结束；"+fecStatus;
            stopWatchingPhysicalNetwork();
            stopWatchingSelectedPackage();
            trace(RootDiagnosticReceipt.Event.OWNER_CLEANUP_FINISHED);
            final boolean nativeLost=nativePhysicalLossDrained,
                retry=retryableStartup||(!nativeStarted&&networkStopRequested),
                drained=!nativeStarted||startupDrained, exhausted=nativeRetryExhausted;
            networkEvents.post(()->{
                if(exhausted){
                    if(drained)status="RECOVERY_EXHAUSTED";
                    running.set(false);stopping.set(false);inFlightRecovery=null;
                    releaseStoppedOwner();return;
                }
                // A native-first loss is only equivalent to a physical
                // callback when the exact old Network is actually absent
                // and the full original process exited cleanly.
                if(nativeLost&&previousOwnerStopConfirmed&&recoverySnapshot!=null&&
                   recoverySnapshot.recoverNetwork&&
                   PhysicalNetwork.exact(this,net.handle,net.interfaceName,net.ifindex,net.mtu,net.address)==null){
                    networkStopRequested=true;
                    recoveryExcludedHandle=net.handle;
                    trace(RootDiagnosticReceipt.Event.ORIGINAL_NATIVE_LOSS_RECOVERY_HANDOFF);
                }
                finishOwner(net,attempt,retry,drained);
            });
        }
    }
    private boolean validRecovery(RootNetworkRecoveryPlan plan){
        return recoveryAttempt==plan;
    }
    private void clearRecoveryRetry(){
        if(recoveryRetry!=null)networkEvents.removeCallbacks(recoveryRetry);
        recoveryRetry=null;
    }
    private void clearRecoveryWindow(){
        clearRecoveryRetry();
        recoveryAttempt=null;
        recoveryCandidate=null;
    }
    private void clearRecovery(){
        clearRecoveryWindow();
        recoveryWaiting=false;recovering=false;inFlightRecovery=null;
        if(recoveryManager!=null){
            if(recoveryCallback!=null)try{recoveryManager.unregisterNetworkCallback(recoveryCallback);}
                catch(IllegalArgumentException ignored){}
            if(recoveryDefaultCallback!=null)try{recoveryManager.unregisterNetworkCallback(recoveryDefaultCallback);}
                catch(IllegalArgumentException ignored){}
        }
        recoveryManager=null;
        recoveryCallback=null;recoveryDefaultCallback=null;
        recoveryExcludedHandle=0;
        recoveryPreferredHandle=0;
    }
    private void cancelRecoveryAuthorization(){
        recoverySnapshot=null;
        reconnectBudget=null;
        clearRecovery();
    }
    private void onOwnerReady(String generation){
        final RecoverySnapshot snapshot=recoverySnapshot;
        if(generation==null||!generation.equals(ownerToken)||
           !running.get()||stopping.get())return;
        updateNotification("原生 M4 / UID 路由就绪");
        if(recoveryAttempt!=null){
            trace(RootDiagnosticReceipt.Event.NETWORK_RECOVERY_READY);
            clearRecovery();
        }
        if(snapshot!=null&&snapshot.recoverNetwork&&snapshot.request.getBooleanExtra("auto_underlay",false))
            watchAutomaticDefaultNetwork();
        // Scheduled generation/lane renewal is entirely native; this
        // callback only updates the existing Android-owned service state.
    }
    private void finishOwner(PhysicalNetwork oldNet,RootNetworkRecoveryPlan attempt,boolean retry,boolean drained){
        final RecoverySnapshot snapshot=recoverySnapshot;
        running.set(false);
        stopping.set(false);
        inFlightRecovery=null;
        if(attempt!=null&&recovering&&!restoring.get()){
            // A displaced attempt can start a new window only after its
            // exact native owner and any installed routing have withdrawn.
            if(attempt!=recoveryAttempt){
                if(drained&&reconnectBudget!=null){reconnectBudget.deferAfterFailure(android.os.SystemClock.elapsedRealtime());if(beginRecoveryWait())return;}
            }
            else if(retry&&drained&&retryRecovery(attempt))return;
        }else if(attempt==null&&retry&&drained&&beginInitialRecovery()){
            return;
        }else if(snapshot!=null&&snapshot.recoverNetwork&&networkStopRequested&&
           previousOwnerStopConfirmed&&!restoring.get()){
            networkStopRequested=false;
            recoveryPreferredHandle=snapshot.request.getBooleanExtra("auto_underlay",false)?0:oldNet.handle;
            recovering=true;
            if(reconnectBudget!=null)reconnectBudget.deferAfterFailure(android.os.SystemClock.elapsedRealtime());
            if(beginRecoveryWait())return;
        }
        releaseStoppedOwner();
    }
    private boolean beginInitialRecovery(){
        RecoverySnapshot snapshot=recoverySnapshot;
        if(snapshot==null||!snapshot.recoverNetwork||restoring.get()||reconnectBudget==null)return false;
        networkStopRequested=false;
        recoveryPreferredHandle=snapshot.request.getBooleanExtra("auto_underlay",false)?0:snapshot.request.getLongExtra("handle",0);
        recovering=true;
        reconnectBudget.deferAfterFailure(android.os.SystemClock.elapsedRealtime());
        return beginRecoveryWait();
    }
    private boolean retryRecovery(RootNetworkRecoveryPlan attempt){
        if(!recovering||recoveryAttempt!=attempt||restoring.get())return false;
        long now=android.os.SystemClock.elapsedRealtime();
        attempt.backoff(now);
        if(attempt.next(now)<0){
            trace(RootDiagnosticReceipt.Event.NETWORK_RECOVERY_EXHAUSTED);
            status="RECOVERY_EXHAUSTED";
            return false;
        }
        return beginRecoveryWait();
    }
    private boolean beginRecoveryWait(){
        if(!recovering||recoverySnapshot==null||restoring.get()||reconnectBudget==null)return false;
        if(!reconnectBudget.canReserve()){status="RECOVERY_EXHAUSTED";trace(RootDiagnosticReceipt.Event.NETWORK_RECOVERY_EXHAUSTED);return false;}
        try{
            recoveryWaiting=true;
            if(recoveryCallback==null)watchRecoveryNetworks();
            trace(RootDiagnosticReceipt.Event.NETWORK_RECOVERY_WAIT);
            status="WAITING_FOR_PHYSICAL_NETWORK";
            updateNotification("网络切换 · STOP 可取消");
            refreshRecovery();
            return true;
        }catch(RuntimeException unavailable){
            status="RECOVERY_NETWORK_WATCH_FAILED";
            clearRecovery();
            return false;
        }
    }
    private void releaseStoppedOwner(){
        cancelRecoveryAuthorization();
        releaseOwnerWakeLock();
        if(!restoring.get()){
            stopForeground(true);
            stopSelf();
        }
        sessionUiReady=false;activeUiServer="";clearOuterQuality();
        sessionOwnerActive=false;activeUiScope=null;
    }
    // Observe validated platform events while waiting and while an attempt
    // owns a native process. A newer default invalidates both pending timers.
    private void watchRecoveryNetworks(){
        ConnectivityManager cm=getSystemService(ConnectivityManager.class);
        if(cm==null)throw new IllegalStateException("ConnectivityManager unavailable");
        class RecoveryCallback extends ConnectivityManager.NetworkCallback {
            private void changed(){
                networkEvents.post(()->{
                    if(recoveryCallback==this||recoveryDefaultCallback==this)refreshRecovery();
                });
            }
            @Override public void onAvailable(Network n){changed();}
            @Override public void onLost(Network n){changed();}
            @Override public void onCapabilitiesChanged(Network n,NetworkCapabilities caps){changed();}
            @Override public void onLinkPropertiesChanged(Network n,LinkProperties link){changed();}
            @Override public void onBlockedStatusChanged(Network n,boolean blocked){
                if((recoveryCallback==this||recoveryDefaultCallback==this)&&
                    !blocked&&recoveryExcludedHandle==n.getNetworkHandle())recoveryExcludedHandle=0;
                changed();
            }
        }
        recoveryManager=cm;
        recoveryCallback=new RecoveryCallback();
        recoveryDefaultCallback=new RecoveryCallback();
        NetworkRequest request=new NetworkRequest.Builder()
            .addTransportType(NetworkCapabilities.TRANSPORT_WIFI)
            .addTransportType(NetworkCapabilities.TRANSPORT_CELLULAR)
            .addTransportType(NetworkCapabilities.TRANSPORT_ETHERNET).build();
        cm.registerNetworkCallback(request,recoveryCallback,networkEvents);
        cm.registerDefaultNetworkCallback(recoveryDefaultCallback,networkEvents);
    }
    private static String recoveryKey(PhysicalNetwork n){
        return n.handle+"|"+n.interfaceName+"|"+n.ifindex+"|"+n.mtu+"|"+n.address+"|"+n.nat64Prefix;
    }
    private void observeRecovery(PhysicalNetwork next,long now){
        String key=recoveryKey(next);
        if(recoveryAttempt!=null&&recoveryAttempt.same(key))return;
        clearRecoveryWindow();
        recoveryCandidate=next;
        RootReconnectPolicy.Budget budget=reconnectBudget;
        if(budget==null)return;
        recoveryAttempt=new RootNetworkRecoveryPlan(key,now,budget);
    }
    private void refreshRecovery(){
        final RecoverySnapshot snapshot=recoverySnapshot;
        if(!recovering||snapshot==null||restoring.get()||recoveryManager==null)return;
        long now=android.os.SystemClock.elapsedRealtime();
        boolean automatic=snapshot.request.getBooleanExtra("auto_underlay",false);
        Network active=automatic?recoveryManager.getActiveNetwork():null;
        long handle=active==null?0:active.getNetworkHandle();
        PhysicalNetwork next=PhysicalNetwork.recoveryTarget(this,recoveryExcludedHandle,recoveryPreferredHandle,
            snapshot.request.getStringExtra("peer"));
        if(automatic&&(next==null||next.handle!=handle||!next.validatedByAndroid))next=null;
        if(next!=null)observeRecovery(next,now);
        else if(automatic&&recoveryCandidate!=null&&handle!=recoveryCandidate.handle)clearRecoveryWindow();
        if(inFlightRecovery!=null&&inFlightRecovery!=recoveryAttempt){
            if(!stopping.get())requestStop("RECOVERY_STALE_START");
            return;
        }
        if(next==null){clearRecoveryRetry();return;}
        if(!recoveryWaiting||running.get())return;
        final RootNetworkRecoveryPlan window=recoveryAttempt;
        if(window==null)return;
        long earliest=window.next(now);
        if(earliest<0){
            status="RECOVERY_EXHAUSTED";
            releaseStoppedOwner();
            return;
        }
        if(now<earliest){
            if(recoveryRetry==null){
                recoveryRetry=()->{recoveryRetry=null;refreshRecovery();};
                networkEvents.postDelayed(recoveryRetry,earliest-now);
            }
            return;
        }
        clearRecoveryRetry();
        if(!window.take(now))return;
        trace(RootDiagnosticReceipt.Event.NETWORK_RECOVERY_ATTEMPT);
        if(!restartOn(snapshot,next,ownerStartId,window))releaseStoppedOwner();
    }
    private boolean restartOn(RecoverySnapshot snapshot,PhysicalNetwork next,int startId,RootNetworkRecoveryPlan attempt){
        try{
            Intent request=new Intent(snapshot.request);
            if(PhysicalNetwork.exact(this,next.handle,next.interfaceName,next.ifindex,next.mtu,next.address)==null)
                throw new PhysicalNetwork.ColdException(PhysicalNetwork.ColdFailure.NETWORK_CHANGED);
            // Preserve manual CIDRs; replace only the previous auto LAN and
            // following IPv4 DNS. Bootstrap DNS and TLS name are unmodified.
            if(request.getBooleanExtra("direct_lan_auto",false)||
               request.getBooleanExtra("physical_dns_follow_network",false)){
                try{
                    if(request.getBooleanExtra("direct_lan_auto",false)){
                        String manual=request.getStringExtra("direct_cidrs_manual");
                        if(manual==null)manual=request.getStringExtra("direct_cidrs");
                        String subnet=PhysicalNetwork.selectedConnectedIPv4Subnet(this,next);
                        request.putExtra("direct_cidrs",subnet.isEmpty()?
                            RootDirectIPv4.canonicalCSV(manual):RootDirectIPv4.withConnectedSubnet(manual,subnet));
                    }
                    if(request.getBooleanExtra("physical_dns_follow_network",false))
                        request.putExtra("physical_dns_upstream",PhysicalNetwork.selectedDNSIPv4(this,next));
                }catch(IllegalArgumentException settling){
                    if(attempt!=null)throw new PhysicalNetwork.ColdException(PhysicalNetwork.ColdFailure.DNS_RESOLUTION_FAILED);
                    throw settling;
                }
            }
            request.putExtra("handle",next.handle);
            request.putExtra("iface",next.interfaceName);
            request.putExtra("index",next.ifindex);
            request.putExtra("mtu",next.mtu);
            request.putExtra("local",next.address);
            RootPrivateCredentialFiles.write(this,RootPrivateCredentialFiles.PASSWORD,snapshot.password);
            RootPrivateCredentialFiles.write(this,RootPrivateCredentialFiles.ROUTE,snapshot.route);
            if(snapshot.ca!=null)
                RootPrivateCredentialFiles.write(this,RootPrivateCredentialFiles.CA,snapshot.ca);
            startOriginalOwner(request,startId,attempt);
            return true;
        }catch(Exception failure){
            new File(getFilesDir(),RootPrivateCredentialFiles.PASSWORD).delete();
            new File(getFilesDir(),RootPrivateCredentialFiles.ROUTE).delete();
            status="COLD_RESTART_REFUSED";
            return attempt!=null&&failure instanceof PhysicalNetwork.ColdException&&RootNetworkRecoveryPlan.platformColdRetry(((PhysicalNetwork.ColdException)failure).reason.name())&&retryRecovery(attempt);
        }
    }
    // The Restore button never changes the firewall in Java. It stops
    // the exact old owner, then executes the same signed original-Go ELF
    // with a dedicated recovery-only CLI, no server credentials or SYN.
    private void restoreOwnedRootNetwork(){
        try{
            long until=android.os.SystemClock.elapsedRealtime()+25000;
            while(running.get()&&android.os.SystemClock.elapsedRealtime()<until)
                Thread.sleep(100);
            if(running.get()){
                trace(RootDiagnosticReceipt.Event.ROOT_RESTORE_REFUSED_LIVE_OWNER);
                status="RESTORE REFUSED: original native owner still stopping";
                return;
            }
            NativePayload signed=NativePayload.stage(this);
            String cmd=RootRecoveryCommand.build(signed.executableName,
                signed.client.getAbsolutePath(),signed.engine.getAbsolutePath());
            Process p=new ProcessBuilder("su","-c",cmd)
                .redirectErrorStream(true).start();
            boolean route=false,rst=false,complete=false;
            try(BufferedReader reader=new BufferedReader(
                    new InputStreamReader(p.getInputStream()))){
                String line;
                while((line=reader.readLine())!=null){
                    if(line.length()>4096)line=line.substring(0,4096);
                    if(OriginalGoMilestones.matches(line,
                        "V4_PUBLIC_ANDROID_RESTORE_ROUTE_CLEARED role=client")){
                        route=true;
                        trace(RootDiagnosticReceipt.Event.ROOT_RESTORE_ROUTE_CLEARED);
                    }
                    if(OriginalGoMilestones.matches(line,
                        "V4_PUBLIC_ANDROID_RESTORE_NATIVE_KERNEL_CLEARED role=client")){
                        rst=true;
                        trace(RootDiagnosticReceipt.Event.ROOT_RESTORE_RST_CLEARED);
                    }
                    if(OriginalGoMilestones.matches(line,"WBD_PUBLIC_ROOT_RESTORE_COMPLETE"))
                        complete=true;
                }
            }
            int exit=p.waitFor();
            if(exit==0&&route&&rst&&complete){
                trace(RootDiagnosticReceipt.Event.ROOT_RESTORE_COMPLETE);
                status="RESTORE VERIFIED: WBD-only firewall/UID/private table cleared";
            }else{
                trace(RootDiagnosticReceipt.Event.ROOT_RESTORE_FAILED);
                status="RESTORE NOT VERIFIED — no broad flush; inspect safe TXT";
            }
        }catch(Exception failure){
            trace(RootDiagnosticReceipt.Event.ROOT_RESTORE_FAILED);
            status="RESTORE NOT VERIFIED — exact root owner/journal check failed";
        }finally{
            restoring.set(false);
            stopForeground(true);
            stopSelf();
        }
    }
    private void signalRootStopIfStarted(){
        if(root==null||ownerToken==null||
           !stopSignalDispatched.compareAndSet(false,true))return;
        final String token=ownerToken;
        trace(RootDiagnosticReceipt.Event.STOP_SIGNAL_STARTED);
        new Thread(()->{
            try{
                Process p=new ProcessBuilder("su","-c",RootStopCommand.build(token,ownerExecutable))
                    .redirectErrorStream(true).start();
                try(BufferedReader r=new BufferedReader(
                    new InputStreamReader(p.getInputStream()))){
                    while(r.readLine()!=null){/* bounded pipe drain */}
                }
                int code=p.waitFor();
                if(code!=0){
                    trace(RootDiagnosticReceipt.Event.STOP_SIGNAL_REFUSED);
                    status="STOP_NOT_CONFIRMED ("+code+") — exact root generation/PID check failed";
                    // Do not clear stopping and accidentally reauthorize.
                }else{
                    trace(RootDiagnosticReceipt.Event.STOP_SIGNAL_ACCEPTED);
                }
                // Signal delivery alone is NOT Go/Rust joined Stop.
            }catch(Exception e){
                trace(RootDiagnosticReceipt.Event.STOP_SIGNAL_ERROR);
                status="STOP_NOT_CONFIRMED — unable to signal exact root process";
            }
        },"wbd-root-stop-signal").start();
    }
    private void requestStop(String why){
        if(deviceVpnSession!=null)stopService(new Intent(this,RootDeviceVpnService.class));
        final boolean physical=why.startsWith("PHYSICAL_NETWORK_");
        boolean windowStop=why.startsWith("RECOVERY_");
        if(!physical&&!windowStop){cancelRecoveryAuthorization();networkStopRequested=false;}
        if(!running.get())return;
        if(!stopping.compareAndSet(false,true))return;
        networkStopRequested=physical;
        if(physical){
            if(inFlightRecovery!=null&&inFlightRecovery==recoveryAttempt)clearRecoveryWindow();
            if(recoverySnapshot!=null&&recoverySnapshot.recoverNetwork){
                if(selection!=null&&(why.startsWith("PHYSICAL_NETWORK_LOST")||
                    why.startsWith("PHYSICAL_NETWORK_BLOCKED")))recoveryExcludedHandle=selection.handle;
            }else cancelRecoveryAuthorization();
        }
        trace(RootDiagnosticReceipt.Event.STOP_REQUESTED);
        sessionUiReady=false;clearOuterQuality();
        status="STOP_REQUESTED ("+why+") — waiting for original Go/Rust joined Stop";
        // Before su launch: runRoot cancels at ownerLaunchLock.
        // During su launch: runRoot signals after root is published.
        signalRootStopIfStarted();
    }
    @Override public void onTaskRemoved(Intent rootIntent){
        // The user explicitly selected whether swiping Recents should end
        // the current tunnel. Keep this foreground owner, not a new session.
        if (!RootBackgroundSetting.retain(RootBackgroundSetting.enabled(this),running.get()||recoveryWaiting,stopping.get()&&!recovering)) {
            requestStop("APP_TASK_REMOVED");
            if(!running.get()&&!restoring.get())releaseStoppedOwner();
        }else{
            trace(RootDiagnosticReceipt.Event.BACKGROUND_TASK_RETAINED);
            updateNotification(sessionUiReady?"隧道已连接 · 后台常驻":"正在连接 · 后台常驻");
        }
        super.onTaskRemoved(rootIntent);
    }
    @Override public void onDestroy(){
        if(current==this)current=null;
        requestStop("SERVICE_DESTROYED");
        releaseOwnerWakeLock();
        if(!running.get())sessionOwnerActive=false;
        stopWatchingPhysicalNetwork();
        stopWatchingSelectedPackage();
        super.onDestroy();
    }
}
