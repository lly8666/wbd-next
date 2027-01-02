package org.wbdnext.productabiprobe;

import android.app.Activity;
import android.os.Bundle;
import android.os.Build;
import android.os.Process;
import android.system.Os;
import android.system.OsConstants;
import android.util.Log;
import android.widget.TextView;
import android.content.pm.ApplicationInfo;
import java.nio.file.Files;
import java.nio.file.Paths;
import java.nio.charset.StandardCharsets;

public final class ProbeActivity extends Activity {
    static native String nativeBuild();
    static native int nativeUID();
    static native boolean nativeEngineLoaded();
    private static final String TAG = "WBDProductABI";
    static String readLocal(String path)throws Exception{
        return new String(Files.readAllBytes(Paths.get(path)),StandardCharsets.UTF_8);
    }
    static void require(boolean check,String message){
        if(!check) throw new IllegalStateException(message);
    }
    @Override public void onCreate(Bundle b){
        super.onCreate(b);
        TextView status=new TextView(this);
        setContentView(status);
        new Thread(()->{
            try {
                require((getApplicationInfo().flags&ApplicationInfo.FLAG_DEBUGGABLE)==0,"debuggable");
                require(Build.TYPE.equals("user"),"not user system");
                int uid=Process.myUid();
                require(uid>=10000&&uid<20000,"not ordinary app");
                System.loadLibrary("wbd_engine");
                System.loadLibrary("wbd_go");
                System.loadLibrary("wbd_product_probe");
                require(nativeUID()==uid,"JNI UID mismatch");
                String build=nativeBuild();
                require(build!=null&&build.equals("uid="+uid+" go=go1.23.12 entry=github.com/lly8666/wobuzhidao/internal/v4productcli.RunAndroidRootClient"),"unexpected marker "+build);
                require(nativeEngineLoaded(),"engine symbols not loaded");
                String context=readLocal("/proc/self/attr/current").trim();
                String proc=readLocal("/proc/self/status");
                require(context.startsWith("u:r:untrusted_app"),"SELinux "+context);
                require(proc.matches("(?s).*CapEff:\\s*0000000000000000[\\r\\n].*"),"effective caps");
                require(proc.matches("(?s).*CapPrm:\\s*0000000000000000[\\r\\n].*"),"permitted caps");
                String result="H3422B_PASS "+build+" jni_uid="+uid+" engine_symbols=true debug=false capeff=0 capprm=0 selinux="+context+" abi="+Build.SUPPORTED_ABIS[0]+" page_size="+Os.sysconf(OsConstants._SC_PAGESIZE)+" source="+getApplicationInfo().sourceDir;
                Log.i(TAG,result);
                runOnUiThread(()->status.setText(result));
            } catch(Throwable t){
                Log.e(TAG,"H3422B_FAIL",t);
                runOnUiThread(()->status.setText("H3422B_FAIL "+t));
            }
        },"product-abi").start();
    }
}
