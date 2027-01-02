package org.wbdnext.android.rootless;
import android.app.Activity;
import android.content.*;
import android.content.pm.PackageManager;
import android.net.VpnService;
import android.os.*;
import android.util.Log;
import android.view.View;
import android.widget.*;
import android.text.InputType;
import java.io.InputStream;
import rikka.shizuku.Shizuku;

/** Ordinary standalone experiment. No credentials or physical owner dispatched in Intent. */
public final class RootlessActivity extends Activity {
    private static final int IMPORT=34561,SHIZUKU=34562,VPN=34563;
    private RootlessProfile profile;
    private TextView status;private Button importButton,startButton,stopButton;
    private EditText peer,sni,port,account,password,key,ca,mtu;
    private boolean awaitingStart;
    private final Handler main=new Handler(Looper.getMainLooper());
    private final Shizuku.OnRequestPermissionResultListener grant=(request,result)->main.post(()->{
        if(request!=SHIZUKU||!awaitingStart)return;
        if(result!=PackageManager.PERMISSION_GRANTED){cancel("未授权Shizuku");return;}
        continueVpnConsent();
    });
    private final Runnable refreshTask=new Runnable(){public void run(){refresh();main.postDelayed(this,500);}};
    private EditText edit(LinearLayout l,String label,int type,String preset){
        TextView t=new TextView(this);t.setText(label);l.addView(t);
        EditText e=new EditText(this);e.setInputType(type);e.setText(preset);e.setSaveEnabled(false);l.addView(e);return e;
    }
    @Override public void onCreate(Bundle state){
        super.onCreate(state);ScrollView sc=new ScrollView(this);LinearLayout l=new LinearLayout(this);l.setOrientation(LinearLayout.VERTICAL);l.setPadding(20,20,20,20);sc.addView(l);
        status=new TextView(this);l.addView(status);
        TextView notes=new TextView(this);notes.setText("独立Android 16实验：Normal Off / ChaCha / 验证TLS / 全IPv4系统VPN。需要已启动的官方非Root Shizuku。暂不支持FEC、Game、IPv6、分流、热点共享或自定义启动DNS。未预填任何服务器或凭据。");l.addView(notes);
        importButton=new Button(this);importButton.setText("Import configuration");importButton.setAllCaps(false);l.addView(importButton);
        startButton=new Button(this);startButton.setText("Connect");startButton.setAllCaps(false);l.addView(startButton);
        stopButton=new Button(this);stopButton.setText("Stop session");stopButton.setAllCaps(false);l.addView(stopButton);
        peer=edit(l,"服务器 IPv4 或域名",InputType.TYPE_CLASS_TEXT,"");
        sni=edit(l,"TLS 服务器名称 SNI（独立）",InputType.TYPE_CLASS_TEXT,"");
        port=edit(l,"端口",InputType.TYPE_CLASS_NUMBER,"443");
        account=edit(l,"账号",InputType.TYPE_CLASS_TEXT,"");
        password=edit(l,"密码",InputType.TYPE_CLASS_TEXT|InputType.TYPE_TEXT_VARIATION_PASSWORD,"");
        key=edit(l,"RouteKey（原8–32位字母数字或64位HEX）",InputType.TYPE_CLASS_TEXT|InputType.TYPE_TEXT_VARIATION_PASSWORD,"");
        ca=edit(l,"CA PEM（可选，空则系统信任）",InputType.TYPE_CLASS_TEXT|InputType.TYPE_TEXT_FLAG_MULTI_LINE,"");ca.setMinLines(3);
        mtu=edit(l,"外层IP MTU（默认1350）",InputType.TYPE_CLASS_NUMBER,"1350");
        importButton.setOnClickListener(v->{if(RootlessVpnService.isOwned()||awaitingStart)return;
            Intent i=new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("application/json").addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
            startActivityForResult(i,IMPORT);});
        startButton.setOnClickListener(v->begin());stopButton.setOnClickListener(v->RootlessVpnService.stopCurrent());
        setContentView(sc);Shizuku.addRequestPermissionResultListener(grant);refresh();
    }
    private boolean supportedScope(){return Build.VERSION.SDK_INT>=36&&android.os.Process.myUid()>=10000;}
    private String notice="";
    private void refresh(){
        if(status==null)return;
        boolean owned=RootlessVpnService.isOwned();
        String nativeState=RootlessVpnService.status();
        status.setText(owned?nativeState:awaitingStart?"等待系统真实授权":!supportedScope()?"本实验需要Android16及普通应用UID":notice.isEmpty()?nativeState:notice);
        importButton.setEnabled(!owned&&!awaitingStart);startButton.setEnabled(!owned&&!awaitingStart&&supportedScope());stopButton.setEnabled(owned);
        for(View v:new View[]{peer,sni,port,account,password,key,ca,mtu})v.setEnabled(!owned&&!awaitingStart);
    }
    private void cancel(String why){awaitingStart=false;if(profile!=null){profile.close();profile=null;}notice=why;refresh();}
    private void begin(){
        if(awaitingStart||RootlessVpnService.isOwned()||!supportedScope())return;
        try{profile=RootlessProfile.fromFields(peer.getText().toString(),sni.getText().toString(),Integer.parseInt(port.getText().toString().trim()),account.getText().toString(),password.getText().toString(),key.getText().toString(),ca.getText().toString(),Integer.parseInt(mtu.getText().toString().trim()));}
        catch(Exception e){notice="连接参数无效，请核对填入的字段";refresh();return;}
        awaitingStart=true;notice="";refresh();
        try{
            if(!Shizuku.pingBinder()||Shizuku.isPreV11()||Shizuku.getUid()!=2000){cancel("需要已正常启动的非Root Shizuku");return;}
            if(Shizuku.checkSelfPermission()==PackageManager.PERMISSION_GRANTED)continueVpnConsent();
            else Shizuku.requestPermission(SHIZUKU);
        }catch(Throwable t){cancel("Shizuku授权不可用");}
    }
    private void continueVpnConsent(){
        try{
            if(!Shizuku.pingBinder()||Shizuku.getUid()!=2000||Shizuku.checkSelfPermission()!=PackageManager.PERMISSION_GRANTED){cancel("Shizuku授权未确认");return;}
            Log.i("H3456Host","H3456_SHIZUKU_CONSENT_GRANTED uid=2000");
            Intent i=VpnService.prepare(this);
            if(i!=null)startActivityForResult(i,VPN);else startAuthorizedService();
        }catch(Throwable t){cancel("系统VPN授权不可用");}
    }
    private void startAuthorizedService(){
        if(VpnService.prepare(this)!=null||!Shizuku.pingBinder()||Shizuku.getUid()!=2000||Shizuku.checkSelfPermission()!=PackageManager.PERMISSION_GRANTED){cancel("两项真实授权未确认");return;}
        Log.i("H3456Host","H3456_VPN_CONSENT_GRANTED");
        RootlessProfile p=profile;
        if(p==null||!RootlessVpnService.offerProfile(p)){cancel("已有活动会话");return;}
        profile=null;awaitingStart=false;
        // A new connection always uses current fields. Secrets live only in
        // the current App process/profile; no Intent, backup or plaintext file.
        try{startForegroundService(new Intent(this,RootlessVpnService.class).setAction(RootlessVpnService.START));}
        catch(Throwable t){RootlessVpnService.cancelPending();notice="前台VPN服务启动失败";}
        refresh();
    }
    @Override protected void onActivityResult(int request,int result,Intent data){
        super.onActivityResult(request,result,data);
        if(request==IMPORT&&result==RESULT_OK&&data!=null&&data.getData()!=null&&!RootlessVpnService.isOwned()){
            try(InputStream in=getContentResolver().openInputStream(data.getData())){
                if(in==null)throw new IllegalStateException("no file");
                try(RootlessProfile p=RootlessProfile.readSelected(in)){
                    peer.setText(p.peer);sni.setText(p.sni);port.setText(Integer.toString(p.port));account.setText(p.user);
                    password.setText(p.passwordText());key.setText(p.routeText());ca.setText(p.caText());mtu.setText(Integer.toString(p.outerMtu));
                    Log.i("H3456Host","H3456_PROFILE_IMPORTED id="+p.id);
                }
                notice="配置已导入，仅支持本实验全IPv4 Normal Off";
            }catch(Exception e){notice="配置无效或含不支持的字段";}
        }else if(request==VPN){if(result==RESULT_OK&&awaitingStart)startAuthorizedService();else cancel("未授权VPN");}
        refresh();
    }
    @Override public void onResume(){super.onResume();main.post(refreshTask);}
    @Override public void onPause(){main.removeCallbacks(refreshTask);super.onPause();}
    @Override public void onDestroy(){Shizuku.removeRequestPermissionResultListener(grant);main.removeCallbacks(refreshTask);if(profile!=null){profile.close();profile=null;}super.onDestroy();}
}
