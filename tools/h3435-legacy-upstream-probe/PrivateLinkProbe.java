package org.wbdnext.rootlessprobe;

// H3435 exact isolated link-client helper from H3420 source 3f63294e;
// only target is private AVD runner host alias, nonce matched.
import android.os.ParcelFileDescriptor;
import android.system.Os;
import android.system.OsConstants;
import android.system.StructPollfd;
import org.json.JSONObject;
import java.security.SecureRandom;
import java.util.Arrays;

final class PrivateLinkProbe {
    private final JSONObject out;
    private final String token;
    private static final byte[] TARGET={(byte)10,0,2,2}; private static final int PORT=34320;
    PrivateLinkProbe(JSONObject out,String token){
        if(!token.matches("[0-9a-f]{32}"))throw new IllegalArgumentException("runner nonce required");
        this.out=out;this.token=token;
    }
    private void put(String k,Object v)throws Exception{out.put(k,v==null?JSONObject.NULL:v);}
    private static String describe(Throwable t){return t.toString();}
    // Isolated standard Ethernet/IPv4 link client. Target is AVD's own host loopback alias only.
    private static int u16(byte[] b,int o){return ((b[o]&255)<<8)|(b[o+1]&255);}
    private static void s16(byte[] b,int o,int x){b[o]=(byte)(x>>8);b[o+1]=(byte)x;}
    private static int checksum(byte[] b,int pos,int len){
        long sum=0; for(int i=0;i<len;i+=2)sum+=((b[pos+i]&255)<<8)+(i+1<len?(b[pos+i+1]&255):0);
        while((sum>>>16)!=0)sum=(sum&65535)+(sum>>>16);return (int)(~sum)&65535;
    }
    private static String ip(byte[] a){return (a[0]&255)+"."+(a[1]&255)+"."+(a[2]&255)+"."+(a[3]&255);}
    static String hex(byte[] a){StringBuilder x=new StringBuilder();for(byte b:a)x.append(String.format("%02x",b&255));return x.toString();}
    private static byte[] at(byte[] a,int off,int count){return Arrays.copyOfRange(a,off,off+count);}
    private static boolean is(byte[] a,int off,byte[] want){return a.length>=off+want.length&&Arrays.equals(at(a,off,want.length),want);}
    private static void copy(byte[] a,byte[] b,int off){System.arraycopy(a,0,b,off,a.length);}
    private static byte[] broadcast(int n){byte[] a=new byte[n];Arrays.fill(a,(byte)255);return a;}
    private static byte[] bytes(String s){return s.getBytes(java.nio.charset.StandardCharsets.US_ASCII);}
    private static long now(){return System.nanoTime()/1000000;}
    private static byte[] readFrame(ParcelFileDescriptor fd,int ms)throws Exception{
        StructPollfd p=new StructPollfd();p.fd=fd.getFileDescriptor();p.events=(short)OsConstants.POLLIN;
        if(Os.poll(new StructPollfd[]{p},ms)<=0||(p.revents&OsConstants.POLLIN)==0)return null;
        byte[] b=new byte[4096];int n=Os.read(fd.getFileDescriptor(),b,0,b.length);return n>0?at(b,0,n):null;
    }
    private static void send(ParcelFileDescriptor fd,byte[] b)throws Exception{if(Os.write(fd.getFileDescriptor(),b,0,b.length)!=b.length)throw new IllegalStateException("short TAP write");}
    private static byte[] udp(byte[] srcMac,byte[] dstMac,byte[] src,byte[] dst,int sport,int dport,byte[] payload){
        byte[] b=new byte[42+payload.length];copy(dstMac,b,0);copy(srcMac,b,6);s16(b,12,0x0800);
        b[14]=0x45;s16(b,16,b.length-14);b[22]=64;b[23]=17;copy(src,b,26);copy(dst,b,30);s16(b,24,checksum(b,14,20));
        s16(b,34,sport);s16(b,36,dport);s16(b,38,payload.length+8);copy(payload,b,42);return b;
    }
    private static int udpOffset(byte[] b){
        if(b==null||b.length<42||u16(b,12)!=0x0800||(b[14]>>>4&15)!=4||(b[23]&255)!=17)return -1;
        int h=(b[14]&15)*4;int u=14+h;
        if(h<20||b.length<u+8)return -1;
        int n=u16(b,u+4);return n>=8&&u+n<=b.length?u:-1;
    }
    static final class Lease {byte[] mac,xid,addr,server,router,mask;}
    private static byte[] dhcpRequest(Lease l,int type){
        byte[] p=new byte[300];p[0]=1;p[1]=1;p[2]=6;copy(l.xid,p,4);s16(p,10,0x8000);copy(l.mac,p,28);
        p[236]=99;p[237]=(byte)130;p[238]=83;p[239]=99;
        int i=240;p[i++]=53;p[i++]=1;p[i++]=(byte)type;
        p[i++]=61;p[i++]=7;p[i++]=1;copy(l.mac,p,i);i+=6;
        if(type==3){p[i++]=50;p[i++]=4;copy(l.addr,p,i);i+=4;p[i++]=54;p[i++]=4;copy(l.server,p,i);i+=4;}
        p[i++]=55;p[i++]=4;p[i++]=1;p[i++]=3;p[i++]=6;p[i++]=51;p[i++]=(byte)255;
        return udp(l.mac,broadcast(6),new byte[4],broadcast(4),68,67,p);
    }
    private static java.util.Map<Integer,byte[]> options(byte[] p,int d,int end){
        java.util.Map<Integer,byte[]> m=new java.util.HashMap<>();
        for(int i=d+240;i<end;){int c=p[i++]&255;if(c==255)break;if(c==0)continue;if(i>=end)break;
            int n=p[i++]&255;if(i+n>end)break;m.put(c,at(p,i,n));i+=n;}
        return m;
    }
    private static byte[] opt4(java.util.Map<Integer,byte[]> m,int c){byte[] a=m.get(c);return a!=null&&a.length>=4?at(a,0,4):null;}
    private boolean dhcpStage(ParcelFileDescriptor fd,Lease l,int request,int expected)throws Exception{
        long finish=now()+18000,next=0;
        while(now()<finish){
            if(now()>=next){send(fd,dhcpRequest(l,request));next=now()+2000;}
            byte[] b=readFrame(fd,350);int u=udpOffset(b);if(u<0)continue;
            int d=u+8,e=u+u16(b,u+4);
            if(e<d+240||u16(b,u)!=67||u16(b,u+2)!=68||b[d]!=2||!is(b,d+4,l.xid)||!is(b,d+28,l.mac)
                ||u16(b,d+236)!=0x6382||u16(b,d+238)!=0x5363)continue;
            java.util.Map<Integer,byte[]> m=options(b,d,e);byte[] t=m.get(53);
            if(t==null||t.length!=1)continue;
            if((t[0]&255)==6){put("dhcp_nak",true);return false;}
            if((t[0]&255)!=expected)continue;
            byte[] yi=at(b,d+16,4),server=opt4(m,54),router=opt4(m,3),mask=opt4(m,1);
            if(Arrays.equals(yi,new byte[4])||server==null)continue;
            if(expected==2){l.addr=yi;l.server=server;l.router=router;l.mask=mask;put("dhcp_offer",ip(yi));return true;}
            if(!Arrays.equals(yi,l.addr)||!Arrays.equals(server,l.server))continue;
            if(router!=null)l.router=router;if(mask!=null)l.mask=mask;
            put("dhcp_ack",ip(yi));byte[] seconds=m.get(51);
            if(seconds!=null&&seconds.length==4)put("lease_seconds",java.nio.ByteBuffer.wrap(seconds).getInt()&0xffffffffL);
            return true;
        }return false;
    }
    Lease dhcpLease(ParcelFileDescriptor fd)throws Exception{
        Lease l=new Lease();l.mac=new byte[6];l.xid=new byte[4];SecureRandom r=new SecureRandom();r.nextBytes(l.mac);r.nextBytes(l.xid);
        l.mac[0]=(byte)((l.mac[0]&0xfc)|2);put("client_mac",hex(l.mac));put("dhcp_xid",hex(l.xid));
        if(!dhcpStage(fd,l,1,2)){put("dhcp_roundtrip","NO_MATCHED_OFFER");return null;}
        if(!dhcpStage(fd,l,3,5)){put("dhcp_roundtrip","OFFER_BUT_NO_MATCHED_ACK");return null;}
        put("dhcp_roundtrip","PASS_DORA_MATCHED_ACK");put("lease_address",ip(l.addr));put("dhcp_server",ip(l.server));
        put("router",l.router==null?null:ip(l.router));put("subnet_mask",l.mask==null?null:ip(l.mask));
        if(l.router==null||l.mask==null)return null;return l;
    }
    private static byte[] arpPacket(Lease l,byte[] dstMac,byte[] targetMac,byte[] targetIp,int op){
        byte[] b=new byte[42];copy(dstMac,b,0);copy(l.mac,b,6);s16(b,12,0x0806);s16(b,14,1);s16(b,16,0x0800);b[18]=6;b[19]=4;s16(b,20,op);
        copy(l.mac,b,22);copy(l.addr,b,28);copy(targetMac,b,32);copy(targetIp,b,38);return b;
    }
    private static boolean validArp(byte[] b){return b!=null&&b.length>=42&&u16(b,12)==0x0806&&u16(b,14)==1&&u16(b,16)==0x0800&&b[18]==6&&b[19]==4;}
    private static void answerArp(ParcelFileDescriptor fd,Lease l,byte[] b)throws Exception{
        if(validArp(b)&&u16(b,20)==1&&is(b,38,l.addr))send(fd,arpPacket(l,at(b,22,6),at(b,22,6),at(b,28,4),2));
    }
    byte[] arp(ParcelFileDescriptor fd,Lease l)throws Exception{
        long finish=now()+10000,next=0;
        while(now()<finish){if(now()>=next){send(fd,arpPacket(l,broadcast(6),new byte[6],l.router,1));next=now()+1000;}
            byte[] b=readFrame(fd,350);answerArp(fd,l,b);
            if(validArp(b)&&u16(b,20)==2&&is(b,28,l.router)&&is(b,38,l.addr)&&is(b,32,l.mac))return at(b,22,6);
        }return null;
    }
    boolean control()throws Exception{
        byte[] p=bytes("control/"+token),want=bytes("reply/control/"+token);
        try(java.net.DatagramSocket s=new java.net.DatagramSocket()){
            s.setSoTimeout(1500);s.connect(java.net.InetAddress.getByAddress(TARGET),PORT);
            for(int i=0;i<3;i++){
                s.send(new java.net.DatagramPacket(p,p.length));
                try{byte[] b=new byte[256];java.net.DatagramPacket r=new java.net.DatagramPacket(b,b.length);s.receive(r);if(Arrays.equals(at(r.getData(),r.getOffset(),r.getLength()),want))return true;}
                catch(java.net.SocketTimeoutException ignored){}
            }
        }catch(java.io.IOException e){put("runner_control_error",describe(e));}
        return false;
    }
    int udpProbe(ParcelFileDescriptor fd,Lease l,byte[] gw)throws Exception{
        int sport=38320,count=0;org.json.JSONArray received=new org.json.JSONArray();put("udp_target",ip(TARGET)+":"+PORT);put("udp_client_port",sport);
        for(int i=0;i<3;i++){
            byte[] p=bytes("h3435/"+token+"/"+i),want=bytes("reply/h3435/"+token+"/"+i);
            long finish=now()+5000,next=0;
            while(now()<finish){
                if(now()>=next){send(fd,udp(l.mac,gw,l.addr,TARGET,sport,PORT,p));next=now()+1200;}
                byte[] b=readFrame(fd,350);answerArp(fd,l,b);int u=udpOffset(b);if(u<0)continue;
                if(!is(b,26,TARGET)||!is(b,30,l.addr)||u16(b,u)!=PORT||u16(b,u+2)!=sport)continue;
                if(!Arrays.equals(at(b,u+8,u16(b,u+4)-8),want))continue;
                received.put(i);count++;break;
            }
        }
        put("udp_reply_ids",received);return count;
    }

}
