package org.wbdnext.rootclient;

import android.content.Context;
import android.os.Build;
import java.lang.reflect.Method;
import java.lang.reflect.Proxy;
import java.net.Inet4Address;
import java.net.InterfaceAddress;
import java.net.NetworkInterface;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Set;
import java.util.concurrent.Executor;

// Public API 36 tethering callback, reflected only to keep the existing
// SDK35 build fallback. The only calls are public register/unregister.
// Also accept the best-effort platform offload status event when the
// framework delivers it to this registered subscriber. No hidden API
// lookup, permission change or tethering mutation is performed.
final class RootTetherScope implements AutoCloseable {
    interface Listener { void changed(List<RootTetherScope> scopes,int hardwareStatus,Set<String> names); }
    final String iface,subnet;
    final int index,type;
    private Object manager,callback;
    private Method unregister;
    private int hardwareStatus=-1;
    private java.util.Map<String,Integer> reported;
    private boolean queued;
    private int rosterRevision;
    private final android.os.Handler main=new android.os.Handler(android.os.Looper.getMainLooper());
    private void deliver(Listener listener,int revision,int retry){
        if(callback==null||revision!=rosterRevision)return;
        List<RootTetherScope> scopes=new ArrayList<>();
        Set<String> names=null;
        if(reported!=null){
            names=new java.util.TreeSet<>(reported.keySet());
            for(String name:names){
                RootTetherScope found=read(name);
                if(found!=null)scopes.add(new RootTetherScope(found.iface,found.subnet,found.index,reported.get(name)));
            }
        }
        listener.changed(scopes,hardwareStatus,names);
        if(names!=null&&names.size()>scopes.size()&&retry<3)
            main.postDelayed(()->deliver(listener,revision,retry+1),280L<<retry);
    }
    private void rescan(Listener listener){
        rosterRevision++;
        if(queued)return;
        queued=true;
        main.postDelayed(()->{
            queued=false;
            deliver(listener,rosterRevision,0);
        },75L);
    }
    private RootTetherScope(String iface,String subnet,int index){
        this(iface,subnet,index,-1);
    }
    private RootTetherScope(String iface,String subnet,int index,int type){
        this.iface=iface;this.subnet=subnet;this.index=index;this.type=type;
    }
    boolean wifiOrUsb(){return type==0||type==1||type==4;}
    RootTetherScope asCompatibility(){
        return new RootTetherScope(iface,subnet,index,9);
    }

    static RootTetherScope read(String iface){
        try{
            if(iface==null||!iface.matches("[A-Za-z0-9_.-]{1,15}"))return null;
            NetworkInterface n=NetworkInterface.getByName(iface);
            if(n==null||!n.isUp()||n.isLoopback()||n.getIndex()<=0)return null;
            RootTetherScope found=null;
            for(InterfaceAddress address:n.getInterfaceAddresses()){
                if(!(address.getAddress() instanceof Inet4Address)||!address.getAddress().isSiteLocalAddress())continue;
                int bits=address.getNetworkPrefixLength();
                if(bits<8||bits>30)continue;
                if(found!=null)return null;
                found=new RootTetherScope(iface,RootDirectIPv4.connectedSubnet(address.getAddress().getHostAddress(),bits),n.getIndex());
            }
            return found;
        }catch(Exception e){return null;}
    }
    boolean same(RootTetherScope other){
        return other!=null&&iface.equals(other.iface)&&subnet.equals(other.subnet)&&index==other.index;
    }
    @Override public String toString(){return iface+" · "+subnet;}
    static boolean hasPublicObserver(){return Build.VERSION.SDK_INT>=36;}
    static RootTetherScope watch(Context c,Listener listener)throws Exception{
        if(!hasPublicObserver())throw new IllegalStateException("Public tether observer unavailable");
        Class<?> type=Class.forName("android.net.TetheringManager");
        Class<?> cb=Class.forName("android.net.TetheringManager$TetheringEventCallback");
        Class<?> downstream=Class.forName("android.net.TetheringInterface");
        Method name=downstream.getMethod("getInterface");
        Method reportedType;
        try{reportedType=downstream.getMethod("getType");}catch(ReflectiveOperationException unavailable){reportedType=null;}
        final Method typeId=reportedType;
        RootTetherScope handle=new RootTetherScope("","",0);
        handle.manager=c.getSystemService(type);
        if(handle.manager==null)throw new IllegalStateException("TetheringManager unavailable");
        handle.unregister=type.getMethod("unregisterTetheringEventCallback",cb);
        handle.callback=Proxy.newProxyInstance(cb.getClassLoader(),new Class<?>[]{cb},(proxy,method,args)->{
            switch(method.getName()){
                case "hashCode":return System.identityHashCode(proxy);
                case "equals":return proxy==args[0];
                case "toString":return "WBD tether callback";
                case "onTetheredInterfacesChanged":
                    if(handle.callback==null)return null;
                    java.util.Map<String,Integer> result=new java.util.TreeMap<>();
                    if(args==null||args.length!=1||!(args[0] instanceof Set))return null;
                    for(Object item:(Set<?>)args[0]){
                        try{
                            String iface=(String)name.invoke(item);
                            if(iface==null||!iface.matches("[A-Za-z0-9_.-]{1,15}"))continue;
                            int kind=-1;
                            try{if(typeId!=null)kind=((Integer)typeId.invoke(item)).intValue();}
                            catch(Exception ignored){} // compatibility picker can still use verified membership
                            result.put(iface,kind);
                        }catch(Exception ignored){}
                    }
                    handle.reported=result;
                    handle.rescan(listener);
                    return null;
                case "onUpstreamChanged":
                    if(handle.callback!=null)handle.rescan(listener);
                    return null;
                case "onOffloadStatusChanged":
                    if(handle.callback!=null&&args!=null&&args.length==1&&args[0] instanceof Integer){
                        int state=(Integer)args[0];
                        handle.hardwareStatus=state>=0&&state<=2?state:-1;
                        handle.rescan(listener);
                    }
                    return null;
                default:return null;
            }
        });
        try{type.getMethod("registerTetheringEventCallback",Executor.class,cb)
            .invoke(handle.manager,c.getMainExecutor(),handle.callback);}
        catch(Exception e){handle.close();throw e;}
        return handle;
    }
    @Override public void close(){
        Object old=callback;callback=null;
        if(old!=null&&manager!=null&&unregister!=null)
            try{unregister.invoke(manager,old);}catch(Exception ignored){}
    }
}
