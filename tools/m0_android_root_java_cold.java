package org.wbdnext.rootclient;

import android.app.Activity;
import android.app.Instrumentation;
import android.net.ConnectivityManager;
import android.net.LinkAddress;
import android.net.LinkProperties;
import android.net.Network;
import android.net.NetworkCapabilities;
import android.os.Bundle;
import android.os.Process;
import android.os.SystemClock;
import java.net.Inet6Address;
import java.net.InetAddress;
import java.net.NetworkInterface;
import java.net.UnknownHostException;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;

/** Compiled beside the actual product PhysicalNetwork class in an ordinary test APK. */
public final class m0_android_root_java_cold extends Instrumentation {
    private static final String PEER4="10.248.79.2";
    private static final String CLIENT4="10.248.79.3";
    private static final String PEER6="fd42:b0d:79::2";
    private static final byte[] PREFIX={(byte)0xfd,0x42,0x0b,0x0d,0,0x79,0,0};
    private Bundle args;

    @Override public void onCreate(Bundle input) {
        args=input;
        super.onCreate(input);
        start();
    }

    private static void need(boolean b) {
        if(!b)throw new AssertionError("owned pre-Root contract");
    }

    private static boolean equalLiteral(String a,String b) throws Exception {
        // Never accidentally send a DNS query while checking a numeric result.
        need((ServerAddress.isIPv4Literal(a)||ServerAddress.isIPv6Literal(a))&&
             (ServerAddress.isIPv4Literal(b)||ServerAddress.isIPv6Literal(b)));
        return Arrays.equals(InetAddress.getByName(a).getAddress(),InetAddress.getByName(b).getAddress());
    }

    private static boolean isOwnedGlobal6(InetAddress a) {
        return a instanceof Inet6Address && !a.isLinkLocalAddress() && !a.isAnyLocalAddress()
            && !a.isLoopbackAddress() && !a.isMulticastAddress() &&
            Arrays.equals(PREFIX,Arrays.copyOf(a.getAddress(),PREFIX.length));
    }

