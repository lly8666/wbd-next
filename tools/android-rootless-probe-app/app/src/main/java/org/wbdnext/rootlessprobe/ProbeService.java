package org.wbdnext.rootlessprobe;

import android.content.Context;
import android.os.Process;
import android.os.ParcelFileDescriptor;
import java.util.concurrent.*;

public final class ProbeService extends IProbeService.Stub {
    private final ExecutorService worker=Executors.newSingleThreadExecutor();
    public ProbeService() {}
    public ProbeService(Context ignored) {}
    @Override public String runProbe(boolean active){
        if(Process.myUid()!=2000) return "{\"verdict\":\"NOT_NONROOT_SHELL\",\"uid\":"+Process.myUid()+"}";
        try {return worker.submit(() -> Probe.report(active,null).toString()).get(70,TimeUnit.SECONDS);}
        catch(Throwable t){return "{\"verdict\":\"SERVICE_PROBE_ERROR\",\"error\":"+org.json.JSONObject.quote(t.toString())+"}";}
    }
    private Probe.TapSession tap;
    @Override public ParcelFileDescriptor openTap(){
        try{return worker.submit(() -> {
            if(tap!=null)throw new IllegalStateException("session already owned");
            tap=new Probe.TapSession();
            try{return tap.open();}catch(Throwable t){tap.error(t);return null;}
        }).get(30,TimeUnit.SECONDS);}
        catch(Throwable t){throw new IllegalStateException(t);}
    }
    @Override public String tapInfo(){try{return worker.submit(() -> tap==null?"{}":tap.info()).get(5,TimeUnit.SECONDS);}catch(Throwable t){return "{}";}}
    @Override public String closeTap(){try{return worker.submit(() -> {
        if(tap==null)return "{}";
        String report=tap.close();tap=null;return report;
    }).get(20,TimeUnit.SECONDS);}catch(Throwable t){return "{\"cleanup_error\":"+org.json.JSONObject.quote(t.toString())+"}";}}
    @Override public void destroy(){
        closeTap();
        worker.shutdown();
        new Thread(() -> {
            try{worker.awaitTermination(75,TimeUnit.SECONDS);}catch(InterruptedException ignored){}
            System.exit(0);
        },"probe-destroy").start();
    }
}
