package org.wbdnext.roottraffic;

import android.content.Context;
import android.net.ConnectivityManager;
import android.net.LinkProperties;
import android.net.Network;
import android.net.NetworkCapabilities;
import android.os.Bundle;
import java.io.ByteArrayOutputStream;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.InputStream;
import java.net.DatagramPacket;
import java.net.DatagramSocket;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.net.SocketTimeoutException;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

/** Ordinary UID, only the private origin and selected Wi-Fi DNS in the CI test. */
final class DnsAudit {
    private static final byte[] DNS={10,(byte)248,79,4};
    private static final byte[] HTTP_ORIGIN={(byte)198,19,79,2};
    private static final int DNS_CAP=4096;
    private static final int HTTP_PORT=45917;
    private static final int HTTP_BYTES=4099;

    private static void require(boolean ok,String literal) {
        if(!ok)throw new IllegalStateException(literal);
    }
    private static byte[] name(String input) throws Exception {
        ByteArrayOutputStream bytes=new ByteArrayOutputStream();
        for(String part:input.split("[.]")){
            require(part.matches("[a-z0-9-]{1,63}"),"owned DNS label");
            bytes.write(part.length());
            bytes.write(part.getBytes(StandardCharsets.US_ASCII));
        }
        bytes.write(0);
        return bytes.toByteArray();
    }
    private static byte[] query(String hostname,int id,int type,int edns) throws Exception {
        ByteArrayOutputStream bytes=new ByteArrayOutputStream();
        DataOutputStream o=new DataOutputStream(bytes);
        o.writeShort(id);o.writeShort(0x100);o.writeShort(1);o.writeShort(0);o.writeShort(0);
        o.writeShort(edns==0?0:1);
        o.write(name(hostname));o.writeShort(type);o.writeShort(1);
        if(edns!=0){
            o.writeByte(0);o.writeShort(41);o.writeShort(edns);o.writeInt(0);o.writeShort(0);
        }
        return bytes.toByteArray();
    }
    private static int u16(byte[] data,int at) {
        require(at>=0&&at+2<=data.length,"bounded DNS word");
        return (data[at]&255)<<8 | data[at+1]&255;
    }
    private static int skipOwner(byte[] data,int at) {
        for(int i=0;i<64;i++){
            require(at<data.length,"bounded DNS owner");
            int n=data[at++]&255;
            if(n==0)return at;
            if((n&0xc0)==0xc0){
                require(at<data.length,"bounded compressed DNS owner");
                require(((n&0x3f)<<8 | data[at]&255)<at-1,"backward compressed DNS owner");
                return at+1;
            }
            require(n<=63&&at+n<=data.length,"bounded uncompressed DNS owner");
            at+=n;
        }
        throw new IllegalStateException("long DNS owner");
    }
    private static final class RR {
        final int type;
        final byte[] data;
        RR(int t,byte[] d){type=t;data=d;}
    }
    private static final class Reply {
        final int rcode,bytes;
        final boolean tc;
        final List<RR> answers=new ArrayList<>();
        Reply(byte[] data,byte[] q,int questionLength) {
            bytes=data.length;
            require(bytes>=questionLength&&u16(data,0)==u16(q,0)&&u16(data,4)==1
                    &&(u16(data,2)&0x8000)!=0,"exact DNS response header");
            require(Arrays.equals(Arrays.copyOfRange(q,12,questionLength),Arrays.copyOfRange(data,12,questionLength)),
                    "response changed DNS question");
            int flags=u16(data,2);
            rcode=flags&15;tc=(flags&0x0200)!=0;
            int n=u16(data,6),extra=u16(data,8)+u16(data,10),at=questionLength;
            require(n+extra<=96,"bounded DNS response records");
            for(int i=0;i<n+extra;i++){
                at=skipOwner(data,at);
                int type=u16(data,at),length=u16(data,at+8);
                require(at+10+length<=bytes,"bounded DNS RR");
                if(i<n)answers.add(new RR(type,Arrays.copyOfRange(data,at+10,at+10+length)));
                at+=10+length;
            }
            require(at==bytes,"trailing DNS bytes");
        }
    }
    private static Reply exchange(Network net,String host,int type,int id,int edns,boolean tcp) throws Exception {
        InetAddress endpoint=InetAddress.getByAddress(DNS);
        byte[] q=query(host,id,type,edns);
        int head=12+name(host).length+4;
        if(tcp){
            try(Socket s=new Socket()){
                net.bindSocket(s);
                s.connect(new InetSocketAddress(endpoint,53),5000);
                s.setSoTimeout(7000);
                DataOutputStream w=new DataOutputStream(s.getOutputStream());
                w.writeShort(q.length);w.write(q);w.flush();
                DataInputStream in=new DataInputStream(s.getInputStream());
                int n=in.readUnsignedShort();
                require(n>=12&&n<=16384,"bounded exact DNS TCP frame");
                byte[] body=new byte[n];in.readFully(body);
                return new Reply(body,q,head);
            }
        }
        try(DatagramSocket s=new DatagramSocket(null)){
            net.bindSocket(s);s.connect(endpoint,53);s.setSoTimeout(7000);
            s.send(new DatagramPacket(q,q.length));
            DatagramPacket p=new DatagramPacket(new byte[DNS_CAP],DNS_CAP);
            s.receive(p);
            return new Reply(Arrays.copyOf(p.getData(),p.getLength()),q,head);
        }
    }
    private static Network wifi(Context c,long handle) throws Exception {
        ConnectivityManager mgr=(ConnectivityManager)c.getSystemService(Context.CONNECTIVITY_SERVICE);
        require(mgr!=null,"selected Wi-Fi manager");
        for(Network n:mgr.getAllNetworks()){
            NetworkCapabilities cap=mgr.getNetworkCapabilities(n);
            LinkProperties lp=mgr.getLinkProperties(n);
            if(n.getNetworkHandle()==handle&&cap!=null&&cap.hasTransport(NetworkCapabilities.TRANSPORT_WIFI)
                &&lp!=null&&lp.getDnsServers().contains(InetAddress.getByAddress(DNS)))return n;
        }
        throw new IllegalStateException("selected Wi-Fi DNS contract absent");
    }
    private static void address(Reply r,int kind,String ip) throws Exception {
        byte[] want=InetAddress.getByName(ip).getAddress(); // all arguments are fixture numeric literals
        require(r.rcode==0&&!r.tc&&r.answers.size()==1&&r.answers.get(0).type==kind
               &&Arrays.equals(r.answers.get(0).data,want),"incorrect private authority answer");
    }
    private static void txt(Reply r,int count,int low,int high) throws Exception {
        require(!r.tc&&r.rcode==0&&r.answers.size()==count&&r.bytes>=low&&r.bytes<=high,"DNS TXT sized RRset");
        for(int i=0;i<count;i++){
            RR each=r.answers.get(i);
            byte[] expected=new byte[231];
            Arrays.fill(expected,(byte)'x');
            expected[0]=(byte)230;expected[1]=(byte)('0'+i/10);expected[2]=(byte)('0'+i%10);expected[3]='-';
            require(each.type==16&&Arrays.equals(each.data,expected),"DNS TXT body mismatch");
        }
    }
    private static String line(InputStream in) throws Exception {
        ByteArrayOutputStream row=new ByteArrayOutputStream();
        for(int ch;(ch=in.read())!=-1;){
            if(ch=='\n'){
                byte[] b=row.toByteArray();
                require(b.length>0&&b[b.length-1]=='\r',"exact private HTTP framing");
                return new String(b,0,b.length-1,StandardCharsets.US_ASCII);
            }
            require(row.size()<512,"bounded HTTP header");
            row.write(ch);
        }
        throw new IllegalStateException("HTTP before EOF");
    }
    private static void http(String host,String lease) throws Exception {
        InetAddress[] resolved=InetAddress.getAllByName(host); // ordinary Android system resolution, not the explicit UDP helper
        require(resolved.length==1&&Arrays.equals(resolved[0].getAddress(),HTTP_ORIGIN),"ordinary DNS HTTP origin");
        try(Socket s=new Socket()){
            s.connect(new InetSocketAddress(resolved[0],HTTP_PORT),5000); // no bind, no setNetwork
            require(lease.equals(s.getLocalAddress().getHostAddress()),"HTTP escaped authenticated UID route");
            s.setSoTimeout(7000);
            httpBody(s,host,HTTP_PORT);
        }
    }

