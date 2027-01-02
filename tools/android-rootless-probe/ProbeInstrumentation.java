package org.wbdnext.rootlessprobe;
import android.app.Instrumentation;
import android.app.UiAutomation;
import android.os.Bundle;
/** Separate CTS-style control: genuine app package attribution, user-authorized permission delegation. */
public final class ProbeInstrumentation extends Instrumentation {
    @Override public void onCreate(Bundle args) {super.onCreate(args);start();}
    @Override public void onStart() {
        super.onStart();
        Bundle result=new Bundle();
        UiAutomation ua=null;
        try {
            ua=getUiAutomation();
            ua.adoptShellPermissionIdentity("android.permission.MANAGE_TEST_NETWORKS",
              "android.permission.NETWORK_SETTINGS","android.permission.TETHER_PRIVILEGED");
            result.putString("WBD_ROOTLESS_PROBE_JSON",Probe.report(true,getTargetContext()).toString());
        } catch(Throwable t){result.putString("probe_error",t.toString());}
        finally{if(ua!=null)try{ua.dropShellPermissionIdentity();}catch(Throwable ignored){}}
        finish(0,result);
    }
}
