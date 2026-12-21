package org.wbdnext.rootclient;

import android.content.Context;
import android.net.ConnectivityManager;
import android.net.LinkProperties;
import android.net.Network;
import android.net.NetworkCapabilities;
import android.os.Build;
import android.os.SystemClock;
import java.io.BufferedReader;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Set;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import java.util.zip.Deflater;
import java.util.zip.ZipEntry;
import java.util.zip.ZipOutputStream;

/** Explicit, bounded, read-only evidence on the selected ordinary App UID(s). */
final class RootAppTrace {
    private RootAppTrace(){}
    private static final int MAX_MS=120_000;
    private static final Pattern HELPER=Pattern.compile(
        "[0-9]{1,8}\\t(HELPER_READY|HELPER_END|TUN|CAPTURE|FLOW|SOCKET)(?:\\t[\\x20-\\x7e\\t]{1,460})?");
    private static final Pattern DNS=Pattern.compile(
        "\\s*time=([^\\r\\n]{1,52}) netId=([0-9]{1,10}) uid=([0-9]{1,8}) pid=(-?[0-9]{1,10}) hostname=([A-Za-z0-9._*:-]{1,253}) answer=\\[([A-Za-z0-9.*:, %_-]{0,256})\\] \\((-?[0-9]{1,10})ms\\)\\s*");
    private static final Pattern FEC_END=Pattern.compile(
        "V4_PUBLIC_FEC2_RX_PROOF role=client(?: [a-z_]{1,32}=[0-9]{1,20}){1,16}");
    private static final Pattern PEER=Pattern.compile("[A-Za-z0-9:._%\\[\\]-]{1,255}");
    private static volatile Session session;
    private static volatile String lastError="";
    private static volatile PhysicalNetwork ownerUnderlay;
    private static volatile String ownerConfig="";
    private static volatile String allowedUids="", blockedUids="";
    static File directory(Context c){return new File(c.getCacheDir(),"app-traces-v1");}
    private static File binary(Context c){
        return new File(c.getApplicationInfo().nativeLibraryDir,"libwbd_apptrace.so");
    }
    static boolean available(Context c){return binary(c).isFile();}
    static boolean active(){return session!=null;}
    static boolean stopping(){
        Session s=session;return s!=null&&s.stop.getCount()==0;
    }
    static String status(){
        Session s=session;
        if(s==null)return lastError.isEmpty()?"未在记录":lastError;
        if(s.stop.getCount()==0)return "正在整理记录…";
        if(!s.helperResolved||!s.dnsBaselineResolved)return "正在准备 App 联网记录…";
        return (s.helperGood?"记录中":"TUN 记录不可用，仍尝试保留其他证据")+
            " · "+Math.min(120,(SystemClock.elapsedRealtime()-s.boot)/1000)+" 秒";
    }
    // Expose actual current session state, not unsaved controls.
    static void ownerSelected(PhysicalNetwork underlay,String mode,String dns,
                              int[] targets,int[] excluded,String peer){
        ownerUnderlay=underlay;
        allowedUids=listUids(targets);blockedUids=listUids(excluded);
        ownerConfig="mode="+mode+" dns="+dns+" route_scope="+RootClientService.activeUiScope+
            " server="+(peer!=null&&PEER.matcher(peer).matches()?peer:"unavailable");
        Session s=session;
        if(s!=null)s.ownerSnapshot();
    }
    private static String listUids(int[] list){
        if(list==null||list.length==0)return "";
        StringBuilder b=new StringBuilder(",");
        for(int uid:list)b.append(uid).append(',');
        return b.toString();
    }
    static void ownerEnded(){ownerUnderlay=null;ownerConfig="";allowedUids="";blockedUids="";}
    static void ownerEvent(String event){
        Session s=session;if(s!=null)s.event("WBD_"+event,"");
    }
    static void ownerLine(String line){
        Session s=session;
        if(s==null||line==null||line.length()>650)return;
        String body=OriginalGoMilestones.goTimePrefix(line)?line.substring(20):line;
        if(body.matches("V4_PUBLIC_ANDROID_LIVE (normal|game) tx=[0-9]{1,20} rx=[0-9]{1,20}")||
           FEC_END.matcher(body).matches())
            s.event("NATIVE",body);
    }
    static synchronized boolean start(Context context,List<InstalledAppTarget> targets,String source){
        if(session!=null||!available(context)||targets.isEmpty()||targets.size()>3)return false;
        Set<Integer> ids=new HashSet<>();
        for(InstalledAppTarget target:targets){
            if(!ids.add(target.uid)||!InstalledAppCatalog.stillSame(context,target.packageName,target.uid))
                return false;
        }
        lastError="";
        session=new Session(context.getApplicationContext(),new ArrayList<>(targets),source);
        new Thread(session,"wbd-apptrace-session").start();
        return true;
    }
    static void mark(){
        Session s=session;if(s!=null&&s.stop.getCount()>0)s.event("USER_MARK","");
    }
    static void finish(){
        Session s=session;
        if(s!=null&&s.stop.getCount()>0){s.event("USER_STOP","");s.stop.countDown();}
    }
    static File latest(Context c){
        if(active())return null;
        File[] files=directory(c).listFiles((d,n)->n.matches("wbd-apptrace-[0-9]{13}\\.zip"));
        File newest=null;
        if(files!=null)for(File f:files)
            if(f.isFile()&&(newest==null||f.getName().compareTo(newest.getName())>0))newest=f;
        return newest;
    }
    private static final class Text {
        final int max;
        final ByteArrayOutputStream bytes=new ByteArrayOutputStream();
        boolean truncated;
        Text(int max){this.max=max;}
        synchronized void add(String s){
            if(truncated)return;
            byte[] data=(s+"\n").getBytes(StandardCharsets.UTF_8);
            if(bytes.size()+data.length>max){truncated=true;return;}
            bytes.write(data,0,data.length);
        }
        synchronized byte[] read(){
            if(!truncated)return bytes.toByteArray();
            byte[] note="\nSTREAM_SIZE_LIMIT_REACHED\n".getBytes(StandardCharsets.US_ASCII);
            ByteArrayOutputStream out=new ByteArrayOutputStream(bytes.size()+note.length);
            byte[] body=bytes.toByteArray();
            out.write(body,0,body.length);
            out.write(note,0,note.length);
            return out.toByteArray();
        }
    }
    private static void put(ZipOutputStream out,String name,byte[] data)throws Exception{
        out.putNextEntry(new ZipEntry(name)); out.write(data); out.closeEntry();
    }
    private static void put(ZipOutputStream out,String name,String data)throws Exception{
        put(out,name,data.getBytes(StandardCharsets.UTF_8));
    }
    private static final class Session implements Runnable {
        final Context ctx;
        final List<InstalledAppTarget> targets;
        final String nativeSource;
        final long wall=System.currentTimeMillis(),boot=SystemClock.elapsedRealtime();
        final CountDownLatch stop=new CountDownLatch(1);
        final Text timeline=new Text(192*1024),flows=new Text(2560*1024),dns=new Text(256*1024);
        final Set<String> dnsSeen=new HashSet<>();
        volatile boolean helperResolved,helperGood,dnsBaselineResolved;
        volatile Process helper, resolver;
        boolean dnsBaselineFound;
        String lastNetwork="";
        Session(Context c,List<InstalledAppTarget> targets,String source){
            ctx=c;this.targets=targets;nativeSource=source;
        }
        long elapsed(){return Math.max(0,SystemClock.elapsedRealtime()-boot);}
        void event(String event,String detail){timeline.add(elapsed()+"\t"+event+"\t"+detail);}
        boolean hasUid(int uid){
            for(InstalledAppTarget target:targets)if(target.uid==uid)return true;
            return false;
        }
        void ownerSnapshot(){
            PhysicalNetwork used=ownerUnderlay;
            event("WBD_OWNER","ready="+RootClientService.sessionUiReady+" "+ownerConfig+
                (used==null?"":" handle="+Long.toUnsignedString(used.handle)+" if="+used.interfaceName+
                 " parent_if="+used.parentInterface+" local="+used.address+" mtu="+used.mtu+
                 " wifi="+used.wifi+" cellular="+used.cellular+
                 " native4="+used.nativeIPv4+" native6="+used.nativeIPv6+" clat="+used.clat));
            RootRouteScope scope=RootClientService.activeUiScope;
            if(scope!=null&&!scope.requiresVpnConsent()){
                String allow=allowedUids,block=blockedUids;
                for(InstalledAppTarget target:targets){
                    int appId=target.uid%AllAppUIDPolicy.PER_USER;
                    boolean captured=scope==RootRouteScope.ALL_APPS?
                        appId>=AllAppUIDPolicy.FIRST_APP_ID&&appId<=AllAppUIDPolicy.LAST_APP_ID&&
                        !block.contains(","+appId+","):allow.contains(","+target.uid+",");
                    event("WBD_UID_SCOPE","uid="+target.uid+" configured="+captured);
                }
            }
        }
        void network(){
            try{
                ConnectivityManager cm=ctx.getSystemService(ConnectivityManager.class);
                if(cm==null)return;
                Network n=cm.getActiveNetwork();
                LinkProperties lp=n==null?null:cm.getLinkProperties(n);
                NetworkCapabilities caps=n==null?null:cm.getNetworkCapabilities(n);
                String value=lp==null?"unavailable":
                    "netId="+n+" if="+lp.getInterfaceName()+" mtu="+linkMtu(lp)+
                    " wifi="+(caps!=null&&caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI))+
                    " cellular="+(caps!=null&&caps.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR))+
                    " v4_route="+lp.getRoutes().stream().anyMatch(r->r.isDefaultRoute()&&r.getDestination().getPrefixLength()==0&&
                        r.getDestination().getAddress() instanceof java.net.Inet4Address)+
                    " v6_route="+lp.getRoutes().stream().anyMatch(r->r.isDefaultRoute()&&
                        r.getDestination().getAddress() instanceof java.net.Inet6Address)+
                    " resolver="+lp.getDnsServers()+" private_dns="+lp.isPrivateDnsActive();
                if(!value.equals(lastNetwork)){
                    lastNetwork=value;event("ANDROID_DEFAULT_NETWORK",value);
                }
            }catch(RuntimeException unavailable){event("ANDROID_DEFAULT_NETWORK_UNAVAILABLE","");}
        }
        private static int linkMtu(LinkProperties link){
            if(Build.VERSION.SDK_INT>=29)return Api29.linkMtu(link);
            String name=link.getInterfaceName();
            if(name!=null)try{
                java.net.NetworkInterface nic=java.net.NetworkInterface.getByName(name);
                return nic==null?0:nic.getMTU();
            }catch(java.net.SocketException|SecurityException ignored){/* no observed MTU */}
            return 0;
        }
        private static final class Api29 {
            static int linkMtu(LinkProperties link){return link.getMtu();}
        }
        void closeInput(Process p){
            if(p!=null)try{p.getOutputStream().close();}catch(java.io.IOException ignored){}
        }
        void helperLoop(){
            boolean ended=false;
            Process p=null;
            try{
                StringBuilder command=new StringBuilder("exec ")
                    .append(OriginalGoCommandArgs.shellQuote(binary(ctx).getAbsolutePath()))
                    .append(' ').append(boot);
                for(InstalledAppTarget target:targets)command.append(' ').append(target.uid);
                p=new ProcessBuilder("su","-c",command.toString()).redirectErrorStream(true).start();
                helper=p;
                if(stop.getCount()==0)closeInput(p);
                try(BufferedReader in=new BufferedReader(new InputStreamReader(p.getInputStream(),StandardCharsets.UTF_8))){
                    String row;
                    while((row=in.readLine())!=null){
                        if(!HELPER.matcher(row).matches())continue;
                        flows.add(row);
                        if(row.contains("\tHELPER_READY\t")){
                            helperGood=true;helperResolved=true;event("HELPER_READY","");
                        }else if(row.contains("\tHELPER_END"))ended=true;
                    }
                }
                event("HELPER_EXIT","complete="+ended+" exit="+p.waitFor());
            }catch(Exception failure){
                event("HELPER_UNAVAILABLE",failure.getClass().getSimpleName());
            }finally{
                if(p!=null)p.destroy();
                helper=null;helperResolved=true;
                if(!helperGood)event("HELPER_NO_CAPTURE","root_or_capture_helper_unavailable");
            }
        }
        // AOSP's query log contains the original query UID + NetID even
        // though Android's resolver service owns the real DNS socket. It
        // may omit cache hits, expose masked names, or be unavailable.
        void sampleDns(boolean baseline){
            Process p=null;
            boolean header=false;
            Set<String> now=new HashSet<>();
            try{
                p=new ProcessBuilder("su","-c","/system/bin/dumpsys -t 2 dnsresolver querylog")
                    .redirectErrorStream(true).start();
                resolver=p;closeInput(p);
                try(BufferedReader in=new BufferedReader(new InputStreamReader(p.getInputStream(),StandardCharsets.UTF_8))){
                    String row;
                    while((row=in.readLine())!=null){
                        if(row.trim().equals("DNS query log:")){header=true;continue;}
                        if(!header||row.length()>700)continue;
                        Matcher m=DNS.matcher(row);
                        if(m.matches()&&hasUid(Integer.parseInt(m.group(3)))&&now.size()<1200)
                            now.add(row.trim());
                    }
                }
                if(!p.waitFor(1,TimeUnit.SECONDS)||p.exitValue()!=0||!header){
                    if(baseline)event("SYSTEM_DNS_QUERYLOG_UNAVAILABLE","no_confirmed_aosp_querylog");
                    return;
                }
                if(!dnsBaselineFound){
                    dnsBaselineFound=true;
                    dnsSeen.addAll(now);
                    event("SYSTEM_DNS_QUERYLOG_BASELINE","marked_rows="+now.size()+
                        (baseline?"":" baseline_recovered_late=1"));
                    return;
                }
                for(String row:now)if(dnsSeen.size()<5000 && dnsSeen.add(row))dns.add(elapsed()+"\t"+row);
            }catch(Exception failure){
                if(baseline)event("SYSTEM_DNS_QUERYLOG_UNAVAILABLE",failure.getClass().getSimpleName());
            }finally{
                if(p!=null)p.destroy();
                resolver=null;
                if(baseline)dnsBaselineResolved=true;
            }
        }
        void resolverLoop(){
            network();sampleDns(true);
            try{
                while(!stop.await(3000,TimeUnit.MILLISECONDS)){
                    network();sampleDns(false);
                }
                network();sampleDns(false);
            }catch(InterruptedException ignored){Thread.currentThread().interrupt();}
        }
        String readMe(){
            String source="unavailable";
            try(InputStream in=ctx.getAssets().open("apptrace-source")){
                byte[] v=new byte[64];int n=in.read(v);
                if(n>0)source=new String(v,0,n,StandardCharsets.US_ASCII).trim();
            }catch(java.io.IOException ignored){}
            StringBuilder b=new StringBuilder();
            b.append("WBD_ANDROID_APPTRACE_V1\n")
             .append("app_source=").append(source).append("\nnative_source=").append(nativeSource)
             .append("\nandroid_sdk=").append(Build.VERSION.SDK_INT).append("\nwall_start_unix_ms=").append(wall)
             .append("\nAll TSV t_ms are milliseconds from the same Android boot-time start.\n");
            for(InstalledAppTarget t:targets)b.append("app=").append(t.packageName).append(" uid=").append(t.uid).append('\n');
            b.append("\n01-timeline.tsv: relative t_ms, stage, detail; includes WBD session counters and selected/default network.\n")
             .append("02-app-path.tsv FLOW: t_ms, kind, uid, flow_id, address_family, transport, attribution, local_ip, local_port, peer_ip, peer_port, first_ms, last_ms, first_peer_packet_ms, first_peer_payload_ms, syn, synack, rst, out_packets, in_packets, out_transport_payload_bytes, in_transport_payload_bytes. Counts cumulative per flow_id. Time 0 for unobserved peer milestones. TCP payload includes its TLS records; not app content. UDP/443 is not by itself proof of QUIC.\n")
             .append("02-app-path.tsv SOCKET: t_ms, kind, uid, address_family, transport, local_ip, local_port, peer_ip, peer_port, Linux state(hex), tx_queue, rx_queue, retransmit_rto_counter, timer. Includes selected sockets not seen on the TUN; state is sampled.\n")
             .append("02-app-path.tsv CAPTURE: proc missing bitmask tcp=1/tcp6=2/udp=4/udp6=8; interval drop counters and flow/row limits. Unattributed flows are not saved. Short-lived sockets, isolated UIDs and policy-rejected attempts can be unobserved. Parent UID identity may be shared between packages.\n")
             .append("03-system-dns.tsv: t_ms when observed, then Android's original query row for selected UIDs. The platform may mask names/answers and omit cached, private or app-internal queries. Empty is not proof of no DNS. No active resolver is queried.\n")
             .append("04-wbd-session.txt: usual WBD stage-only report; native FEC final counters are available only if the WBD tunnel itself stopped in this window.\n")
             .append("No TLS decryption, app contents, secret config, general logcat, or automatic upload. Share manually in the intended private conversation.\n");
            return b.toString();
        }
        void archive()throws Exception{
            File dir=directory(ctx);
            if(!dir.isDirectory()&&!dir.mkdirs())throw new java.io.IOException("trace directory");
            String name="wbd-apptrace-"+wall;
            File tmp=new File(dir,name+".part"), dst=new File(dir,name+".zip");
            try{
                try(ZipOutputStream out=new ZipOutputStream(new FileOutputStream(tmp))){
                    out.setLevel(Deflater.BEST_SPEED);
                    put(out,"00-readme.txt",readMe());
                    put(out,"01-timeline.tsv",timeline.read());
                    put(out,"02-app-path.tsv",flows.read());
                    put(out,"03-system-dns.tsv",dns.read());
                    put(out,"04-wbd-session.txt",RootDiagnosticReport.build(ctx.getFilesDir(),nativeSource,Build.VERSION.SDK_INT));
                }
                if(!tmp.renameTo(dst))throw new java.io.IOException("trace rename");
                // Retain just this and the newest prior capture for sharing.
                File[] files=dir.listFiles((d,n)->n.matches("wbd-apptrace-[0-9]{13}\\.zip"));
                if(files!=null){
                    java.util.Arrays.sort(files,java.util.Comparator.comparing(File::getName).reversed());
                    for(int i=2;i<files.length;++i)files[i].delete();
                }
            }finally{tmp.delete();}
        }
        @Override public void run(){
            Thread tap=new Thread(this::helperLoop,"wbd-apptrace-tun");
            Thread queries=new Thread(this::resolverLoop,"wbd-apptrace-dns");
            try{
                event("START","wall_unix_ms="+wall);ownerSnapshot();
                tap.start();queries.start();
                if(!stop.await(MAX_MS,TimeUnit.MILLISECONDS)){event("TIME_LIMIT","");stop.countDown();}
                closeInput(helper);
                tap.join(2000);queries.join(3200);
                if(tap.isAlive()){
                    Process p=helper;if(p!=null)p.destroyForcibly();
                    event("HELPER_DRAIN_TIMEOUT","");
                }
                if(queries.isAlive()){
                    Process p=resolver;if(p!=null)p.destroyForcibly();
                    queries.interrupt();event("SYSTEM_DNS_DRAIN_TIMEOUT","");
                }
                event("END","");
                archive();
            }catch(Exception failure){lastError="未能生成 App 联网记录";}
            finally{
                if(helper!=null)helper.destroyForcibly();
                if(resolver!=null)resolver.destroyForcibly();
                session=null;
            }
        }
    }
}

