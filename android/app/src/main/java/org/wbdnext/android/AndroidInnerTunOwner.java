package org.wbdnext.android;

import android.net.VpnService;
import android.os.ParcelFileDescriptor;
import java.io.IOException;
import java.net.Inet4Address;
import java.net.InterfaceAddress;
import java.net.NetworkInterface;
import java.util.Objects;
import java.util.regex.Pattern;

/**
 * One authorized ordinary-app VPN OS lease. The existing VpnService host owns
 * user consent, foreground notification, routing choice and native Stop.
 * Only the original authenticated native callback invokes establishForNative.
 */
public final class AndroidInnerTunOwner {
    @FunctionalInterface public interface RoutePlan {
        void apply(VpnService.Builder builder) throws Exception;
    }
    private static final Pattern LEASE=Pattern.compile("(?:[0-9]{1,3}\\.){3}[0-9]{1,3}/32");
    private final VpnService service;
    private final String session;
    private final RoutePlan route;
    private ParcelFileDescriptor owned;
    private boolean disabled;

    public AndroidInnerTunOwner(VpnService service,String session,RoutePlan route){
        this.service=Objects.requireNonNull(service);
        this.session=Objects.requireNonNull(session);
        this.route=Objects.requireNonNull(route);
    }

    /** Java retains the original PFD. Native receives only one detached dup. */
    public synchronized int establishForNative(String authenticatedLease,int mtu){
        if(disabled||owned!=null||VpnService.prepare(service)!=null)return -20;
        if(authenticatedLease==null||!LEASE.matcher(authenticatedLease).matches()||mtu<576||mtu>1500)return -21;
        try{
            String address=authenticatedLease.substring(0,authenticatedLease.length()-3);
            for(String octet:address.split("\\.")){int n=Integer.parseInt(octet);if(n<0||n>255)return -21;}
            VpnService.Builder builder=service.new Builder().setSession(session).setMtu(mtu)
                    .setBlocking(false).addAddress(address,32);
            // The explicit host route/DNS/allowed-app and underlay choice is
            // applied here; the owner neither assumes nor broadens that scope.
            route.apply(builder);
            owned=builder.establish();
            if(owned==null)return -22;
            try(ParcelFileDescriptor duplicate=ParcelFileDescriptor.dup(owned.getFileDescriptor())){
                return duplicate.detachFd();
            }
        }catch(Exception e){
            closeOwned();return -23;
        }
    }

    /**
     * Read actual OS-applied state of the FD-proven TUN name. Android denies
     * ordinary-app netlink enumeration; this uses the normal public Java API.
     * Do not return Builder inputs, and do not inspect if this owner is closed.
     */
    public synchronized String readbackForNative(String kernelName){
        if(disabled||owned==null||!owned.getFileDescriptor().valid()||kernelName==null)return null;
        try{
            NetworkInterface actual=NetworkInterface.getByName(kernelName);
            if(actual==null||actual.getIndex()<=0)return null;
            String prefix=null;
            for(InterfaceAddress address:actual.getInterfaceAddresses()){
                if(!(address.getAddress() instanceof Inet4Address))continue;
                if(prefix!=null||address.getNetworkPrefixLength()!=32)return null;
                prefix=address.getAddress().getHostAddress()+"/32";
            }
            int mtu=actual.getMTU();
            if(prefix==null||mtu<576||mtu>1500)return null;
            return prefix+" "+mtu;
        }catch(Exception e){return null;}
    }

    /** Host invokes on VpnService.onRevoke before signaling native cancellation. */
    public synchronized void disableAcquisition(){disabled=true;}
    public synchronized boolean established(){return owned!=null&&owned.getFileDescriptor().valid();}

    /** Native invokes only after original Rust/shared reader and Go FD drain. */
    public synchronized boolean closeForNative(){
        disabled=true;
        return closeOwned();
    }

    private boolean closeOwned(){
        if(owned==null)return true;
        try{owned.close();return true;}
        catch(IOException e){return false;}
        finally{owned=null;}
    }
}
