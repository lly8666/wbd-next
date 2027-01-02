package org.wbdnext.fullvpnclient;
import android.app.Activity;import android.os.Bundle;
public final class ClientStopActivity extends Activity {
    @Override public void onCreate(Bundle state){super.onCreate(state);ClientActivity.stopOwned();finish();}
}