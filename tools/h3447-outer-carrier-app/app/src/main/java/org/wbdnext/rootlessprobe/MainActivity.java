package org.wbdnext.rootlessprobe;
import android.app.Activity;
import android.app.AlertDialog;
import android.content.*;
import android.content.pm.PackageManager;
import android.os.*;
import android.view.*;
import android.widget.*;
import org.json.JSONObject;
import java.util.concurrent.*;
import rikka.shizuku.Shizuku;
import org.wbdnext.android.outer.*;

public final class MainActivity extends Activity {
    private static final int REQUEST=3447;
    private static final String PKG="org.wbdnext.rootlessprobe.h3447";
    private final Handler main=new Handler(Looper.getMainLooper());
    private final ExecutorService worker=Executors.newSingleThreadExecutor();
    private TextView status,report;private Button inspect,active,copy,share,open;
    private boolean busy,bound,destroyed,pendingActive;private String rawReport="";
    private Shizuku.UserServiceArgs args;
    private final Shizuku.OnBinderReceivedListener received=()->main.post(this::refresh);
    private final Shizuku.OnBinderDeadListener dead=()->main.post(()->{if(busy)status.setText("Shizuku 服务已断开，无法确认本次状态");else refresh();});
    private final Shizuku.OnRequestPermissionResultListener permission=(requestCode,grantResult)->main.post(()->{
        if(requestCode!=REQUEST||destroyed)return;
        if(grantResult==PackageManager.PERMISSION_GRANTED)bind();else fail("未授权 Shizuku");
    });
    private final ServiceConnection connection=new ServiceConnection(){
        @Override public void onServiceConnected(ComponentName n,IBinder b){
            if(destroyed||!busy){release();return;}bound=true;
            final IOuterCarrierControl svc=IOuterCarrierControl.Stub.asInterface(b);
            worker.execute(()->{
                try{String result=pendingActive?runBoundary(svc):svc.inspectOuterCarrier();main.post(()->complete(result));}
                catch(Throwable e){main.post(()->fail("检测服务调用失败："+e));}
            });
        }
        @Override public void onServiceDisconnected(ComponentName n){bound=false;if(busy&&!destroyed)status.setText("检测服务断开，本次恢复未确认");}
    };
    @Override public void onCreate(Bundle b){
        super.onCreate(b);LinearLayout layout=new LinearLayout(this);layout.setOrientation(LinearLayout.VERTICAL);layout.setPadding(dp(14),dp(14),dp(14),dp(14));
        TextView title=new TextView(this);title.setText("H3447 外层 Carrier 所有权检测");title.setTextSize(22);layout.addView(title);
        status=new TextView(this);layout.addView(status);
        open=button("打开 Shizuku");open.setOnClickListener(v->{Intent it=getPackageManager().getLaunchIntentForPackage("moe.shizuku.privileged.api");if(it!=null)startActivity(it);else status.setText("请先安装并启动 Shizuku");});layout.addView(open);
        inspect=button("只读检查");inspect.setOnClickListener(v->begin(false));layout.addView(inspect);
        active=button("实际检测");active.setOnClickListener(v->new AlertDialog.Builder(this).setTitle("实际检测")
            .setMessage("仅在隔离官方模拟器测试本次独占TAP；普通App Rust负责本地DHCP/ARP与私有runner UDP，Shell只保留系统控制。")
            .setNegativeButton("取消",null).setPositiveButton("开始检测",(d,w)->begin(true)).show());layout.addView(active);
        LinearLayout actions=new LinearLayout(this);copy=button("复制报告");share=button("分享报告");copy.setEnabled(false);share.setEnabled(false);
        copy.setOnClickListener(v->((android.content.ClipboardManager)getSystemService(CLIPBOARD_SERVICE)).setPrimaryClip(ClipData.newPlainText("WBD",rawReport)));
        share.setOnClickListener(v->startActivity(Intent.createChooser(new Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT,rawReport),"分享报告")));
        actions.addView(copy,new LinearLayout.LayoutParams(0,-2,1));actions.addView(share,new LinearLayout.LayoutParams(0,-2,1));layout.addView(actions);
        ScrollView scroll=new ScrollView(this);report=new TextView(this);report.setTextIsSelectable(true);report.setText("等待检测。");scroll.addView(report);layout.addView(scroll,new LinearLayout.LayoutParams(-1,0,1));
        setContentView(layout);
        Shizuku.addBinderReceivedListenerSticky(received);Shizuku.addBinderDeadListener(dead);Shizuku.addRequestPermissionResultListener(permission);refresh();
    }
    private int dp(int x){return (int)(x*getResources().getDisplayMetrics().density+0.5f);}
    private Button button(String t){Button b=new Button(this);b.setText(t);b.setAllCaps(false);return b;}
    @Override protected void onResume(){super.onResume();if(status!=null)refresh();}
    private void refresh(){if(busy||destroyed)return;boolean ready=false;
        try{ready=Shizuku.pingBinder()&&!Shizuku.isPreV11();}catch(Throwable ignored){}
        status.setText(ready?"Shizuku 已连接，请选择检测。":"Shizuku 未运行，请打开并启动。");inspect.setEnabled(ready);active.setEnabled(ready);}
    private void begin(boolean activeMode){if(busy||destroyed)return;busy=true;pendingActive=activeMode;inspect.setEnabled(false);active.setEnabled(false);
        status.setText("等待 Shizuku 授权…");
        try{if(!Shizuku.pingBinder()||Shizuku.isPreV11()){fail("未检测到可用 Shizuku");return;}
            if(Shizuku.checkSelfPermission()==PackageManager.PERMISSION_GRANTED)bind();else Shizuku.requestPermission(REQUEST);
        }catch(Throwable t){fail(t.toString());}}
    private void bind(){if(!busy||destroyed)return;
        try{if(Shizuku.getUid()!=2000){fail("当前 Shizuku 不是未 Root 的 ADB UID2000");return;}
            args=new Shizuku.UserServiceArgs(new ComponentName(PKG,OuterCarrierService.class.getName())).daemon(false).processNameSuffix("outer").version(3447).debuggable(false);
            Shizuku.bindUserService(args,connection);
            main.postDelayed(()->{if(busy&&!bound)fail("Shizuku 服务启动超时");},40000);
        }catch(Throwable t){fail(t.toString());}}
    private void release(){Shizuku.UserServiceArgs a=args;args=null;bound=false;if(a!=null)try{Shizuku.unbindUserService(a,connection,true);}catch(Throwable ignored){}}

    private String runBoundary(IOuterCarrierControl svc)throws Exception{
        JSONObject j=new JSONObject();j.put("schema",1);j.put("uid",android.os.Process.myUid());j.put("sdk",Build.VERSION.SDK_INT);j.put("type",Build.TYPE);
        j.put("scope","SHARED_RUST_VIRTUAL_LAN_OUTER_CARRIER_PRIVATE_RUNNER_ONLY");
        String token=getIntent().getStringExtra("runner_nonce");
        boolean controlOnly=getIntent().getBooleanExtra("control_only",false)&&Build.VERSION.SDK_INT==33&&Build.FINGERPRINT.contains("google/sdk_google_atv_");
        if(!(Build.FINGERPRINT.contains("google/sdk_gphone")||Build.FINGERPRINT.contains("google/sdk_google_atv_")||Build.FINGERPRINT.toLowerCase(java.util.Locale.ROOT).contains("google/sdk_gcar_"))||token==null||!token.matches("[0-9a-f]{32}")){
            j.put("verdict","AVD_PRIVATE_RUNNER_ONLY");return j.toString();}
        android.net.ConnectivityManager cm=getSystemService(android.net.ConnectivityManager.class);
        android.net.Network net=cm.getActiveNetwork();
        android.net.NetworkCapabilities caps=net==null?null:cm.getNetworkCapabilities(net);
        boolean fullVpn=Build.VERSION.SDK_INT==30&&caps!=null&&caps.hasTransport(android.net.NetworkCapabilities.TRANSPORT_VPN);
        j.put("full_vpn_active_before_carrier",fullVpn);
        boolean control=false;
        j.put("control_only",controlOnly);
        if(!controlOnly&&!fullVpn)try(java.net.DatagramSocket socket=new java.net.DatagramSocket()){
            socket.setSoTimeout(1500);socket.connect(java.net.InetAddress.getByAddress(new byte[]{10,0,2,2}),34320);
            byte[] p=("control/"+token).getBytes(java.nio.charset.StandardCharsets.US_ASCII);
            byte[] want=("reply/control/"+token).getBytes(java.nio.charset.StandardCharsets.US_ASCII);
            for(int i=0;i<3&&!control;i++){socket.send(new java.net.DatagramPacket(p,p.length));
                try{byte[] b=new byte[256];java.net.DatagramPacket packet=new java.net.DatagramPacket(b,b.length);socket.receive(packet);
                    control=java.util.Arrays.equals(want,java.util.Arrays.copyOf(b,packet.getLength()));}catch(java.net.SocketTimeoutException ignored){}}
        }
        j.put("runner_control_before",control);if(!controlOnly&&!control&&!fullVpn){j.put("verdict","PRIVATE_RUNNER_CONTROL_FAILED");return j.toString();}
        OuterCarrierAppOwner owner=null;boolean nativeClosed=false;
        j.put("binder_fd_received",false);
        try{
            if(android.os.Process.myUid()<10000)throw new SecurityException("not ordinary app UID");
            owner=new OuterCarrierAppOwner(svc);OuterCarrierLease lease=owner.lease();
            if(lease==null||!lease.hasData()){j.put("tap_setup",lease==null?"NONE":new JSONObject(lease.controlState));j.put("verdict","CARRIER_NOT_AVAILABLE");return j.toString();}
            j.put("tap_setup",new JSONObject(lease.controlState));j.put("binder_fd_received",true);
            j.put("carrier_kind",lease.kind);if(fullVpn){android.util.Log.i("WBDRootlessProbe","H3451_CARRIER_READY "+lease.interfaceName);Thread.sleep(12000);}j.put("carrier_interface",lease.interfaceName);
            if(!controlOnly)NativeTap.load();
            byte[] seed=new byte[10];new java.security.SecureRandom().nextBytes(seed);
            int fd=owner.detachForNative();
            boolean secondRejected=false;try{owner.detachForNative();}catch(IllegalStateException expected){secondRejected=true;}j.put("second_detach_rejected",secondRejected);
            if(controlOnly){
                try(android.os.ParcelFileDescriptor data=android.os.ParcelFileDescriptor.adoptFd(fd)){
                    j.put("app_control_only_fd_valid",data.getFileDescriptor().valid());
                }
                nativeClosed=true;j.put("app_control_only_fd_closed",true);j.put("app_fd_close","OK");
            }else{
                JSONObject nativeReport=new JSONObject(NativeTap.run(fd,lease.interfaceName.getBytes(java.nio.charset.StandardCharsets.UTF_8),seed,token.getBytes(java.nio.charset.StandardCharsets.US_ASCII)));
                j.put("native",nativeReport);nativeClosed=nativeReport.optBoolean("owned_fd_closed");
                j.put("app_fd_close",nativeClosed?"OK":"UNCONFIRMED");
            }
        }catch(Throwable t){j.put("app_error",t.toString());}
        finally{if(owner!=null)try{
            j.put("tap_cleanup",new JSONObject(owner.stopAfterNativeDrain(nativeClosed)));
        }catch(Throwable t){j.put("cleanup_error",t.toString());}}
        JSONObject result=j.optJSONObject("native"),cleanup=j.optJSONObject("tap_cleanup");
        boolean clean=j.optBoolean("binder_fd_received")&&j.optBoolean("second_detach_rejected")&&nativeClosed&&cleanup!=null
            &&"PASS".equals(cleanup.optString("owner_cleanup"))&&cleanup.optBoolean("tap_removed");
        if(controlOnly)j.put("verdict",clean&&j.optBoolean("app_control_only_fd_valid")&&j.optBoolean("app_control_only_fd_closed")?"OUTER_CARRIER_APP_CONTROL_FD_PASS":"OUTER_CARRIER_APP_CONTROL_FD_NOT_PASSED");
        else j.put("verdict",clean&&result!=null&&result.optInt("udp_echoes")==3&&result.optBoolean("actual_parallel_wait_write")?"OUTER_CARRIER_RUST_APP_PASS":"OUTER_CARRIER_RUST_APP_NOT_PASSED");
        return j.toString();
    }
    private void complete(String data){busy=false;rawReport=data;if(destroyed){release();return;}
        try{JSONObject j=new JSONObject(data);status.setText(j.optString("verdict"));report.setText(j.toString(2));String raw=j.toString();int count=(raw.length()+2399)/2400;for(int i=0;i<count;i++)android.util.Log.i("WBDRootlessProbe","H3447_JSON_PART "+i+"/"+count+":"+raw.substring(i*2400,Math.min(raw.length(),(i+1)*2400)));android.util.Log.i("WBDRootlessProbe","RESULT uid="+j.optInt("uid",-1)+" verdict="+j.optString("verdict"));}
        catch(Throwable e){report.setText(data);status.setText("报告异常");}
        copy.setEnabled(true);share.setEnabled(true);release();inspect.setEnabled(true);active.setEnabled(true);}
    private void fail(String msg){busy=false;if(!destroyed){status.setText(msg);report.setText(msg);android.util.Log.w("WBDRootlessProbe","FAILED "+msg);}release();refresh();}
    @Override protected void onDestroy(){destroyed=true;Shizuku.removeBinderReceivedListener(received);Shizuku.removeBinderDeadListener(dead);Shizuku.removeRequestPermissionResultListener(permission);if(!busy)release();worker.shutdown();super.onDestroy();}
}
