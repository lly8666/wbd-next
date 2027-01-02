package org.wbdnext.nativeabiprobe;

import android.app.Activity;
import android.os.Bundle;
import android.os.Build;
import android.os.ParcelFileDescriptor;
import android.os.Process;
import android.os.SystemClock;
import android.system.Os;
import android.system.OsConstants;
import android.system.StructPollfd;
import android.util.Log;
import android.widget.TextView;
import android.content.pm.ApplicationInfo;
import java.io.FileDescriptor;
import java.nio.file.Files;
import java.nio.file.Paths;
import java.nio.charset.StandardCharsets;

public final class ProbeActivity extends Activity {
    static native int nativeStart(int inFd,int outFd);
    static native int nativeStop();
    static native int nativeGoUID();
    static native int nativeRustUID();
    static native int nativeJNIUID();

    private static final String TAG="WBDNativeABI";
    private TextView status;

    @Override public void onCreate(Bundle b) {
        super.onCreate(b);
        status=new TextView(this);
        status.setText("Running local ABI probe");
        setContentView(status);
        new Thread(this::runProbe,"abi-test").start();
    }

    static String readLocal(String path)throws Exception{
        return new String(Files.readAllBytes(Paths.get(path)),StandardCharsets.UTF_8);
    }

    static void require(boolean check,String message){
        if(!check)throw new IllegalStateException(message);
    }

    static void writeAll(FileDescriptor fd,byte[] bytes)throws Exception{
        int done=0;
        while(done<bytes.length){
            int n=Os.write(fd,bytes,done,bytes.length-done);
            require(n>0,"pipe write");
            done+=n;
        }
    }

    static byte[] readExactly(FileDescriptor fd,int length)throws Exception{
        byte[] got=new byte[length];
        int done=0;
        long until=SystemClock.elapsedRealtime()+5000;
        while(done<length){
            int left=(int)(until-SystemClock.elapsedRealtime());
            require(left>0,"pipe timeout");
            StructPollfd p=new StructPollfd();
            p.fd=fd;p.events=(short)OsConstants.POLLIN;
            int ready=Os.poll(new StructPollfd[]{p},left);
            require(ready==1&&(p.revents&OsConstants.POLLIN)!=0,"pipe not ready");
            int n=Os.read(fd,got,done,length-done);
            require(n>0,"pipe read");
            done+=n;
        }
        return got;
    }

    private void runProbe(){
        try{
            require((getApplicationInfo().flags&ApplicationInfo.FLAG_DEBUGGABLE)==0,"app debug");
            require(Build.TYPE.equals("user"),"not user build");
            final int uid=Process.myUid();
            require(uid>=10000&&uid<20000,"not ordinary app uid");
            System.loadLibrary("native_probe_rust");
            System.loadLibrary("native_probe_go");
            System.loadLibrary("native_probe_jni");
            require(uid==nativeGoUID()&&uid==nativeRustUID()&&uid==nativeJNIUID(),"UID mismatch");
            Log.i(TAG,"H3422_UID java="+uid+" go="+nativeGoUID()+" rust="+nativeRustUID()+" jni="+nativeJNIUID());
            int total=0;
            long worstStop=0;
            for(int run=0;run<3;run++){
                ParcelFileDescriptor[] incoming=ParcelFileDescriptor.createPipe();
                ParcelFileDescriptor[] outgoing=ParcelFileDescriptor.createPipe();
                boolean active=false;
                try{
                    require(nativeStart(incoming[0].getFd(),outgoing[1].getFd())==0,"native start");
                    active=true;
                    require(nativeStart(incoming[0].getFd(),outgoing[1].getFd())==-1,"duplicate start");
                    // Close Java's borrowed ends. Only native duplicates remain.
                    incoming[0].close();outgoing[1].close();
                    for(int pass=0;pass<4;pass++){
                        byte[] sent=new byte[32];
                        for(int i=0;i<sent.length;i++)sent[i]=(byte)(run*61+pass*29+i*7);
                        writeAll(incoming[1].getFileDescriptor(),sent);
                        byte[] got=readExactly(outgoing[0].getFileDescriptor(),sent.length);
                        for(int i=0;i<sent.length;i++){
                            require((got[i]&255)==(((sent[i]&255)+17)&255),"Rust transform byte mismatch");
                        }
                        total+=got.length;
                    }
                    // Writer remains open and no bytes are queued: Stop must wake idle poll.
                    SystemClock.sleep(50);
                    long at=SystemClock.elapsedRealtime();
                    int processed=nativeStop();
                    active=false;
                    long ms=SystemClock.elapsedRealtime()-at;
                    require(processed==128,"worker byte count");
                    require(ms<=3000,"slow stop");
                    require(nativeStop()==-9,"duplicate stop");
                    worstStop=Math.max(worstStop,ms);
                    // Native writer duplicate is closed. Only one read end remains, so EOF.
                    StructPollfd check=new StructPollfd();
                    check.fd=outgoing[0].getFileDescriptor();check.events=(short)OsConstants.POLLHUP;
                    require(Os.poll(new StructPollfd[]{check},1000)==1&&(check.revents&OsConstants.POLLHUP)!=0,"native FD still open");
                    Log.i(TAG,"H3422_CYCLE="+(run+1)+" bytes="+processed+" stop_ms="+ms+" eof=true");
                }finally{
                    if(active)nativeStop();
                    for(ParcelFileDescriptor p:incoming)try{p.close();}catch(Exception ignored){}
                    for(ParcelFileDescriptor p:outgoing)try{p.close();}catch(Exception ignored){}
                }
            }
            String context=readLocal("/proc/self/attr/current").trim();
            String statusText=readLocal("/proc/self/status");
            require(context.startsWith("u:r:untrusted_app"),"app SELinux context "+context);
            require(statusText.matches("(?s).*CapEff:\\s*0000000000000000[\\r\\n].*"),"effective caps");
            require(statusText.matches("(?s).*CapPrm:\\s*0000000000000000[\\r\\n].*"),"permitted caps");
            String maps=readLocal("/proc/self/maps");
            for(String name:new String[]{"rust","go","jni"}){
                boolean found=false;
                for(String line:maps.split("\n"))if(line.contains("libnative_probe_"+name+".so")&&(line.contains("/data/app/")||line.contains("base.apk")))found=true;
                // With direct APK mmap, Linux may only show base.apk, not member names.
                if(!found)require(maps.contains(getApplicationInfo().sourceDir),"APK mapping missing");
            }
            Log.i(TAG,"H3422_PAGE_SIZE="+Os.sysconf(OsConstants._SC_PAGESIZE));
            String result="H3422_PASS uid="+uid+" java=go=rust=jni app_user=true debug=false"
                    +" cycles=3 exchanges=12 matched_bytes="+total+" max_stop_ms="+worstStop
                    +" fd_eof=3 capeff=0 capprm=0 selinux="+context+" abi="+Build.SUPPORTED_ABIS[0]
                    +" source="+getApplicationInfo().sourceDir;
            Log.i(TAG,result);runOnUiThread(()->status.setText(result));
        }catch(Throwable t){
            Log.e(TAG,"H3422_FAIL",t);runOnUiThread(()->status.setText("H3422_FAIL "+t));
        }
    }
}
