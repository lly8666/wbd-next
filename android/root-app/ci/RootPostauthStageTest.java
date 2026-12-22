package org.wbdnext.rootclient;

import java.io.File;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.StandardOpenOption;

public final class RootPostauthStageTest {
    private static final String PREFIX="V4_PUBLIC_ANDROID_POSTAUTH_STAGE role=client ";
    private static final String BEGIN="phase=NATIVE_LOOP outcome=begin elapsed_ms=0";
    private static final String OK="phase=UID_APPLY outcome=ok elapsed_ms=600000";
    private static void check(boolean ok) {
        if(!ok)throw new AssertionError("post-auth receipt contract");
    }
    private static void append(File file,String payload) throws Exception {
        appendAt(file,1760000000000L,payload);
    }
    private static void appendAt(File file,long stamp,String payload) throws Exception {
        Files.write(file.toPath(),(stamp+"|"+payload+"\n").getBytes(StandardCharsets.US_ASCII),
            StandardOpenOption.CREATE, StandardOpenOption.APPEND);
    }
    private static void coldHistory(File dir,String base,String prefix) throws Exception {
        File file=new File(dir,"wbd-root-diagnostic.txt");
        File previous=new File(dir,"wbd-root-diagnostic.txt.previous");
        final String extra=" rx_frame=0/0 rx_ip_header=0/0 rx_ip_length=0/0 rx_tcp_header=0/0"+
            " rx_tcp_checksum=2/1 rx_local=0/0 rx_other=0/0 rx_exact_reject_synack=1";
        check((base+extra).equals(RootDiagnosticReceipt.cold6Fields(prefix+base+extra)));
        check(RootDiagnosticReceipt.cold6Fields(prefix+base+extra+" data=secret")==null);
        check(RootDiagnosticReceipt.cold6Fields(prefix+base+extra.replace("2/1","2/s"))==null);
        try {
            Files.deleteIfExists(file.toPath());
            appendAt(previous,1760000000000L,RootDiagnosticReceipt.COLD6_TOKEN+base+extra);
            // Count one group for tap plus service start, four retained groups
            // across file rotation, and ignore unattached/orphan samples.
            for(int i=0;i<5;i++){
                long ts=1760000000101L+100L*i;
                File part=i<2?previous:file;
                appendAt(part,ts-1,"UI_START_TAPPED");
                appendAt(part,ts,"START_REQUESTED");
                appendAt(part,ts+1,"SERVER_COLD_NETWORK_"+(i==2?"WIFI":"CELLULAR"));
                appendAt(part,ts+2,"SERVER_COLD_INPUT_IPV6_LITERAL");
                appendAt(part,ts+3,"SERVER_COLD_PEER_IPV6");
                appendAt(part,ts+4,"ORIGINAL_GO_COLD_IPV6_LINK_"+(i==2?"ETHERNET":"NATIVE_L3"));
                appendAt(part,ts+5,"ORIGINAL_GO_COLD_SYN_TX_OK");
                if(i==2)appendAt(part,ts+6,"NATIVE_M4_AND_UID_READY");
                else appendAt(part,ts+6,"ORIGINAL_GO_COLD_IPV6_PATH_RX_PARSE_REJECT");
                appendAt(part,ts+7,"STOP_REQUESTED");
                if(i==1)part=file; // this start crosses the persisted file split
                appendAt(part,ts+8,RootDiagnosticReceipt.COLD6_TOKEN+base+(i==4?extra:""));
                if(i==4)appendAt(part,ts+9,RootDiagnosticReceipt.COLD6_TOKEN+base+extra+" data=secret");
            }
            String history=RootDiagnosticReport.build(dir,"",36);
            check(history.contains("cold_ipv6_starts_retained=4"));
            check(!history.contains("cold_ipv6_start_ms=1760000000101"));
            check(!history.contains("receipt_ms=1760000000000"));
            check(history.contains("cold_ipv6_start_ms=1760000000201 current=0 net=CELLULAR") &&
                history.contains("receipt_ms=1760000000209"));
            check(history.contains("current=0 net=WIFI input=IPV6_LITERAL link=ETHERNET highest=READY"));
            check(history.contains("current=1 net=CELLULAR input=IPV6_LITERAL link=NATIVE_L3 highest=SYN_SUBMITTED stop_requested=1 first_parse_reject_events=1 attempts_retained=1"));
            check(history.contains("cold_ipv6_samples_current_start_only=1\nreceipt_ms=1760000000509 "+base+extra));
            check(!history.contains("secret"));
            appendAt(file,1760000000600L,"UI_START_TAPPED");
            check(RootDiagnosticReport.build(dir,"",36).contains("cold_ipv6_samples_current_start_only=0"));
        }finally{
            Files.deleteIfExists(previous.toPath());
        }
    }
    public static void main(String[] args) throws Exception {
        String cold="V4_PUBLIC_ANDROID_COLD_IPV6_LINK role=client class=NATIVE_L3";
        if(!"NATIVE_L3".equals(OriginalGoMilestones.coldIPv6Class(cold,"COLD_IPV6_LINK",
                OriginalGoMilestones.COLD_IPV6_LINKS)) ||
                !OriginalGoMilestones.coldIPv6Class(cold+" detail=fd11::1","COLD_IPV6_LINK",
                    OriginalGoMilestones.COLD_IPV6_LINKS).isEmpty() ||
                !OriginalGoMilestones.coldIPv6Class(cold.replace("NATIVE_L3","UNKNOWN_19"),"COLD_IPV6_LINK",
                    OriginalGoMilestones.COLD_IPV6_LINKS).isEmpty())
            throw new AssertionError("cold IPv6 receipt must use precise fixed events");

        String marked="V4_PUBLIC_ANDROID_PRE_TUN_FAILED role=client class=MARKED_ROUTE_QUERY";
        check("MARKED_ROUTE_QUERY".equals(OriginalGoMilestones.startupFailure(
            "2026/12/17 13:00:00 "+marked)));
        for(String bad:new String[]{marked+" addr=2001:db8::77","root output: "+marked,
                marked.replace("client","server"),marked+"_"+marked,marked+"\n"+marked})
            check(OriginalGoMilestones.startupFailure(bad).isEmpty());
        File dir=Files.createTempDirectory("wbd-postauth-test").toFile();
        File file=new File(dir,"wbd-root-diagnostic.txt");
        try {
            append(file,RootDiagnosticReceipt.POSTAUTH_TOKEN+OK);
            check(RootDiagnosticReport.build(dir,"",36).contains("postauth_stage_samples_current_start_only=0"));
            append(file,"START_REQUESTED");
            check(BEGIN.equals(RootDiagnosticReceipt.postauthFields("2026/12/17 13:00:00 "+PREFIX+BEGIN)));
            check(OK.equals(RootDiagnosticReceipt.postauthFields(PREFIX+OK)));
            append(file,RootDiagnosticReceipt.POSTAUTH_TOKEN+BEGIN);
            append(file,RootDiagnosticReceipt.POSTAUTH_TOKEN+OK);
            for(String bad:new String[]{
                "message "+PREFIX+BEGIN, " "+PREFIX+BEGIN, PREFIX+BEGIN+" ",
                PREFIX+BEGIN+" raw=secret", PREFIX+BEGIN+"\n"+PREFIX+OK,
                PREFIX+BEGIN+"\r", PREFIX+BEGIN.replace("NATIVE_LOOP","UNKNOWN"),
                PREFIX+BEGIN.replace("begin","done"), PREFIX+BEGIN.replace("=0","=-1"),
                PREFIX+OK.replace("600000","600001"), PREFIX+OK.replace("600000","060000"),
                PREFIX+BEGIN.replace("phase=","uid=10001 phase="),
                PREFIX.replace("client","server")+BEGIN
            })check(RootDiagnosticReceipt.postauthFields(bad)==null);
            Files.write(file.toPath(),("1760000000000|NATIVE_POSTAUTH_STAGE "+BEGIN+
                " raw=secret\n").getBytes(StandardCharsets.US_ASCII),StandardOpenOption.APPEND);
            append(file,"NATIVE_M4_DIAG kind=peer peer=192.0.2.1 port=443");
            append(file,"NATIVE_DNS_B6_DIAG server=192.0.2.53");
            String report=RootDiagnosticReport.build(dir,"",36);
            check(report.contains("native_legacy_debug_export=OMITTED_STAGE_ONLY"));
            check(!report.contains("192.0.2."));
            check(report.contains("postauth_stage_samples_current_start_only=2\n"+BEGIN+"\n"+OK));
            check(!report.contains("secret"));
            check(report.contains("device_real_business_tcp_udp=NOT_PROVEN_BY_THIS_REPORT"));
            String base="result=not_established tap=ready ifindex=12 sport=41387 elapsed_ms=6012 send=6 "+
                "accepted=6 dev_tx=6 dev_rx=0 synack=0 rst=0 unreachable=0 too_big=0 time_exceeded=0 param_problem=0 dropped=0";
            String prefix="V4_PUBLIC_ANDROID_COLD6_SAMPLE role=client ";
            check(base.equals(RootDiagnosticReceipt.cold6Fields("2026/12/22 08:28:01 "+prefix+base)));
            check(base.equals(RootDiagnosticReceipt.cold6Fields(prefix+base)));
            String witness=" tap_w=0123456789abcdef.0123456789abcdef.0af0.0af0.32.v.s "+
                "go_w=0123456789abcdef.0123456789abcdef.0af0.0af0.32.u.a";
            check((base+witness).equals(RootDiagnosticReceipt.cold6Fields(prefix+base+witness)));
            String fieldRow="0123456789abcdef.0123456789abcdef.1760000000001.6000000040.801210000000."+
                "m04c4_n02_w08_s_t0102030405060708_h22070123456789abcdef_p010123456789abcdef";
            String fieldDetail=" tap_f="+fieldRow+" go_f="+fieldRow+" tap_aux=0/1/0/0/0/0";
            String combined=base+witness+fieldDetail;
            check(combined.equals(RootDiagnosticReceipt.cold6Fields(prefix+combined)));
            check(RootDiagnosticReceipt.cold6Fields(prefix+combined.replace("h2207","raw="))==null);
            check(RootDiagnosticReceipt.cold6Fields(prefix+combined+" token=private")==null);
            check(RootDiagnosticReceipt.cold6Fields(prefix+combined.replace(".1760000000001.",".1760."))==null);
            String boundary="0123456789abcdef.0123456789abcdef.0.6000000040.801210000000."+
                String.join("_",java.util.Collections.nCopies(13,"h22030123456789abcdef"));
            String longFields=base+witness+" tap_f="+boundary+","+boundary+" go_f="+boundary+","+boundary+
                " tap_aux=0/0/0/0/0/2";
            check(longFields.length()>820&&longFields.equals(RootDiagnosticReceipt.cold6Fields(prefix+longFields)));
            check(RootDiagnosticReceipt.cold6Fields(prefix+base+witness.replace(".32.v.s",".33.v.s"))==null);
            check(RootDiagnosticReceipt.cold6Fields(prefix+base+witness.replace(".32.u.a",".32.v.a"))==null);
            check(RootDiagnosticReceipt.cold6Fields(prefix+base+witness+" payload=secret")==null);
            check(RootDiagnosticReceipt.cold6Fields(prefix+base+" payload=secret")==null);
            check(RootDiagnosticReceipt.cold6Fields(prefix+base.replace("tap=ready","tap=maybe"))==null);
            check(RootDiagnosticReceipt.cold6Fields(prefix+base.replace("send=6","send=-1"))==null);
            for(int i=0;i<10;i++)append(file,RootDiagnosticReceipt.COLD6_TOKEN+base);
            append(file,RootDiagnosticReceipt.COLD6_TOKEN+combined);
            append(file,RootDiagnosticReceipt.COLD6_TOKEN+longFields);
            append(file,RootDiagnosticReceipt.COLD6_TOKEN+base+" raw=secret");
            String diag=RootDiagnosticReport.build(dir,"",36);
            check(diag.contains("cold_ipv6_samples_current_start_only=8"));
            check(diag.contains("receipt_ms=1760000000000 "+base));
            check(diag.contains("receipt_ms=1760000000000 "+combined));
            check(diag.contains("receipt_ms=1760000000000 "+longFields));
            check(diag.contains("KERNEL_COPY_NOT_WIRE_PROOF")&&!diag.contains("secret"));
            append(file,"LOCAL_DNS_ROUTE_APPLIED uid=10000 dns=192.0.2.53");
            check(RootDiagnosticReport.build(dir,"",36).contains("selected_local_dns_route=NOT_OBSERVED"));
            append(file,"LOCAL_DNS_ROUTE_APPLIED");
            check(RootDiagnosticReport.build(dir,"",36).contains("selected_local_dns_route=APPLIED_SELECTED_LOCAL_RULE_ONLY"));
            append(file,"LOCAL_DNS_ROUTE_REMOVED");
            check(RootDiagnosticReport.build(dir,"",36).contains("selected_local_dns_route=REMOVED"));
            append(file,"LOCAL_DNS_ROUTE_UNAVAILABLE");
            check(RootDiagnosticReport.build(dir,"",36).contains("selected_local_dns_route=UNAVAILABLE"));
            append(file,"START_REQUESTED");
            check(RootDiagnosticReport.build(dir,"",36).contains("postauth_stage_samples_current_start_only=0"));
            check(RootDiagnosticReport.build(dir,"",36).contains("cold_ipv6_samples_current_start_only=0"));
            append(file,"DNS6_READY");
            append(file,"DNS6_A_REPLY");
            append(file,"ADMISSION_RETURNED_TIMEOUT");
            String active=RootDiagnosticReport.build(dir,"",36);
            check(active.contains("managed_dns6_transport=LOCAL_ONLY"));
            check(active.contains("managed_dns6_reply_seen=A "));
            check(active.contains("last_admission_result=ADMISSION_RETURNED_TIMEOUT"));
            append(file,"START_REQUESTED");
            check(!RootDiagnosticReport.build(dir,"",36).contains("managed_dns6_reply_seen=A "));
            append(file,"START_DIAGNOSTIC_STAGES_V2");
            append(file,"ROOT_PROCESS_EXIT_NONZERO");
            append(file,"ORIGINAL_GO_PRE_TUN_FAILED_MARKED_ROUTE_QUERY");
            check(RootDiagnosticReport.build(dir,"",36).contains("ORIGINAL_GO_PRE_TUN_FAILED_MARKED_ROUTE_QUERY"));
            for(int i=0;i<33;i++)append(file,RootDiagnosticReceipt.POSTAUTH_TOKEN+OK);
            check(RootDiagnosticReport.build(dir,"",36).contains("postauth_stage_samples_current_start_only=32"));
            coldHistory(dir,base,prefix);
        } finally {
            Files.deleteIfExists(file.toPath());
            Files.deleteIfExists(dir.toPath());
        }
    }
}
