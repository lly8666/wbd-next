package org.wbdnext.rootlessprobe;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.*;
import android.content.pm.PackageManager;
import android.graphics.Color;
import android.os.*;
import android.view.*;
import android.widget.*;
import org.json.JSONObject;
import java.util.concurrent.*;
import rikka.shizuku.Shizuku;

public final class MainActivity extends Activity {
    private static final int REQUEST=3421;
    private static final String PKG="org.wbdnext.rootlessprobe.lifecycle";
    private final Handler main=new Handler(Looper.getMainLooper());
    private final ExecutorService worker=Executors.newSingleThreadExecutor();
    private TextView status,report;
    private Button inspect,active,copy,share,open,tun;
    private boolean busy,pendingActive,bound,destroyed,pendingTun;
    private volatile boolean holding,stopSession,controlDead,serviceDead;
    private Button endSession;
    private String rawReport="";
    private Shizuku.UserServiceArgs args;
    private final Shizuku.OnBinderReceivedListener received=()->main.post(this::refresh);
    private final Shizuku.OnBinderDeadListener dead=()->main.post(()->{if(holding){controlDead=true;}else if(busy)finishFailure("Shizuku 服务已停止");refresh();});
    private final Shizuku.OnRequestPermissionResultListener permission=(requestCode,grantResult)->main.post(()->{
        if(requestCode!=REQUEST||destroyed)return;
        if(grantResult==PackageManager.PERMISSION_GRANTED)bindProbe();else finishFailure("未授权 Shizuku");
    });
    private final ServiceConnection connection=new ServiceConnection(){
        @Override public void onServiceConnected(ComponentName name, IBinder binder){
            if(destroyed||!busy){releaseService();return;}
            bound=true;
            final IProbeService service=IProbeService.Stub.asInterface(binder);
            worker.execute(()->{
                try{String result=pendingTun?runTun(service):pendingActive?runBoundary(service):service.runProbe(false);main.post(()->complete(result));}
                catch(Throwable e){main.post(()->finishFailure("检测服务调用失败："+e));}
            });
        }
        @Override public void onServiceDisconnected(ComponentName name){
            bound=false;if(holding){serviceDead=true;}else if(busy&&!destroyed)finishFailure("检测服务断开");
        }
    };
    @Override public void onCreate(Bundle b){
        super.onCreate(b);
        getWindow().setStatusBarColor(Color.rgb(23,51,84));
        getWindow().setNavigationBarColor(Color.rgb(23,51,84));
        LinearLayout layout=new LinearLayout(this);layout.setOrientation(LinearLayout.VERTICAL);layout.setPadding(dp(18),dp(18),dp(18),dp(16));
        layout.setBackgroundColor(Color.rgb(249,251,254));
        TextView title=new TextView(this);title.setText("WBD 无 Root 检测");title.setTextSize(24);title.setTextColor(Color.rgb(23,51,84));title.setTypeface(null,android.graphics.Typeface.BOLD);
        layout.addView(title);
        TextView sub=new TextView(this);sub.setText("H3429 · 隔离虚拟网络生命周期诊断");sub.setTextSize(14);sub.setPadding(0,dp(6),0,dp(12));layout.addView(sub);
        status=new TextView(this);status.setTextSize(16);status.setPadding(0,dp(8),0,dp(8));layout.addView(status);
        open=button("打开 Shizuku");open.setOnClickListener(v->{
            Intent it=getPackageManager().getLaunchIntentForPackage("moe.shizuku.privileged.api");
            if(it!=null)startActivity(it);else status.setText("请先安装并通过无线调试启动官方 Shizuku。");
        });layout.addView(open);
        inspect=button("只读检查");inspect.setOnClickListener(v->begin(false));layout.addView(inspect);
        active=button("实际检测");active.setOnClickListener(v->new AlertDialog.Builder(this).setTitle("实际检测")
            .setMessage("会创建临时虚拟网络，仅发送本地 DHCP 测试包，检测结束后清理。请先确保没有正在使用的热点或网络共享。")
            .setNegativeButton("取消",null).setPositiveButton("开始检测",(d,w)->begin(true)).show());layout.addView(active);
        endSession=button("结束会话");endSession.setEnabled(false);endSession.setOnClickListener(v->stopSession=true);layout.addView(endSession);
        tun=button("反向 TUN 检查");tun.setOnClickListener(v->{
            Intent grant=android.net.VpnService.prepare(this);
            if(grant!=null)startActivityForResult(grant,3422);else begin(true,true);
        });layout.addView(tun);
        LinearLayout actions=new LinearLayout(this);actions.setOrientation(LinearLayout.HORIZONTAL);
        copy=button("复制报告");copy.setEnabled(false);copy.setOnClickListener(v->{
            ((android.content.ClipboardManager)getSystemService(CLIPBOARD_SERVICE)).setPrimaryClip(ClipData.newPlainText("WBD 检测报告",rawReport));
            Toast.makeText(this,"已复制",Toast.LENGTH_SHORT).show();
        });share=button("分享报告");share.setEnabled(false);share.setOnClickListener(v->startActivity(Intent.createChooser(
            new Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT,rawReport),"分享检测报告")));
        actions.addView(copy,new LinearLayout.LayoutParams(0,-2,1));actions.addView(share,new LinearLayout.LayoutParams(0,-2,1));layout.addView(actions);
        ScrollView scroll=new ScrollView(this);scroll.setFillViewport(true);report=new TextView(this);report.setTextSize(13);report.setTextIsSelectable(true);
        report.setText("等待检测。需要已通过 ADB / 无线调试启动的非 Root Shizuku。");report.setPadding(dp(10),dp(10),dp(10),dp(10));scroll.addView(report);layout.addView(scroll,new LinearLayout.LayoutParams(-1,0,1));
        setContentView(layout);
        Shizuku.addBinderReceivedListenerSticky(received);
        Shizuku.addBinderDeadListener(dead);
        Shizuku.addRequestPermissionResultListener(permission);
        refresh();
    }
    private int dp(int x){return (int)(x*getResources().getDisplayMetrics().density+0.5f);}
    private Button button(String text){Button b=new Button(this);b.setText(text);b.setAllCaps(false);return b;}
    @Override protected void onResume(){super.onResume();if(status!=null)refresh();}
    private void refresh(){
        if(destroyed||busy)return;
        boolean ready=false;
        try{
            ready=Shizuku.pingBinder()&&!Shizuku.isPreV11();
            status.setText(ready?"Shizuku 已连接，请选择检测。":"Shizuku 未运行，请打开并启动。");
        }catch(Throwable e){status.setText("Shizuku 尚未连接");}
        inspect.setEnabled(ready);active.setEnabled(ready);tun.setEnabled(ready);
    }
    @Override protected void onActivityResult(int requestCode,int resultCode,Intent data){
        super.onActivityResult(requestCode,resultCode,data);
        if(requestCode==3422&&resultCode==RESULT_OK)begin(true,true);
    }
    private void begin(boolean mode){begin(mode,false);}
    private void begin(boolean mode,boolean reverse){
        if(busy||destroyed)return;
        busy=true;pendingActive=mode;pendingTun=reverse;holding=false;stopSession=false;serviceDead=false;controlDead=false;
        inspect.setEnabled(false);active.setEnabled(false);tun.setEnabled(false);
        status.setText("等待 Shizuku 授权…");
        try{
            if(!Shizuku.pingBinder()||Shizuku.isPreV11()){finishFailure("未检测到可用 Shizuku");return;}
            if(Shizuku.checkSelfPermission()==PackageManager.PERMISSION_GRANTED)bindProbe();
            else if(Shizuku.shouldShowRequestPermissionRationale())finishFailure("请在 Shizuku 的应用管理中授权此检测工具");
            else Shizuku.requestPermission(REQUEST);
        }catch(Throwable e){finishFailure("Shizuku 权限检查失败："+e);}
    }
    private void bindProbe(){
        if(!busy||destroyed)return;
        try{
            if(Shizuku.getUid()!=2000){finishFailure("当前 Shizuku 不是未 Root 的 ADB UID2000；请用无线调试方式启动。");return;}
            status.setText("Shell UID2000，正在检测…");
            args=new Shizuku.UserServiceArgs(new ComponentName(PKG,ProbeService.class.getName()))
                .daemon(false).processNameSuffix("diagnostic").version(3429).debuggable(false);
            Shizuku.bindUserService(args,connection);
            main.postDelayed(()->{if(busy&&!bound)finishFailure("Shizuku 检测服务启动超时");},40000);
        }catch(Throwable e){finishFailure("无法启动 Shizuku 检测服务："+e);}
    }
    private void releaseService(){
        Shizuku.UserServiceArgs a=args;args=null;bound=false;
        if(a!=null)try{Shizuku.unbindUserService(a,connection,true);}catch(Throwable ignored){}
    }
    private String runBoundary(IProbeService svc)throws Exception{
        JSONObject j=new JSONObject();
        j.put("schema",1);j.put("uid",android.os.Process.myUid());j.put("pid",android.os.Process.myPid());
        j.put("sdk",Build.VERSION.SDK_INT);j.put("type",Build.TYPE);
        j.put("app_selinux",new String(java.nio.file.Files.readAllBytes(java.nio.file.Paths.get("/proc/self/attr/current"))).trim());
        j.put("scope","SHELL_TO_APP_TAP_LOCAL_DHCP_ONLY");
        JSONObject ctrl=new JSONObject(svc.runProbe(true));
        j.put("shell_control",ctrl);
        if(!"LOCAL_VIRTUAL_LINK_PASS_UPSTREAM_UNTESTED".equals(ctrl.optString("verdict"))||!ctrl.optBoolean("tap_removed")){
            j.put("verdict","SHELL_CONTROL_NOT_PASSED");return j.toString();
        }
        ParcelFileDescriptor fd=null;
        j.put("binder_fd_received",false);j.put("app_dhcp","NOT_RUN");
        try{
            long before=System.nanoTime();
            fd=svc.openTap();
            if(fd==null)throw new IllegalStateException("openTap returned null");
            j.put("binder_fd_received",fd.getFileDescriptor().valid());
            j.put("binder_call_ms",(System.nanoTime()-before)/1000000);
            // Only this ordinary app UID reads/writes the transferred TAP; shell retains
            // its original FD for ownership and cleanup, never reads this TAP.
            if(android.os.Process.myUid()<10000)throw new SecurityException("not ordinary app UID");
            j.put("app_fstat_mode",android.system.Os.fstat(fd.getFileDescriptor()).st_mode);
            try{j.put("native_tungetiff_fcntl",new JSONObject(FdNative.inspect(fd.getFd())));}catch(Throwable t){j.put("native_error",t.toString());}
            j.put("app_dhcp",Probe.dhcp(fd)?"PASS_MATCHED_OFFER":"NOT_OBSERVED");
            j.put("tap_setup",new JSONObject(svc.tapInfo()));
            if("PASS_MATCHED_OFFER".equals(j.optString("app_dhcp"))){
                holding=true;
                android.util.Log.i("WBDRootlessProbe","H3429_READY="+j.toString());
                main.post(()->{status.setText("生命周期会话已建立");endSession.setEnabled(true);});
                long expiry=System.nanoTime()+TimeUnit.SECONDS.toNanos(100);
                while(!stopSession&&!controlDead&&!serviceDead&&System.nanoTime()<expiry)Thread.sleep(100);
                j.put("end_reason",stopSession?"NORMAL_UI_STOP":controlDead?"CONTROL_BINDER_DEAD":serviceDead?"SERVICE_BINDER_DEAD":"BOUNDED_TIMEOUT");
                Thread.sleep(500);
                j.put("control_binder_alive",Shizuku.pingBinder());
                // Test-only: the runner explicitly approves observation of the original local session through normal manager stop (not permission revocation). No privileged reconnect, no external traffic.
                j.put("post_event_fstat_valid",fd.getFileDescriptor().valid());
                try{j.put("post_event_native",new JSONObject(FdNative.inspect(fd.getFd())));}catch(Throwable t){j.put("post_event_fd_error",t.toString());}
                android.util.Log.i("WBDRootlessProbe","H3429_EVENT="+j.toString());
                if("manager-stop".equals(getIntent().getStringExtra("lifecycle_mode"))&&!Shizuku.pingBinder()){
                    try{j.put("post_control_stop_local_dhcp",Probe.dhcp(fd)?"PASS_MATCHED_OFFER":"NOT_OBSERVED");}catch(Throwable t){j.put("post_control_stop_local_dhcp_error",t.toString());}
                }
            }
        }catch(Throwable t){j.put("app_error",t.toString());}
        finally{
            if(fd!=null)try{fd.close();j.put("app_fd_close","OK");}catch(Throwable t){j.put("app_fd_close",t.toString());}
            try{if(!j.has("tap_setup"))j.put("tap_setup",new JSONObject(svc.tapInfo()));}catch(Throwable t){j.put("tap_setup_error",t.toString());}
            try{j.put("tap_cleanup",new JSONObject(svc.closeTap()));}catch(Throwable t){j.put("tap_cleanup_error",t.toString());}
            holding=false;
        }
        j.put("verdict",j.optBoolean("binder_fd_received")&&"PASS_MATCHED_OFFER".equals(j.optString("app_dhcp"))&&j.optJSONObject("tap_cleanup")!=null&&j.optJSONObject("tap_cleanup").optBoolean("tap_removed")?"APP_TAP_DHCP_PASS":"APP_TAP_DHCP_NOT_PASSED");
        return j.toString();
    }
    private String runTun(IProbeService svc)throws Exception{
        JSONObject j=new JSONObject();
        j.put("schema",1);j.put("scope","APP_TO_SHELL_TUN_LOCAL_UDP_ONLY");j.put("uid",android.os.Process.myUid());j.put("sdk",Build.VERSION.SDK_INT);j.put("type",Build.TYPE);
        BoundaryVpnService.reset();
        Intent intent=new Intent(this,BoundaryVpnService.class);
        main.post(()->startService(intent));
        ParcelFileDescriptor fd=null;
        try{
            fd=BoundaryVpnService.ready.get(10,TimeUnit.SECONDS);
            j.put("app_vpn_fd",fd.getFileDescriptor().valid());
            byte[] nonce=new byte[16];new java.security.SecureRandom().nextBytes(nonce);
            Thread sender=new Thread(()->{
                try(java.net.DatagramSocket sock=new java.net.DatagramSocket()){
                    java.net.InetAddress target=java.net.InetAddress.getByName("192.0.2.2");
                    for(int k=0;k<6;k++){sock.send(new java.net.DatagramPacket(nonce,nonce.length,target,3421));Thread.sleep(300);}
                }catch(Throwable t){android.util.Log.w("WBDRootlessProbe","local UDP sender: "+t);}
            },"h3421-local-udp");
            sender.start();
            try{j.put("shell_tun",new JSONObject(svc.readTun(fd,nonce)));}catch(Throwable t){j.put("binder_error",t.toString());}
            sender.join(2500);
        }catch(Throwable t){j.put("app_error",t.toString());}
        finally{
            main.post(()->{BoundaryVpnService.closeDiagnostic();stopService(intent);});
            try{j.put("app_owned_tun_closed",BoundaryVpnService.ended.get(8,TimeUnit.SECONDS));}catch(Throwable t){j.put("stop_error",t.toString());}
        }
        JSONObject r=j.optJSONObject("shell_tun");
        j.put("verdict",r!=null&&r.optInt("uid")==2000&&r.optBoolean("shell_matched_app_udp")&&j.optBoolean("app_owned_tun_closed")?"SHELL_TUN_READ_PASS":"SHELL_TUN_READ_NOT_PASSED");
        return j.toString();
    }
    private void complete(String data){
        if(destroyed){releaseService();return;}
        busy=false;endSession.setEnabled(false);rawReport=data;
        try{
            JSONObject j=new JSONObject(data);
            String verdict=j.optString("verdict","UNKNOWN");
            String human=verdict.equals("LOCAL_VIRTUAL_LINK_PASS_UPSTREAM_UNTESTED")?"本地虚拟网络双向交互成功；上游未测试"
                :verdict.equals("TAP_ONLY_VIRTUAL_API_OR_PERMISSION_UNAVAILABLE")?"TAP 可用；该系统虚拟联网 API 不可用"
                :verdict.equals("INVENTORY_ONLY")?"只读检查完成"
                :verdict.equals("HARNESS_ATTRIBUTION_NOT_VERIFIED")?"调用身份归属无法验证，未发起虚拟联网请求"
                :verdict.equals("VIRTUAL_TETHER_NOT_STARTED")?"系统未允许启动虚拟联网"
                :"检测结束："+verdict;
            status.setText(human);report.setText(human+"\n\n"+j.toString(2));
            android.util.Log.i("WBDRootlessProbe","H3421_JSON="+j.toString());
            android.util.Log.i("WBDRootlessProbe","RESULT uid="+j.optInt("uid",-1)+" sdk="+j.optInt("sdk",-1)+" verdict="+verdict
                +" tap="+j.optString("tap")+" virtual_tether="+j.optString("virtual_tether")+" dhcp="+j.optString("dhcp_roundtrip")
                +" removed="+j.optBoolean("tap_removed")+" attribution="+j.optBoolean("caller_attribution_matches_uid"));
        }catch(Throwable e){status.setText("检测报告格式异常");report.setText(data);}
        copy.setEnabled(true);share.setEnabled(true);releaseService();
        inspect.setEnabled(Shizuku.pingBinder());active.setEnabled(Shizuku.pingBinder());tun.setEnabled(Shizuku.pingBinder());
    }
    private void finishFailure(String message){
        if(destroyed)return;busy=false;endSession.setEnabled(false);status.setText(message);report.setText(message);
        android.util.Log.w("WBDRootlessProbe","FAILED "+message);
        releaseService();boolean ready=false;try{ready=Shizuku.pingBinder();}catch(Throwable ignored){}
        inspect.setEnabled(ready);active.setEnabled(ready);tun.setEnabled(ready);
    }
    @Override protected void onDestroy(){
        destroyed=true;Shizuku.removeBinderReceivedListener(received);Shizuku.removeBinderDeadListener(dead);Shizuku.removeRequestPermissionResultListener(permission);
        releaseService();worker.shutdown();super.onDestroy();
    }
}
