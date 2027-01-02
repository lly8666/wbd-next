package org.wbdnext.vpncoexistence;
import android.app.Activity;import android.content.Intent;import android.os.Bundle;import android.os.Build;import android.util.Log;
public final class StopActivity extends Activity {
    @Override public void onCreate(Bundle s){
        super.onCreate(s);
        if(Build.VERSION.SDK_INT==36&&Build.FINGERPRINT.contains("google/sdk_gphone")&&"user".equals(Build.TYPE)){
            boolean requested=stopService(new Intent(this,LabVpn.class));Log.i("H3420VPN","STOP_ACTIVITY_CALL "+requested);
        }
        finish();
    }
}