package org.wbdnext.roottraffic;

import android.app.Activity;
import android.app.ActivityManager;
import android.app.Instrumentation;
import android.content.Context;
import android.content.Intent;
import android.net.ConnectivityManager;
import android.net.LinkAddress;
import android.net.LinkProperties;
import android.net.Network;
import android.net.NetworkCapabilities;
import android.os.Bundle;
import android.os.Process;
import android.os.SystemClock;
import android.widget.TextView;
import java.io.ByteArrayOutputStream;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.net.DatagramPacket;
import java.net.DatagramSocket;
import java.net.InetAddress;
import java.net.Inet4Address;
import java.net.InetSocketAddress;
import java.io.IOException;
import java.net.Socket;
import java.net.ServerSocket;
import java.nio.charset.StandardCharsets;
import java.net.UnknownHostException;
import java.security.MessageDigest;
import java.util.Arrays;
import java.util.Locale;
import java.util.TreeSet;

/** Ordinary UID sockets: this test package never invokes a root service. */
public final class m0_android_root_traffic extends Instrumentation {
    private Bundle args;
    private Activity foreground;
    private static final int UDP = 45911;
    private static final int TCP = 45912;

    // Same ordinary in-app foreground witness as the mature API35 traffic
    // fixture. This Activity requests no additional permission and has no
    // external entry point.
    public static final class Foreground extends Activity {
        @Override protected void onCreate(Bundle state) {
            super.onCreate(state);
            TextView label = new TextView(this);
            label.setText("Owned ordinary Wi-Fi / tunnel traffic test");
            setContentView(label);
        }
    }

    private int importance() {
        ActivityManager.RunningAppProcessInfo info = new ActivityManager.RunningAppProcessInfo();
        ActivityManager.getMyMemoryState(info);
        return info.importance;
    }

    private boolean windowFocused() {
        final boolean[] focused = {false};
        if (foreground != null) runOnMainSync(() -> focused[0] = foreground.hasWindowFocus());
        return focused[0];
    }

