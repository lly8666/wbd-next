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
    private static final String PKG="org.wbdnext.rootlessprobe.fdboundary";
    private final Handler main=new Handler(Looper.getMainLooper());
    private final ExecutorService worker=Executors.newSingleThreadExecutor();
    private TextView status,report;
    private Button inspect,active,copy,share,open,tun;
    private boolean busy,pendingActive,bound,destroyed,pendingTun;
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
            final IProbeService service=IProbeService.Stub.asInterface(binder);
            worker.execute(()->{
                try{String result=pendingTun?runTun(service):pendingActive?runBoundary(service):service.runProbe(false);main.post(()->complete(result));}
                catch(Throwable e){main.post(()->finishFailure("检测服务调用失败："+e));}
            });
        }
        @Override public void onServiceDisconnected(ComponentName name){
            bound=false;if(busy&&!destroyed)finishFailure("检测服务断开");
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
        TextView sub=new TextView(this);sub.setText("H3431 · Rust virtual LAN cold→steady 私有 AVD 诊断");sub.setTextSize(14);sub.setPadding(0,dp(6),0,dp(12));layout.addView(sub);
        status=new TextView(this);status.setTextSize(16);status.setPadding(0,dp(8),0,dp(8));layout.addView(status);
        open=button("打开 Shizuku");open.setOnClickListener(v->{
            Intent it=getPackageManager().getLaunchIntentForPackage("moe.shizuku.privileged.api");
            if(it!=null)startActivity(it);else status.setText("请先安装并通过无线调试启动官方 Shizuku。");
        });layout.addView(open);
        inspect=button("只读检查");inspect.setOnClickListener(v->begin(false));layout.addView(inspect);
        active=button("实际检测");active.setOnClickListener(v->new AlertDialog.Builder(this).setTitle("实际检测")
            .setMessage("会创建临时虚拟网络，仅在测试模拟器发送本地 DHCP / ARP 和私有 runner UDP 测试包，检测结束后清理。请先确保没有正在使用的热点或网络共享。")
            .setNegativeButton("取消",null).setPositiveButton("开始检测",(d,w)->begin(true)).show());layout.addView(active);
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
        busy=true;pendingActive=mode;pendingTun=reverse;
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
                .daemon(false).processNameSuffix("diagnostic").version(3431).debuggable(false);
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
        j.put("scope","SHELL_TO_APP_ORIGINAL_GO_TLS_REAL_HOST_PRIVATE_ONLY");
        String token=getIntent().getStringExtra("runner_nonce");
        if(!Build.FINGERPRINT.contains("google/sdk_gphone")||token==null||!token.matches("[0-9a-f]{32}")){
            j.put("verdict","AVD_PRIVATE_RUNNER_ONLY");return j.toString();
        }
        boolean control=false;
        android.net.ConnectivityManager cm=(android.net.ConnectivityManager)getSystemService(CONNECTIVITY_SERVICE);
        long controlUntil=android.os.SystemClock.elapsedRealtime()+30000;
        int attempts=0;
        while(!control&&android.os.SystemClock.elapsedRealtime()<controlUntil){
            android.net.Network active=cm.getActiveNetwork();
            android.net.LinkProperties lp=active==null?null:cm.getLinkProperties(active);
            android.net.NetworkCapabilities caps=active==null?null:cm.getNetworkCapabilities(active);
            boolean wlan=lp!=null&&"wlan0".equals(lp.getInterfaceName())&&caps!=null&&caps.hasTransport(android.net.NetworkCapabilities.TRANSPORT_WIFI);
            boolean expectedAddress=false;
            if(lp!=null)for(android.net.LinkAddress addr:lp.getLinkAddresses())if("10.248.79.3".equals(addr.getAddress().getHostAddress()))expectedAddress=true;
            j.put("control_active_network",active==null?"none":active.toString());
            j.put("control_active_interface",lp==null?"none":lp.getInterfaceName());
            j.put("control_active_wifi",wlan);j.put("control_active_expected_address",expectedAddress);
            if(wlan&&expectedAddress){
                attempts++;
                // Fresh ordinary App default socket, no route/Network override.
                try(java.net.DatagramSocket s=new java.net.DatagramSocket()){
                    s.setSoTimeout(1500);s.connect(java.net.InetAddress.getByAddress(new byte[]{10,(byte)248,79,2}),34320);
                    byte[] msg=("control/"+token).getBytes(java.nio.charset.StandardCharsets.US_ASCII);
                    byte[] expectedReply=("reply/control/"+token).getBytes(java.nio.charset.StandardCharsets.US_ASCII);
                    s.send(new java.net.DatagramPacket(msg,msg.length));
                    try{byte[] b=new byte[256];java.net.DatagramPacket packet=new java.net.DatagramPacket(b,b.length);s.receive(packet);
                        control=java.util.Arrays.equals(expectedReply,java.util.Arrays.copyOf(b,packet.getLength()));
                    }catch(java.net.SocketTimeoutException ignored){}
                }catch(java.io.IOException e){j.put("control_socket_error",e.getClass().getSimpleName());}
            }
            if(!control)android.os.SystemClock.sleep(500);
        }
        j.put("control_attempts",attempts);
        j.put("runner_control_before",control);
        if(!control){j.put("verdict","PRIVATE_RUNNER_CONTROL_FAILED");return j.toString();}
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
            String expected=new JSONObject(svc.tapInfo()).getString("tap_name");
            NativeTap.load(); // resolve the library before transferring ownership
            byte[] seed=new byte[10];new java.security.SecureRandom().nextBytes(seed);
            int owned=fd.detachFd();fd=null;
            // No Java-side packet I/O. Rust owns the transferred fd on entry, even on attach failure.
            JSONObject nativeReport=new JSONObject(NativeTap.run(owned,expected.getBytes(java.nio.charset.StandardCharsets.UTF_8),seed,token.getBytes(java.nio.charset.StandardCharsets.US_ASCII),getIntent().getBooleanExtra("h3443_gate",true)));
            j.put("native",nativeReport);
            j.put("app_fd_close",nativeReport.optBoolean("owned_fd_closed")?"OK":"UNCONFIRMED");
            j.put("app_dhcp",nativeReport.optBoolean("lease_acquired")?"PASS_DORA":"NOT_OBSERVED");
        }catch(Throwable t){j.put("app_error",t.toString());}
        finally{
            if(fd!=null)try{fd.close();j.put("app_fd_close","OK");}catch(Throwable t){j.put("app_fd_close",t.toString());}
            j.put("tap_setup",new JSONObject(svc.tapInfo()));
            j.put("tap_cleanup",new JSONObject(svc.closeTap()));
        }
        j.put("verdict",j.optBoolean("binder_fd_received")&&j.optJSONObject("native")!=null&&j.getJSONObject("native").optBoolean("pass")&&j.getJSONObject("native").optBoolean("real_tls_admitted")&&j.getJSONObject("native").optBoolean("owned_fd_closed")&&j.getJSONObject("tap_cleanup").optBoolean("tap_removed")?"H3443_PRIVATE_REAL_COLD_TLS_PASS":"H3443_PRIVATE_REAL_COLD_TLS_NOT_PASSED");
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
        busy=false;rawReport=data;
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
            android.util.Log.i("WBDRootlessProbe","H3443_JSON="+j.toString());
            android.util.Log.i("WBDRootlessProbe","RESULT uid="+j.optInt("uid",-1)+" sdk="+j.optInt("sdk",-1)+" verdict="+verdict
                +" tap="+j.optString("tap")+" virtual_tether="+j.optString("virtual_tether")+" dhcp="+j.optString("dhcp_roundtrip")
                +" removed="+j.optBoolean("tap_removed")+" attribution="+j.optBoolean("caller_attribution_matches_uid"));
        }catch(Throwable e){status.setText("检测报告格式异常");report.setText(data);}
        copy.setEnabled(true);share.setEnabled(true);releaseService();
        inspect.setEnabled(Shizuku.pingBinder());active.setEnabled(Shizuku.pingBinder());tun.setEnabled(Shizuku.pingBinder());
    }
    private void finishFailure(String message){
        if(destroyed)return;busy=false;status.setText(message);report.setText(message);
        android.util.Log.w("WBDRootlessProbe","FAILED "+message);
        releaseService();boolean ready=false;try{ready=Shizuku.pingBinder();}catch(Throwable ignored){}
        inspect.setEnabled(ready);active.setEnabled(ready);tun.setEnabled(ready);
    }
    @Override protected void onDestroy(){
        destroyed=true;Shizuku.removeBinderReceivedListener(received);Shizuku.removeBinderDeadListener(dead);Shizuku.removeRequestPermissionResultListener(permission);
        releaseService();worker.shutdown();super.onDestroy();
    }
}
