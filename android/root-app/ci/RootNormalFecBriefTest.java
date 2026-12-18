package org.wbdnext.rootclient;

import java.io.File;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.StandardOpenOption;

public final class RootNormalFecBriefTest {
    private static void check(boolean condition){if(!condition)throw new AssertionError("normal FEC report");}
    private static void append(File f,String event)throws Exception{
        Files.write(f.toPath(),("1760000000000|"+event+"\n").getBytes(StandardCharsets.US_ASCII),
            StandardOpenOption.CREATE,StandardOpenOption.APPEND);
    }
    public static void main(String[] args)throws Exception{
        String mtu=RootNormalFecBrief.fromNative("2026/12/18 00:00:00 V4_PUBLIC_MTU role=client outer_config=1350 interface=1500 path_budget_mtu=1350 tun_mtu=1220 peer=192.0.2.1 pass=private");
        check(mtu.equals("MTU outer_config=1350 path_budget_mtu=1350 tun_mtu=1220"));
        check(RootNormalFecBrief.fromNative("junk V4_PUBLIC_FEC2_M1_INGRESS role=client read_ipv4=7")==null);
        check(RootNormalFecBrief.fromNative("V4_PUBLIC_FEC2_M1_INGRESS role=server read_ipv4=7")==null);
        check(RootNormalFecBrief.fromNative("V4_PUBLIC_FEC2_M1_INGRESS role=client read_ipv4=7 read_ipv4=8")==null);
        check(RootNormalFecBrief.fromNative("V4_PUBLIC_FEC2_M1_INGRESS role=client read_ipv4=7\npassword=private")==null);
        check(RootNormalFecBrief.fromNative("V4_PUBLIC_FEC2_READBACK_ERROR role=client error=private")==null);
        check(RootNormalFecBrief.fromNative("V4_PUBLIC_FEC2_READBACK role=client mode=auto requested=2 applied=1 profile=5 pending=true").contains("pending=true"));
        check(RootNormalFecBrief.fromNative("V4_PUBLIC_FEC2_M1_STAGE role=client queued=0 not_ready=1 oversize=2").equals(
            "FEC2_M1_STAGE queued=0 not_ready=1 oversize=2"));
        check(RootNormalFecBrief.fromNative("V4_PUBLIC_FEC2_RX_PROOF role=client source_seen=47 source_accepted=43 systematic_tun=40 decoder_rejected=4").endsWith("decoder_rejected=4"));
        File dir=Files.createTempDirectory("wbd-normal-fec").toFile();
        File file=new File(dir,"wbd-root-diagnostic.txt");
        File older=new File(dir,"wbd-root-diagnostic.txt.previous");
        try{
            append(older,"START_REQUESTED");append(older,"REQUEST_MODE_NORMAL_OFF");
            append(older,RootNormalFecBrief.PREFIX+mtu);
            append(file,"START_REQUESTED");append(file,"REQUEST_MODE_NORMAL_FIXED");
            append(file,RootNormalFecBrief.PREFIX+"FEC2_M1_INGRESS read_ipv4=100 exposed=private");
            append(file,RootNormalFecBrief.PREFIX+"FEC2_M1_INGRESS read_ipv4=10");
            append(file,"START_REQUESTED");append(file,"REQUEST_MODE_NORMAL_AUTO");
            append(file,RootNormalFecBrief.PREFIX+"FEC2_M1_INGRESS read_ipv4=0");
            String report=RootDiagnosticReport.build(dir,"",36);
            check(report.contains("normal_off_native_readbacks: "+mtu));
            check(report.contains("normal_fixed_native_readbacks: FEC2_M1_INGRESS read_ipv4=10\n"));
            check(report.contains("normal_auto_native_readbacks: FEC2_M1_INGRESS read_ipv4=0\n"));
            check(!report.contains("private"));
            append(file,"START_REQUESTED");append(file,"REQUEST_MODE_NORMAL_FIXED");
            check(RootDiagnosticReport.build(dir,"",36).contains("normal_fixed_native_readbacks: NOT_OBSERVED"));
        }finally{
            Files.deleteIfExists(file.toPath());Files.deleteIfExists(older.toPath());Files.deleteIfExists(dir.toPath());
        }
    }
}
