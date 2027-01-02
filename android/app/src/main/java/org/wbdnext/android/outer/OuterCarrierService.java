package org.wbdnext.android.outer;
import android.content.Context;
import android.os.Binder;
import android.os.Process;

/** Constructed only by a normally authorized Shizuku UserService binding. Not exported as app Service. */
public final class OuterCarrierService extends IOuterCarrierControl.Stub {
    private final OuterCarrierController owner=new OuterCarrierController();
    public OuterCarrierService(){}
    public OuterCarrierService(Context ignored){}
    @Override public OuterCarrierLease acquireOuterCarrier(){return owner.acquireOuterCarrier(Binder.getCallingUid());}
    @Override public String inspectOuterCarrier(){return owner.inspectOuterCarrier(Binder.getCallingUid());}
    @Override public String stopOuterCarrier(String id){return owner.stopOuterCarrier(id,Binder.getCallingUid());}
    @Override public void destroy(){
        owner.destroyOwned();
        if(Process.myUid()==2000)System.exit(0);
    }
}