    private void enterForeground(Bundle out) {
        // Fixture-only retry before ordinary sockets/gate. Every success still
        // requires actual foreground process importance AND real Window focus.
        for(int attempt=1;attempt<=3;attempt++){
            if(foreground!=null){
                runOnMainSync(()->foreground.finish());
                foreground=null;
                waitForIdleSync();
                SystemClock.sleep(400);
            }
            Intent intent=new Intent(getTargetContext(),Foreground.class);
            intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK|Intent.FLAG_ACTIVITY_CLEAR_TOP);
            foreground=startActivitySync(intent);
            waitForIdleSync();
            long limit=SystemClock.elapsedRealtime()+6000;
            do{
                int current=importance();
                boolean focused=windowFocused();
                out.putInt("app_foreground_attempt",attempt);
                out.putInt("app_importance",current);
                out.putString("app_window_focused",Boolean.toString(focused));
                if(current==ActivityManager.RunningAppProcessInfo.IMPORTANCE_FOREGROUND&&focused)return;
                SystemClock.sleep(100);
            }while(SystemClock.elapsedRealtime()<limit);
        }
        throw new IllegalStateException("ordinary app foreground focus not proven after actual activity retry");
    }

    private void finishTraffic(int code, Bundle out) {
        if (foreground != null) {
            runOnMainSync(() -> foreground.finish());
            foreground = null;
        }
        finish(code, out);
    }

    @Override public void onCreate(Bundle input) {
        super.onCreate(input);
        args = input;
        start();
    }

    static byte[] data(int n, int salt) {
        byte[] bytes = new byte[n];
        for (int i = 0; i < n; i++) bytes[i] = (byte)(i * 17 + (i / 251) + salt);
        return bytes;
    }

    static String sha(byte[] bytes) throws Exception {
        StringBuilder s = new StringBuilder();
        for (byte b : MessageDigest.getInstance("SHA-256").digest(bytes)) s.append(String.format(Locale.ROOT, "%02x", b & 0xff));
        return s.toString();
    }

    private void findPhysicalNetwork(Bundle out) {
        String ifname=args.getString("iface"), addr=args.getString("ipv4"), transport=args.getString("transport");
        boolean wifi="WIFI".equals(transport);
        if ((!wifi && !"ETHERNET".equals(transport)) || ifname==null ||
            !ifname.matches(wifi?"wlan[0-9]+":"eth[0-9]+") || !"10.248.79.3".equals(addr)) {
            throw new IllegalArgumentException("invalid owned physical Network lookup parameters");
        }
        int capability=wifi?NetworkCapabilities.TRANSPORT_WIFI:NetworkCapabilities.TRANSPORT_ETHERNET;
        ConnectivityManager cm=(ConnectivityManager)getTargetContext().getSystemService(Context.CONNECTIVITY_SERVICE);
        long limit=SystemClock.elapsedRealtime()+18000;
        do {
            for (Network net : cm.getAllNetworks()) {
                NetworkCapabilities nc=cm.getNetworkCapabilities(net);
                LinkProperties lp=cm.getLinkProperties(net);
                if (nc==null || !nc.hasTransport(capability) ||
                    lp==null || !ifname.equals(lp.getInterfaceName())) continue;
                for (LinkAddress ip : lp.getLinkAddresses()) {
                    if (!addr.equals(ip.getAddress().getHostAddress()) || ip.getPrefixLength()!=24) continue;
                    long handle=net.getNetworkHandle();
                    if (handle<=0) throw new IllegalStateException("invalid platform Network handle");
                    out.putString("network_handle",Long.toString(handle));
                    out.putString("network_transport",transport);
                    out.putString("network_ifname",ifname);
                    out.putString("network_ipv4",addr);
                    TreeSet<String> systemDns4=new TreeSet<>();
                    for (InetAddress dns : lp.getDnsServers()) {
                        if (dns instanceof Inet4Address) systemDns4.add(dns.getHostAddress());
                    }
                    if (!systemDns4.isEmpty()) out.putString("network_dns_ipv4",String.join(",",systemDns4));
                    out.putString("network_cap_internet",Boolean.toString(nc.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)));
                    out.putString("network_cap_validated",Boolean.toString(nc.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED)));
                    out.putString("network_is_active",Boolean.toString(net.equals(cm.getActiveNetwork())));
                    return;
                }
            }
            SystemClock.sleep(250);
        } while (SystemClock.elapsedRealtime()<limit);
        throw new IllegalStateException("stock AOSP exposes no "+transport+" Network for owned DHCP interface/address");
    }

    private static void proveExcluded(Bundle out) throws Exception {
        InetAddress address = InetAddress.getByAddress(new byte[] {(byte)198, 19, 79, 2});
        // Send on an ordinary app socket even when UDP has no response.
        // A host-side listener separately asserts *zero* UDP or TCP arrivals.
        try (DatagramSocket udp = new DatagramSocket()) {
            udp.setSoTimeout(800);
            udp.connect(address, UDP);
            byte[] witness = new byte[] {1, 7, 3, 9};
            udp.send(new DatagramPacket(witness, witness.length));
            udp.receive(new DatagramPacket(new byte[64], 64));
            throw new IllegalStateException("excluded ordinary UID received an origin UDP response");
        } catch (IOException expected) {
            out.putString("udp_outcome", expected.getClass().getSimpleName());
        }
        try (Socket tcp = new Socket()) {
            tcp.connect(new InetSocketAddress(address, TCP), 900);
            throw new IllegalStateException("excluded ordinary UID connected to origin TCP");
        } catch (IOException expected) {
            out.putString("tcp_outcome", expected.getClass().getSimpleName());
        }
        out.putString("socket_path", "default-unbound");
    }

    private void verifyPlatformDns(Bundle out) throws Exception {
        String name=args.getString("dns_yes"), missing=args.getString("dns_no");
        if (name==null || missing==null || !name.matches("yes-[0-9a-f]{16}\\.m0\\.test\\.")
                || !missing.matches("no-[0-9a-f]{16}\\.m0\\.test\\.")) {
            throw new IllegalArgumentException("only fixture-owned DNS names");
        }
        // Ordinary app API: no explicit Network, custom DNS socket, global
        // resolver setting, or host lookup. The peer checks both exact names.
        InetAddress[] answers=InetAddress.getAllByName(name);
        if (answers.length!=1 || !"198.19.79.2".equals(answers[0].getHostAddress())) {
            throw new IllegalStateException("incorrect owned authoritative A answer");
        }
        out.putString("dns_answer",answers[0].getHostAddress());
        try {
            InetAddress.getAllByName(missing);
            throw new IllegalStateException("nonexistent owned DNS name resolved");
        } catch (UnknownHostException expected) {
            out.putString("dns_negative","UnknownHostException");
        }
        out.putString("socket_path","android-system-resolver-unbound");
    }

    // Owned stock AVD only. Match the IPv6 DNS address actually advertised
    // on one exact Wi-Fi Network. The two arms use the same app UID.
    private void checkFamily(Bundle out) throws Exception {
        String nonce=args.getString("nonce");
        if(nonce==null||!nonce.matches("[0-9a-f]{16}"))throw new IllegalArgumentException();
        long handle=Long.parseLong(args.getString("dns_handle"));
        ConnectivityManager cm=getTargetContext().getSystemService(ConnectivityManager.class);
        Network selected=null;
        for(Network n:cm.getAllNetworks())if(n.getNetworkHandle()==handle)selected=n;
        if(selected==null)throw new IllegalStateException("no exact network");
        LinkProperties lp=cm.getLinkProperties(selected);
        boolean visible=false;
        for(LinkAddress a:lp.getLinkAddresses())if(a.getAddress() instanceof java.net.Inet6Address&&
             !a.getAddress().isLinkLocalAddress())visible=true;
        out.putString("link6",Boolean.toString(visible));
        out.putString("is_default",Boolean.toString(selected.equals(cm.getActiveNetwork())));
        for(boolean v6:new boolean[]{false,true}){
            java.io.FileDescriptor fd=android.system.Os.socket(
                v6?android.system.OsConstants.AF_INET6:android.system.OsConstants.AF_INET,
                android.system.OsConstants.SOCK_DGRAM,0);
            String verdict="OK";
            try{
                android.system.Os.connect(fd,InetAddress.getByName(v6?"2001:db8:79::53":"10.248.79.2"),53);
            }catch(android.system.ErrnoException reject){
                verdict=android.system.OsConstants.errnoName(reject.errno);
            }finally{android.system.Os.close(fd);}
            out.putString(v6?"route6":"route4",verdict);
        }
        for(String mode:new String[]{"bound","default"}){
            String host=mode+"."+nonce+".uidpair.m0.test.";
            String order="";
            try{
                InetAddress[] addresses=mode.equals("bound")?selected.getAllByName(host):InetAddress.getAllByName(host);
                for(InetAddress a:addresses)order+=a instanceof Inet4Address?"4":"6";
            }catch(UnknownHostException e){order="NO_ANSWER";}
            out.putString("order_"+mode,order);
        }
    }

    private void verifyDnsSocketOwner(Bundle out) throws Exception {
        String kind=args.getString("dns_owner_kind"),nonce=args.getString("dns_owner_nonce");
        if (kind==null||!kind.matches("advertised|raw|platform|relay-platform|cache-platform|cache-wire")||
                nonce==null||!nonce.matches("[0-9a-f]{16}")) {
            throw new IllegalArgumentException("only owned IPv6 DNS scope fixture");
        }
        long handle=Long.parseLong(args.getString("dns_handle"));
        InetAddress resolver=InetAddress.getByName("fd42:b0d:79::2");
        ConnectivityManager cm=getTargetContext().getSystemService(ConnectivityManager.class);
        Network chosen=null;
        long limit=SystemClock.elapsedRealtime()+12000;
        do {
            for (Network candidate:cm.getAllNetworks()) {
                if(candidate.getNetworkHandle()!=handle)continue;
                NetworkCapabilities caps=cm.getNetworkCapabilities(candidate);
                LinkProperties lp=cm.getLinkProperties(candidate);
                if(caps!=null&&caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI)&&
                        !caps.hasTransport(NetworkCapabilities.TRANSPORT_VPN)&&lp!=null&&
                        args.getString("iface").equals(lp.getInterfaceName())){
                    String privateName=lp.getPrivateDnsServerName();
                    if(lp.isPrivateDnsActive()||(privateName!=null&&!privateName.isEmpty()))
                        out.putString("dns_owner_link","PRIVATE_DNS_ACTIVE_OR_STRICT");
                    else if(!lp.getDnsServers().contains(resolver))
                        out.putString("dns_owner_link","OWNED_IPV6_DNS_NOT_ADVERTISED");
                    else if(lp.getDnsServers().size()!=1)out.putString("dns_owner_link","OTHER_DNS_PRESENT");
                    else{chosen=candidate;break;}
                }
            }
            if(chosen==null)SystemClock.sleep(200);
        } while(chosen==null&&SystemClock.elapsedRealtime()<limit);
        if(chosen==null)throw new IllegalStateException("sole advertised plain IPv6 DNS not proved on exact Network");
        out.putString("dns_owner_network",Long.toString(chosen.getNetworkHandle()));
        out.putString("dns_owner_sole_advertised_ipv6","true");
        out.putString("dns_owner_arm",kind);
        if("advertised".equals(kind))return;
        String question=(kind.startsWith("cache-")?"cache":kind)+"."+nonce+".uidpair.m0.test.";
        String expected="cache-wire".equals(kind)?"198.18.0.54":"198.18.0.53";
        if("relay-platform".equals(kind)){
            verifyLocalDnsRelay(chosen,question,out);
        }else if("platform".equals(kind)||"cache-platform".equals(kind)){
            InetAddress[] answers=chosen.getAllByName(question);
            if(answers.length!=1)throw new IllegalStateException("platform resolver did not read one owned A answer");
            String answer=answers[0].getHostAddress();
            if("cache-platform".equals(kind)){
                if(!answer.equals("198.18.0.53")&&!answer.equals("198.18.0.54"))
                    throw new IllegalStateException("platform resolver did not read an owned cache answer");
                out.putString("dns_cache_answer",answer);
                out.putInt("dns_cache_pid",Process.myPid());
            }else if(!expected.equals(answer)){
                throw new IllegalStateException("platform resolver did not read owned A answer");
            }
        }else{
            final int id=0x4736;
            byte[] data=fixtureQuery(question,id);
            try(DatagramSocket sock=new DatagramSocket(null)){
                sock.bind(new InetSocketAddress(40053)); // isolated fixture port for a positive counter control
                chosen.bindSocket(sock);
                sock.connect(resolver,53);
                sock.setSoTimeout(5000);
                sock.send(new DatagramPacket(data,data.length));
                DatagramPacket reply=new DatagramPacket(new byte[512],512);
                sock.receive(reply);
                if(fixtureDnsReply(Arrays.copyOf(reply.getData(),reply.getLength()),id,false,expected))
                    throw new IllegalStateException("owned UDP53 A answer unexpectedly truncated");
            }
        }
        out.putString("dns_owner_owned_a_answer","true");
    }

    private static void verifyLocalDnsRelay(Network chosen,String question,Bundle out) throws Exception {
        final java.util.concurrent.atomic.AtomicInteger heard=new java.util.concurrent.atomic.AtomicInteger();
        try(DatagramSocket listener=new DatagramSocket(new InetSocketAddress(InetAddress.getByName("::1"),53077))){
            listener.setSoTimeout(6500);
            Thread relay=new Thread(()->{
                try{
                    while(!listener.isClosed()){
                        DatagramPacket request=new DatagramPacket(new byte[512],512);
                        listener.receive(request);
                        byte[] b=request.getData();
                        int end=12;
                        while(end<request.getLength()&&b[end]>0&&b[end]<=63)end+=1+b[end];
                        if(end+4>=request.getLength()||b[end]!=0)continue;
                        int type=((b[end+1]&255)<<8)|(b[end+2]&255);
                        if(type!=1&&type!=28)continue;
                        boolean answer=type==1;
                        ByteArrayOutputStream raw=new ByteArrayOutputStream();
                        DataOutputStream response=new DataOutputStream(raw);
                        response.write(b,0,2);response.writeShort(0x8180);response.writeShort(1);
                        response.writeShort(answer?1:0);response.writeShort(0);response.writeShort(0);
                        response.write(b,12,end+5-12);
                        if(answer){
                            response.writeShort(0xc00c);response.writeShort(1);response.writeShort(1);
                            response.writeInt(0);response.writeShort(4);response.write(new byte[]{(byte)198,18,0,54});
                        }
                        response.flush();
                        byte[] payload=raw.toByteArray();
                        listener.send(new DatagramPacket(payload,payload.length,request.getSocketAddress()));
                        if(answer)heard.incrementAndGet();
                    }
                }catch(IOException closed){ /* fixture socket closes at the end of the arm */ }
            },"owned-loopback-dns");
            relay.start();
            InetAddress[] answers;
            try{answers=chosen.getAllByName(question);}
            finally{listener.close();relay.join(2000);}
            if(answers.length!=1||!"198.18.0.54".equals(answers[0].getHostAddress())||heard.get()!=1)
                throw new IllegalStateException("platform DNS did not receive the owned local A answer");
            out.putString("dns_owner_loopback_a","true");
        }
    }

    private void verifyNonDnsTcp(Bundle out) throws Exception {
        String lease=args.getString("lease");
        if (lease==null || !lease.matches("10\\.66\\.0\\.[0-9]{3}")) {
            throw new IllegalArgumentException("only the exact owned fixture lease is allowed");
        }
        InetAddress resolver=InetAddress.getByAddress(new byte[]{10,(byte)248,79,4});
        int salt=Integer.parseInt(args.getString("salt"));
        try (Socket tcp=new Socket()) {
            tcp.connect(new InetSocketAddress(resolver,45915),5000);
            out.putString("socket_path","default-unbound");
            out.putString("tcp_source",tcp.getLocalAddress().getHostAddress());
            if (!lease.equals(out.getString("tcp_source"))) {
                throw new IllegalStateException("non-DNS traffic did not keep the authenticated route");
            }
            tcp.setSoTimeout(5000);
            byte[] request=data(773,salt);
            tcp.getOutputStream().write(request);
            tcp.shutdownOutput();
            ByteArrayOutputStream reply=new ByteArrayOutputStream();
            byte[] buf=new byte[1024];
            for (int n; (n=tcp.getInputStream().read(buf))!=-1;) {
                reply.write(buf,0,n);
                if (reply.size()>1021) throw new IllegalStateException("non-DNS TCP wrong size");
            }
            if (!Arrays.equals(reply.toByteArray(),data(1021,salt+1))) {
                throw new IllegalStateException("non-DNS TCP wrong response");
            }
            out.putString("tcp_up",sha(request));
            out.putString("tcp_down",sha(reply.toByteArray()));
            out.putString("tcp_eof","true");
        }
    }

    private static String managedFixtureName(String role,String nonce) {
        if (!role.matches("cn|global|missing|tc-cn|tc-global|stream-cn|stream-global") ||
                nonce==null || !nonce.matches("[0-9a-f]{16}")) {
            throw new IllegalArgumentException("only owned managed DNS fixture labels");
        }
        return role+"."+nonce+".m0.test.";
    }

    private static byte[] fixtureQuery(String name,int id) throws Exception {
        ByteArrayOutputStream raw=new ByteArrayOutputStream();
        DataOutputStream q=new DataOutputStream(raw);
        q.writeShort(id);q.writeShort(0x0100);q.writeShort(1);
        q.writeShort(0);q.writeShort(0);q.writeShort(0);
        for (String part:name.split("\\.")) {
            byte[] label=part.getBytes(java.nio.charset.StandardCharsets.US_ASCII);
            if (label.length<1 || label.length>63) throw new IllegalArgumentException("invalid DNS test label");
            q.writeByte(label.length);q.write(label);
        }
        q.writeByte(0);q.writeShort(1);q.writeShort(1);q.flush();
        return raw.toByteArray();
    }

    private static boolean fixtureDnsReply(byte[] response,int id,boolean tcp,String expected) throws Exception {
        if (response.length<12 || (response[0]&255)!=(id>>>8) || (response[1]&255)!=(id&255) ||
                (response[2]&128)==0 || (response[3]&15)!=0) {
            throw new IllegalStateException("wrong owned UDP/TCP DNS response");
        }
        boolean truncated=(response[2]&2)!=0;
        if (truncated) {
            if (tcp) throw new IllegalStateException("owned TCP DNS still truncated");
            return true;
        }
        if ((response[6]&255)!=0 || (response[7]&255)!=1 || response.length<16 ||
                !expected.equals(InetAddress.getByAddress(Arrays.copyOfRange(response,response.length-4,response.length))
                                             .getHostAddress())) {
            throw new IllegalStateException("wrong owned authoritative A answer");
        }
        return false;
    }

    private void systemDnsQual(Bundle out) throws Exception {
        String nonce=args.getString("dns_nonce"),candidate=args.getString("dns_candidate");
        if(nonce==null||!nonce.matches("[0-9a-f]{16}")||
            candidate==null||!candidate.matches("cn|global"))throw new IllegalArgumentException("owned DNS case");
        String expected=args.getString("dns_expected");
        if(!Arrays.asList("198.18.0.53","192.0.2.41","192.0.2.42").contains(expected))
            throw new IllegalArgumentException("owned DNS answer");
        long handle=Long.parseLong(args.getString("dns_handle"));
        ConnectivityManager cm=getTargetContext().getSystemService(ConnectivityManager.class);
        Network wifi=null;
        for(Network n:cm.getAllNetworks())if(n.getNetworkHandle()==handle)wifi=n;
        if(wifi==null)throw new IllegalStateException("owned Wi-Fi not found");
        LinkProperties lp=cm.getLinkProperties(wifi);
        InetAddress advertised=InetAddress.getByName("fd42:b0d:79::2");
        if(lp==null||lp.isPrivateDnsActive()||lp.getPrivateDnsServerName()!=null||
            lp.getDnsServers().size()!=1||!lp.getDnsServers().contains(advertised))
            throw new IllegalStateException("sole advertised IPv6 DNS not confirmed");
        String name=candidate+"."+nonce+".m0.test.";
        InetAddress[] results=wifi.getAllByName(name);
        if (results.length!=1||!expected.equals(results[0].getHostAddress()))
            throw new IllegalStateException("wrong actual Android system resolver answer "+Arrays.toString(results));
        out.putString("system_answer",results[0].getHostAddress());
        if("1".equals(args.getString("system_business"))){
            InetAddress origin=InetAddress.getByAddress(new byte[]{(byte)198,19,79,2});
            int[] io=fecBusinessProbe(origin,1,false);
            if((io[0]&9)!=9)throw new IllegalStateException("owned IPv4 UDP or TCP failed "+Arrays.toString(io));
            out.putString("system_business_io","UDP47_AND_TCP6553");
        }
        if("1".equals(args.getString("dns_explicit"))) {
            int id=0x4089;
            try(DatagramSocket s=new DatagramSocket(null)){
                wifi.bindSocket(s);s.connect(advertised,53);s.setSoTimeout(5000);
                byte[] q=fixtureQuery(name,id);
                s.send(new DatagramPacket(q,q.length));
                DatagramPacket reply=new DatagramPacket(new byte[4096],4096);s.receive(reply);
                if(fixtureDnsReply(Arrays.copyOf(reply.getData(),reply.getLength()),id,false,expected))
                    throw new IllegalStateException("local UDP A was truncated");
                // On-wire qtype immediately precedes class; the fixture has no OPT here.
                q[q.length-3]=28;
                s.send(new DatagramPacket(q,q.length));s.receive(reply);
                byte[] v=reply.getData();
                if(reply.getLength()<12||(v[3]&15)!=0||v[6]!=0||v[7]!=0)
                    throw new IllegalStateException("local AAAA was not empty");
            }
            try(Socket s=new Socket()){
                wifi.bindSocket(s);s.setSoTimeout(5000);s.connect(new InetSocketAddress(advertised,53),5000);
                byte[] q=fixtureQuery(name,id+1);
                DataOutputStream tx=new DataOutputStream(s.getOutputStream());
                tx.writeShort(q.length);tx.write(q);tx.flush();
                DataInputStream rx=new DataInputStream(s.getInputStream());
                int size=rx.readUnsignedShort();
                if(size<12||size>4096)throw new IllegalStateException("misframed TCP A");
                byte[] b=new byte[size];rx.readFully(b);
                fixtureDnsReply(b,id+1,true,expected);
            }
            out.putString("explicit_udp_tcp_and_aaaa","true");
        }
    }

    private static void explicitDns(Network wifi,String role,String nonce,String expected) throws Exception {
        String name=managedFixtureName(role,nonce);
        InetAddress resolver=InetAddress.getByAddress(new byte[]{10,(byte)248,79,4});
        int id=0x43a1;
        byte[] q=fixtureQuery(name,id);
        try (DatagramSocket sock=new DatagramSocket(null)) {
            wifi.bindSocket(sock);
            sock.connect(resolver,53);
            sock.setSoTimeout(6500);
            sock.send(new DatagramPacket(q,q.length));
            DatagramPacket reply=new DatagramPacket(new byte[4096],4096);
            sock.receive(reply);
            // Native relay consumes authoritative TC, dials the same
            // upstream using TCP, and gives the app the complete A answer.
            if (fixtureDnsReply(Arrays.copyOf(reply.getData(),reply.getLength()),id,false,expected))
                throw new IllegalStateException("managed UDP DNS did not complete TC-to-TCP upstream");
        }
        // A different QNAME ensures this explicit App-side TCP connection
        // cannot be satisfied by the preceding UDP exchange or a DNS cache.
        id++;
        q=fixtureQuery(managedFixtureName("stream-"+role.substring(3),nonce),id);
        try (Socket sock=new Socket()) {
            wifi.bindSocket(sock);
            sock.connect(new InetSocketAddress(resolver,53),6500);
            sock.setSoTimeout(6500);
            DataOutputStream tx=new DataOutputStream(sock.getOutputStream());
            tx.writeShort(q.length);tx.write(q);tx.flush();
            DataInputStream rx=new DataInputStream(sock.getInputStream());
            int len=rx.readUnsignedShort();
            if (len<12 || len>4096) throw new IllegalStateException("unbounded DNS TCP frame");
            byte[] response=new byte[len];rx.readFully(response);
            fixtureDnsReply(response,id,true,expected);
        }
    }

    private void verifyManagedDns(Bundle out) throws Exception {
        String nonce=args.getString("dns_nonce"), role=args.getString("dns_role");
        boolean selected="selected".equals(role);
        if (!selected && !"excluded".equals(role)) throw new IllegalArgumentException("owned ordinary UID DNS role");
        String policy=args.getString("dns_policy","cn");
        if (!("cn".equals(policy) || "physical".equals(policy) || "tunnel".equals(policy)))
            throw new IllegalArgumentException("owned managed DNS policy");
        out.putString("dns_policy",policy);
        out.putString("managed_dns_phase","ordinary-system");
        String physical="192.0.2.41", tunnel="192.0.2.42";
        String cnAnswer=selected && "tunnel".equals(policy)?tunnel:physical;
        String globalAnswer=selected && !"physical".equals(policy)?tunnel:physical;
        for (String name : new String[]{"cn","global"}) {
            InetAddress[] answer=InetAddress.getAllByName(managedFixtureName(name,nonce));
            String expected="cn".equals(name)?cnAnswer:globalAnswer;
            if (answer.length!=1 || !expected.equals(answer[0].getHostAddress())) {
                throw new IllegalStateException("owned resolver answered from an unexpected authority");
            }
        }
        try {
            InetAddress.getAllByName(managedFixtureName("missing",nonce));
            throw new IllegalStateException("owned negative DNS query resolved");
        } catch (UnknownHostException expected) {
            out.putString("dns_nxdomain","true");
        }
        out.putString("dns_system_answers","true");
        if (selected) {
            out.putString("managed_dns_phase","explicit-selected-network");
            ConnectivityManager cm=(ConnectivityManager)getTargetContext().getSystemService(Context.CONNECTIVITY_SERVICE);
            long handle=Long.parseLong(args.getString("dns_handle"));
            Network wifi=null;
            for (Network n : cm.getAllNetworks()) {
                NetworkCapabilities cap=cm.getNetworkCapabilities(n);
                LinkProperties lp=cm.getLinkProperties(n);
                if (n.getNetworkHandle()==handle && cap!=null && cap.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) &&
                        lp!=null && lp.getDnsServers().contains(InetAddress.getByAddress(new byte[]{10,(byte)248,79,4}))) {
                    wifi=n;
                    break;
                }
            }
            if (wifi==null) throw new IllegalStateException("exact owned selected Wi-Fi Network not witnessed");
            explicitDns(wifi,"tc-cn",nonce,cnAnswer);
            explicitDns(wifi,"tc-global",nonce,globalAnswer);
            out.putString("dns_explicit_udp_tc_tcp","true");
            out.putString("dns_selected_wifi_handle","true");
        }
        out.putString("dns_role",role);
    }

    // A single ordinary test process holds real UDP sockets across several
    // independently started WBD CLI owners. The adb-forwarded control
    // socket stays on fixture loopback and never carries the test traffic.
    private void fecSwitchProbe(Bundle out) throws Exception {
        String nonce=args.getString("dns_nonce");
        String name=managedFixtureName("global",nonce);
        long handle=Long.parseLong(args.getString("dns_handle"));
        ConnectivityManager cm=(ConnectivityManager)getTargetContext().getSystemService(Context.CONNECTIVITY_SERVICE);
        Network wifi=null;
        InetAddress resolver=InetAddress.getByAddress(new byte[]{10,(byte)248,79,4});
        InetAddress origin=InetAddress.getByAddress(new byte[]{(byte)198,19,79,2});
        for (Network n : cm.getAllNetworks()) {
            NetworkCapabilities caps=cm.getNetworkCapabilities(n);
            LinkProperties lp=cm.getLinkProperties(n);
            if(n.getNetworkHandle()==handle && caps!=null && caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI)
                    && lp!=null && lp.getDnsServers().contains(resolver)){wifi=n;break;}
        }
        if(wifi==null)throw new IllegalStateException("exact owned DNS Network missing");
        InetAddress loop=InetAddress.getByAddress(new byte[]{127,0,0,1});
        try (java.net.ServerSocket listener=new java.net.ServerSocket(45979,1,loop);
             DatagramSocket retainedA=new DatagramSocket(null);
             DatagramSocket duringStop=new DatagramSocket(null);
             DatagramSocket retainedB=new DatagramSocket(null);
             DatagramSocket retainedOffRepeat=new DatagramSocket(null)) {
            for(DatagramSocket held:new DatagramSocket[]{retainedA,duringStop,retainedB,retainedOffRepeat}) {
                wifi.bindSocket(held);
                held.connect(resolver,53);
                held.setSoTimeout(3000);
            }
            listener.setSoTimeout(18000);
            Bundle started=new Bundle();
            started.putString("owned_fec_control","LISTENING");
            sendStatus(88,started);
            try (Socket control=listener.accept()) {
                control.setSoTimeout(80000);
                DataInputStream input=new DataInputStream(control.getInputStream());
                DataOutputStream result=new DataOutputStream(control.getOutputStream());
                int ordinal=0;
                for(int action; (action=input.readUnsignedByte())!=0; ) {
                    if(++ordinal>50)throw new IllegalStateException("unbounded fixture");
                    if(action==5||action==7){
                        for(int field:fecBusinessProbe(origin,ordinal,action==7))result.writeInt(field);
                        result.flush(); continue;
                    }
                    DatagramSocket probe=action==1?retainedA:action==2?duringStop:action==3?retainedB:
                        action==4?new DatagramSocket(null):action==6?retainedOffRepeat:null;
                    if(probe==null)throw new IllegalStateException("unknown fixture operation");
                    try {
                        if(action==4){wifi.bindSocket(probe);probe.connect(resolver,53);probe.setSoTimeout(3500);}
                        result.writeInt(probe.getLocalPort());
                        int id=0x6700+ordinal;
                        byte[] q=fixtureQuery(name,id);
                        int outcome=-3;
                        try {
                            probe.send(new DatagramPacket(q,q.length));
                            DatagramPacket reply=new DatagramPacket(new byte[512],512);
                            probe.receive(reply);
                            byte[] body=Arrays.copyOf(reply.getData(),reply.getLength());
                            if(body.length>=4){
                                int kind=body[body.length-1]&255;
                                if((kind==41||kind==42)&&!fixtureDnsReply(body,id,false,"192.0.2."+kind))outcome=kind;
                            }
                        } catch(java.net.SocketTimeoutException timeout){outcome=-1;}
                          catch(java.net.PortUnreachableException closed){outcome=-2;}
                        result.writeInt(outcome); result.flush();
                    } finally { if(action==4)probe.close(); }
                }
            }
        }
        out.putString("owned_persistent_udp_probe","true");
    }

    private static int[] fecBusinessProbe(InetAddress origin,int salt,boolean shortTCP) throws Exception {
        int result=0,slot=0;
        for(int size:shortTCP?new int[0]:new int[]{47,1200,1232}){
            try(DatagramSocket udp=new DatagramSocket()){
                udp.connect(origin,45923);udp.setSoTimeout(2500);
                byte[] body=data(size,salt);
                udp.send(new DatagramPacket(body,body.length));
                DatagramPacket reply=new DatagramPacket(new byte[2048],2048);
                udp.receive(reply);
                if(Arrays.equals(body,Arrays.copyOf(reply.getData(),reply.getLength())))result|=1<<slot;
            }catch(IOException loss){ /* Record each sized probe independently. */ }
            slot++;
        }
        int state=1, received=0, fault=0;
        long start=android.os.SystemClock.elapsedRealtime();
        try(Socket tcp=new Socket()){
            tcp.connect(new InetSocketAddress(origin,shortTCP?45925:45924),2500);
            tcp.setSoTimeout(2500);
            byte[] body=data(shortTCP?137:6553,salt);
            state=2;
            tcp.getOutputStream().write(body);
            if(!shortTCP)tcp.shutdownOutput();
            state=3;
            byte[] reply=new byte[body.length];
            java.io.InputStream read=tcp.getInputStream();
            while(received<reply.length){
                int n=read.read(reply,received,reply.length-received);
                if(n<0)throw new java.io.EOFException();
                received+=n;
            }
            state=4;
            if(Arrays.equals(body,reply)&&read.read()==-1){result|=8;state=5;}
            else fault=4;
        }catch(java.net.SocketTimeoutException loss){fault=1;}
         catch(java.io.EOFException loss){fault=2;}
         catch(IOException loss){fault=3;}
        return new int[]{result,state,fault,received,(int)(android.os.SystemClock.elapsedRealtime()-start)};
    }

    // H3092 fixture only. A real ordinary UID opens unbound sockets to
    // one isolated origin. An inner-IP ping runs independently of these downloads.
    private void h3092Load(Bundle out) throws Exception {
        final String lease=args.getString("lease");
        if(lease==null||!lease.matches("10\\.66\\.0\\.[0-9]{1,3}"))
            throw new IllegalArgumentException("expected fixture's authenticated lease");
        final InetAddress host=InetAddress.getByAddress(new byte[]{(byte)198,19,79,2});
        final java.nio.charset.Charset ascii=java.nio.charset.StandardCharsets.US_ASCII;
        final int workers=6, size=512*1024;
        final long[] bytes=new long[workers], slowest=new long[workers];
        final int[] ok=new int[workers], error=new int[workers];
        final String[] first=new String[workers];
        final Thread[] threads=new Thread[workers];
        Bundle status=new Bundle();
        status.putString("h3092_load","ACTIVE");
        sendStatus(1,status);
        final long t0=SystemClock.elapsedRealtime(), deadline=t0+45000;
        for(int w=0;w<workers;w++){
            final int slot=w;
            threads[w]=new Thread(()->{
                int serial=0;byte[] buf=new byte[16384],header=new byte[4096];
                while(SystemClock.elapsedRealtime()+1000<deadline) {
                    int begin=(((serial++*13)+slot*7)%384)*4096;
                    long started=SystemClock.elapsedRealtime();
                    String phase="DIAL";
                    try(Socket s=new Socket()) {
                        s.connect(new InetSocketAddress(host,45936),3200);
                        if(!lease.equals(s.getLocalAddress().getHostAddress())){
                            throw new IllegalStateException("source_not_tun");
                        }
                        s.setSoTimeout(3200);
                        s.getOutputStream().write(("GET /owned-media HTTP/1.1\r\nHost: owned.test\r\nRange: bytes="+begin+"-"+(begin+size-1)+"\r\nConnection: close\r\n\r\n").getBytes(ascii));
                        phase="HEADER";
                        java.io.InputStream in=new java.io.BufferedInputStream(s.getInputStream());
                        int n=0,tail=0;
                        do{
                            int c=in.read(); if(c<0||n==header.length)throw new IOException("header ended");
                            header[n++]=(byte)c;tail=(tail<<8)|c;
                        }while(tail!=0x0d0a0d0a);
                        String h=new String(header,0,n,ascii);
                        if(!h.startsWith("HTTP/1.1 206 ")||!h.contains("\r\nContent-Length: "+size+"\r\n")||
                           !h.contains("\r\nContent-Range: bytes "+begin+"-"+(begin+size-1)+"/2097152\r\n"))
                            throw new IOException("wrong owned response");
                        phase="BODY";
                        int received=0;
                        while(received<size){
                            int got=in.read(buf,0,Math.min(buf.length,size-received));
                            if(got<0)throw new IOException("early EOF");
                            for(int j=0;j<got;j++)if(buf[j]!=(byte)0x5A)throw new IOException("wrong payload");
                            bytes[slot]+=got;received+=got;
                        }
                        ok[slot]++;
                        slowest[slot]=Math.max(slowest[slot],SystemClock.elapsedRealtime()-started);
                    } catch(Exception e) {
                        error[slot]++;
                        if(first[slot]==null)first[slot]=(started-t0)+":"+phase+":"+e.getClass().getSimpleName();
                        if(e instanceof IllegalStateException)break;
                        SystemClock.sleep(100);
                    }
                }
            },"owned-media-"+w);
            threads[w].start();
        }
        for(Thread t:threads){t.join(49000);if(t.isAlive())throw new IllegalStateException("load worker did not finish");}
        long total=0,max=0;int done=0,bad=0;
        for(int i=0;i<workers;i++){total+=bytes[i];done+=ok[i];bad+=error[i];max=Math.max(max,slowest[i]);}
        out.putString("load_bytes",Long.toString(total));
        out.putInt("load_ranges",done);out.putInt("load_errors",bad);
        out.putString("load_first_error",Arrays.toString(first));
        out.putString("load_max_range_ms",Long.toString(max));
    }

    private void receivePrivatePeerHttp(Bundle out) throws Exception {
        String witness=args.getString("witness","");
        if (!witness.matches("[a-f0-9]{16}")) throw new IllegalArgumentException("invalid private test nonce");
        byte[] body=("h3131-android:"+witness).getBytes(StandardCharsets.US_ASCII);
        try (ServerSocket http=new ServerSocket()) {
            http.bind(new InetSocketAddress(InetAddress.getByName("10.67.0.42"),18080));
            http.setSoTimeout(18000);
            Bundle ready=new Bundle();
            ready.putString("h3131_listening","10.67.0.42:18080");
            sendStatus(1,ready);
            try (Socket peer=http.accept()) {
                peer.setSoTimeout(3500);
                String src=peer.getInetAddress().getHostAddress();
                if (!"10.67.0.1".equals(src)) throw new IllegalStateException("wrong server tunnel address: "+src);
                StringBuilder header=new StringBuilder();
                for (int i=0;i<2048&&!header.toString().endsWith("\r\n\r\n");i++) {
                    int value=peer.getInputStream().read();
                    if (value<0) break;
                    header.append((char)value);
                }
                if (!header.toString().startsWith("GET /"+witness+" HTTP/") ||
                        !header.toString().endsWith("\r\n\r\n"))
                    throw new IllegalStateException("expected the unique HTTP request");
                peer.getOutputStream().write(("HTTP/1.1 200 OK\r\nContent-Length: "+body.length+
                    "\r\nConnection: close\r\n\r\n").getBytes(StandardCharsets.US_ASCII));
                peer.getOutputStream().write(body);
                peer.getOutputStream().flush();
                out.putString("h3131_http_source",src);
                out.putString("h3131_tun_listener","10.67.0.42:18080");
            }
        }
    }

    @Override public void onStart() {
        Bundle out = new Bundle();
        String stage = "uid";
        try {
            int uid = Process.myUid();
            if (uid < 10000 || uid != getTargetContext().getApplicationInfo().uid) {
                throw new IllegalStateException("expected ordinary application UID");
            }
            out.putInt("uid", uid);
            String phase = args.getString("phase", "business");
            if ("network".equals(phase)) {
                stage = "network";
                findPhysicalNetwork(out);
                out.putString("result", "PASS");
                finish(Activity.RESULT_OK, out);
                return;
            }
            if ("h3246-mixed".equals(phase)) {
                stage="h3246-foreground";enterForeground(out);
                stage="h3246-owned-mixed";H3246Mixed.run(args,out);
                if(!windowFocused()||importance()!=ActivityManager.RunningAppProcessInfo.IMPORTANCE_FOREGROUND)throw new IllegalStateException("mixed foreground lost");
                out.putString("result","PASS");finishTraffic(Activity.RESULT_OK,out);return;
            }
            if ("h3131-private-inbound".equals(phase)) {
                stage="h3131-private-http";
                receivePrivatePeerHttp(out);
                out.putString("result","PASS");
                finishTraffic(Activity.RESULT_OK,out);
                return;
            }
            if ("h3092-stall-load".equals(phase)) {
                stage="h3092-foreground";
                enterForeground(out);
                stage="h3092-owned-range-load";
                h3092Load(out);
                out.putString("result","PASS");
                finishTraffic(Activity.RESULT_OK,out);
                return;
            }
            if ("fec-switch-probe".equals(phase)) {
                stage="fec-switch-foreground";
                enterForeground(out);
                stage="fec-switch-owned-network";
                fecSwitchProbe(out);
                if (!windowFocused() || importance()!=ActivityManager.RunningAppProcessInfo.IMPORTANCE_FOREGROUND)
                    throw new IllegalStateException("probe lost ordinary app foreground");
                out.putString("result","PASS");
                finishTraffic(Activity.RESULT_OK,out);
                return;
            }
            if ("family-route".equals(phase)) {
                stage="family-route";
                enterForeground(out);
                checkFamily(out);
                out.putString("result","PASS");
                finishTraffic(Activity.RESULT_OK,out);
                return;
            }
            if ("system-dns-qual".equals(phase)) {
                stage="system-dns-qual";
                enterForeground(out);
                systemDnsQual(out);
                out.putString("result","PASS");
                finishTraffic(Activity.RESULT_OK,out);
                return;
            }
            if ("dns-socket-owner".equals(phase)) {
                stage="dns-socket-owner-foreground";
                enterForeground(out);
                stage="dns-socket-owner-exact-network";
                verifyDnsSocketOwner(out);
                if (!windowFocused() || importance()!=ActivityManager.RunningAppProcessInfo.IMPORTANCE_FOREGROUND)
                    throw new IllegalStateException("ordinary DNS probe lost foreground focus");
                out.putString("result","PASS");
                finishTraffic(Activity.RESULT_OK,out);
                return;
            }
            if ("ipv6-privacy".equals(phase)) {
                stage="ipv6-privacy-foreground";
                enterForeground(out);
                stage="ipv6-privacy-literal-io";
                IPv6Privacy.run(args,out);
                out.putString("app_window_focused_after",Boolean.toString(windowFocused()));
                if (!windowFocused() || importance()!=ActivityManager.RunningAppProcessInfo.IMPORTANCE_FOREGROUND)
                    throw new IllegalStateException("ordinary IPv6 privacy app lost focus");
                out.putString("result","PASS");
                finishTraffic(Activity.RESULT_OK,out);
                return;
            }
            if ("non-dns-tcp".equals(phase)) {
                stage="non-dns-tcp-foreground";
                enterForeground(out);
                stage="non-dns-tcp-business";
                verifyNonDnsTcp(out);
                out.putString("result","PASS");
                finishTraffic(Activity.RESULT_OK,out);
                return;
            }
            if ("audited-dns".equals(phase)) {
                stage="audited-dns-foreground";
                enterForeground(out);
                stage="audited-dns-business";
                DnsAudit.run(getTargetContext(),args,out);
                if (!windowFocused() || importance()!=ActivityManager.RunningAppProcessInfo.IMPORTANCE_FOREGROUND)
                    throw new IllegalStateException("ordinary DNS audit app lost focus");
                out.putString("result","PASS");
                finishTraffic(Activity.RESULT_OK,out);
                return;
            }
            if ("managed-dns".equals(phase)) {
                stage="managed-dns-foreground";
                enterForeground(out);
                stage="managed-dns-business";
                verifyManagedDns(out);
                if (!windowFocused() || importance()!=ActivityManager.RunningAppProcessInfo.IMPORTANCE_FOREGROUND)
                    throw new IllegalStateException("ordinary managed DNS app lost focus");
                out.putString("result","PASS");
                finishTraffic(Activity.RESULT_OK,out);
                return;
            }
            if ("system-dns".equals(phase)) {
                stage="dns-foreground";
                enterForeground(out);
                stage="dns-lookup";
                verifyPlatformDns(out);
                if (!windowFocused() || importance()!=ActivityManager.RunningAppProcessInfo.IMPORTANCE_FOREGROUND) {
                    throw new IllegalStateException("ordinary DNS app lost foreground focus");
                }
                out.putString("result","PASS");
                finishTraffic(Activity.RESULT_OK,out);
                return;
            }
            if ("scope-excluded".equals(phase)) {
                if (!"true".equals(args.getString("foreground","false"))) {
                    throw new IllegalArgumentException("route qualification requires an ordinary focused app");
                }
                out.putString("app_foreground_requested","true");
                stage = "excluded-foreground";
                enterForeground(out);
                stage = "excluded-origin-probe";
                proveExcluded(out);
                out.putString("app_window_focused_after",Boolean.toString(windowFocused()));
                if (!"true".equals(out.getString("app_window_focused_after")) ||
                        importance()!=ActivityManager.RunningAppProcessInfo.IMPORTANCE_FOREGROUND) {
                    throw new IllegalStateException("excluded ordinary app lost window focus");
                }
                out.putString("traffic_phase", phase);
                out.putString("result", "PASS");
                finishTraffic(Activity.RESULT_OK, out);
                return;
            }
            boolean directAlias = "wifi-direct-alias".equals(phase);
            boolean direct = directAlias || "wifi-control".equals(phase);
            if (!direct && !"business".equals(phase)) throw new IllegalArgumentException("unknown traffic phase");
            stage = "fixture-input";
            InetAddress target = InetAddress.getByAddress(direct ? new byte[] {10, (byte)248, 79, (byte)(directAlias ? 4 : 2)}
                                                                : new byte[] {(byte)198, 19, 79, 2});
            String expected = args.getString("lease");
            if (expected == null || (direct ? !"10.248.79.3".equals(expected)
                                            : !expected.matches("10\\.66\\.0\\.[0-9]{3}"))) {
                throw new IllegalArgumentException("unexpected fixture source expectation");
            }
            int udpPort = direct ? UDP + 2 : UDP;
            int tcpPort = direct ? TCP + 2 : TCP;
            out.putString("socket_path", "default-unbound");
            out.putString("traffic_phase", phase);
            boolean wantForeground = "true".equals(args.getString("foreground","false"));
            out.putString("app_foreground_requested", Boolean.toString(wantForeground));
            out.putInt("app_importance", importance());
            if (wantForeground) {
                stage = "foreground";
                enterForeground(out);
            }
            int salt = Integer.parseInt(args.getString("salt"));
            int max = Integer.parseInt(args.getString("udp_mtu"));
            if (max < 1010 || max > 1432) throw new IllegalArgumentException("unexpected UDP MTU");
            ByteArrayOutputStream udpUp = new ByteArrayOutputStream();
            ByteArrayOutputStream udpDown = new ByteArrayOutputStream();
            stage = "udp-open";
            try (DatagramSocket sock = new DatagramSocket()) {
                sock.setSoTimeout(9000);
                stage = "udp-connect";
                sock.connect(target, udpPort);
                String source = sock.getLocalAddress().getHostAddress();
                out.putString("udp_source", source);
                out.putInt("udp_local_port", sock.getLocalPort());
                int index = 0;
                for (int n : new int[] {47, 512, 987, max}) {
                    byte[] send = data(n, salt + index);
                    stage = "udp-send-" + index;
                    sock.send(new DatagramPacket(send, send.length));
                    if (!expected.equals(source)) throw new IllegalStateException("unexpected UDP selected source " + source);
                    udpUp.write(send);
                    DatagramPacket packet = new DatagramPacket(new byte[2048], 2048);
                    stage = "udp-recv-" + index;
                    sock.receive(packet);
                    byte[] recv = Arrays.copyOf(packet.getData(), packet.getLength());
                    if (!Arrays.equals(data(n, salt + 32 + index), recv)) throw new IllegalStateException("UDP hash/bytes");
                    udpDown.write(recv);
                    index++;
                    out.putInt("udp_echoes_completed",index);
                }
                out.putString("udp_up", sha(udpUp.toByteArray()));
                out.putString("udp_down", sha(udpDown.toByteArray()));
                out.putString("udp_datagrams", "4");
            }
            stage = "tcp-open";
            try (Socket sock = new Socket()) {
                stage = "tcp-connect";
                sock.connect(new InetSocketAddress(target, tcpPort), 9000);
                String source = sock.getLocalAddress().getHostAddress();
                out.putString("tcp_source", source);
                out.putInt("tcp_local_port", sock.getLocalPort());
                if (!expected.equals(source)) throw new IllegalStateException("unexpected TCP selected source " + source);
                sock.setSoTimeout(12000);
                byte[] send = data(65573, salt + 64);
                stage = "tcp-send";
                sock.getOutputStream().write(send);
                sock.shutdownOutput();
                stage = "tcp-recv-eof";
                ByteArrayOutputStream rx = new ByteArrayOutputStream();
                byte[] chunk = new byte[32768];
                for (int n; (n = sock.getInputStream().read(chunk)) != -1;) {
                    rx.write(chunk, 0, n);
                    if (rx.size() > 131101) throw new IllegalStateException("oversize TCP response");
                }
                if (!Arrays.equals(rx.toByteArray(), data(131101, salt + 96))) throw new IllegalStateException("TCP hash/bytes");
                out.putString("tcp_up", sha(send));
                out.putString("tcp_down", sha(rx.toByteArray()));
                out.putString("tcp_eof", "true");
            }
            if (wantForeground) {
                stage = "foreground-after";
                out.putString("app_window_focused_after", Boolean.toString(windowFocused()));
                if (!"true".equals(out.getString("app_window_focused_after"))
                        || importance()!=ActivityManager.RunningAppProcessInfo.IMPORTANCE_FOREGROUND) {
                    throw new IllegalStateException("ordinary app lost foreground focus during traffic");
                }
            }
            out.putString("result", "PASS");
            finishTraffic(Activity.RESULT_OK, out);
        } catch (Exception err) {
            out.putString("result", "FAIL");
            out.putString("error_stage", stage);
            out.putString("error", err.toString());
            finishTraffic(Activity.RESULT_CANCELED, out);
        }
    }
}