    private PhysicalNetwork authorizedNetwork(ConnectivityManager cm,Bundle out) throws Exception {
        long until=SystemClock.elapsedRealtime()+14000;
        while(SystemClock.elapsedRealtime()<until) {
            for(PhysicalNetwork candidate:PhysicalNetwork.available(getTargetContext())) {
                if(!candidate.wifi||candidate.clat||!candidate.nativeIPv4||!CLIENT4.equals(candidate.address))continue;
                NetworkInterface nic=NetworkInterface.getByName(candidate.interfaceName);
                if(nic==null||!nic.isUp()||nic.getIndex()!=candidate.ifindex)continue;
                for(Network net:cm.getAllNetworks()) {
                    if(net.getNetworkHandle()!=candidate.handle)continue;
                    NetworkCapabilities caps=cm.getNetworkCapabilities(net);
                    LinkProperties lp=cm.getLinkProperties(net);
                    if(caps==null||lp==null||!caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI)||
                        !candidate.interfaceName.equals(lp.getInterfaceName())||
                        !lp.getDnsServers().contains(InetAddress.getByName(PEER4)))continue;
                    out.putString("cold_java_owned_wifi_dhcp","true");
                    ArrayList<String> sources=new ArrayList<>();
                    for(LinkAddress la:lp.getLinkAddresses()) {
                        InetAddress v=la.getAddress();
                        if(isOwnedGlobal6(v)&&Collections.list(nic.getInetAddresses()).contains(v))
                            sources.add(v.getHostAddress());
                    }
                    if(!sources.isEmpty()) {
                        // Kept only in the private runner log, used to verify resolver packet sources.
                        out.putString("cold_java_v6_sources",String.join(",",sources));
                        out.putString("cold_java_v6_linkproperties_kernel","true");
                        need(candidate.nativeIPv6);
                        need(PhysicalNetwork.exact(getTargetContext(),candidate.handle,candidate.interfaceName,
                                candidate.ifindex,candidate.mtu,candidate.address)!=null);
                        return candidate;
                    }
                }
            }
            SystemClock.sleep(250);
        }
        throw new IllegalStateException("owned stock Wi-Fi address or DNS did not become ready");
    }

    private static boolean actualOwnedSource(ConnectivityManager cm,PhysicalNetwork selected,String source) throws Exception {
        if(!ServerAddress.isIPv6Literal(source))return false;
        InetAddress source6=InetAddress.getByName(source);
        if(!isOwnedGlobal6(source6))return false;
        NetworkInterface iface=NetworkInterface.getByName(selected.interfaceName);
        if(iface==null || !Collections.list(iface.getInetAddresses()).contains(source6))return false;
        for(Network n:cm.getAllNetworks()) {
            if(n.getNetworkHandle()!=selected.handle)continue;
            LinkProperties lp=cm.getLinkProperties(n);
            if(lp==null||!selected.interfaceName.equals(lp.getInterfaceName()))return false;
            for(LinkAddress address:lp.getLinkAddresses())
                if(Arrays.equals(address.getAddress().getAddress(),source6.getAddress()))return true;
        }
        return false;
    }

    @Override public void onStart() {
        Bundle out=new Bundle();
        String stage="ORDINARY_UID";
        try {
            final int uid=Process.myUid();
            need(uid>=10000&&uid==getTargetContext().getApplicationInfo().uid);
            out.putString("cold_java_ordinary_uid","true");
            final String token=args.getString("nonce","");
            need(token.matches("[0-9a-f]{16}"));
            final String suffix="."+token+".m0.test";
            ConnectivityManager cm=getTargetContext().getSystemService(ConnectivityManager.class);
            need(cm!=null);
            stage="REAL_SELECTED_WIFI_DHCP_AND_IPV6";
            PhysicalNetwork picked=authorizedNetwork(cm,out);
            stage="IPV4_LITERAL";
            String literal4=PhysicalNetwork.coldPeer(getTargetContext(),picked,PEER4,false);
            need(PEER4.equals(literal4));
            String source4=PhysicalNetwork.selectedSource(getTargetContext(),picked,literal4);
            need(CLIENT4.equals(source4)&&CLIENT4.equals(PhysicalNetwork.nativeLocalSource(source4,literal4)));
            out.putString("cold_java_literal4","PASS");
            stage="IPV6_LITERAL";
            String literal6=PhysicalNetwork.coldPeer(getTargetContext(),picked,PEER6,false);
            need(equalLiteral(literal6,PEER6));
            String source6=PhysicalNetwork.selectedSource(getTargetContext(),picked,literal6);
            need(actualOwnedSource(cm,picked,source6)&&PhysicalNetwork.nativeLocalSource(source6,literal6).isEmpty());
            out.putString("cold_java_literal6","PASS");
            stage="OWNED_HOSTNAME_A";
            String resolved4=PhysicalNetwork.coldPeer(getTargetContext(),picked,"a"+suffix,false);
            need(PEER4.equals(resolved4)&&CLIENT4.equals(
                PhysicalNetwork.selectedSource(getTargetContext(),picked,resolved4)));
            out.putString("cold_java_hostname4","PASS");
            stage="OWNED_HOSTNAME_AAAA";
            String resolved6=PhysicalNetwork.coldPeer(getTargetContext(),picked,"aaaa"+suffix,false);
            need(equalLiteral(resolved6,PEER6));
            String hostnameSource6=PhysicalNetwork.selectedSource(getTargetContext(),picked,resolved6);
            need(actualOwnedSource(cm,picked,hostnameSource6)&&PhysicalNetwork.nativeLocalSource(hostnameSource6,resolved6).isEmpty());
            out.putString("cold_java_hostname6","PASS");
            stage="EXPLICIT_BOOTSTRAP_DEFERS_HOSTNAME";
            String explicit="explicit"+suffix;
            String deferred=PhysicalNetwork.selectedSource(getTargetContext(),picked,explicit);
            need(deferred.isEmpty()&&PhysicalNetwork.nativeLocalSource(deferred,explicit).isEmpty());
            out.putString("cold_java_explicit_go_dns_unpinned","PASS");
            stage="IPV4_ONLY_REJECTS_AAAA";
            try {
                PhysicalNetwork.coldPeer(getTargetContext(),picked,"v4scope"+suffix,true);
                throw new AssertionError("IPv4-only unexpectedly admitted AAAA");
            } catch(PhysicalNetwork.ColdException expected) {
                need(expected.reason==PhysicalNetwork.ColdFailure.NO_COMPATIBLE_PEER);
                out.putString("cold_java_ipv4_only_aaaa","REJECTED");
            }
            stage="COMPLETE";
            out.putString("cold_java_stage",stage);
            out.putString("cold_java_result","PASS");
            finish(Activity.RESULT_OK,out);
        } catch(Exception | AssertionError rejected) {
            out.putString("cold_java_stage",stage);
            out.putString("cold_java_reason",rejected instanceof PhysicalNetwork.ColdException ?
                ((PhysicalNetwork.ColdException)rejected).reason.name() :
                rejected instanceof UnknownHostException ? "UNKNOWN_HOST" :
                rejected instanceof AssertionError ? "CONTRACT_MISMATCH" : "UNAVAILABLE");
            out.putString("cold_java_result","FAIL");
            finish(Activity.RESULT_CANCELED,out);
        }
    }
}
