package org.wbdnext.rootlessprobe;

import android.content.Context;
import android.os.Process;
import java.util.concurrent.*;
import java.util.concurrent.atomic.*;

public final class ProbeService extends IProbeService.Stub {
    private final ExecutorService worker=Executors.newSingleThreadExecutor();
    private final AtomicReference<AtomicBoolean> owner=new AtomicReference<>();
    private final AtomicBoolean preCancelled=new AtomicBoolean();
    public ProbeService() {}
    public ProbeService(Context ignored) {}
    private String run(boolean active,boolean legacy){
        if(Process.myUid()!=2000)return "{\"verdict\":\"NOT_NONROOT_SHELL\",\"uid\":"+Process.myUid()+"}";
        AtomicBoolean stop=new AtomicBoolean(preCancelled.getAndSet(false));
        if(!owner.compareAndSet(null,stop))return "{\"verdict\":\"PROBE_ALREADY_RUNNING\"}";
        if(preCancelled.getAndSet(false))stop.set(true);
        try {
            return worker.submit(()->{try{return (legacy?LegacySession.report(stop):Probe.report(active,null,stop)).toString();}
                finally{owner.compareAndSet(stop,null);}}).get(170,TimeUnit.SECONDS);
        }catch(Throwable t){
            stop.set(true);return "{\"verdict\":\"SERVICE_PROBE_ERROR\",\"error\":"+org.json.JSONObject.quote(t.toString())+"}";
        }
    }
    @Override public String runProbe(boolean active){return run(active,false);}
    @Override public String runLegacyProbe(){return run(true,true);}
    @Override public void cancelProbe(){AtomicBoolean stop=owner.get();if(stop!=null)stop.set(true);else preCancelled.set(true);}
    @Override public void destroy(){
        cancelProbe();worker.shutdown();
        new Thread(()->{
            try{worker.awaitTermination(175,TimeUnit.SECONDS);}catch(InterruptedException ignored){}
            System.exit(0);
        },"probe-destroy").start();
    }
}
