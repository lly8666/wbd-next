package org.wbdnext.android.outer;
import android.os.RemoteException;
import java.io.IOException;

/** Ordinary app-side handle. Native has sole data FD ownership after detach. */
public final class OuterCarrierAppOwner {
    private final IOuterCarrierControl control;
    private final OuterCarrierLease lease;
    private boolean detached,stopped;
    public OuterCarrierAppOwner(IOuterCarrierControl control)throws RemoteException{
        this.control=control;this.lease=control.acquireOuterCarrier();
    }
    public OuterCarrierLease lease(){return lease;}
    public synchronized int detachForNative(){
        if(stopped||detached||lease==null)throw new IllegalStateException("carrier not available");
        int fd=lease.detachForNative();detached=true;return fd;
    }
    /** Host calls after its original workers join and native confirms data FD drain. */
    public synchronized String stopAfterNativeDrain(boolean nativeFdClosed)throws RemoteException,IOException{
        if(stopped)return "{\"verdict\":\"ALREADY_STOPPED\"}";
        if(lease==null||lease.sessionId==null){stopped=true;return lease==null?"{}":lease.controlState;}
        if((detached||lease.wasDetached())&&!nativeFdClosed)return "{\"verdict\":\"NATIVE_DRAIN_UNCONFIRMED_NO_STOP_REQUEST\"}";
        if(!detached&&!lease.wasDetached())lease.close();
        String result=control.stopOuterCarrier(lease.sessionId);
        try{String state=new org.json.JSONObject(result).optString("owner_cleanup");
            stopped="PASS".equals(state)||"NOT_NEEDED".equals(state);
        }catch(org.json.JSONException ignored){/* no terminal claim without actual cleanup report */}
        return result;
    }
}
