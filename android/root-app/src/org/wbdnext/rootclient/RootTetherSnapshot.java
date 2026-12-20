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
    private final RootTetherScope only;
    private boolean closed;
    private String last;
    RootTetherSnapshot(File directory,String generation,RootTetherScope only) {
        this.only=only;
        if(!generation.matches("[a-f0-9]{32}"))throw new IllegalArgumentException("invalid sharing generation");
        path=new File(directory,"wbd-tether-"+generation+".state");
        store=new AtomicFile(path);
    }
    String path(){return path.getAbsolutePath();}
    synchronized void watch(Context c,String upstream,Runnable error)throws Exception{
        publish(Collections.emptyList(),upstream);
        watcher=RootTetherScope.watch(c,scopes->{
            try{publish(scopes,upstream);}
            catch(Exception unable){error.run();}
        });
    }
    private synchronized void publish(List<RootTetherScope> scopes,String upstream)throws Exception{
        if(closed)return;
        StringBuilder out=new StringBuilder("v1 "+android.os.Process.myUid()+"\n");
        int count=0;
        for(RootTetherScope scope:scopes){
            if(!scope.wifiOrUsb()||scope.iface.equals(upstream)||(only!=null&&!only.same(scope)))continue;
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
