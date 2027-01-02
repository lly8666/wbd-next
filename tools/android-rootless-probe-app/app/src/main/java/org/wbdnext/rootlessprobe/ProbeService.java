package org.wbdnext.rootlessprobe;

import android.content.Context;
import android.os.Process;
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
    @Override public void destroy(){
        worker.shutdown();
        new Thread(() -> {
            try{worker.awaitTermination(75,TimeUnit.SECONDS);}catch(InterruptedException ignored){}
            System.exit(0);
        },"probe-destroy").start();
    }
}
