package org.wbdnext.fullvpn;
import android.app.Activity;import android.content.Intent;import android.os.Bundle;import android.os.Build;import android.util.Log;
public final class StopActivity extends Activity {
    @Override public void onCreate(Bundle s){
        super.onCreate(s);
        if(Build.VERSION.SDK_INT==30&&Build.FINGERPRINT.toLowerCase(java.util.Locale.ROOT).contains("google/sdk_gcar_")&&"user".equals(Build.TYPE)){
            boolean requested=LabVpn.requestOwnStop();Log.i("H3451VPN","STOP_ACTIVITY_CALL "+requested);
        }
        finish();
    }
}