package org.wbdnext.vpncallbackprobe;
import android.app.Activity;
import android.content.Intent;
import android.net.VpnService;
import android.os.Bundle;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.TextView;
import android.util.Log;
public final class ProbeActivity extends Activity{
 private int mode;
 @Override public void onCreate(Bundle b){
  super.onCreate(b);mode=getIntent().getIntExtra("mode",1);
  LinearLayout l=new LinearLayout(this);l.setOrientation(LinearLayout.VERTICAL);l.setPadding(32,300,32,32);
  TextView t=new TextView(this);t.setText("H3436 local VPN callback fixture only");l.addView(t);
  Button start=new Button(this);start.setText("Start local fixture");l.addView(start);
  start.setAllCaps(false);start.setOnClickListener(v->{Log.i("H3436","CLICK_START");Intent grant=VpnService.prepare(this);if(grant!=null)startActivityForResult(grant,3436);else launch();});
  Button stop=new Button(this);stop.setText("Stop local fixture");l.addView(stop);
  stop.setOnClickListener(v->{ProbeVpnService x=ProbeVpnService.owner;if(x!=null)x.shutdown("UI_STOP");});
  setContentView(l);
 }
 @Override protected void onActivityResult(int r,int c,Intent d){super.onActivityResult(r,c,d);if(r==3436&&c==RESULT_OK)launch();}
 private void launch(){Log.i("H3436","USER_CONSENT_OK mode="+mode);startService(new Intent(this,ProbeVpnService.class).putExtra("mode",mode));}
}
