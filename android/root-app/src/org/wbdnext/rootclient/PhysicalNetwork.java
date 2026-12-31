package org.wbdnext.rootclient;

import android.content.Context;
import android.net.ConnectivityManager;
import android.net.LinkAddress;
import android.net.LinkProperties;
import android.net.IpPrefix;
import android.os.Build;
import android.system.OsConstants;
import java.net.Inet6Address;
import java.net.InterfaceAddress;
import android.net.Network;
import android.net.NetworkCapabilities;
import java.net.Inet4Address;
import java.net.NetworkInterface;
import java.net.UnknownHostException;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

// Only real ConnectivityManager Network instances: NEVER infer a netId
// from an interface name, use VpnService, or select the default after loss.
// Stateless and cold-only; native Bionic independently binds its RAW FD.
final class PhysicalNetwork {
    final long handle;
    final String interfaceName;
    final int ifindex;
    final int mtu;
    final String address;
    final String parentInterface,nat64Prefix;
    final boolean clat;
    final boolean hasInternetCapability;
    final boolean validatedByAndroid;
    final boolean wifi,cellular,nativeIPv4,nativeIPv6;
    private PhysicalNetwork(long handle,String name,int index,int mtu,String addr,
                            boolean internetCapability,boolean validated,NetworkCapabilities caps,boolean ipv6){
        this(handle,name,index,mtu,addr,internetCapability,validated,name,"",caps,ipv6);
    }
    private PhysicalNetwork(long handle,String name,int index,int mtu,String addr,
                            boolean internetCapability,boolean validated,
                            String parent,String nat64Prefix,NetworkCapabilities caps,boolean ipv6){
        this.handle=handle;this.interfaceName=name;
        this.ifindex=index;this.mtu=mtu;this.address=addr;
        this.parentInterface=parent;this.nat64Prefix=nat64Prefix;
        this.clat=!name.equals(parent);
        this.hasInternetCapability=internetCapability;
        this.validatedByAndroid=validated;
        this.wifi=caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI);
        this.cellular=caps.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR);
        this.nativeIPv4=!clat&&ServerAddress.isIPv4Literal(addr);
        this.nativeIPv6=!clat&&ipv6;
    }
    int defaultRank(String peer){
        if(peer!=null&&peer.startsWith("[")&&peer.endsWith("]"))
            peer=peer.substring(1,peer.length()-1);
        // All candidates already passed the physical transport allowlist.
        // Ethernet follows the same family checks as cellular.
        return PhysicalUnderlayPolicy.defaultRank(wifi,!wifi,nativeIPv4||clat,nativeIPv6,
            ServerAddress.isIPv4Literal(peer),ServerAddress.isIPv6Literal(peer));
    }
    String pickerLabel(boolean systemDefault){
        return linkTitle(wifi,cellular,interfaceName)+(clat?" · IPv4 转换":"")+
            (systemDefault?" · 系统默认":hasInternetCapability?"":" · 局域网");
    }
    static long defaultHandle(Context context){
        ConnectivityManager cm=context.getSystemService(ConnectivityManager.class);
        Network active=cm==null?null:cm.getActiveNetwork();
        return active==null?0:active.getNetworkHandle();
    }
    private static String linkTitle(boolean wifi,boolean cellular,String iface){
        return (wifi?"Wi-Fi":cellular?"蜂窝":"有线")+" · "+iface;
    }
    // Ask Android directly for this one Network. Displaying Android's local
    // address must not depend on a packet-capable WBD candidate being present.
    static String describeLocalAddresses(Context context,PhysicalNetwork manual){
        ConnectivityManager cm=context.getSystemService(ConnectivityManager.class);
        if(cm==null)return "";
        Network active=cm.getActiveNetwork();
        Network selected=manual==null?active:Network.fromNetworkHandle(manual.handle);
        if(selected==null)return "";
        NetworkCapabilities caps=cm.getNetworkCapabilities(selected);
        if(!physicalUnderlay(caps))return "";
        boolean internet=caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET);
        if(manual==null&&!internet)return "";
        LinkProperties link=cm.getLinkProperties(selected);
        if(link==null||link.getInterfaceName()==null||
           (manual!=null&&!manual.parentInterface.equals(link.getInterfaceName())))return "";

        ArrayList<String> v4=new ArrayList<>(),v6=new ArrayList<>();
        for(LinkAddress a:link.getLinkAddresses()){
            java.net.InetAddress ip=a.getAddress();
            int flags=a.getFlags();
            if(ip instanceof Inet4Address){
                if((flags&(OsConstants.IFA_F_TENTATIVE|OsConstants.IFA_F_DADFAILED|
                           OsConstants.IFA_F_DEPRECATED))==0&&!ip.isAnyLocalAddress()&&
                   !ip.isLoopbackAddress()&&!ip.isLinkLocalAddress())v4.add(ip.getHostAddress());
            }else{
                // Display assigned IPv6 scopes; this does NOT imply a
                // usable WBD peer source, or global Internet connectivity.
                String shown=LocalIPv6Display.label(ip,translatedIPv6(ip,link),
                    (flags&OsConstants.IFA_F_TEMPORARY)!=0,
                    (flags&OsConstants.IFA_F_DEPRECATED)!=0,
                    (flags&OsConstants.IFA_F_TENTATIVE)!=0,
                    (flags&OsConstants.IFA_F_DADFAILED)!=0);
                if(shown!=null&&!v6.contains(shown))v6.add(shown);
            }
        }
        if(manual!=null&&manual.clat)v4.add(manual.address+"（IPv4 转换）");
        String label=linkTitle(caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI),
            caps.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR),link.getInterfaceName())+
            (selected.equals(active)&&internet?" · 系统默认":internet?"":" · 局域网");
        return label+"\n本机 IPv4："+(v4.isEmpty()?"未分配":String.join("、",v4))+
            "\n本机 IPv6："+(v6.isEmpty()?"未分配":String.join("\n",v6));
    }
    // Picker identity only: a real address/MTU update must not switch a
    // manually selected Wi-Fi/Ethernet to automatic cellular. Native
    // owner exact(), same() and route checks remain deliberately stricter.
    boolean samePickerIdentity(PhysicalNetwork other){
        return other!=null&&handle==other.handle&&ifindex==other.ifindex&&
            interfaceName.equals(other.interfaceName)&&parentInterface.equals(other.parentInterface);
    }
    boolean same(PhysicalNetwork other){
        return other!=null&&handle==other.handle&&
            interfaceName.equals(other.interfaceName)&&
            ifindex==other.ifindex&&mtu==other.mtu&&
            address.equals(other.address)&&parentInterface.equals(other.parentInterface)&&
            nat64Prefix.equals(other.nat64Prefix);
    }
    // A cellular transport alone includes special-purpose links. Apply the
    // same general-purpose capability gate in the picker, Start and callbacks.
    static boolean physicalUnderlay(NetworkCapabilities caps){
        return caps!=null&&PhysicalUnderlayPolicy.accepts(
            caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI),
            caps.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR),
            caps.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET),
            caps.hasTransport(NetworkCapabilities.TRANSPORT_VPN),
            caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_RESTRICTED),
            caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET),
            caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_IMS)||
                caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_EIMS));
    }
    static List<PhysicalNetwork> available(Context context){
        ConnectivityManager cm=(ConnectivityManager)context.getSystemService(
            Context.CONNECTIVITY_SERVICE);
        if(cm==null)return Collections.emptyList();
        ArrayList<PhysicalNetwork> out=new ArrayList<>();
        for(Network network:cm.getAllNetworks()){
            try{
                NetworkCapabilities caps=cm.getNetworkCapabilities(network);
                if(!physicalUnderlay(caps)){
                    continue;
                }
                LinkProperties link=cm.getLinkProperties(network);
                if(link==null||link.getInterfaceName()==null)continue;
                String name=link.getInterfaceName();
                NetworkInterface iface=NetworkInterface.getByName(name);
                if(iface==null||iface.getIndex()<=0||!iface.isUp())continue;
                int mtu=iface.getMTU();
                if(mtu<576||mtu>65535)continue;
                String addr=null;
                for(LinkAddress a:link.getLinkAddresses()){
                    if(a.getAddress() instanceof Inet4Address){
                        String ip=a.getAddress().getHostAddress();
                        if(!a.getAddress().isAnyLocalAddress()&&
                           !a.getAddress().isLoopbackAddress()&&
                           !a.getAddress().isLinkLocalAddress()){
                            // The Network handle and actual kernel interface
                            // MUST agree on this source IP before FakeTCP SYN.
                            java.util.Enumeration<java.net.InetAddress> owned=
                                iface.getInetAddresses();
                            while(owned.hasMoreElements()){
                                if(ip.equals(owned.nextElement().getHostAddress())){
                                    addr=ip;break;
                                }
                            }
                            if(addr!=null)break;
                        }
                    }
                }
                long handle=network.getNetworkHandle();
                if(handle==0)continue;
                String ipv6=ownedIPv6(link,iface);
                if(addr==null){
                    PhysicalNetwork translated=existingClat(handle,link,caps);
                    if(translated!=null)out.add(translated);
                    addr=ipv6;
                    if(addr==null)continue;
                }
                out.add(new PhysicalNetwork(handle,name,iface.getIndex(),mtu,addr,
                    caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET),
                    caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED),caps,ipv6!=null));
            }catch(Exception ignored){
                // A disappearing Network is never a candidate.
            }
        }
        return out;
    }
    // Android 11+ exposes the selected Network's NAT64 prefix publicly.
    // AOSP ClatCoordinator creates v4-<parent>, assigns an RFC7335 /32
    // and sets the translated MTU. Never create/reconfigure CLAT here.
    private static PhysicalNetwork existingClat(long handle,LinkProperties link,
                                                NetworkCapabilities caps){
        if(Build.VERSION.SDK_INT<30||link==null||caps==null)return null;
        try{
            String parent=link.getInterfaceName();
            String name=PhysicalUnderlayPolicy.clatInterface(parent);
            IpPrefix prefix=link.getNat64Prefix();
            if(name==null||prefix==null||!(prefix.getAddress() instanceof Inet6Address))return null;
            NetworkInterface parentNIC=NetworkInterface.getByName(parent);
            if(parentNIC==null||!parentNIC.isUp())return null;
            boolean nativeIPv4=false,globalIPv6=false;
            for(LinkAddress address:link.getLinkAddresses()){
                java.net.InetAddress ip=address.getAddress();
                if(ip instanceof Inet4Address&&!ip.isAnyLocalAddress()&&!ip.isLoopbackAddress()&&!ip.isLinkLocalAddress())
                    nativeIPv4=true;
                if(ip instanceof Inet6Address&&!ip.isAnyLocalAddress()&&!ip.isLoopbackAddress()&&
                   !ip.isLinkLocalAddress()&&!ip.isMulticastAddress()){
                    java.util.Enumeration<java.net.InetAddress> local=parentNIC.getInetAddresses();
                    while(local.hasMoreElements())if(ip.equals(local.nextElement())){globalIPv6=true;break;}
                }
            }
            NetworkInterface translated=NetworkInterface.getByName(name);
            if(translated==null||!translated.isUp()||translated.getIndex()<=0||
               translated.getMTU()<576||translated.getMTU()>65535)return null;
            String chosen=null;
            for(InterfaceAddress address:translated.getInterfaceAddresses()){
                if(!(address.getAddress() instanceof Inet4Address))continue;
                String candidate=address.getAddress().getHostAddress();
                if(!PhysicalUnderlayPolicy.useClat(nativeIPv4,globalIPv6,prefix.getPrefixLength(),
                    parent,name,candidate,address.getNetworkPrefixLength()))continue;
                if(chosen!=null)return null;
                chosen=candidate;
            }
            if(chosen==null)return null;
            return new PhysicalNetwork(handle,name,translated.getIndex(),translated.getMTU(),chosen,
                caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET),
                caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED),parent,prefix.toString(),caps,false);
        }catch(Exception ignored){return null;}
    }
    private boolean matchesClat(LinkProperties link){
        if(Build.VERSION.SDK_INT<30||link==null||!parentInterface.equals(link.getInterfaceName()))return false;
        try{
            IpPrefix prefix=link.getNat64Prefix();
            if(prefix==null||!nat64Prefix.equals(prefix.toString()))return false;
            NetworkInterface parent=NetworkInterface.getByName(parentInterface);
            NetworkInterface translated=NetworkInterface.getByName(interfaceName);
            if(parent==null||!parent.isUp()||translated==null||!translated.isUp()||
               translated.getIndex()!=ifindex||translated.getMTU()!=mtu)return false;
            boolean nativeIPv4=false,globalIPv6=false;
            for(LinkAddress a:link.getLinkAddresses()){
                java.net.InetAddress ip=a.getAddress();
                if(ip instanceof Inet4Address&&!ip.isAnyLocalAddress()&&!ip.isLoopbackAddress()&&!ip.isLinkLocalAddress())nativeIPv4=true;
                if(ip instanceof Inet6Address&&!ip.isAnyLocalAddress()&&!ip.isLoopbackAddress()&&!ip.isLinkLocalAddress()&&!ip.isMulticastAddress()){
                    java.util.Enumeration<java.net.InetAddress> local=parent.getInetAddresses();
                    while(local.hasMoreElements())if(ip.equals(local.nextElement())){globalIPv6=true;break;}
                }
            }
            for(InterfaceAddress a:translated.getInterfaceAddresses()){
                if(address.equals(a.getAddress().getHostAddress())&&
                   PhysicalUnderlayPolicy.useClat(nativeIPv4,globalIPv6,prefix.getPrefixLength(),
                       parentInterface,interfaceName,address,a.getNetworkPrefixLength()))return true;
            }
            return false;
        }catch(Exception e){return false;}
    }
    /**
     * B28: one pre-Root, off-UI resolution of a WBD server hostname.
     * For a non-VALIDATED local LAN, use Android's DNS bound to the EXACT
     * selected Network rather than original-Go's fixed public 223.5.5.5
     * bootstrap, which may be unreachable. This only obtains peer IPv4;
     * original Go still emits the real SYN and standard TLS/Admission.
     * It does NOT capture any ordinary Android app/netd DNS traffic.
     */
    // B36: only this actual ConnectivityManager.Network LinkProperties,
    // never the OS process-default resolver or a guessed interface DNS.
    // B38: read one selected physical IPv4 LinkAddress prefix, on demand
    // at START only. No default Network, global route or packet callback.
    static String selectedConnectedIPv4Subnet(Context context,PhysicalNetwork chosen){
        ConnectivityManager cm=(ConnectivityManager)context.getSystemService(
            Context.CONNECTIVITY_SERVICE);
        if(cm==null||chosen==null)
            throw new IllegalArgumentException("没有选定的实体Network");
        for(Network network:cm.getAllNetworks()){
            if(network.getNetworkHandle()!=chosen.handle)continue;
            LinkProperties link=cm.getLinkProperties(network);
            if(!chosen.matchesLinkProperties(link))
                throw new IllegalArgumentException("实体Network子网已改变");
            // A CLAT /32 represents the translator itself, not an on-link
            // IPv4 LAN. Do not synthesize a direct route for 192.0.0.x.
            if(chosen.clat||!ServerAddress.isIPv4Literal(chosen.address))return "";
            for(LinkAddress address:link.getLinkAddresses()){
                if(address.getAddress() instanceof Inet4Address&&
                   chosen.address.equals(address.getAddress().getHostAddress()))
                    return RootDirectIPv4.connectedSubnet(chosen.address,
                        address.getPrefixLength());
            }
            throw new IllegalArgumentException("选定Network没有可信IPv4本地前缀");
        }
        throw new IllegalArgumentException("选定Network已断开");
    }
    static String selectedDNSIPv4(Context context,PhysicalNetwork chosen){
        ConnectivityManager cm=(ConnectivityManager)context.getSystemService(
            Context.CONNECTIVITY_SERVICE);
        if(cm==null||chosen==null)
            throw new IllegalArgumentException("没有所选Android Network");
        for(Network network:cm.getAllNetworks()){
            if(network.getNetworkHandle()!=chosen.handle)continue;
            LinkProperties link=cm.getLinkProperties(network);
            if(!chosen.matchesLinkProperties(link))
                throw new IllegalArgumentException("读取DNS时选中Network已变化");
            return RootPhysicalDNSUpstream.firstSelectedIPv4(link.getDnsServers());
        }
        throw new IllegalArgumentException("所选Network已断开");
    }
    // The same Network's IPv4 DNS list also covers ordinary stock tethering
    // that starts after WBD, without choosing a new DNS server.
    static String selectedStockDNSIPv4(Context context,PhysicalNetwork chosen){
        if(chosen==null||chosen.clat)return "";
        try{
            ConnectivityManager cm=context.getSystemService(ConnectivityManager.class);
            if(cm==null)return "";
            for(Network n:cm.getAllNetworks()){
                if(n.getNetworkHandle()!=chosen.handle)continue;
                LinkProperties lp=cm.getLinkProperties(n);
                if(!chosen.matchesLinkProperties(lp))return "";
                java.util.LinkedHashSet<String> dns=new java.util.LinkedHashSet<>();
                for(java.net.InetAddress a:lp.getDnsServers()){
                    if(!(a instanceof Inet4Address))continue;
                    try{dns.add(RootPhysicalDNSUpstream.canonical(a.getHostAddress()));}
                    catch(IllegalArgumentException ignored){continue;}
                    if(dns.size()==4)break;
                }
                return String.join(",",dns);
            }
        }catch(RuntimeException unavailable){return "";}
        return "";
    }
    // Refuse to advertise managed DNS for a selected network whose Android
    // resolver is configured for encrypted Private DNS. Do not change it.
    static boolean plainDNSAvailable(Context ctx,PhysicalNetwork selected){
        ConnectivityManager cm=ctx.getSystemService(ConnectivityManager.class);
        if(cm==null||selected==null)return false;
        try{
            String mode=android.provider.Settings.Global.getString(ctx.getContentResolver(),"private_dns_mode");
            if(RootSystemLocalDNS.unsetMode(mode))
                mode=android.provider.Settings.Global.getString(ctx.getContentResolver(),"private_dns_default_mode");
            for(Network n:cm.getAllNetworks()){
                if(n.getNetworkHandle()!=selected.handle)continue;
                LinkProperties lp=cm.getLinkProperties(n);
                return lp!=null&&selected.matchesLinkProperties(lp)&&
                    RootSystemLocalDNS.allowsPlain(mode,lp.isPrivateDnsActive(),lp.getPrivateDnsServerName());
            }
        }catch(RuntimeException unavailable){return false;}
        return false;
    }
    static String selectedSystemLocalDNS(Context context,PhysicalNetwork chosen){
        if(chosen==null||chosen.clat||!chosen.nativeIPv4||Build.VERSION.SDK_INT<28)return "";
        try{
            String mode=android.provider.Settings.Global.getString(
                context.getContentResolver(),"private_dns_mode");
            if(RootSystemLocalDNS.unsetMode(mode))mode=android.provider.Settings.Global.getString(
                context.getContentResolver(),"private_dns_default_mode");
            ConnectivityManager cm=context.getSystemService(ConnectivityManager.class);
            if(cm==null)return "";
            for(Network network:cm.getAllNetworks()){
                if(network.getNetworkHandle()!=chosen.handle)continue;
                LinkProperties link=cm.getLinkProperties(network);
                if(link==null||!chosen.matchesLinkProperties(link))return "";
                if(!RootSystemLocalDNS.allowsPlain(mode,link.isPrivateDnsActive(),link.getPrivateDnsServerName()))
                    return "";
                LinkAddress local=null;
                for(LinkAddress a:link.getLinkAddresses()){
                    if(a.getAddress() instanceof Inet4Address&&a.getPrefixLength()>0&&
                        chosen.address.equals(a.getAddress().getHostAddress())){
                        local=a;
                        break;
                    }
                }
                if(local==null)return "";
                java.util.ArrayList<java.net.InetAddress> candidates=new java.util.ArrayList<>();
                for(java.net.InetAddress resolver:link.getDnsServers()){
                    if(!RootSystemLocalDNS.sameIPv4Prefix(local.getAddress(),resolver,local.getPrefixLength()))continue;
                    android.net.RouteInfo best=null;
                    boolean ambiguous=false;
                    for(android.net.RouteInfo route:link.getRoutes()){
                        if(!route.getDestination().contains(resolver))continue;
                        int bits=route.getDestination().getPrefixLength();
                        if(best==null||bits>best.getDestination().getPrefixLength()){
                            best=route;ambiguous=false;
                        }else if(bits==best.getDestination().getPrefixLength()&&!route.equals(best)){
                            ambiguous=true;
                        }
                    }
                    if(best!=null&&!ambiguous&&RootSystemLocalDNS.onLinkGateway(best.getGateway())&&
                        best.getDestination().getPrefixLength()>0&&
                        chosen.interfaceName.equals(best.getInterface()))
                        candidates.add(resolver);
                }
                return RootSystemLocalDNS.canonicalCandidates(candidates);
            }
        }catch(Exception unavailable){
            // Missing metadata must not introduce a plain DNS route.
        }
        return "";
    }
    enum ColdFailure {
        NETWORK_CHANGED("所选网络已变化，请重新选择网络 / The selected network changed. Select it again."),
        DNS_RESOLUTION_FAILED("所选网络未能解析服务器域名，请核对域名或启动 DNS / The selected network could not resolve the server name. Check the hostname or startup DNS."),
        NO_COMPATIBLE_PEER("所选网络没有可用的服务器地址，请核对域名或切换网络 / No compatible server address was found. Check the hostname or select another network."),
        IPV4_SOURCE_UNAVAILABLE("所选网络没有可用的 IPv4 地址，请切换网络 / Select a network with an IPv4 address."),
        IPV6_SOURCE_UNAVAILABLE("所选网络没有可用的原生 IPv6 地址，请切换到支持 IPv6 的网络 / Select a network with a usable native IPv6 address."),
        IPV6_CLAT_ONLY("所选项是 IPv4 转换接口。连接 IPv6 服务器请选择原生网络 / Select the native network, not its IPv4 translation interface."),
        IPV6_DESTINATION_UNSUPPORTED("请使用服务器的原生 IPv6 地址或域名 / Use the server's native IPv6 address or hostname.");
        final String notice;
        ColdFailure(String notice){this.notice=notice;}
    }
    static final class ColdException extends UnknownHostException {
        final ColdFailure reason;
        ColdException(ColdFailure reason){super(reason.name());this.reason=reason;}
    }
    static String coldPeer(Context context,PhysicalNetwork selected,
                           String peer,boolean ipv4Only)throws UnknownHostException{
        if(selected==null||!ServerAddress.valid(peer))
            throw new ColdException(ColdFailure.NO_COMPATIBLE_PEER);
        if(ServerAddress.isIPv4Literal(peer)||ServerAddress.isIPv6Literal(peer))return peer;
        ConnectivityManager cm=context.getSystemService(ConnectivityManager.class);
        if(cm==null)throw new ColdException(ColdFailure.NETWORK_CHANGED);
        for(Network network:cm.getAllNetworks()){
            if(network.getNetworkHandle()!=selected.handle)continue;
            java.net.InetAddress[] answers;
            boolean lookupFailed=false;
            try{answers=network.getAllByName(peer);}
            catch(UnknownHostException e){
                answers=new java.net.InetAddress[0];
                lookupFailed=true;
            }
            PhysicalNetwork live=exact(context,selected.handle,selected.interfaceName,
                                       selected.ifindex,selected.mtu,selected.address);
            if(live==null)throw new ColdException(ColdFailure.NETWORK_CHANGED);
            String ip=ServerAddress.isIPv4Literal(live.address)
                ?PhysicalPeerIPv4Choice.select(answers):null;
            if(ip!=null)return ip;
            if(!live.clat&&!ipv4Only){
                LinkProperties link=cm.getLinkProperties(network);
                if(!live.nativeIPv6){
                    if(nativeIPv6Peer(java.util.Arrays.asList(answers),link)!=null)
                        throw new ColdException(ColdFailure.IPV6_SOURCE_UNAVAILABLE);
                }else{
                    ip=nativeIPv6Peer(java.util.Arrays.asList(answers),link);
                    if(ip==null&&Build.VERSION.SDK_INT>=29){
                        // getaddrinfo can omit AAAA on a private native IPv6
                        // link despite the selected network owning its source.
                        // Reuse netd on that same Network; don't change the
                        // resolver, Private DNS, or the preferred IPv4 path.
                        List<java.net.InetAddress> aaaa=PlatformAAAA.query(network,peer);
                        live=exact(context,selected.handle,selected.interfaceName,
                                   selected.ifindex,selected.mtu,selected.address);
                        if(live==null)throw new ColdException(ColdFailure.NETWORK_CHANGED);
                        if(live.nativeIPv6&&!live.clat)
                            ip=nativeIPv6Peer(aaaa,cm.getLinkProperties(network));
                    }
                }
            }
            if(ip==null)throw new ColdException(lookupFailed?ColdFailure.DNS_RESOLUTION_FAILED:
                live.clat?ColdFailure.IPV6_CLAT_ONLY:ColdFailure.NO_COMPATIBLE_PEER);
            return ip;
        }
        throw new ColdException(ColdFailure.NETWORK_CHANGED);
    }
    static String nativeIPv6Peer(List<java.net.InetAddress> answers,LinkProperties link){
        for(java.net.InetAddress a:answers)
            if(eligibleNativeIPv6(a)&&!translatedIPv6(a,link))return withoutZone(a);
        return null;
    }
    @android.annotation.TargetApi(29)
    private static final class PlatformAAAA {
        static List<java.net.InetAddress> query(Network network,String peer){
            android.os.CancellationSignal cancel=new android.os.CancellationSignal();
            java.util.concurrent.CountDownLatch completion=new java.util.concurrent.CountDownLatch(1);
            java.util.concurrent.atomic.AtomicReference<List<java.net.InetAddress>> result=
                new java.util.concurrent.atomic.AtomicReference<>(Collections.emptyList());
            try{
                android.net.DnsResolver.getInstance().query(network,peer,android.net.DnsResolver.TYPE_AAAA,
                    android.net.DnsResolver.FLAG_EMPTY,Runnable::run,cancel,
                    new android.net.DnsResolver.Callback<List<java.net.InetAddress>>(){
                        public void onAnswer(List<java.net.InetAddress> answer,int rcode){
                            if(rcode==0)result.set(answer);
                            completion.countDown();
                        }
                        public void onError(android.net.DnsResolver.DnsException error){
                            completion.countDown();
                        }
                    });
                // This method runs on the existing cold owner thread, not UI.
                return completion.await(3,java.util.concurrent.TimeUnit.SECONDS)
                    ?result.get():Collections.emptyList();
            }catch(InterruptedException e){
                Thread.currentThread().interrupt();
                return Collections.emptyList();
            }catch(SecurityException|IllegalArgumentException e){
                return Collections.emptyList();
            }finally{cancel.cancel();}
        }
    }
    // Consume the callback's own LinkProperties, never synchronously
    // requery ConnectivityManager inside its asynchronous callback.
    boolean matchesLinkProperties(LinkProperties link){
        if(clat)return matchesClat(link);
        if(link==null||!interfaceName.equals(link.getInterfaceName()))return false;
        try{
            NetworkInterface iface=NetworkInterface.getByName(interfaceName);
            if(iface==null||!iface.isUp()||iface.getIndex()!=ifindex||
                iface.getMTU()!=mtu)return false;
            boolean linkAddress=false,kernelAddress=false;
            for(LinkAddress a:link.getLinkAddresses()){
                if(address.equals(withoutZone(a.getAddress()))){
                    linkAddress=true;break;
                }
            }
            java.util.Enumeration<java.net.InetAddress> addrs=iface.getInetAddresses();
            while(addrs.hasMoreElements()){
                if(address.equals(withoutZone(addrs.nextElement()))){
                    kernelAddress=true;break;
                }
            }
            return linkAddress&&kernelAddress;
        }catch(Exception ignored){return false;}
    }
    private static String withoutZone(java.net.InetAddress address){
        String value=address.getHostAddress();
        int zone=value.indexOf('%');
        return zone<0?value:value.substring(0,zone);
    }
    private static String ownedIPv6(LinkProperties link,NetworkInterface nic){
        for(LinkAddress a:link.getLinkAddresses()){
            java.net.InetAddress ip=a.getAddress();
            String value=withoutZone(ip);
            if(!eligibleNativeIPv6(ip)||translatedIPv6(ip,link))continue;
            java.util.Enumeration<java.net.InetAddress> local=nic.getInetAddresses();
            while(local.hasMoreElements())if(ip.equals(local.nextElement()))return value;
        }
        return null;
    }
    static boolean eligibleNativeIPv6(java.net.InetAddress ip){
        return ip instanceof Inet6Address&&!ip.isAnyLocalAddress()&&!ip.isLoopbackAddress()&&
            !ip.isLinkLocalAddress()&&!ip.isMulticastAddress()&&!ip.isSiteLocalAddress();
    }
    private static boolean translatedIPv6(java.net.InetAddress ip,LinkProperties link){
        byte[] raw=ip.getAddress();
        if(raw.length!=16)return false;
        boolean wellKnown=raw[0]==0&&raw[1]==0x64&&(raw[2]&255)==0xff&&(raw[3]&255)==0x9b;
        if(wellKnown){
            for(int i=4;i<12;i++)wellKnown&=raw[i]==0;
            if(wellKnown||raw[4]==0&&raw[5]==1)return true; // RFC 6052 /96, RFC 8215 /48.
        }
        IpPrefix prefix=Build.VERSION.SDK_INT>=30&&link!=null?link.getNat64Prefix():null;
        return prefix!=null&&prefix.contains(ip);
    }
    static String nativeLocalSource(String preflightSource,String resolvedPeer){
        // Preserve exact IPv4 semantics. On native IPv6 the Go owner uses
        // the selected Network's marked kernel route, rather than pinning
        // whichever temporary/global address Java enumerated first.
        return ServerAddress.isIPv6Literal(resolvedPeer)?"":preflightSource;
    }
    static String selectedSource(Context context,PhysicalNetwork chosen,String peer)throws Exception{
        if(ServerAddress.isIPv4Literal(peer)){
            if(!ServerAddress.isIPv4Literal(chosen.address))
                throw new ColdException(ColdFailure.IPV4_SOURCE_UNAVAILABLE);
            return chosen.address;
        }
        if(!ServerAddress.isIPv6Literal(peer))return ""; // Go owns explicit A/AAAA lookup.
        if(chosen.clat)throw new ColdException(ColdFailure.IPV6_CLAT_ONLY);
        java.net.InetAddress target=java.net.InetAddress.getByName(peer);
        if(!eligibleNativeIPv6(target))throw new ColdException(ColdFailure.IPV6_DESTINATION_UNSUPPORTED);
        ConnectivityManager cm=context.getSystemService(ConnectivityManager.class);
        if(cm==null)throw new ColdException(ColdFailure.NETWORK_CHANGED);
        for(Network n:cm.getAllNetworks()){
            if(n.getNetworkHandle()!=chosen.handle)continue;
            LinkProperties link=cm.getLinkProperties(n);
            if(!chosen.matchesLinkProperties(link))break;
            if(translatedIPv6(target,link))throw new ColdException(ColdFailure.IPV6_DESTINATION_UNSUPPORTED);
            NetworkInterface nic=NetworkInterface.getByName(chosen.interfaceName);
            String source=nic==null?null:ownedIPv6(link,nic);
            if(source!=null)return source;
            throw new ColdException(ColdFailure.IPV6_SOURCE_UNAVAILABLE);
        }
        throw new ColdException(ColdFailure.NETWORK_CHANGED);
    }
    // The Network handle alone cannot distinguish a CLAT interface from its
    // IPv6 parent. Use one peer-aware choice before Start and both reconnects.
    static int automaticIndex(Context ctx,List<PhysicalNetwork> choices,String peer,long excluded){
        long current=defaultHandle(ctx);
        if(current==0||current==excluded)return -1;
        int best=-1,score=Integer.MAX_VALUE;
        for(int i=0;i<choices.size();i++){
            PhysicalNetwork n=choices.get(i);
            int candidate=PhysicalUnderlayPolicy.automaticScore(n.defaultRank(peer),
                current==n.handle,n.hasInternetCapability,n.clat);
            if(candidate<score){best=i;score=candidate;}
        }
        return best;
    }
    static PhysicalNetwork recoveryTarget(Context ctx,long excluded,String peer){
        return recoveryTarget(ctx,excluded,0,peer);
    }
    static PhysicalNetwork recoveryTarget(Context ctx,long excluded,long preferred,String peer){
        List<PhysicalNetwork> choices=available(ctx);
        if(preferred!=0&&preferred!=excluded){
            PhysicalNetwork keep=null;
            for(PhysicalNetwork link:choices){
                if(link.handle==preferred&&link.defaultRank(peer)<2&&(keep==null||keep.clat))
                    keep=link;
            }
            if(keep!=null)return keep; // A still usable, explicitly chosen LAN/Internet Network.
        }
        int selected=automaticIndex(ctx,choices,peer,excluded);
        return selected<0?null:choices.get(selected);
    }
    static PhysicalNetwork exact(Context ctx,long handle,String iface,
                                 int ifindex,int mtu,String address){
        for(PhysicalNetwork n:available(ctx)){
            if(n.handle!=handle||!n.interfaceName.equals(iface)||n.ifindex!=ifindex||n.mtu!=mtu)continue;
            if(n.address.equals(address))return n;
            if(n.clat)continue;
            ConnectivityManager cm=ctx.getSystemService(ConnectivityManager.class);
            if(cm==null)return null;
            for(Network candidate:cm.getAllNetworks()){
                if(candidate.getNetworkHandle()!=handle)continue;
                NetworkCapabilities caps=cm.getNetworkCapabilities(candidate);
                if(!physicalUnderlay(caps))break;
                PhysicalNetwork retained=new PhysicalNetwork(handle,iface,ifindex,mtu,address,
                    n.hasInternetCapability,n.validatedByAndroid,caps,n.nativeIPv6);
                if(retained.matchesLinkProperties(cm.getLinkProperties(candidate)))return retained;
                break;
            }
        }

        return null;
    }
}
