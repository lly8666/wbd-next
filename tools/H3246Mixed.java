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
    static final int SECONDS=20, UDP_PORT=45942, PAYLOAD=192, PPS=50;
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
    static void run(Bundle args,Bundle out)throws Exception{
        String lease=args.getString("lease"),direction=args.getString("direction");check(lease!=null&&lease.startsWith("10.66.0."),"lease");check("up".equals(direction)||"down".equals(direction),"direction");boolean up="up".equals(direction);
        ExecutorService ex=Executors.newFixedThreadPool(4);
        try(DatagramSocket u=new DatagramSocket();Socket a=new Socket();Socket b=new Socket()){
            u.connect(InetAddress.getByName(HOST),UDP_PORT);u.setSoTimeout(2500);check(lease.equals(u.getLocalAddress().getHostAddress()),"UDP not tunnel source");byte[] marker=new byte[]{77,88,1,2};u.send(new DatagramPacket(marker,marker.length));byte[] reply=new byte[4];u.receive(new DatagramPacket(reply,reply.length));check(Arrays.equals(marker,reply),"UDP readiness");u.setSoTimeout(250);
            int n=0;for(Socket s:new Socket[]{a,b}){s.connect(new InetSocketAddress(HOST,45940+n++),5000);source(s,lease);s.setSoTimeout(45000);s.getOutputStream().write(up?85:68);s.getOutputStream().flush();}
            check(a.getInputStream().read()==71&&b.getInputStream().read()==71,"no gate");
            long start=ms();Future<JSONObject> f1=ex.submit(()->flow(a,up,0,start)),f2=ex.submit(()->flow(b,up,1,start)),f3=ex.submit(()->udp(u,start)),f4=ex.submit(()->ping(lease));
            JSONObject receipt=new JSONObject().put("direction",direction).put("seconds",SECONDS).put("lease",lease).put("tcp",new JSONArray().put(f1.get(100,TimeUnit.SECONDS)).put(f2.get(100,TimeUnit.SECONDS))).put("udp",f3.get(12,TimeUnit.SECONDS)).put("ping",f4.get(12,TimeUnit.SECONDS));
            out.putString("h3246_mixed",receipt.toString());
        }finally{ex.shutdownNow();}
    }
}
