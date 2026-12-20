package org.wbdnext.rootclient;

import android.content.Context;
import android.system.Os;
import android.util.AtomicFile;
import java.io.File;
import java.io.FileOutputStream;
import java.nio.charset.StandardCharsets;
import java.util.Collections;
import java.util.List;

// The app publishes only Android's current Wi-Fi/USB membership. It does
// not start tethering, change the selected Network or reload the carrier.
final class RootTetherSnapshot implements AutoCloseable {
    private final File path;
    private final AtomicFile store;
    private RootTetherScope watcher;
    private List<RootTetherScope> observed=Collections.emptyList();
    private String upstream="";
    private boolean enabled;
    private boolean closed;
    private String last;
    RootTetherSnapshot(File directory,String generation,boolean enabled) {
        this.enabled=enabled;
        if(!generation.matches("[a-f0-9]{32}"))throw new IllegalArgumentException("invalid sharing generation");
        path=new File(directory,"wbd-tether-"+generation+".state");
        store=new AtomicFile(path);
    }
    String path(){return path.getAbsolutePath();}
    synchronized void watch(Context c,String upstream,Runnable error)throws Exception{
        this.upstream=upstream;
        publish();
        watcher=RootTetherScope.watch(c,scopes->{
            try{update(scopes);}
            catch(Exception unable){error.run();}
        });
    }
    private synchronized void update(List<RootTetherScope> scopes)throws Exception{
        if(closed)return;
        observed=scopes;
        publish();
    }
    synchronized void setEnabled(boolean value)throws Exception{
        if(closed||enabled==value)return;
        boolean prior=enabled;
        enabled=value;
        try{publish();}
        catch(Exception failure){enabled=prior;throw failure;}
    }
    private void publish()throws Exception{
        StringBuilder out=new StringBuilder("v2 "+android.os.Process.myUid()+" "+(enabled?"1":"0")+"\n");
        int count=0;
        if(enabled)for(RootTetherScope scope:observed){
            if(!scope.wifiOrUsb()||scope.iface.equals(upstream))continue;
            if(++count>4)break;
            out.append(scope.iface).append(' ').append(scope.index).append(' ')
                .append(scope.subnet).append(' ').append(scope.type).append('\n');
        }
        String next=out.toString();
        if(next.equals(last))return;
        FileOutputStream f=store.startWrite();
        try{
            Os.fchmod(f.getFD(),0600);
            f.write(next.getBytes(StandardCharsets.US_ASCII));
            store.finishWrite(f);
            last=next;
        }catch(Exception failure){
            store.failWrite(f);throw failure;
        }
    }
    @Override public synchronized void close(){
        closed=true;
        if(watcher!=null){watcher.close();watcher=null;}
        store.delete();
    }
}
