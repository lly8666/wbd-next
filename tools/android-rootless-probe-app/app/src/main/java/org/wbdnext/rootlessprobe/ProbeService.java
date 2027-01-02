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
    @Override public String readTun(ParcelFileDescriptor fd, byte[] nonce){
        org.json.JSONObject j=new org.json.JSONObject();
        try {
            j.put("uid",Process.myUid());j.put("fd_received",fd!=null&&fd.getFileDescriptor().valid());
            if(Process.myUid()!=2000||fd==null||nonce==null||nonce.length!=16)throw new IllegalStateException("invalid diagnostic");
            j.put("fstat_mode",android.system.Os.fstat(fd.getFileDescriptor()).st_mode);
            byte[] bytes=new byte[4096];android.system.StructPollfd p=new android.system.StructPollfd();
            p.fd=fd.getFileDescriptor();p.events=(short)android.system.OsConstants.POLLIN;
            long end=System.nanoTime()+TimeUnit.SECONDS.toNanos(8);boolean matched=false;
            while(System.nanoTime()<end){
                p.revents=0;
                if(android.system.Os.poll(new android.system.StructPollfd[]{p},400)<=0)continue;
                if((p.revents&android.system.OsConstants.POLLIN)==0)continue;
                int n=android.system.Os.read(fd.getFileDescriptor(),bytes,0,bytes.length);
                if(n<28+nonce.length||(bytes[0]&0xf0)!=0x40||(bytes[9]&255)!=17)continue;
                int off=(bytes[0]&15)*4;
                if(off<20||n<off+8+nonce.length)continue;
                if((bytes[16]&255)!=192||bytes[17]!=0||bytes[18]!=2||bytes[19]!=2)continue;
                int dst=((bytes[off+2]&255)<<8)|(bytes[off+3]&255);
                if(dst!=3421)continue;
                if(java.util.Arrays.equals(nonce,java.util.Arrays.copyOfRange(bytes,off+8,off+8+nonce.length))){
                    matched=true;j.put("packet_bytes",n);break;
                }
            }
            j.put("shell_matched_app_udp",matched);
        }catch(Throwable t){try{j.put("error",t.toString());}catch(Exception ignored){}}
        finally{if(fd!=null)try{fd.close();j.put("shell_fd_close","OK");}catch(Throwable t){try{j.put("shell_fd_close",t.toString());}catch(Exception ignored){}}}
        return j.toString();
    }
    @Override public void destroy(){
        closeTap();
        worker.shutdown();
        new Thread(() -> {
            try{worker.awaitTermination(75,TimeUnit.SECONDS);}catch(InterruptedException ignored){}
            System.exit(0);
        },"probe-destroy").start();
    }
}
