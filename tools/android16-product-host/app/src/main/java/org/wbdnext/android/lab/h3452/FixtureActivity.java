package org.wbdnext.android.lab.h3452;
import android.app.Activity;
import android.content.*;
import android.content.pm.PackageManager;
import android.net.VpnService;
import android.os.*;
import android.util.Log;
import android.widget.*;
import java.io.InputStream;
import rikka.shizuku.Shizuku;

/** Independent ordinary release fixture shell. Product implementation is not in this Activity. */
public final class FixtureActivity extends Activity {
    private static final int IMPORT=34521,SHIZUKU=34522,VPN=34523;
    private static FixtureProfile profile;
    private TextView status;private Button importButton,startButton,stopButton;
    private boolean awaitingStart;
    private final Handler main=new Handler(Looper.getMainLooper());
    private final Shizuku.OnRequestPermissionResultListener grant=(request,result)->main.post(()->{
        if(request!=SHIZUKU||!awaitingStart)return;
        if(result!=PackageManager.PERMISSION_GRANTED){awaitingStart=false;refresh();return;}
        continueVpnConsent();
    });
    private final Runnable refreshTask=new Runnable(){public void run(){refresh();main.postDelayed(this,500);}};
    @Override public void onCreate(Bundle state){
        super.onCreate(state);LinearLayout l=new LinearLayout(this);l.setOrientation(LinearLayout.VERTICAL);
        l.setPadding(20,20,20,20);status=new TextView(this);l.addView(status);
        importButton=new Button(this);importButton.setText("Import fixture profile");importButton.setAllCaps(false);l.addView(importButton);
        startButton=new Button(this);startButton.setText("Start private Normal Off");startButton.setAllCaps(false);l.addView(startButton);
        stopButton=new Button(this);stopButton.setText("Stop session");stopButton.setAllCaps(false);l.addView(stopButton);
        importButton.setOnClickListener(v->{if(FixtureVpnService.isOwned()||awaitingStart)return;
            Intent i=new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("application/json").addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
            startActivityForResult(i,IMPORT);});
        startButton.setOnClickListener(v->begin());
        stopButton.setOnClickListener(v->FixtureVpnService.stopCurrent());
        setContentView(l);Shizuku.addRequestPermissionResultListener(grant);refresh();
    }
    private boolean qualifiedFixture(){
        return Build.VERSION.SDK_INT==36&&"user".equals(Build.TYPE)&&Build.FINGERPRINT.contains("google/sdk_gphone")
            &&android.os.Process.myUid()>=10000;
    }
    private void refresh(){
        if(status==null)return;
        boolean owned=FixtureVpnService.isOwned();
        String nativeState=FixtureVpnService.status();
        status.setText(owned?nativeState:awaitingStart?"Waiting for actual user consent":profile==null?"No ephemeral fixture profile":"Fixture profile imported");
        importButton.setEnabled(!owned&&!awaitingStart);startButton.setEnabled(!owned&&!awaitingStart&&profile!=null&&qualifiedFixture());
        stopButton.setEnabled(owned);
    }
    private void begin(){
        if(awaitingStart||FixtureVpnService.isOwned()||profile==null||!qualifiedFixture())return;
        awaitingStart=true;refresh();
        try{
            if(!Shizuku.pingBinder()||Shizuku.isPreV11()||Shizuku.getUid()!=2000){awaitingStart=false;status.setText("Actual unrooted Shizuku required");return;}
            if(Shizuku.checkSelfPermission()==PackageManager.PERMISSION_GRANTED)continueVpnConsent();
            else Shizuku.requestPermission(SHIZUKU);
        }catch(Throwable t){awaitingStart=false;status.setText("Shizuku authorization not available");}
    }
    private void continueVpnConsent(){
        try{
            if(!Shizuku.pingBinder()||Shizuku.getUid()!=2000||Shizuku.checkSelfPermission()!=PackageManager.PERMISSION_GRANTED){awaitingStart=false;return;}
            Log.i("H3452Host","H3452_SHIZUKU_CONSENT_GRANTED uid=2000");
            Intent i=VpnService.prepare(this);
            if(i!=null)startActivityForResult(i,VPN);else startAuthorizedService();
        }catch(Throwable t){awaitingStart=false;status.setText("VPN consent unavailable");}
    }
    private void startAuthorizedService(){
        if(VpnService.prepare(this)!=null||!Shizuku.pingBinder()||Shizuku.getUid()!=2000||Shizuku.checkSelfPermission()!=PackageManager.PERMISSION_GRANTED){awaitingStart=false;return;}
        Log.i("H3452Host","H3452_VPN_CONSENT_GRANTED");
        FixtureProfile p=profile;
        if(p==null||!FixtureVpnService.offerProfile(p)){awaitingStart=false;return;}
        profile=null;awaitingStart=false;
        try{startForegroundService(new Intent(this,FixtureVpnService.class).setAction(FixtureVpnService.START));}
        catch(Throwable t){FixtureVpnService.cancelPending();status.setText("Foreground start failed");}
        refresh();
    }
    @Override protected void onActivityResult(int request,int result,Intent data){
        super.onActivityResult(request,result,data);
        if(request==IMPORT&&result==RESULT_OK&&data!=null&&data.getData()!=null&&!FixtureVpnService.isOwned()){
            try(InputStream in=getContentResolver().openInputStream(data.getData())){
                if(in==null)throw new IllegalStateException("no file");
                FixtureProfile next=FixtureProfile.readSelected(in);if(profile!=null)profile.close();profile=next;
                Log.i("H3452Host","H3452_PROFILE_IMPORTED id="+profile.id);
            }catch(Exception e){status.setText("Fixture profile rejected");}
        }else if(request==VPN){if(result==RESULT_OK&&awaitingStart)startAuthorizedService();else awaitingStart=false;}
        refresh();
    }
    @Override public void onResume(){super.onResume();main.post(refreshTask);}
    @Override public void onPause(){main.removeCallbacks(refreshTask);super.onPause();}
    @Override public void onDestroy(){Shizuku.removeRequestPermissionResultListener(grant);main.removeCallbacks(refreshTask);super.onDestroy();}
}
