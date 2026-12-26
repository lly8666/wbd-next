package org.wbdnext.roottraffic;

import android.os.Bundle;
import android.os.SystemClock;
import java.io.*;
import java.net.*;
import java.nio.ByteBuffer;
import java.security.MessageDigest;
import java.util.*;
import java.util.concurrent.*;
import org.json.*;

final class H3246Mixed {
    static final int SECONDS=20, UDP_PORT=45942, PAYLOAD=192, PPS=50, BULK_N=8, SHORT_PORT=16440, SHORT_N=40;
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
    static JSONObject udp(DatagramSocket s,long start)throws Exception{
        ExecutorService ex=Executors.newSingleThreadExecutor();final Set<Integer> seen=Collections.synchronizedSet(new HashSet<Integer>());
        final ArrayList<Double> times=new ArrayList<>();
        Future<?> rx=ex.submit(()->{try{byte[] arr=new byte[PAYLOAD];while(ms()<start+(SECONDS+4)*1000){DatagramPacket d=new DatagramPacket(arr,arr.length);try{s.receive(d);}catch(SocketTimeoutException e){continue;}check(d.getLength()==PAYLOAD,"bad udp len");ByteBuffer q=ByteBuffer.wrap(arr);int seq=q.getInt();long ns=q.getLong();check(seq>=0&&seq<SECONDS*PPS,"bad udp seq");for(int k=12;k<PAYLOAD;k++)check(arr[k]==(byte)((seq+k)%251),"udp payload mismatch");if(seen.add(seq))times.add((System.nanoTime()-ns)/1000000.0);}}catch(Exception e){throw new RuntimeException(e);}});
        int sent=0;try{for(int seq=0;seq<SECONDS*PPS;seq++){long due=start+seq*1000L/PPS;long rem=due-ms();if(rem>0)SystemClock.sleep(rem);if(ms()>=start+SECONDS*1000)break;byte[] a=new byte[PAYLOAD];ByteBuffer.wrap(a).putInt(seq).putLong(System.nanoTime());for(int k=12;k<PAYLOAD;k++)a[k]=(byte)((seq+k)%251);s.send(new DatagramPacket(a,a.length));sent++;}rx.get(12,TimeUnit.SECONDS);}finally{ex.shutdownNow();}
        Collections.sort(times);JSONArray seqs=new JSONArray(new TreeSet<>(seen));return new JSONObject().put("sent",sent).put("seqs",seqs).put("rtt_ms",new JSONArray(times));
    }
    static JSONObject ping(String lease)throws Exception{
        Process p=new ProcessBuilder("/system/bin/ping","-I",lease,"-c",Integer.toString(SECONDS),"-i","1","-W","1","10.66.0.1").redirectErrorStream(true).start();
        ByteArrayOutputStream raw=new ByteArrayOutputStream();byte[] b=new byte[4096];try(InputStream in=p.getInputStream()){for(int n;(n=in.read(b))>=0;)raw.write(b,0,n);}
        int exit=p.waitFor();return new JSONObject().put("exit",exit).put("raw",raw.toString("UTF-8"));
    }
    static byte[] shortData(int seq,int len,int salt){
        byte[] a=new byte[len];ByteBuffer.wrap(a).putInt(seq).putInt(0x32730000+salt);
        for(int i=8;i<len;i++)a[i]=(byte)((seq+i*17+salt)%251);return a;
    }
    static JSONObject shortTxn(int seq,long start,String lease)throws Exception{
        long due=start+seq*500L, now=ms(), deadline=due+8000;
        byte[] request=shortData(seq,128,9), expected=shortData(seq,4096,37);String stage="dial",error=null;boolean ok=false;
        long began=ms(),dial=-1;
        try(Socket s=new Socket()){
            long remain=deadline-ms();if(remain<=0)throw new SocketTimeoutException("launch late");
            s.connect(new InetSocketAddress(HOST,SHORT_PORT),(int)remain);source(s,lease);dial=ms()-began;
            stage="request";s.getOutputStream().write(request);s.getOutputStream().flush();s.shutdownOutput();
            stage="reply";ByteArrayOutputStream got=new ByteArrayOutputStream();byte[] b=new byte[4096];InputStream in=s.getInputStream();
            while(true){remain=deadline-ms();if(remain<=0)throw new SocketTimeoutException("8s deadline");s.setSoTimeout((int)remain);int n=in.read(b);if(n<0)break;got.write(b,0,n);check(got.size()<=4096,"oversize short response");}
            check(Arrays.equals(expected,got.toByteArray()),"short reply bytes mismatch");ok=true;
        }catch(Exception e){error=e.toString();}
        long elapsed=ms()-began;
        return new JSONObject().put("seq",seq).put("launch_late_ms",Math.max(0,began-due)).put("dial_ms",dial).put("elapsed_ms",elapsed).put("within_2",ok&&elapsed<=2000).put("within_5",ok&&elapsed<=5000).put("within_8",ok&&elapsed<=8000).put("ok",ok).put("stage",stage).put("error",error==null?JSONObject.NULL:error).put("request_sha256",hex(MessageDigest.getInstance("SHA-256").digest(request))).put("expected_reply_sha256",hex(MessageDigest.getInstance("SHA-256").digest(expected)));
    }
    static void run(Bundle args,Bundle out)throws Exception{
        String lease=args.getString("lease"),direction=args.getString("direction");check(lease!=null&&lease.startsWith("10.66.0."),"lease");check("up".equals(direction)||"down".equals(direction),"direction");boolean up="up".equals(direction);
        ExecutorService ex=Executors.newFixedThreadPool(BULK_N+2);
        ScheduledExecutorService shorts=Executors.newScheduledThreadPool(16);
        ArrayList<Socket> sockets=new ArrayList<>();
        try(DatagramSocket u=new DatagramSocket()){
            u.connect(InetAddress.getByName(HOST),UDP_PORT);u.setSoTimeout(2500);check(lease.equals(u.getLocalAddress().getHostAddress()),"UDP not tunnel source");byte[] marker=new byte[]{77,88,1,2};u.send(new DatagramPacket(marker,marker.length));byte[] reply=new byte[4];u.receive(new DatagramPacket(reply,reply.length));check(Arrays.equals(marker,reply),"UDP readiness");u.setSoTimeout(250);
            for(int i=0;i<BULK_N;i++){Socket s=new Socket();sockets.add(s);s.connect(new InetSocketAddress(HOST,46000+i),5000);source(s,lease);s.setSoTimeout(45000);s.getOutputStream().write(up?85:68);s.getOutputStream().flush();}
            for(Socket s:sockets)check(s.getInputStream().read()==71,"no gate");
            long start=ms();ArrayList<Future<JSONObject>> fs=new ArrayList<>(), shortFs=new ArrayList<>();
            for(int i=0;i<BULK_N;i++){final int k=i;fs.add(ex.submit(()->flow(sockets.get(k),up,k,start)));}
            Future<JSONObject> f3=ex.submit(()->udp(u,start)),f4=ex.submit(()->ping(lease));
            for(int i=0;i<SHORT_N;i++){final int k=i;long delay=Math.max(0,start+i*500L-ms());shortFs.add(shorts.schedule(()->shortTxn(k,start,lease),delay,TimeUnit.MILLISECONDS));}
            JSONArray tcp=new JSONArray(), shortRows=new JSONArray();for(Future<JSONObject> f:fs)tcp.put(f.get(100,TimeUnit.SECONDS));for(Future<JSONObject> f:shortFs)shortRows.put(f.get(12,TimeUnit.SECONDS));
            JSONObject receipt=new JSONObject().put("direction",direction).put("seconds",SECONDS).put("lease",lease).put("tcp",tcp).put("short",shortRows).put("udp",f3.get(12,TimeUnit.SECONDS)).put("ping",f4.get(12,TimeUnit.SECONDS));
            out.putString("h3246_mixed",receipt.toString());
        }finally{for(Socket s:sockets)try{s.close();}catch(Exception ignored){}ex.shutdownNow();shorts.shutdownNow();}
    }
}
