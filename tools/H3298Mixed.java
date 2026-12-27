package org.wbdnext.roottraffic;

import android.os.Bundle;
import android.os.SystemClock;
import java.io.*;
import java.net.*;
import java.nio.ByteBuffer;
import java.security.MessageDigest;
import java.util.*;
import java.util.concurrent.*;
import java.util.concurrent.locks.LockSupport;
import org.json.*;

final class H3246Mixed {
    static final int SECONDS=60, UDP_PORT=45942, PAYLOAD=192, PPS=100, BULK_PPS=2000;
    static final String HOST="198.19.79.2";
    static String hex(byte[] v){StringBuilder b=new StringBuilder();for(byte x:v)b.append(String.format(Locale.ROOT,"%02x",x&255));return b.toString();}
    static void check(boolean v,String msg)throws IOException{if(!v)throw new IOException(msg);}
    static void source(Socket s,String lease)throws IOException{check(lease.equals(s.getLocalAddress().getHostAddress()),"TCP not ordinary TUN lease "+s.getLocalAddress());}
    static long ms(){return SystemClock.elapsedRealtime();}
    static JSONObject flow(Socket s,boolean up,int idx,long start)throws Exception{
        byte[] a=new byte[16384];for(int i=0;i<a.length;i++)a[i]=(byte)((i*19+idx*37)%251);
        MessageDigest digest=MessageDigest.getInstance("SHA-256");long count=0;long[] bins=new long[SECONDS];InputStream in=s.getInputStream();OutputStream out=s.getOutputStream();
        boolean eof=false;String error=null;
        try{if(up){
            while(ms()<start+SECONDS*1000){out.write(a);digest.update(a);count+=a.length;long b=(ms()-start)/1000;if(b>=0&&b<SECONDS)bins[(int)b]+=a.length;}
            s.shutdownOutput();check(in.read()==75,"no receiver EOF receipt");check(in.read()==-1,"receiver not EOF");
        }else{
            while(true){int n=in.read(a);if(n<0)break;digest.update(a,0,n);count+=n;long b=(ms()-start)/1000;if(b>=0&&b<SECONDS)bins[(int)b]+=n;}
            out.write(75);out.flush();s.shutdownOutput();
        }
        check(count>0,"empty flow");eof=true;
        }catch(Exception e){error=e.toString();try{s.close();}catch(Exception ignored){}}
        return new JSONObject().put("flow",idx).put("bytes",count).put("sha256",hex(digest.digest())).put("bins",new JSONArray(bins)).put("eof",eof).put("error",error==null?JSONObject.NULL:error);
    }
    static final class UdpRx {
        final BitSet seen=new BitSet(); final ArrayList<Double> rtt=new ArrayList<>();
        final int[] bins=new int[SECONDS];
    }
    static byte[] payload(int seq,long stamp,int size){
        byte[] a=new byte[size];ByteBuffer.wrap(a).putInt(seq).putLong(stamp);
        for(int k=12;k<size;k++)a[k]=(byte)((seq+k)%251);
        return a;
    }
    static UdpRx receive(DatagramSocket s,long start,int pps,boolean send,boolean echo,int size)throws Exception{
        UdpRx result=new UdpRx();byte[] arr=new byte[size];int total=SECONDS*pps;
        s.setSoTimeout(200);
        while(System.nanoTime()<start+(SECONDS+5L)*1_000_000_000L){
            DatagramPacket d=new DatagramPacket(arr,arr.length);
            try{s.receive(d);}catch(SocketTimeoutException e){continue;}
            check(d.getLength()==size,"bad udp len");ByteBuffer q=ByteBuffer.wrap(arr);
            int seq=q.getInt();long ns=q.getLong();
            check(seq>=0&&seq<total,"bad udp seq");
            for(int k=12;k<size;k++)check(arr[k]==(byte)((seq+k)%251),"udp payload mismatch");
            if(!result.seen.get(seq)){
                result.seen.set(seq);
                if(send)result.rtt.add((System.nanoTime()-ns)/1000000.0);
                else{long bin=(System.nanoTime()-start)/1_000_000_000L;if(bin>=0&&bin<SECONDS)result.bins[(int)bin]++;}
            }
            if(!send&&echo)s.send(new DatagramPacket(arr,arr.length));
        }
        return result;
    }
    static JSONObject udp(DatagramSocket s,long start,int pps,boolean send,boolean echo,int size)throws Exception{
        int sent=0,lateOver=0;long lateMax=0;int[] txBins=new int[SECONDS];
        UdpRx r;
        if(send){
            ExecutorService ex=Executors.newSingleThreadExecutor();
            Future<UdpRx> rx=echo?ex.submit(()->receive(s,start,pps,true,true,size)):null;
            try{
                for(int seq=0;seq<SECONDS*pps;seq++){
                    long due=start+seq*1_000_000_000L/pps,now;
                    while((now=System.nanoTime())<due)LockSupport.parkNanos(due-now);
                    if(now>=start+SECONDS*1_000_000_000L)break;
                    long late=Math.max(0,now-due);lateMax=Math.max(lateMax,late);if(late>10_000_000L)lateOver++;
                    byte[] a=payload(seq,now,size);s.send(new DatagramPacket(a,a.length));sent++;
                    txBins[(int)((now-start)/1_000_000_000L)]++;
                }
                r=rx==null?new UdpRx():rx.get(12,TimeUnit.SECONDS);
            }finally{ex.shutdownNow();}
        }else{r=receive(s,start,pps,false,echo,size);}
        Collections.sort(r.rtt);
        return new JSONObject().put("sent",sent).put("bits",android.util.Base64.encodeToString(r.seen.toByteArray(),android.util.Base64.NO_WRAP))
            .put("received",r.seen.cardinality()).put("rtt_ms",new JSONArray(r.rtt)).put("bins",new JSONArray(send?txBins:r.bins))
            .put("late_max_ms",lateMax/1000000.0).put("late_over_10ms",lateOver).put("rcvbuf",s.getReceiveBufferSize()).put("local_port",s.getLocalPort());
    }
    static void marker(DatagramSocket s,String lease,int port,int tag)throws Exception{
        s.setReceiveBufferSize(4<<20);s.connect(InetAddress.getByName(HOST),port);s.setSoTimeout(2500);
        check(lease.equals(s.getLocalAddress().getHostAddress()),"UDP not tunnel source");
        byte[] mark=new byte[]{77,88,1,(byte)(2+tag)};
        s.send(new DatagramPacket(mark,mark.length));byte[] reply=new byte[4];
        DatagramPacket d=new DatagramPacket(reply,reply.length);s.receive(d);
        check(d.getLength()==4&&Arrays.equals(mark,reply),"UDP readiness");
    }
    static JSONObject ping(String lease)throws Exception{
        Process p=new ProcessBuilder("/system/bin/ping","-I",lease,"-c",Integer.toString(SECONDS),"-i","1","-W","1","10.66.0.1").redirectErrorStream(true).start();
        ByteArrayOutputStream raw=new ByteArrayOutputStream();byte[] b=new byte[4096];try(InputStream in=p.getInputStream()){for(int n;(n=in.read(b))>=0;)raw.write(b,0,n);}
        int exit=p.waitFor();return new JSONObject().put("exit",exit).put("raw",raw.toString("UTF-8"));
    }
    static JSONObject shortFlows(String lease,long start)throws Exception{
        JSONArray rows=new JSONArray();
        for(int seq=0;seq<SECONDS;seq++){
            long due=start+seq*1000L;
            while(ms()<due)Thread.sleep(Math.min(100,Math.max(1,due-ms())));
            long began=ms();JSONObject row=new JSONObject().put("seq",seq).put("start_late_ms",Math.max(0,began-due));
            if(began>=start+SECONDS*1000L){rows.put(row.put("ok",false).put("error","not started within window"));continue;}
            try(Socket s=new Socket()){
                s.connect(new InetSocketAddress(HOST,45945),1600);source(s,lease);s.setSoTimeout(2200);
                byte[] req=new byte[128];ByteBuffer.wrap(req).putInt(seq);
                for(int k=4;k<req.length;k++)req[k]=(byte)((seq+k)%251);
                s.getOutputStream().write(req);s.shutdownOutput();
                byte[] rsp=new byte[4096];DataInputStream in=new DataInputStream(s.getInputStream());in.readFully(rsp);
                for(int k=0;k<rsp.length;k++)check(rsp[k]==(k<128?req[k]:(byte)((seq+k)%251)),"short bytes mismatch");
                check(in.read()==-1,"short EOF missing");
                rows.put(row.put("ok",true).put("elapsed_ms",ms()-began));
            } catch(Exception e){rows.put(row.put("ok",false).put("elapsed_ms",ms()-began).put("error",e.toString()));}
        }
        return new JSONObject().put("rows",rows);
    }
    static void run(Bundle args,Bundle out)throws Exception{
        String lease=args.getString("lease"),direction=args.getString("direction");check(lease!=null&&lease.startsWith("10.66.0."),"lease");check("up".equals(direction)||"down".equals(direction),"direction");boolean up="up".equals(direction);
        ExecutorService ex=Executors.newFixedThreadPool(7);
        try(DatagramSocket voice=new DatagramSocket();DatagramSocket bulk=new DatagramSocket();DatagramSocket bulk2=new DatagramSocket();DatagramSocket large=new DatagramSocket();Socket a=new Socket()){
            marker(voice,lease,UDP_PORT,0);marker(bulk,lease,UDP_PORT+1,1);marker(bulk2,lease,UDP_PORT+2,2);marker(large,lease,UDP_PORT+4,3);
            int n=0;for(Socket s:new Socket[]{a}){s.connect(new InetSocketAddress(HOST,45940+n++),5000);source(s,lease);s.setSoTimeout(120000);s.getOutputStream().write(up?85:68);s.getOutputStream().flush();}
            check(a.getInputStream().read()==71,"no gate");
            long start=ms();long ns=System.nanoTime();
            Future<JSONObject> f1=ex.submit(()->flow(a,up,0,start));
            Future<JSONObject> f3=ex.submit(()->udp(voice,ns,PPS,up,true,PAYLOAD)),f4=ex.submit(()->udp(bulk,ns,BULK_PPS,up,false,PAYLOAD)),f5=ex.submit(()->ping(lease)),f6=ex.submit(()->udp(bulk2,ns,BULK_PPS,up,false,PAYLOAD)),f7=ex.submit(()->shortFlows(lease,start)),f8=ex.submit(()->udp(large,ns,PPS,up,true,1152));
            JSONObject receipt=new JSONObject().put("direction",direction).put("seconds",SECONDS).put("lease",lease)
                .put("tcp",new JSONArray().put(f1.get(180,TimeUnit.SECONDS)))
                .put("voice",f3.get(12,TimeUnit.SECONDS)).put("bulk",f4.get(12,TimeUnit.SECONDS)).put("bulk2",f6.get(12,TimeUnit.SECONDS)).put("ping",f5.get(12,TimeUnit.SECONDS)).put("short",f7.get(20,TimeUnit.SECONDS)).put("large",f8.get(12,TimeUnit.SECONDS));
            out.putString("h3246_mixed",receipt.toString());
        }finally{ex.shutdownNow();}
    }
}
