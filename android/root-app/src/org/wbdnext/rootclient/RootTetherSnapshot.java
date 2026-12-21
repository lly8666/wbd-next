package org.wbdnext.rootclient;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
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
    private static final String TETHER_STATE_CHANGED="android.net.conn.TETHER_STATE_CHANGED";
    private RootTetherScope watcher;
    private Context broadcastContext;
    private BroadcastReceiver broadcastWake;
    private List<RootTetherScope> observed=Collections.emptyList();
    private String upstream="";
    private boolean enabled,fullCone;
    private final RootTetherScope compatibility;
    private java.util.Set<String> reportedNames;
    private int hardwareStatus=-1;
    private boolean closed;
    private String last;
    RootTetherSnapshot(File directory,String generation,boolean enabled,boolean fullCone,RootTetherScope compatibility) {
        this.enabled=enabled;this.fullCone=fullCone;
        this.compatibility=compatibility;
        if(!generation.matches("[a-f0-9]{32}"))throw new IllegalArgumentException("invalid sharing generation");
        path=new File(directory,"wbd-tether-"+generation+".state");
        store=new AtomicFile(path);
    }
    String path(){return path.getAbsolutePath();}
    synchronized boolean watch(Context c,String upstream,Runnable error)throws Exception{
        this.upstream=upstream;
        publish();
        try{
            watcher=RootTetherScope.watch(c,(scopes,offload,names)->{
                try{update(scopes,offload,names);}
                catch(Exception unable){error.run();}
            });
            return true;
        }catch(Exception noCallback){
            // Keep the user's enabled snapshot alive for the native verifier.
            // The system broadcast is only a wake: never trust its extras as
            // Wi-Fi/USB membership, offload state, or permission to route.
            BroadcastReceiver wake=new BroadcastReceiver(){
                @Override public void onReceive(Context context,Intent intent){
                    if(intent==null||!TETHER_STATE_CHANGED.equals(intent.getAction()))return;
                    try{wakeRoot();}
                    catch(Exception unable){error.run();}
                }
            };
            try{
                c.registerReceiver(wake,new IntentFilter(TETHER_STATE_CHANGED),Context.RECEIVER_EXPORTED);
                broadcastContext=c;
                broadcastWake=wake;
            }catch(RuntimeException noBroadcast){
                // An authoritative native dump and route-netlink wakes remain.
            }
            return false;
        }
    }
    private synchronized void wakeRoot()throws Exception{
        if(!closed&&enabled)publish(true);
    }
    private synchronized void update(List<RootTetherScope> scopes,int offload,java.util.Set<String> names)throws Exception{
        if(closed)return;
        observed=scopes;
        reportedNames=names;
        hardwareStatus=offload;
        publish();
    }
    synchronized void setEnabled(boolean value)throws Exception{
        if(closed||enabled==value)return;
        boolean prior=enabled;
        enabled=value;
        try{publish();}
        catch(Exception failure){enabled=prior;throw failure;}
    }
    synchronized void setFullCone(boolean value)throws Exception{
        if(closed||fullCone==value)return;
        boolean prior=fullCone;
        fullCone=value;
        try{publish();}
        catch(Exception failure){fullCone=prior;throw failure;}
    }
    private void publish()throws Exception{publish(false);}
    private void publish(boolean force)throws Exception{
        StringBuilder out=new StringBuilder("v4 "+android.os.Process.myUid()+" "+(enabled?"1":"0")+" "+hardwareStatus+" "+(enabled&&fullCone?"1":"0")+"\n");
        int count=0;
        // The old manual method pinned a verified live interface at START.
        // Include that same exact scope as a seed before the Service's first
        // callback, then retain it only while Android still reports it.
        boolean usedCompatibility=false;
        if(enabled&&compatibility!=null&&!compatibility.iface.equals(upstream)&&
            (reportedNames==null||reportedNames.contains(compatibility.iface))&&
            compatibility.same(RootTetherScope.read(compatibility.iface))){
            appendScope(out,compatibility.asCompatibility());
            usedCompatibility=true;
            count++;
        }
        if(enabled)for(RootTetherScope scope:observed){
            if(!scope.wifiOrUsb()||scope.iface.equals(upstream)||
                (usedCompatibility&&compatibility.iface.equals(scope.iface)))continue;
            if(++count>4)break;
            appendScope(out,scope);
        }
        String next=out.toString();
        if(!force&&next.equals(last))return;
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
    private static void appendScope(StringBuilder out,RootTetherScope scope){
        out.append(scope.iface).append(' ').append(scope.index).append(' ')
            .append(scope.subnet).append(' ').append(scope.type).append('\n');
    }
    @Override public synchronized void close(){
        closed=true;
        if(watcher!=null){watcher.close();watcher=null;}
        if(broadcastWake!=null){
            try{broadcastContext.unregisterReceiver(broadcastWake);}catch(RuntimeException ignored){}
            broadcastWake=null;
            broadcastContext=null;
        }
        store.delete();
    }
}
