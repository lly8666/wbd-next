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
    private static final int REQUEST=3439;
    private static final String PKG="org.wbdnext.rootlessprobe.h3439";
    private final Handler main=new Handler(Looper.getMainLooper());
    private final ExecutorService worker=Executors.newSingleThreadExecutor();
    private TextView status,report;
    private Button inspect,active,legacy,restore,copy,share,open;
    private boolean busy,pendingActive,pendingLegacy,bound,destroyed;
    private volatile IProbeService runningService;
    private String rawReport="";
    private Shizuku.UserServiceArgs args;
    private final Shizuku.OnBinderReceivedListener received=()->main.post(this::refresh);
    private final Shizuku.OnBinderDeadListener dead=()->main.post(()->{if(busy)finishFailure("Shizuku 服务已停止");refresh();});
    private final Shizuku.OnRequestPermissionResultListener permission=(requestCode,grantResult)->main.post(()->{
        if(requestCode!=REQUEST||destroyed)return;
        if(grantResult==PackageManager.PERMISSION_GRANTED)bindProbe();else finishFailure("未授权 Shizuku");
    });
    private final ServiceConnection connection=new ServiceConnection(){
        @Override public void onServiceConnected(ComponentName name, IBinder binder){
            if(destroyed||!busy){releaseService();return;}
            bound=true;
            final IProbeService service=IProbeService.Stub.asInterface(binder);runningService=service;restore.setEnabled(true);
            worker.execute(()->{
                try{String result=pendingLegacy?service.runLegacyProbe():service.runProbe(pendingActive);main.post(()->complete(result));}
                catch(Throwable e){main.post(()->finishFailure("检测服务调用失败："+e));}
            });
        }
        @Override public void onServiceDisconnected(ComponentName name){
            bound=false;runningService=null;if(busy&&!destroyed)finishFailure("检测服务断开");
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
        TextView sub=new TextView(this);sub.setText("H3439 · Shizuku · 具名虚拟 / Legacy 实测");sub.setTextSize(14);sub.setPadding(0,dp(6),0,dp(12));layout.addView(sub);
        status=new TextView(this);status.setTextSize(16);status.setPadding(0,dp(8),0,dp(8));layout.addView(status);
        open=button("打开 Shizuku");open.setOnClickListener(v->{
            Intent it=getPackageManager().getLaunchIntentForPackage("moe.shizuku.privileged.api");
            if(it!=null)startActivity(it);else status.setText("请先安装并通过 ADB（Android 11+ 可用无线调试）启动官方 Shizuku。");
        });layout.addView(open);
        inspect=button("只读检查");inspect.setOnClickListener(v->begin(false,false));layout.addView(inspect);
        active=button("实际检测");active.setOnClickListener(v->new AlertDialog.Builder(this).setTitle("实际检测")
            .setMessage("仅在具名虚拟联网 API 可用时创建临时网络并测试本地 DHCP。旧版 Ethernet 仅作只读判别，不改变全局设置。请先确保没有正在使用的热点或网络共享。")
            .setNegativeButton("取消",null).setPositiveButton("开始检测",(d,w)->begin(true,false)).show());layout.addView(active);
        legacy=button("旧版 Ethernet 隔离实测");legacy.setOnClickListener(v->new AlertDialog.Builder(this).setTitle("旧版 Ethernet 隔离实测")
            .setMessage("仅在确认空闲、自有测试接口和已知旗标状态时进行本地 DHCP 实测。请先停止热点、USB/蓝牙共享及其他测试；期间不要插拔网卡。旧测试旗标属于全局状态，其他会话并发变化时不会抢占恢复。未知状态只报告原因，不强制修改。")
            .setNegativeButton("取消",null).setPositiveButton("开始旧版检测",(d,w)->begin(true,true)).show());layout.addView(legacy);
        restore=button("停止 / 恢复本次");restore.setEnabled(false);restore.setOnClickListener(v->cancelOwned());layout.addView(restore);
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
        inspect.setEnabled(ready);active.setEnabled(ready);legacy.setEnabled(ready);restore.setEnabled(false);
    }
    private void begin(boolean mode,boolean legacyMode){
        if(busy||destroyed)return;
        busy=true;pendingActive=mode;pendingLegacy=legacyMode;
        inspect.setEnabled(false);active.setEnabled(false);legacy.setEnabled(false);restore.setEnabled(false);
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
            if(Shizuku.getUid()!=2000){finishFailure("当前 Shizuku 不是未 Root 的 ADB UID2000；请用 ADB 方式启动。");return;}
            status.setText("Shell UID2000，正在检测…");
            args=new Shizuku.UserServiceArgs(new ComponentName(PKG,ProbeService.class.getName()))
                .daemon(false).processNameSuffix("diagnostic").version(3439).debuggable(false);
            Shizuku.bindUserService(args,connection);
            main.postDelayed(()->{if(busy&&!bound)finishFailure("Shizuku 检测服务启动超时");},40000);
        }catch(Throwable e){finishFailure("无法启动 Shizuku 检测服务："+e);}
    }
    private void cancelOwned(){
        IProbeService service=runningService;
        if(!busy||service==null){status.setText("没有可确认归属的本次会话，不执行全局恢复。");return;}
        restore.setEnabled(false);status.setText("停止本次检测，等待本次资源清理…");
        new Thread(()->{try{service.cancelProbe();}catch(Throwable e){main.post(()->status.setText("会话已断开，无法确认恢复状态。"));}},"probe-cancel").start();
    }
    private void releaseService(){
        Shizuku.UserServiceArgs a=args;args=null;bound=false;runningService=null;
        if(a!=null)try{Shizuku.unbindUserService(a,connection,true);}catch(Throwable ignored){}
    }
    private void complete(String data){
        if(destroyed){releaseService();return;}
        busy=false;rawReport=data;
        try{
            JSONObject j=new JSONObject(data);
            String verdict=j.optString("verdict","UNKNOWN");
            String human=verdict.equals("LEGACY_LOCAL_DORA_PASS_UPSTREAM_UNTESTED")?"旧版 Ethernet 本地 DORA 成功；上游未测试"
                :verdict.equals("USER_STOP_REQUESTED")?"已请求停止本次会话"
                :verdict.equals("LEGACY_FLAG_UNKNOWN_NO_POSITIVE_FILTER_EVIDENCE")?"旧版测试旗标无法确认；未修改全局旗标"
                :verdict.equals("LEGACY_BASELINE_NOT_EMPTY_OR_UNOBSERVABLE")?"未确认空闲网络基线；未抢占现有资源"
                :verdict.equals("LOCAL_VIRTUAL_LINK_PASS_UPSTREAM_UNTESTED")?"本地虚拟网络双向交互成功；上游未测试"
                :verdict.equals("API29_INVENTORY_ONLY")?"Android 10：未验证受管理的旧版转发路径，仅库存"
                :verdict.equals("LEGACY_CANDIDATE_ISOLATED_FIXTURE_REQUIRED")?"旧版 Ethernet API 候选；需明确隔离条件，不改全局设置"
                :verdict.equals("NO_NAMED_VIRTUAL_INVENTORY_ONLY")?"无具名虚拟联网 API；只读检查完成"
                :verdict.equals("INVENTORY_ONLY")?"只读检查完成"
                :verdict.equals("HARNESS_ATTRIBUTION_NOT_VERIFIED")?"调用身份归属无法验证，未发起虚拟联网请求"
                :verdict.equals("VIRTUAL_TETHER_NOT_STARTED")?"系统未允许启动虚拟联网"
                :"检测结束："+verdict;
            if(j.has("owner_cleanup"))human+="；本次清理："+j.optString("owner_cleanup");
            status.setText(human);report.setText(human+"\n\n"+j.toString(2));
            android.util.Log.i("WBDRootlessProbe","RESULT uid="+j.optInt("uid",-1)+" sdk="+j.optInt("sdk",-1)+" verdict="+verdict
                +" tap="+j.optString("tap")+" virtual_tether="+j.optString("virtual_tether")+" dhcp="+j.optString("dhcp_roundtrip")
                +" removed="+j.optBoolean("tap_removed")+" attribution="+j.optBoolean("caller_attribution_matches_uid")
                +" legacy="+(j.optJSONObject("legacy")==null?"MISSING":j.optJSONObject("legacy").optString("legacy_verdict"))
                +" cleanup="+j.optString("owner_cleanup"));
        }catch(Throwable e){status.setText("检测报告格式异常");report.setText(data);}
        copy.setEnabled(true);share.setEnabled(true);releaseService();
        inspect.setEnabled(Shizuku.pingBinder());active.setEnabled(Shizuku.pingBinder());legacy.setEnabled(Shizuku.pingBinder());restore.setEnabled(false);
    }
    private void finishFailure(String message){
        if(destroyed)return;busy=false;status.setText(message);report.setText(message);
        android.util.Log.w("WBDRootlessProbe","FAILED "+message);
        releaseService();boolean ready=false;try{ready=Shizuku.pingBinder();}catch(Throwable ignored){}
        inspect.setEnabled(ready);active.setEnabled(ready);
    }
    @Override protected void onDestroy(){
        destroyed=true;Shizuku.removeBinderReceivedListener(received);Shizuku.removeBinderDeadListener(dead);Shizuku.removeRequestPermissionResultListener(permission);
        if(busy&&runningService!=null){try{runningService.cancelProbe();}catch(Throwable ignored){}}
        else releaseService();worker.shutdown();super.onDestroy();
    }
}
