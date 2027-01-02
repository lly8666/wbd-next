package org.wbdnext.android.outer;
import android.content.Context;
import android.os.Build;
import android.os.ParcelFileDescriptor;
import android.os.Process;
import org.json.*;
import java.util.UUID;
import java.util.concurrent.atomic.AtomicBoolean;

/** One control plane owner. No data-plane worker, no network reset, no alternate permission path. */
public final class OuterCarrierController {
    private static final class Owned {
        final String id=UUID.randomUUID().toString();final int caller;final CarrierSession carrier;
        Owned(int uid,CarrierSession c){caller=uid;carrier=c;}
    }
    private Owned owned;
    private boolean unresolved;
    private String last="{}";
    private static JSONObject error(String verdict,String detail){
        JSONObject j=new JSONObject();try{j.put("verdict",verdict);j.put("detail",detail);}catch(Exception ignored){}return j;
    }
    public synchronized String inspectOuterCarrier(int callerUid){
        try{
            if(owned!=null){
                if(owned.caller!=callerUid)return error("OTHER_OWNER_NOT_TOUCHED","active session belongs to another caller").toString();
                return owned.carrier.status().toString();
            }
            if(unresolved)return last;
            JSONObject j=new JSONObject();j.put("sdk",Build.VERSION.SDK_INT);j.put("shell_uid",Process.myUid());j.put("shell_packet_io",false);
            if(Process.myUid()!=2000){j.put("verdict","NOT_NONROOT_SHELL");return j.toString();}
            if(Build.VERSION.SDK_INT<=29){j.put("verdict","NO_VERIFIED_MANAGED_OUTER_CARRIER_API29");return j.toString();}
            OuterCarrierInventory inventory=new OuterCarrierInventory();Context ctx=inventory.shellContext();
            if(!OuterCarrierInventory.ownAttribution(ctx)){j.put("verdict","SHELL_ATTRIBUTION_NOT_VERIFIED");return j.toString();}
            JSONObject p=OuterCarrierInventory.permissions(ctx);j.put("permissions",p);
            if(!OuterCarrierInventory.authorized(p)){j.put("verdict","REQUIRED_PERMISSION_UNAVAILABLE");return j.toString();}
            JSONObject v=OuterCarrierInventory.namedVirtual(ctx);j.put("virtual",v);
            if("AVAILABLE".equals(v.optString("named_virtual"))){j.put("candidate","VIRTUAL_7");j.put("verdict","INVENTORY_ONLY");return j.toString();}
            if(Build.VERSION.SDK_INT<=35){
                JSONObject l=inventory.legacyInventory(ctx,p);j.put("legacy",l);
                if(l.optBoolean("legacy_candidate"))j.put("candidate","ETHERNET_5");
            }
            j.put("verdict",j.has("candidate")?"INVENTORY_ONLY":"NO_VERIFIED_OUTER_CARRIER_API");
            return j.toString();
        }catch(Throwable t){return error("INVENTORY_ERROR",t.toString()).toString();}
    }
    public synchronized OuterCarrierLease acquireOuterCarrier(int callerUid){
        if(owned!=null)return new OuterCarrierLease(null,null,null,error("CARRIER_ALREADY_OWNED","stop the current owner before reacquiring").toString(),null);
        if(unresolved)return new OuterCarrierLease(null,null,null,last,null);
        CarrierSession session=null;Owned candidate=null;
        try{
            JSONObject cap=new JSONObject(inspectOuterCarrier(callerUid));
            String selected=cap.optString("candidate");
            if("VIRTUAL_7".equals(selected))session=new VirtualCarrierSession();
            else if("ETHERNET_5".equals(selected))session=new LegacyCarrierSession(new AtomicBoolean());
            else{last=cap.toString();return new OuterCarrierLease(null,null,null,last,null);}
            candidate=new Owned(callerUid,session);
            session.open(); // normal OS authorization and scoped acquisition; no fallback on failure
            JSONObject state=session.status();state.put("session_id",candidate.id);state.put("requester_uid",callerUid);
            ParcelFileDescriptor transfer=session.duplicateForApp();
            owned=candidate;last=state.toString();
            return new OuterCarrierLease(candidate.id,session.name(),session.kind(),last,transfer);
        }catch(Throwable t){
            JSONObject report=session==null?new JSONObject():session.status();
            try{report.put("acquire_error",t.toString());if(!report.has("verdict")||"OUTER_CARRIER_READY".equals(report.optString("verdict")))report.put("verdict","OUTER_CARRIER_ACQUIRE_FAILED");}catch(Exception ignored){}
            if(session!=null){
                report=session.close();
                if("INCOMPLETE_OR_UNCONFIRMED".equals(report.optString("owner_cleanup"))&&candidate!=null){
                    owned=candidate;unresolved=true;
                    try{report.put("session_id",candidate.id);report.put("requester_uid",callerUid);}catch(Exception ignored){}
                    last=report.toString();
                    return new OuterCarrierLease(candidate.id,session.name(),session.kind(),last,null);
                }
            }
            last=report.toString();
            return new OuterCarrierLease(null,null,null,last,null);
        }
    }
    public synchronized String stopOuterCarrier(String id,int callerUid){
        if(owned==null||id==null||!id.equals(owned.id)||owned.caller!=callerUid)
            return error("OWNER_NOT_VERIFIED_NO_RESET","No matching live session; no system change").toString();
        return closeOwned(false);
    }
    private String closeOwned(boolean serviceDestroyed){
        Owned current=owned;if(current==null)return error("NO_LIVE_OWNER","no recovery attempted").toString();
        JSONObject cleanup=current.carrier.close();
        try{cleanup.put("session_id",current.id);cleanup.put("requester_uid",current.caller);cleanup.put("service_destroyed",serviceDestroyed);}
        catch(Exception ignored){}
        String state=cleanup.optString("owner_cleanup");
        boolean complete="PASS".equals(state)||"NOT_NEEDED".equals(state);
        unresolved=!complete;
        last=cleanup.toString();if(complete)owned=null;return last;
    }
    /** Exceptional service destruction: try only its recorded live session. No general recovery. */
    public synchronized String destroyOwned(){return owned==null?last:closeOwned(true);}
}
