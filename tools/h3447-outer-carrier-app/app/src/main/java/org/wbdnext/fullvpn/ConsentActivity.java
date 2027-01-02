package org.wbdnext.fullvpn;
import android.app.Activity;
import android.content.Intent;
import android.net.VpnService;
import android.os.Bundle;
import android.os.Build;
import android.util.Log;
import android.widget.TextView;

public final class ConsentActivity extends Activity {
    private String nonce;
    private boolean consentPending;
    private static final String TAG="H3451VPN";
    @Override public void onCreate(Bundle state){
        super.onCreate(state);
        TextView view=new TextView(this);view.setText("Isolated AVD-only VPN: own app, one private destination. User approval required.");setContentView(view);
        if(!Build.FINGERPRINT.toLowerCase(java.util.Locale.ROOT).contains("google/sdk_gcar_")||Build.VERSION.SDK_INT!=30||!"user".equals(Build.TYPE)){finish();return;}
        Intent i=getIntent();
        if("stop".equals(i.getStringExtra("command"))){stopService(new Intent(this,LabVpn.class));finish();return;}
        nonce=i.getStringExtra("nonce");
        if(state!=null){nonce=state.getString("nonce",nonce);consentPending=state.getBoolean("consentPending");}
        if(nonce==null||!nonce.matches("[0-9a-f]{32}")){finish();return;}
        if(consentPending)return;
        Intent consent=VpnService.prepare(this);
        if(consent==null){Log.w(TAG,"NO_FRESH_CONSENT_DIALOG");finish();return;}
        consentPending=true;Log.i(TAG,"CONSENT_REQUEST "+consent.getComponent());startActivityForResult(consent,42);
    }
    @Override protected void onSaveInstanceState(Bundle s){s.putString("nonce",nonce);s.putBoolean("consentPending",consentPending);super.onSaveInstanceState(s);}
    @Override protected void onActivityResult(int req,int result,Intent data){
        super.onActivityResult(req,result,data);consentPending=false;
        if(req!=42||result!=RESULT_OK){Log.w(TAG,"CONSENT_NOT_GRANTED");finish();return;}
        Log.i(TAG,"CONSENT_GRANTED");
        startForegroundService(new Intent(this,LabVpn.class).putExtra("nonce",nonce));finish();
    }
}