    static void httpBody(Socket s,String host,int port) throws Exception {
        s.getOutputStream().write(("GET /owned HTTP/1.1\r\nHost: "+host+":"+port+
            "\r\nConnection: close\r\n\r\n").getBytes(StandardCharsets.US_ASCII));
        InputStream in=s.getInputStream();
        require("HTTP/1.0 200 OK".equals(line(in)),"actual private HTTP success");
        boolean length=false,closed=false;
        for(int i=0;i<12;i++){
            String h=line(in);
            if(h.isEmpty()){closed=true;break;}
            if(h.equalsIgnoreCase("Content-Length: "+HTTP_BYTES))length=true;
        }
        require(length&&closed,"exact HTTP payload length");
        byte[] body=new byte[HTTP_BYTES],want=new byte[HTTP_BYTES];
        new DataInputStream(in).readFully(body);
        for(int i=0;i<want.length;i++)want[i]=(byte)((i*17+i/251+13)&255);
        require(MessageDigest.isEqual(MessageDigest.getInstance("SHA-256").digest(want),
                MessageDigest.getInstance("SHA-256").digest(body))&&in.read()==-1,"HTTP exact payload and EOF");
    }

    static void run(Context c,Bundle args,Bundle out) throws Exception {
        String nonce=args.getString("dns_nonce"),role=args.getString("dns_role"),policy=args.getString("dns_policy");
        require(nonce!=null&&nonce.matches("[0-9a-f]{16}"),"owned DNS nonce");
        boolean selected="selected".equals(role);
        require(selected||"excluded".equals(role),"ordinary audit role");
        require("system".equals(policy)||"tunnel".equals(policy)||"physical".equals(policy)||"cn".equals(policy),
                "bounded DNS policy");
        String suffix="."+nonce+".m0.test";
        String digit=!selected||"system".equals(policy)?"41":"physical".equals(policy)?"43":"42";
        int id=17500;
        Network net=wifi(c,Long.parseLong(args.getString("dns_handle")));
        out.putString("dns_audit_stage","platform-a");
        InetAddress[] ordinary=InetAddress.getAllByName("a"+suffix);
        require(ordinary.length==1&&ordinary[0].getHostAddress().equals("192.0.2."+digit),"ordinary platform DNS A");
        out.putString("dns_audit_platform_a","true");
        boolean emptyAAAA="1".equals(args.getString("managed_empty_aaaa"));
        if(!selected){
            if(emptyAAAA){
                address(exchange(net,"aaaa"+suffix,28,id++,0,false),28,"2001:db8::"+digit);
                out.putString("dns_audit_aaaa","EXCLUDED_UPSTREAM_ANSWER");
            }
            return;
        }
        out.putString("dns_audit_stage","typed-aaaa-cname");
        if(emptyAAAA){
            Reply udp=exchange(net,"aaaa"+suffix,28,id++,0,false);
            Reply tcp=exchange(net,"aaaa"+suffix,28,id++,DNS_CAP,true);
            require(udp.rcode==0&&!udp.tc&&udp.answers.isEmpty() &&
                    tcp.rcode==0&&!tcp.tc&&tcp.answers.isEmpty(),"ordinary app UDP/TCP AAAA NODATA");
            out.putString("dns_audit_aaaa","NOERROR_NODATA_UDP_AND_TCP");
        }else{
            address(exchange(net,"aaaa"+suffix,28,id++,0,false),28,"2001:db8::"+digit);
            out.putString("dns_audit_aaaa","UPSTREAM_ANSWER");
        }
        Reply alias=exchange(net,"alias"+suffix,1,id++,0,false);
        require(alias.rcode==0&&!alias.tc&&alias.answers.size()==2&&alias.answers.get(0).type==5
                &&Arrays.equals(alias.answers.get(0).data,name("target"+suffix))&&alias.answers.get(1).type==1
                &&Arrays.equals(alias.answers.get(1).data,InetAddress.getByName("192.0.2."+digit).getAddress()),
                "complete private CNAME chain");
        if("cn".equals(policy)){
            address(exchange(net,"cn-a"+suffix,1,id++,0,false),1,"192.0.2.43");
            address(exchange(net,"global-a"+suffix,1,id++,0,false),1,"192.0.2.42");
        }
        out.putString("dns_audit_stage","negative-rcode");
        String[] labels={"missing","refused","servfail"};
        int[] codes={3,5,2};
        for(int i=0;i<labels.length;i++){
            Reply r=exchange(net,labels[i]+suffix,1,id++,0,false);
            require(r.rcode==codes[i]&&!r.tc&&r.answers.isEmpty(),"DNS exact negative RCODE");
        }
        out.putString("dns_audit_negative_rcodes","3,5,2");
        out.putString("dns_audit_stage","explicit-tcp");
        address(exchange(net,"stream"+suffix,1,id++,0,true),1,"192.0.2."+digit);
        out.putString("dns_audit_explicit_tcp","true");
        out.putString("dns_audit_stage","http-fetch");
        http("fetch"+suffix,args.getString("dns_lease"));
        out.putString("dns_audit_http","true");
        if("1".equals(args.getString("owned_ipv6_probe")))m0_android_root_dns_v6.run("v6"+suffix,out);
        if(args.containsKey("owned_https_ca_der"))OwnedHttps.run(args,out,suffix,HTTP_ORIGIN);
        out.putString("dns_audit_stage","edns4096-tc-tcp");
        Reply local=exchange(net,"tc-large"+suffix,16,id++,DNS_CAP,false);
        require(local.rcode==0&&local.tc&&local.answers.isEmpty(),"local app TC above EDNS4096");
        Reply full=exchange(net,"tc-large"+suffix,16,id++,DNS_CAP,true);
        txt(full,19,4097,16384);
        out.putInt("dns_audit_tc_tcp_bytes",full.bytes);
        out.putString("dns_audit_stage","large-udp");
        try{
            Reply large=exchange(net,"large-udp"+suffix,16,id++,DNS_CAP,false);
            if(large.tc&&large.rcode==0){
                txt(exchange(net,"large-udp"+suffix,16,id++,DNS_CAP,true),8,1501,4096);
                out.putString("dns_audit_large_app","APP_TC_TCP_FULL");
            }else if(large.rcode==2){
                out.putString("dns_audit_large_app","SERVFAIL");
            }else{
                txt(large,8,1501,4096);
                out.putString("dns_audit_large_app","UDP_FULL");
                out.putInt("dns_audit_large_udp_bytes",large.bytes);
            }
        }catch(SocketTimeoutException e){
            out.putString("dns_audit_large_app","TIMEOUT");
        }
        out.putString("dns_audit_stage","no-tc-no-app-retry");
        try{
            Reply late=exchange(net,"no-tc"+suffix,1,id++,DNS_CAP,false);
            if(late.rcode==2){
                out.putString("dns_audit_no_tc_app","SERVFAIL");
            }else{
                address(late,1,"192.0.2."+digit);
                out.putString("dns_audit_no_tc_app","A");
            }
        }catch(SocketTimeoutException e){
            out.putString("dns_audit_no_tc_app","TIMEOUT");
        }
        out.putString("dns_audit_stage","COMPLETE");
    }
}
