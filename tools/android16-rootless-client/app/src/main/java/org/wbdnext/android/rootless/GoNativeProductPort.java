package org.wbdnext.android.rootless;
import java.io.File;
import java.util.Arrays;
import org.wbdnext.android.AndroidInnerTunOwner;

/** Actual combined Go c-shared bridge, linked to the single original engine DSO. */
public final class GoNativeProductPort implements NativeProductPort {
    static {System.loadLibrary("wbd_engine");System.loadLibrary("wbd_go");}
    private static native long nativePrepare(Callback cb,AndroidInnerTunOwner owner,byte[] peer,byte[] sni,byte[] user,byte[] password,byte[] route,byte[] ca,String installation,int peerPort,int localPort,int outerMtu);
    private static native int nativeSubmit(long ticket,int fd,String tap,String kind);
    private static native void nativeCancel(long ticket);
    private static native int nativeAbort(long ticket);
    @Override public Prepared prepare(RootlessProfile p,File install,AndroidInnerTunOwner owner,Observer observer)throws Exception{
        Callback cb=new Callback(observer);byte[] password=p.passwordCopy(),route=p.routeKeyCopy(),ca=p.caPemCopy();
        long handle;
        try{handle=nativePrepare(cb,owner,p.numericPeer.getBytes(java.nio.charset.StandardCharsets.UTF_8),p.sni.getBytes(java.nio.charset.StandardCharsets.UTF_8),p.user.getBytes(java.nio.charset.StandardCharsets.UTF_8),password,route,ca,install.getAbsolutePath(),p.port,p.localPort,p.outerMtu);}
        finally{Arrays.fill(password,(byte)0);Arrays.fill(route,(byte)0);Arrays.fill(ca,(byte)0);}
        if(handle<=0)throw new IllegalStateException("actual native registration refused");
        return new NativePrepared(handle);
    }
    private static boolean bit(int mask,int n){return (mask&(1<<n))!=0;}
    private static TerminalReceipt terminal(long t,int m){return new TerminalReceipt(t,bit(m,0),bit(m,1),bit(m,2),bit(m,3),bit(m,4),bit(m,5),bit(m,6),bit(m,7),bit(m,8),bit(m,9));}
    private static final class Callback {
        final Observer observer;Callback(Observer o){observer=o;}
        // Invoked by actual native worker/receipt, not Java startup logic.
        public void onAuth(long t,String lease,String iface,int mtu){observer.authenticated(new AuthReceipt(t,lease,iface,mtu));}
        public void onReady(long t,int mask){observer.ready(new ReadyReceipt(t,bit(mask,0),bit(mask,1),bit(mask,2)));}
        public void onTerminal(long t,int mask){observer.terminal(terminal(t,mask));}
    }
    private static final class NativePrepared implements Prepared {
        final long t;boolean submitted,aborted;
        NativePrepared(long id){t=id;}
        public long ticket(){return t;}
        public synchronized void submitOwnedOuterFd(int fd,String name,String kind){
            if(submitted||aborted)throw new IllegalStateException("native session already submitted");
            submitted=true;int rc=nativeSubmit(t,fd,name,kind);
            if(rc!=0)throw new IllegalStateException("native submit rejected; owner result unconfirmed");
        }
        public void requestStop(){nativeCancel(t);}
        public synchronized TerminalReceipt abortBeforeSubmission(){
            if(submitted||aborted)return terminal(t,1<<2);
            aborted=true;return terminal(t,nativeAbort(t));
        }
    }
}
