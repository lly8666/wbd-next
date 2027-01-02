package org.wbdnext.android.outer;
import android.os.Build;
import android.os.Process;
import android.os.ParcelFileDescriptor;
import org.json.JSONObject;

/** Control-only fixture for the exact product provider. No packet IO. */
public final class LegacyControlFixture {
    public static void main(String[] args)throws Exception{
        JSONObject j=new JSONObject();j.put("uid",Process.myUid());j.put("sdk",Build.VERSION.SDK_INT);j.put("fingerprint",Build.FINGERPRINT);
        if(Process.myUid()!=2000||Build.VERSION.SDK_INT!=33||!Build.FINGERPRINT.contains("google/sdk_google_atv_"))throw new IllegalStateException("isolated stock TV only");
        OuterCarrierController owner=new OuterCarrierController();int uid=Process.myUid();
        OuterCarrierLease lease=owner.acquireOuterCarrier(uid);
        j.put("setup",new JSONObject(lease.controlState));
        if(!lease.hasData()||!"ETHERNET_5".equals(lease.kind))throw new IllegalStateException(j.toString());
        j.put("name",lease.interfaceName);j.put("kind",lease.kind);
        int n=lease.detachForNative();
        boolean rejected=false;try{lease.detachForNative();}catch(IllegalStateException expected){rejected=true;}
        j.put("second_detach_rejected",rejected);
        j.put("wrong_owner",new JSONObject(owner.stopOuterCarrier("not-this-session",uid)));
        try(ParcelFileDescriptor data=ParcelFileDescriptor.adoptFd(n)){j.put("transfer_fd_valid",data.getFileDescriptor().valid());}
        j.put("transfer_fd_closed",true);
        j.put("cleanup",new JSONObject(owner.stopOuterCarrier(lease.sessionId,uid)));
        j.put("scope","SHELL_CONTROL_FIXTURE_ONLY_NO_PACKET_IO");
        System.out.println("H3447_LEGACY_JSON="+j);System.out.flush();System.exit(0);
    }
}
