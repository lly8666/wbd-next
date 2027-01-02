package org.wbdnext.android.outer;
import android.os.Build;
import android.os.Process;
import android.os.ParcelFileDescriptor;
import org.json.JSONObject;
import java.lang.reflect.Field;
import java.net.NetworkInterface;

/** Isolated test-only injection into our own Java field, never Android permissions or policies. */
public final class RetryFixture {
    static Field field(Object o,String name)throws Exception{
        Field f=o.getClass().getDeclaredField(name);f.setAccessible(true);return f;
    }
    public static void main(String[] args)throws Exception{
        int sdk=Build.VERSION.SDK_INT,uid=Process.myUid();
        if(uid!=2000||!"user".equals(Build.TYPE)||!(sdk==33&&Build.FINGERPRINT.contains("google/sdk_google_atv_")||sdk==36&&Build.FINGERPRINT.contains("google/sdk_gphone")))
            throw new IllegalStateException("isolated stock fixture only");
        JSONObject j=new JSONObject();j.put("sdk",sdk);j.put("uid",uid);j.put("fingerprint",Build.FINGERPRINT);
        OuterCarrierController owner=new OuterCarrierController();
        IOuterCarrierControl inProcess=new IOuterCarrierControl.Stub(){
            public OuterCarrierLease acquireOuterCarrier(){return owner.acquireOuterCarrier(uid);}
            public String inspectOuterCarrier(){return owner.inspectOuterCarrier(uid);}
            public String stopOuterCarrier(String id){return owner.stopOuterCarrier(id,uid);}
            public void destroy(){owner.destroyOwned();}
        };
        OuterCarrierAppOwner app=new OuterCarrierAppOwner(inProcess);OuterCarrierLease lease=app.lease();
        j.put("setup",new JSONObject(lease.controlState));j.put("kind",lease.kind);j.put("name",lease.interfaceName);
        if(!lease.hasData())throw new IllegalStateException(j.toString());
        try(ParcelFileDescriptor d=ParcelFileDescriptor.adoptFd(app.detachForNative())){if(!d.getFileDescriptor().valid())throw new IllegalStateException("bad data FD");}
        Object owned=field(owner,"owned").get(owner);Object carrier=field(owned,"carrier").get(owned);
        Field fault=field(carrier,sdk==33?"include":"stop");Object real=fault.get(carrier);
        try{
            fault.set(carrier,null); // fail only our invocation, not the actual Android method/service
            JSONObject first=new JSONObject(app.stopAfterNativeDrain(true));j.put("first",first);
            j.put("live_session_retained",field(owner,"owned").get(owner)==owned);
            j.put("session_id_matches",lease.sessionId.equals(first.optString("session_id")));
            j.put("wrong_uid",new JSONObject(owner.stopOuterCarrier(lease.sessionId,uid+1)));
            j.put("wrong_id",new JSONObject(owner.stopOuterCarrier("other",uid)));
            j.put("reacquire_blocked",new JSONObject(owner.acquireOuterCarrier(uid).controlState));
            j.put("tap_present_after_first",NetworkInterface.getByName(lease.interfaceName)!=null);
            j.put("injection_stage",sdk==33?"FLAG_RESTORE_INVOCATION":"VIRTUAL_STOP_INVOCATION");
        }finally{
            fault.set(carrier,real);
            JSONObject second=new JSONObject(app.stopAfterNativeDrain(true));j.put("second",second);
            if(!"PASS".equals(second.optString("owner_cleanup")))owner.destroyOwned();
        }
        j.put("app_third",new JSONObject(app.stopAfterNativeDrain(true)));
        j.put("owner_after",field(owner,"owned").get(owner)==null);
        j.put("tap_removed",NetworkInterface.getByName(lease.interfaceName)==null);
        // A second fresh owned session is a normal service destroy control; no injected fault.
        OuterCarrierAppOwner normal=new OuterCarrierAppOwner(inProcess);OuterCarrierLease normalLease=normal.lease();
        if(!normalLease.hasData())throw new IllegalStateException(normalLease.controlState);
        try(ParcelFileDescriptor data=ParcelFileDescriptor.adoptFd(normal.detachForNative())){if(!data.getFileDescriptor().valid())throw new IllegalStateException("bad normal FD");}
        j.put("normal_destroy",new JSONObject(owner.destroyOwned()));
        j.put("normal_destroy_tap_removed",NetworkInterface.getByName(normalLease.interfaceName)==null);
        j.put("normal_destroy_owner_gone",field(owner,"owned").get(owner)==null);
        if(sdk==36){
            // Simulate a successful owned system Stop whose reply was lost before the controller recorded it.
            OuterCarrierAppOwner lost=new OuterCarrierAppOwner(inProcess);OuterCarrierLease lostLease=lost.lease();
            if(!lostLease.hasData())throw new IllegalStateException(lostLease.controlState);
            try(ParcelFileDescriptor data=ParcelFileDescriptor.adoptFd(lost.detachForNative())){if(!data.getFileDescriptor().valid())throw new IllegalStateException("bad lost-reply FD");}
            Object lostOwned=field(owner,"owned").get(owner);Object lostCarrier=field(lostOwned,"carrier").get(lostOwned);
            java.lang.reflect.Method activeMethod=lostCarrier.getClass().getDeclaredMethod("active");activeMethod.setAccessible(true);
            java.util.Set<String> current=(java.util.Set<String>)activeMethod.invoke(lostCarrier);
            if(!current.equals(java.util.Collections.singleton(lostLease.interfaceName)))throw new IllegalStateException("owned downstream not verified");
            Field stopField=field(lostCarrier,"stop");java.lang.reflect.Method actualStop=(java.lang.reflect.Method)stopField.get(lostCarrier);
            actualStop.invoke(field(lostCarrier,"tether").get(lostCarrier),7);
            long deadline=System.nanoTime()+java.util.concurrent.TimeUnit.SECONDS.toNanos(12);
            while(System.nanoTime()<deadline){
                current=(java.util.Set<String>)activeMethod.invoke(lostCarrier);
                if(current.isEmpty()&&OuterCarrierInventory.sharingIdle(current))break;
                Thread.sleep(150);
            }
            if(!current.isEmpty()||!OuterCarrierInventory.sharingIdle(current))throw new IllegalStateException("prior owned stop not confirmed");
            try{
                stopField.set(lostCarrier,null); // no second system call is needed or possible.
                j.put("lost_reply_recovery",new JSONObject(lost.stopAfterNativeDrain(true)));
            }finally{stopField.set(lostCarrier,actualStop);owner.destroyOwned();}
        }
        j.put("scope","IN_PROCESS_AIDL_STUB_ACTUAL_STOCK_SHELL_CARRIER_NO_PACKET_IO");
        System.out.println("H3453_JSON="+j);System.out.flush();System.exit(0);
    }
}
