package org.wbdnext.rootclient;

import java.io.BufferedReader;
import java.io.File;
import java.io.FileInputStream;
import java.io.InputStreamReader;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;

/**
 * Production safe diagnostic export, NOT raw Android logcat/native stdout.
 * Each stage is exactly RootDiagnosticReceipt.Event. A47 additionally
 * exports strictly allowlisted original-Rust numeric RAW diagnostic frames,
 * including numeric IP/ports; arbitrary native stderr is still rejected.
 * Host JVM tests run this SAME report builder.
 */
final class RootDiagnosticReport {
    private RootDiagnosticReport(){}
    private static final int FILE_BOUND=16384;
    private static final int MAX_LINES=180;
    private static final int MAX_NATIVE_DEBUG=44;
    private static final int MAX_POSTAUTH_STAGES=32;
    private static final int MAX_COLD6_SAMPLES=8;
    private static final int MAX_COLD6_PREVIOUS_STARTS=3;

    private static final class Cold6Start {
        final String stamp;
        final boolean serviceStart;
        final ArrayList<String> samples=new ArrayList<>();
        String net="UNKNOWN",input="UNKNOWN",link="UNKNOWN";
        boolean ipv6,stop;
        int milestone;
        int firstParseRejected;
        Cold6Start(String stamp,boolean serviceStart){
            this.stamp=stamp;this.serviceStart=serviceStart;
        }
        void event(String event){
            switch(event){
                case "SERVER_COLD_NETWORK_WIFI": net="WIFI";break;
                case "SERVER_COLD_NETWORK_CELLULAR": net="CELLULAR";break;
                case "SERVER_COLD_NETWORK_ETHERNET": net="ETHERNET";break;
                case "SERVER_COLD_NETWORK_CLAT": net="CLAT";break;
                case "SERVER_COLD_INPUT_HOSTNAME": input="HOSTNAME";break;
                case "SERVER_COLD_INPUT_IPV6_LITERAL": input="IPV6_LITERAL";ipv6=true;break;
                case "SERVER_COLD_PEER_IPV6": ipv6=true;milestone=Math.max(milestone,1);break;
                case "ORIGINAL_GO_COLD_IPV6_LINK_NATIVE_L3": ipv6=true;link="NATIVE_L3";break;
                case "ORIGINAL_GO_COLD_IPV6_LINK_ETHERNET": ipv6=true;link="ETHERNET";break;
                case "ORIGINAL_GO_COLD_IPV6_LINK_UNSUPPORTED": ipv6=true;link="UNSUPPORTED";break;
                case "ORIGINAL_GO_COLD_IPV6_OPEN_READY": ipv6=true;milestone=Math.max(milestone,2);break;
                case "ORIGINAL_GO_COLD_SYN_TX_OK": milestone=Math.max(milestone,3);break;
                case "ORIGINAL_GO_COLD_IPV6_PATH_RX_PARSE_REJECT": ipv6=true;firstParseRejected++;break;
                case "ORIGINAL_GO_TCP_SYNACK_SEEN": milestone=Math.max(milestone,4);break;
                case "ORIGINAL_GO_ADMISSION_VERIFIED": milestone=Math.max(milestone,5);break;
                case "NATIVE_M4_AND_UID_READY": milestone=Math.max(milestone,6);break;
                case "STOP_REQUESTED": stop=true;break;
                default: break;
            }
        }
        void summary(StringBuilder out,boolean current){
            final String[] milestones={"START","IPV6_PEER_SELECTED","RAW_READY","SYN_SUBMITTED",
                "SYNACK_SEEN","ADMISSION_VERIFIED","READY"};
            out.append("cold_ipv6_start_ms=").append(stamp).append(" current=").append(current?1:0)
                .append(" net=").append(net).append(" input=").append(input).append(" link=").append(link)
                .append(" highest=").append(milestones[milestone]).append(" stop_requested=").append(stop?1:0)
                .append(" first_parse_reject_events=").append(firstParseRejected)
                .append(" attempts_retained=").append(samples.size()).append('\n');
        }
    }
    private static final class Cold6History {
        final ArrayList<Cold6Start> previous=new ArrayList<>();
        Cold6Start current;
        void event(String stamp,String event){
            if(event.equals("UI_START_TAPPED")||event.equals("START_REQUESTED")){
                // A normal tap and its service start account for one attempt
                // group. Auto redial can have its own service start with no tap.
                if(current!=null&&current.ipv6){
                    if(previous.size()==MAX_COLD6_PREVIOUS_STARTS)previous.remove(0);
                    previous.add(current);
                }
                current=new Cold6Start(stamp,event.equals("START_REQUESTED"));
            }else if(current!=null)current.event(event);
        }
        void sample(String stamp,String fields){
            // Never attach a rotated/truncated sample to an unknown start.
            if(current==null||!current.serviceStart)return;
            if(current.samples.size()==MAX_COLD6_SAMPLES)current.samples.remove(0);
            current.ipv6=true;
            current.samples.add("receipt_ms="+stamp+" "+fields);
        }
        void appendEarlier(StringBuilder out){
            boolean live=current!=null&&current.ipv6;
            out.append("cold_ipv6_starts_retained=").append(previous.size()+(live?1:0)).append('\n');
            if(!previous.isEmpty()||live){
                out.append("cold_ipv6_reject_counts=ALL_LOCAL_FILTER_MATCHES/EXACT_CONFIGURED_TUPLE;EXACT_SYNACK_FLAGS_NOT_PROOF\n");
                out.append("cold_ipv6_witness=HEADER_ONLY_MATCH.HEADER.SEEN.EXPECTED.TCP_BYTES.AUX.RESULT;NOT_WIRE_OR_SERVER_IDENTITY\n");
                out.append("cold_ipv6_fields=MATCH.HEADER.UTC_MS.IPV6_VTCFLOW_HOP.TCP_CONTROL_WINDOW_URG.OPTIONS;0_TIME_UNAVAILABLE\n");
                out.append("cold_ipv6_tap_aux_order=NO_FLAG/VALIDATED/PARTIAL/CONTRADICTORY/TRUNCATED/UNAVAILABLE\n");
            }
            for(Cold6Start start:previous){
                start.summary(out,false);
                for(String fields:start.samples)out.append(fields).append('\n');
            }
            if(live)current.summary(out,true);
        }
        List<String> currentSamples(){
            return current==null?java.util.Collections.emptyList():current.samples;
        }
    }
    private static boolean validSource(String s){
        if(s==null||s.length()!=40)return false;
        for(int i=0;i<s.length();i++){
            char c=s.charAt(i);
            if(!((c>='0'&&c<='9')||(c>='a'&&c<='f')))return false;
        }
        return true;
    }
    private static void appendSafe(File f,List<String> into,List<String> postauth,Cold6History cold6,boolean[] started,RootNormalFecBrief fecBrief){
        if(!f.isFile()||f.length()<0||f.length()>FILE_BOUND)return;
        try(BufferedReader input=new BufferedReader(new InputStreamReader(
                new FileInputStream(f),StandardCharsets.US_ASCII))){
            String line;
            int count=0;
            while((line=input.readLine())!=null&&count++<800){
                if(line.length()<15||line.length()>RootDiagnosticReceipt.MAX_RECEIPT_LINE||line.charAt(13)!='|')continue;
                boolean stamp=true;
                for(int j=0;j<13;j++){
                    if(line.charAt(j)<'0'||line.charAt(j)>'9'){stamp=false;break;}
                }
                String event=line.substring(14);
                if(stamp&&RootDiagnosticReceipt.safeEventToken(event)){
                    into.add(line);
                    fecBrief.event(event);
                    cold6.event(line.substring(0,13),event);
                    if(event.equals("START_REQUESTED")||event.equals("UI_START_TAPPED")){
                        postauth.clear();
                        started[0]=true;
                    }
                }
                else if(stamp&&event.startsWith(RootNormalFecBrief.PREFIX)){
                    fecBrief.sample(event.substring(RootNormalFecBrief.PREFIX.length()));
                }
                else if(stamp&&started[0]&&event.startsWith(RootDiagnosticReceipt.COLD6_TOKEN)){
                    String fields=event.substring(RootDiagnosticReceipt.COLD6_TOKEN.length());
                    if(RootDiagnosticReceipt.safeCold6Fields(fields))cold6.sample(line.substring(0,13),fields);
                }
                else if(stamp&&started[0]&&event.startsWith(RootDiagnosticReceipt.POSTAUTH_TOKEN)){
                    String fields=event.substring(RootDiagnosticReceipt.POSTAUTH_TOKEN.length());
                    if(RootDiagnosticReceipt.safePostauthFields(fields)){
                        if(postauth.size()==MAX_POSTAUTH_STAGES)postauth.remove(0);
                        postauth.add(fields);
                    }
                }
            }
        }catch(Exception ignored){
            // Read-only diagnostic export must never affect live Root.
        }
    }
    private static boolean has(List<String> session,String event){
        for(String s:session)if(s.endsWith("|"+event))return true;
        return false;
    }
    private static String stage(List<String> session){
        if(session.isEmpty())return "NOT_STARTED";
        // A39: old 0-event reports gave no clue when on-device START was
        // rejected before Service. A UI tap is a real session boundary.
        if(has(session,"UI_START_DISPATCH_FAILED"))
            return "UI_START_SERVICE_DISPATCH_FAILED";
        if(has(session,"UI_START_VALIDATION_REJECTED"))
            return "UI_START_PRE_SERVICE_REJECTED";
        if(has(session,"UI_START_TAPPED")&&!has(session,"START_REQUESTED")){
            if(has(session,"UI_START_DISPATCHED"))
                return "UI_START_DISPATCHED_SERVICE_NOT_OBSERVED";
            return "UI_START_TAPPED_BEFORE_SERVICE";
        }
        if(has(session,"UI_OPENED")&&!has(session,"START_REQUESTED"))
            return "UI_OPEN_NO_START";
        if(has(session,"ROOT_RESTORE_COMPLETE"))return "ROOT_RESTORE_VERIFIED_OWNED_KERNEL_CLEAR";
        if(has(session,"ROOT_RESTORE_FAILED"))return "ROOT_RESTORE_FAILED_NO_GLOBAL_MUTATION";
        if(has(session,"ROOT_RESTORE_REFUSED_LIVE_OWNER"))return "ROOT_RESTORE_REFUSED_LIVE_OWNER";
        if(has(session,"ROOT_RESTORE_REQUESTED"))return "ROOT_RESTORE_REQUESTED_NOT_VERIFIED";
        // This is a last-proven-boundary classification, not an assumed
        // errno or a promise of physical network/TLS success.
        for(String familyFailure:new String[]{"NETWORK_CHANGED","DNS_RESOLUTION_FAILED","NO_COMPATIBLE_PEER",
                "IPV4_SOURCE_UNAVAILABLE","IPV6_SOURCE_UNAVAILABLE","IPV6_CLAT_ONLY","IPV6_DESTINATION_UNSUPPORTED"}){
            String event="SERVER_COLD_"+familyFailure;
            if(has(session,event))return event;
        }
        for(String launchFailure:new String[]{"ROOT_ARGV_BUILD_FAILED","ROOT_SU_EXEC_PERMISSION_DENIED",
                "ROOT_SU_EXEC_NOT_FOUND","ROOT_SU_EXEC_IO_FAILED"}){
            if(has(session,launchFailure))return launchFailure;
        }
        if(has(session,"START_DIAGNOSTIC_STAGES_V2")&&
           has(session,"ROOT_PROCESS_EXIT_NONZERO")){
            for(String coldFailure:OriginalGoMilestones.COLD_IPV6_FAILURES){
                String event="ORIGINAL_GO_COLD_IPV6_OPEN_FAILED_"+coldFailure;
                if(has(session,event))return event;
            }
            for(String routeFailure:new String[]{"SCOPE","RECOVER_IPV6","RECOVER_TETHER","RECOVER_DNS6","RECOVER_DNS4","RECOVER_DNS_RELAY","UID_IPV4","DNS_RELAY","DNS_RELAY_ROUTE","DNS4","DNS6","TETHER","IPV6"}){
                String event="ORIGINAL_GO_POSTAUTH_ROUTE_FAILED_"+routeFailure;
                if(has(session,event))return event;
            }
            for(String tetherFailure:new String[]{
                "ORIGINAL_TETHER_FAILED_DOWNSTREAM",
                "ORIGINAL_TETHER_FAILED_FORWARDING",
                "ORIGINAL_TETHER_FAILED_HARDWARE_OFFLOAD",
                "ORIGINAL_TETHER_FAILED_BPF_OFFLOAD",
                "ORIGINAL_TETHER_FAILED_BPF_PAUSE",
                "ORIGINAL_TETHER_FAILED_BPF_RESTORE",
                "ORIGINAL_TETHER_FAILED_BPF_ENABLED",
                "ORIGINAL_TETHER_FAILED_BPF_UNKNOWN",
                "ORIGINAL_TETHER_FAILED_HARDWARE_RESTORE",
                "ORIGINAL_TETHER_FAILED_DNS_BIND",
                "ORIGINAL_TETHER_FAILED_KERNEL_RULES",
                "ORIGINAL_TETHER_FAILED_POSTAUTH_ROUTE"
            })if(has(session,tetherFailure))return tetherFailure;
            for(String coldFailure:OriginalGoMilestones.STARTUP_FAILURES){
                String event="ORIGINAL_GO_PRE_TUN_FAILED_"+coldFailure;
                if(has(session,event))return event;
            }
            if(has(session,"ORIGINAL_GO_PARSE_FLAG_SYNTAX"))
                return "ORIGINAL_GO_ARGUMENT_PARSE_REJECTED_FLAG_SYNTAX";
            if(has(session,"ORIGINAL_GO_PARSE_PASSWORD_FILE"))
                return "ORIGINAL_GO_ARGUMENT_PARSE_REJECTED_PASSWORD_FILE";
            if(has(session,"ORIGINAL_GO_PARSE_ROUTE_KEY_FILE"))
                return "ORIGINAL_GO_ARGUMENT_PARSE_REJECTED_ROUTE_KEY_FILE";
            if(has(session,"ORIGINAL_GO_PARSE_ROUTE_KEY_VALUE"))
                return "ORIGINAL_GO_ARGUMENT_PARSE_REJECTED_ROUTE_KEY_VALUE";
            if(has(session,"ORIGINAL_GO_PARSE_INSTALLATION_ID"))
                return "ORIGINAL_GO_ARGUMENT_PARSE_REJECTED_INSTALLATION_ID";
            if(has(session,"ORIGINAL_GO_PARSE_CN_GEOSITE_FILE"))
                return "ORIGINAL_GO_ARGUMENT_PARSE_REJECTED_CN_GEOSITE_FILE";
            if(has(session,"ORIGINAL_GO_PARSE_TLS_CA_FILE"))
                return "ORIGINAL_GO_ARGUMENT_PARSE_REJECTED_TLS_CA_FILE";
            if(has(session,"ORIGINAL_GO_PARSE_ALL_APP_EXCLUSIONS"))
                return "ORIGINAL_GO_ARGUMENT_PARSE_REJECTED_ALL_APP_EXCLUSIONS";
            if(has(session,"ORIGINAL_GO_PARSE_ANDROID_NETWORK_SCOPE"))
                return "ORIGINAL_GO_ARGUMENT_PARSE_REJECTED_ANDROID_NETWORK_SCOPE";
            if(has(session,"ORIGINAL_GO_PARSE_PEER_ADDRESS"))
                return "ORIGINAL_GO_ARGUMENT_PARSE_REJECTED_PEER_ADDRESS";
            if(has(session,"ORIGINAL_GO_PARSE_REQUIRED_COLD_SETTINGS"))
                return "ORIGINAL_GO_ARGUMENT_PARSE_REJECTED_REQUIRED_COLD_SETTINGS";
            if(has(session,"ORIGINAL_GO_PARSE_POLICY"))
                return "ORIGINAL_GO_ARGUMENT_PARSE_REJECTED_POLICY";
            if(has(session,"ORIGINAL_GO_PARSE_MTU"))
                return "ORIGINAL_GO_ARGUMENT_PARSE_REJECTED_MTU";
            if(has(session,"ORIGINAL_GO_PARSE_OTHER"))
                return "ORIGINAL_GO_ARGUMENT_PARSE_REJECTED_OTHER";
            if(has(session,"ORIGINAL_GO_ARGS_REJECTED"))
                return "ORIGINAL_GO_ARGUMENT_PARSE_REJECTED";
            if(has(session,"ORIGINAL_GO_COLD_RST_GUARD_STOP_UNVERIFIED"))
                return "COLD_RST_GUARD_STOP_UNVERIFIED";
            for(String failure:new String[]{
                "ORIGINAL_GO_COLD_RST_GUARD_FAILED_SCOPE_CONFLICT",
                "ORIGINAL_GO_COLD_RST_GUARD_FAILED_OWNER_LOCKED",
                "ORIGINAL_GO_COLD_RST_GUARD_FAILED_JOURNAL_UNSAFE",
                "ORIGINAL_GO_COLD_RST_GUARD_FAILED_READBACK_MISMATCH",
                "ORIGINAL_GO_COLD_RST_GUARD_FAILED_CLEANUP_UNVERIFIED",
                "ORIGINAL_GO_COLD_RST_GUARD_FAILED_IPTABLES_UNAVAILABLE"
            }){
                if(has(session,failure))return failure;
            }
            if(has(session,"ORIGINAL_GO_TLS_HANDSHAKE_FAILED_TIMEOUT"))
                return "TLS_HANDSHAKE_FAILED_TIMEOUT";
            if(has(session,"ORIGINAL_GO_TLS_HANDSHAKE_FAILED_CERTIFICATE"))
                return "TLS_HANDSHAKE_FAILED_CERTIFICATE";
            if(has(session,"ORIGINAL_GO_TLS_HANDSHAKE_FAILED_PEER_CLOSED"))
                return "TLS_HANDSHAKE_FAILED_PEER_CLOSED";
            if(has(session,"ORIGINAL_GO_TLS_HANDSHAKE_FAILED_DEADLINE_ELAPSED_OTHER"))
                return "TLS_HANDSHAKE_FAILED_DEADLINE_ELAPSED_OTHER";
            if(has(session,"ORIGINAL_GO_TLS_HANDSHAKE_FAILED_CANCELLED"))
                return "TLS_HANDSHAKE_FAILED_CANCELLED";
            if(has(session,"ORIGINAL_GO_TLS_HANDSHAKE_FAILED_BOOTSTRAP_CLOSED"))
                return "TLS_HANDSHAKE_FAILED_BOOTSTRAP_CLOSED";
            if(has(session,"ORIGINAL_GO_TLS_HANDSHAKE_FAILED_OTHER"))
                return "TLS_HANDSHAKE_FAILED_OTHER";
            if(has(session,"ORIGINAL_GO_PROTECTED_REPLY_FAILED_AUTH_REJECTED"))
                return "PROTECTED_REPLY_FAILED_AUTH_REJECTED";
            if(has(session,"ORIGINAL_GO_PROTECTED_REPLY_FAILED_VERSION_REJECTED"))
                return "PROTECTED_REPLY_FAILED_VERSION_REJECTED";
            if(has(session,"ORIGINAL_GO_PROTECTED_REPLY_FAILED_TIMEOUT"))
                return "PROTECTED_REPLY_FAILED_TIMEOUT";
            if(has(session,"ORIGINAL_GO_PROTECTED_REPLY_FAILED_PEER_CLOSED"))
                return "PROTECTED_REPLY_FAILED_PEER_CLOSED";
            if(has(session,"ORIGINAL_GO_PROTECTED_REPLY_FAILED_POLICY_REJECTED"))
                return "PROTECTED_REPLY_FAILED_POLICY_REJECTED";
            if(has(session,"ORIGINAL_GO_PROTECTED_REPLY_FAILED_OTHER"))
                return "PROTECTED_REPLY_FAILED_OTHER";
            if(has(session,"ORIGINAL_GO_PROTECTED_REQUEST_WRITE_FAILED"))
                return "PROTECTED_REQUEST_WRITE_FAILED";
            if(has(session,"ORIGINAL_GO_COLD_PRODUCT_FAILED"))
                return "COLD_PRODUCT_PRE_TLS_FAILED";
            for(String failure:new String[]{
                "ORIGINAL_GO_POSTAUTH_COLD_FAILED",
                "ORIGINAL_GO_POSTAUTH_DETACH_FAILED",
                "ORIGINAL_GO_POSTAUTH_NATIVE_PREPARE_FAILED",
                "ORIGINAL_GO_POSTAUTH_NATIVE_COMMIT_FAILED",
                "ORIGINAL_GO_POSTAUTH_NATIVE_OTHER_FAILED",
                "ORIGINAL_GO_POSTAUTH_LEASE_FIELD_FAILED",
                "ORIGINAL_GO_POSTAUTH_LEASE_ADD_FAILED",
                "ORIGINAL_GO_POSTAUTH_LEASE_DEL_FAILED",
                "ORIGINAL_GO_POSTAUTH_LEASE_READBACK_FAILED",
                "ORIGINAL_GO_POSTAUTH_LEASE_MISMATCH",
                "ORIGINAL_GO_POSTAUTH_LEASE_OS_FAILED",
                "ORIGINAL_GO_POSTAUTH_NATIVE_IP_BIND_FAILED",
                "ORIGINAL_GO_POSTAUTH_MTU_FAILED",
                "ORIGINAL_GO_POSTAUTH_UNDERLAY_FAILED",
                "ORIGINAL_GO_POSTAUTH_RAW_FAILED",
                "ORIGINAL_GO_POSTAUTH_TUN_FAILED",
                "ORIGINAL_GO_POSTAUTH_TUNNEL_DNS_FAILED",
                "ORIGINAL_GO_POSTAUTH_HEALTH_FAILED",
                "ORIGINAL_GO_POSTAUTH_M4_START_FAILED",
                "ORIGINAL_GO_POSTAUTH_UID_ROUTE_FAILED",
                "ORIGINAL_GO_POSTAUTH_COLD_RTO_STOP_FAILED",
                "ORIGINAL_GO_POSTAUTH_DETACH_STATE_FAILED",
                "ORIGINAL_GO_POSTAUTH_GO_RX_FILTER_FAILED",
            }){
                if(has(session,failure))return failure;
            }
            for(String done:new String[]{
                "ORIGINAL_GO_POSTAUTH_UID_ROUTE_ENTERED",
                "ORIGINAL_GO_POSTAUTH_GO_RX_HANDOFF_OK",
                "ORIGINAL_GO_POSTAUTH_GO_RX_FILTER_OK",
                "ORIGINAL_GO_POSTAUTH_M4_STARTED",
                "ORIGINAL_GO_POSTAUTH_TUNNEL_DNS_ENABLED",
                "ORIGINAL_GO_POSTAUTH_TUN_ATTACHED",
                "ORIGINAL_GO_POSTAUTH_RAW_ATTACHED",
                "ORIGINAL_GO_POSTAUTH_UNDERLAY_OK",
                "ORIGINAL_GO_POSTAUTH_NATIVE_IP_BOUND",
                "ORIGINAL_GO_POSTAUTH_LEASE_OS_OK",
                "ORIGINAL_GO_POSTAUTH_LEASE_FIELD_OK",
                "ORIGINAL_GO_POSTAUTH_NATIVE_COMMIT_OK",
                "ORIGINAL_GO_POSTAUTH_DETACH_OK",
                "ORIGINAL_GO_POSTAUTH_COLD_OK",
            }){
                if(has(session,done))return done+"_NEXT_STAGE_UNPROVEN";
            }
            if(has(session,"AUTHENTICATED_LEASE_OS_READBACK"))
                return "LEASE_APPLIED_M4_UID_UNPROVEN";
            if(has(session,"ORIGINAL_GO_ADMISSION_VERIFIED"))
                return "PROTECTED_ADMISSION_VERIFIED_LEASE_UNPROVEN";
            if(has(session,"ORIGINAL_GO_PROTECTED_REPLY_PARSED"))
                return "PROTECTED_REPLY_PARSED_VERIFICATION_UNPROVEN";
            if(has(session,"ORIGINAL_GO_PROTECTED_REQUEST_WRITE_OK"))
                return "PROTECTED_REQUEST_WRITTEN_REPLY_UNPROVEN";
            if(has(session,"ORIGINAL_GO_TLS_HANDSHAKE_VERIFIED"))
                return "TLS_VERIFIED_ADMISSION_UNPROVEN";
            if(has(session,"ORIGINAL_GO_TLS_HANDSHAKE_ATTEMPTED"))
                return "TLS_HANDSHAKE_ATTEMPTED_RESULT_UNPROVEN";
            if(has(session,"ORIGINAL_GO_COLD_PRODUCT_PREPARED"))
                return "COLD_PRODUCT_PREPARED_TLS_UNPROVEN";
            if(has(session,"ORIGINAL_GO_ASSOC_ESTABLISHED"))
                return "FAKETCP_ASSOC_ESTABLISHED_TLS_UNPROVEN";
            if(has(session,"ORIGINAL_GO_TCP_SYNACK_SEEN"))
                return "SYNACK_CANDIDATE_ASSOC_NOT_PROVEN";
            if(has(session,"ORIGINAL_GO_COLD_SYN_TX_OK"))
                return "SYN_SENDTO_ONLY_PEER_SYNACK_UNPROVEN";
            if(has(session,"ORIGINAL_GO_RAW_SOCKET_READY"))
                return "ORIGINAL_GO_RAW_BEFORE_SYNACK";
            if(has(session,"ORIGINAL_GO_TUN_OPENED"))
                return "ORIGINAL_GO_TUN_OPENED_CONFIG_BEFORE_RAW";
            if(has(session,"ORIGINAL_GO_TUN_OPEN_ATTEMPTED"))
                return "ORIGINAL_GO_TUN_OPEN_FAILED_OR_UNCONFIRMED";
            if(has(session,"ORIGINAL_GO_INTERFACE_FOUND"))
                return "ORIGINAL_GO_INTERFACE_FOUND_PRE_BUDGET_OR_DNS";
            if(has(session,"ORIGINAL_GO_MTU_READY"))
                return "ORIGINAL_GO_MTU_READY_PRE_TUN";
            if(has(session,"ORIGINAL_GO_MARKED_ROUTE_VERIFIED"))
                return "ORIGINAL_GO_MARKED_ROUTE_VERIFIED_PRE_MTU";
            if(has(session,"ORIGINAL_GO_ARGS_ACCEPTED"))
                return "ORIGINAL_GO_ARGS_ACCEPTED_PRE_INTERFACE";
            if(has(session,"ORIGINAL_GO_ENTRY"))
                return "ORIGINAL_GO_ENTRY_PRE_ARGS_ACCEPTANCE";
            if(has(session,"ROOT_SHELL_EXEC_ATTEMPTED"))
                return "ROOT_EXEC_ATTEMPTED_NO_GO_ENTRY_OR_LOADER";
            if(has(session,"ROOT_SHELL_OWNER_PID_WRITTEN"))
                return "ROOT_OWNER_RECORD_WRITTEN_PRE_EXEC";
            if(has(session,"ROOT_SHELL_NATIVE_FILES_STAGED"))
                return "ROOT_NATIVE_STAGED_OWNER_RECORD_UNVERIFIED";
            if(has(session,"ROOT_SHELL_OWNER_GUARD_PASSED"))
                return "ROOT_NATIVE_BINARY_STAGE_UNVERIFIED";
            if(has(session,"ROOT_SHELL_PRIVATE_DIR_VERIFIED"))
                return "ROOT_PREVIOUS_OWNER_GUARD_UNVERIFIED";
            if(has(session,"ROOT_SHELL_ROOT_UID_VERIFIED"))
                return "ROOT_PRIVATE_DIRECTORY_VERIFICATION_FAILED_OR_UNCONFIRMED";
            if(has(session,"ROOT_SHELL_ENTERED"))
                return "SU_ENTERED_BUT_ROOT_UID_UNVERIFIED";
            if(has(session,"ROOT_PROCESS_LAUNCHED"))
                return "SU_SUBPROCESS_STARTED_COMMAND_NOT_REACHED";
        }
        if(has(session,"APP_PRIVATE_CREDENTIALS_UNSAFE"))
            return "APP_PRIVATE_CREDENTIAL_FILE_0600_OR_SOURCE_REJECTED";
        if(has(session,"STOP_REQUESTED")&&has(session,"OWNER_CLEANUP_FINISHED")&&
           has(session,"ROOT_PROCESS_EXIT_ZERO")&&has(session,"ORIGINAL_GO_COLD_IPV6_OPEN_READY")&&
           !has(session,"ORIGINAL_GO_TCP_SYNACK_SEEN")&&!has(session,"ORIGINAL_GO_RUST_HANDOFF"))
            return "STOPPED_BEFORE_IPV6_SYNACK";
        if(has(session,"STOP_REQUESTED")&&!has(session,"ORIGINAL_GO_RUST_STOP_JOINED"))
            return "STOP_JOIN_NOT_PROVEN";
        if(has(session,"NATIVE_M4_AND_UID_READY"))
            return "NATIVE_UID_READY_BUT_APP_TRAFFIC_UNVERIFIED";
        if(has(session,"AUTHENTICATED_LEASE_OS_READBACK"))
            return "LEASE_APPLIED_M4_UID_UNPROVEN";
        if(has(session,"ORIGINAL_GO_TCP_SYNACK_SEEN"))
            return "SYNACK_OBSERVED_TLS_LEASE_UNPROVEN";
        if(has(session,"ORIGINAL_GO_COLD_SYN_TX_OK"))
            return "SYN_SENDTO_ONLY_PEER_SYNACK_UNPROVEN";
        if(has(session,"ORIGINAL_GO_RAW_SOCKET_READY"))
            return "ORIGINAL_GO_RAW_BEFORE_SYNACK";
        if(has(session,"ROOT_PROCESS_LAUNCHED"))
            return "ROOT_PROCESS_BEFORE_RAW_OR_GRANT_UNPROVEN";
        if(has(session,"START_REFUSED")||has(session,"ROOT_LAUNCH_FAILED"))
            return "APP_OR_ROOT_START_REFUSED";
        return "APP_PRE_NATIVE";
    }
    private static void appendGameAttempts(StringBuilder out,List<String> events){
        ArrayList<String> summaries=new ArrayList<>();
        String mode=null,start="0";
        int protectedRejects=0,admissions=0;
        boolean ready=false;
        for(int i=0;i<=events.size();i++){
            String row=i==events.size()?"0|START_REQUESTED":events.get(i);
            int split=row.indexOf('|');
            if(split<=0)continue;
            String event=row.substring(split+1);
            if("START_REQUESTED".equals(event)){
                if(mode!=null)summaries.add("game_start="+start+" mode="+mode+
                    " protected_reply_policy_rejected="+protectedRejects+
                    " admissions="+admissions+" ready="+(ready?1:0));
                start=row.substring(0,split);
                mode=null;protectedRejects=0;admissions=0;ready=false;
            }else if(event.matches("REQUEST_MODE_GAME[24]_(OFF|FIXED)")){
                mode=event.substring("REQUEST_MODE_".length());
            }else if("ORIGINAL_GO_PROTECTED_REPLY_FAILED_POLICY_REJECTED".equals(event)){
                protectedRejects++;
            }else if("ORIGINAL_GO_ADMISSION_VERIFIED".equals(event)){
                admissions++;
            }else if("ORIGINAL_GO_GAME_NATIVE_READY".equals(event)){
                ready=true;
            }
        }
        for(int i=Math.max(0,summaries.size()-6);i<summaries.size();i++)
            out.append(summaries.get(i)).append('\n');
    }
    static String build(File appFilesDir,String source,int sdk){
        if(appFilesDir==null)throw new IllegalArgumentException("missing app files");
        ArrayList<String> events=new ArrayList<>();
        ArrayList<String> postauth=new ArrayList<>();
        Cold6History cold6=new Cold6History();
        boolean[] started={false};
        RootNormalFecBrief fecBrief=new RootNormalFecBrief();
        appendSafe(new File(appFilesDir,"wbd-root-diagnostic.txt.previous"),events,postauth,cold6,started,fecBrief);
        appendSafe(new File(appFilesDir,"wbd-root-diagnostic.txt"),events,postauth,cold6,started,fecBrief);
        int start=0;
        for(int i=0;i<events.size();i++){
            if(events.get(i).endsWith("|START_REQUESTED")||
               events.get(i).endsWith("|UI_START_TAPPED"))start=i;
        }
        List<String> session=events.subList(start,events.size());
        boolean peer=has(session,"SERVER_PEER_THROW_PRIVATE_FIB_READBACK");
        StringBuilder out=new StringBuilder(18000);
        out.append("WBD_ANDROID_ROOT_SAFE_DIAGNOSTIC_V1\n");
        out.append("source=").append(validSource(source)?source:"UNAVAILABLE").append('\n');
        out.append("android_api=").append(sdk>=28&&sdk<=200?sdk:"UNAVAILABLE").append('\n');
        String linkReceipt="NOT_OBSERVED",openReceipt="NOT_OBSERVED";
        for(String value:OriginalGoMilestones.COLD_IPV6_LINKS)
            if(has(session,"ORIGINAL_GO_COLD_IPV6_LINK_"+value))linkReceipt=value;
        for(String value:OriginalGoMilestones.COLD_IPV6_FAILURES)
            if(has(session,"ORIGINAL_GO_COLD_IPV6_OPEN_FAILED_"+value))openReceipt=value;
        if(has(session,"ORIGINAL_GO_COLD_IPV6_OPEN_READY"))openReceipt="READY";
        out.append("ipv6_cold_link=").append(linkReceipt).append('\n');
        out.append("ipv6_cold_open=").append(openReceipt).append('\n');
        if(has(session,"SERVER_COLD_PEER_IPV6")||has(session,"ORIGINAL_GO_COLD_IPV6_OPEN_READY")){
            // Session evidence, not a claim that the modem transmitted or that
            // a single attempt saw every event. Never include tuples or packets.
            out.append("ipv6_cold_syn_submit=").append(has(session,"ORIGINAL_GO_COLD_SYN_TX_OK")?
                "KERNEL_ACCEPTED":"NOT_CONFIRMED").append('\n');
            out.append("ipv6_cold_rx=").append(has(session,"ORIGINAL_GO_TCP_SYNACK_SEEN")?"SYNACK":
                has(session,"ORIGINAL_GO_COLD_IPV6_PATH_INVALID_MSS")?"INVALID_MSS":
                has(session,"ORIGINAL_GO_COLD_UNAUTH_RST_RX")?"RST":
                has(session,"ORIGINAL_GO_COLD_IPV6_PATH_PEER_SEGMENT")?"PEER_SEGMENT":
                has(session,"ORIGINAL_GO_COLD_IPV6_PATH_RX_PARSE_REJECT")?"PARSE_REJECT":
                has(session,"ORIGINAL_GO_COLD_IPV6_PATH_RX_FRAME_REJECT")?"FRAME_REJECT":
                has(session,"ORIGINAL_GO_COLD_IPV6_PATH_RX_FILTER_MATCH")?"FILTER_MATCH":
                has(session,"ORIGINAL_GO_COLD_IPV6_PATH_RX_ERROR")?"READ_ERROR":"NO_MATCH_OBSERVED").append('\n');
        }

        out.append("proxy_scope=").append(has(session,"SYSTEM_TUN_READY")?
            "ROOT_SYSTEM_TUN_DEFAULT_IPV4":has(session,"SYSTEM_DNS_READY")?
            "ORDINARY_APP_IPV4_UID_AND_LOCAL_PLAIN_DNS":"ORDINARY_APP_IPV4_UID_ONLY_NOT_SYSTEM_IPV6_OR_SYSTEM_DNS").append('\n');
        out.append("server_ip_exclusion=PRIVATE_TABLE_THROW32_REQUIRED_ALL_APPS\n");
        out.append("server_ip_exclusion_readback=").append(peer?"OBSERVED_PRIVATE_FIB_ONLY":"NOT_OBSERVED").append('\n');
        out.append("last_session_stage=").append(stage(session)).append('\n');
        String systemDNS=has(session,"SYSTEM_DNS_READY")?"LOCAL_PORT53_V4_POLICY":"NOT_OBSERVED";
        String systemDNSCache=has(session,"SYSTEM_DNS_CACHE_FLUSHED")?"FLUSHED":
            has(session,"SYSTEM_DNS_CACHE_UNVERIFIED")?"UNVERIFIED":"NOT_OBSERVED";
        String dns6State=has(session,"ORIGINAL_GO_POSTAUTH_DNS6_READY")?"KERNEL_CAPTURE_INSTALLED":"NOT_OBSERVED";
        for(String reason:new String[]{"NAT_PROBE","LISTEN","LINK","ADDRESS","ROUTE","NAT","RULES","READBACK"})
            if(has(session,"ORIGINAL_GO_DNS6_UNAVAILABLE_"+reason))dns6State="UNAVAILABLE_"+reason;
        if(has(session,"ORIGINAL_GO_POSTAUTH_IPV6_DROP_READY")&&"NOT_OBSERVED".equals(dns6State))dns6State="NOT_REQUESTED_IPV4_ONLY";
        out.append("dns6_capture=").append(dns6State).append('\n');
        out.append("tether_ipv6_ra=").append(has(session,"ORIGINAL_GO_TETHER_RA_SUPPRESSED")?"OUTPUT_SUPPRESSION_INSTALLED":"NOT_OBSERVED").append('\n');
        out.append("ipv6_entry_drop=").append(has(session,"ORIGINAL_GO_POSTAUTH_IPV6_DROP_READY")?"INSTALLED":"NOT_OBSERVED").append('\n');
        out.append("cold_server_input=").append(
            has(session,"SERVER_COLD_INPUT_HOSTNAME")?"HOSTNAME":
            has(session,"SERVER_COLD_INPUT_IPV6_LITERAL")?"IPV6_LITERAL":
            has(session,"SERVER_COLD_INPUT_IPV4_LITERAL")?"IPV4_LITERAL":"NOT_OBSERVED").append('\n');
        out.append("cold_network_scope=").append(
            has(session,"SERVER_COLD_NETWORK_CLAT")?"CLAT":
            has(session,"SERVER_COLD_NETWORK_WIFI")?"WIFI":
            has(session,"SERVER_COLD_NETWORK_CELLULAR")?"CELLULAR":
            has(session,"SERVER_COLD_NETWORK_ETHERNET")?"ETHERNET":"NOT_OBSERVED").append('\n');
        out.append("cold_server_peer=").append(
            has(session,"SERVER_COLD_PEER_IPV6")?"IPV6":
            has(session,"SERVER_COLD_PEER_IPV4")?"IPV4":
            has(session,"SERVER_COLD_PEER_NATIVE_DNS_PENDING")?"NATIVE_DNS_PENDING":"NOT_OBSERVED").append('\n');
        // Real Go logs TUNNEL_DNS_ENABLED only after original Rust cold
        // effective readback returned 1; this is not system netd capture or
        // observed successful DNS request/answer delivery.
        String tunnelDNS=has(session,"ORIGINAL_GO_POSTAUTH_TUNNEL_DNS_FAILED")
            ?"COLD_NATIVE_GRANT_FAILED":
             has(session,"ORIGINAL_GO_POSTAUTH_TUNNEL_DNS_ENABLED")
            ?"RUST_COLD_ENABLED_APP_TUN_UDP53_ONLY":
             "NOT_OBSERVED";
        out.append("tunnel_dns_native_cold=").append(tunnelDNS).append('\n');
        // Genuine original M4 DNS RAW copy and AEAD/M3 inverse TUN write.
        String tunnelLive=has(session,"ORIGINAL_RUST_DNS_TUNNEL_REVERSE_TUN_WRITTEN")
            ? "AUTHENTIC_M3_DNS_INVERSE_TUN_WRITTEN":
             has(session,"ORIGINAL_RUST_DNS_TUNNEL_RAW_COPIED")
            ? "QUERY_ORIGINAL_M4_RAW_COPIED_REPLY_NOT_OBSERVED":
             "NOT_OBSERVED";
        out.append("tunnel_dns_live=").append(tunnelLive).append('\n');
        // Distinct B4 physical DNS path: native cold selection does not
        // imply the physical UDP question was sent or inverse TUN written.
        String physicalCold=has(session,"ORIGINAL_GO_POSTAUTH_PHYSICAL_DNS_FAILED")
            ? "PHYSICAL_COLD_GRANT_FAILED":
             has(session,"ORIGINAL_GO_POSTAUTH_PHYSICAL_DNS_ENABLED")
            ? "PHYSICAL_COLD_GRANTED_ALL_APP_TUN_UDP53_ONLY":
             "NOT_OBSERVED";
        out.append("physical_dns_native_cold=").append(physicalCold).append('\n');
        String physicalLive=has(session,"ORIGINAL_RUST_DNS_PHYSICAL_REVERSE_TUN_WRITTEN")
            ? "PHYSICAL_UDP_REPLY_INVERSE_TUN_WRITTEN":
             has(session,"ORIGINAL_RUST_DNS_PHYSICAL_UDP_COPIED")
            ? "PHYSICAL_UDP_QUERY_SENT_REPLY_NOT_OBSERVED":
             has(session,"ORIGINAL_RUST_DNS_PHYSICAL_ERROR")
            ? "PHYSICAL_DNS_ERROR_NO_DELIVERY_PROOF":"NOT_OBSERVED";
        out.append("physical_dns_live=").append(physicalLive).append('\n');
        // B5 actual Go/Rust split grant is distinct from old cold-only file.
        String cnCold=has(session,"ORIGINAL_GO_POSTAUTH_CN_DNS_SPLIT_FAILED")
            ?"CN8503_SPLIT_GRANT_FAILED":
             has(session,"ORIGINAL_GO_POSTAUTH_CN_DNS_SPLIT_ENABLED")
            ?"CN8503_SPLIT_M4_COLD_ENABLED":"NOT_OBSERVED";
        out.append("cn_dns_split_native_cold=").append(cnCold).append('\n');
        String cnLive=has(session,"ORIGINAL_GO_POSTAUTH_CN_DNS_SPLIT_ENABLED")&&
            has(session,"ORIGINAL_RUST_DNS_PHYSICAL_REVERSE_TUN_WRITTEN")&&
            has(session,"ORIGINAL_RUST_DNS_TUNNEL_REVERSE_TUN_WRITTEN")
            ?"BOTH_PHYSICAL_AND_TUNNEL_DNS_TUN_WRITTEN":
             "DUAL_PATH_NOT_OBSERVED";
        out.append("cn_dns_split_live=").append(cnLive).append('\n');
        // B6: classify only true original M4 socket/RAW/TUN copy events.
        // CN match itself cannot be mistaken for physical delivery.
        String splitCopied=has(session,"ORIGINAL_RUST_DNS_CN_PHYSICAL_SENT")&&
            has(session,"ORIGINAL_RUST_DNS_NONCN_TUNNEL_RAW_COPIED")
            ?"CN_PHYSICAL_AND_NONCN_TUNNEL_QUERY_COPIED":
             has(session,"ORIGINAL_RUST_DNS_CN_PHYSICAL_SENT")
            ?"CN_PHYSICAL_QUERY_COPIED_NONCN_NOT_OBSERVED":
             has(session,"ORIGINAL_RUST_DNS_NONCN_TUNNEL_RAW_COPIED")
            ?"NONCN_TUNNEL_QUERY_COPIED_CN_NOT_OBSERVED":"NOT_OBSERVED";
        out.append("cn_dns_split_route_copies=").append(splitCopied).append('\n');
        String tcpPass=has(session,"ORIGINAL_RUST_DNS_TCP53_ORIGINAL_RAW_COPIED")
            ?"ORIGINAL_M3_TCP53_RAW_COPIED_NO_REPLY_PROOF":
             has(session,"ORIGINAL_RUST_DNS_TCP53_TUN_SEEN")
            ?"ORIGINAL_TUN_TCP53_SEEN_RAW_NOT_OBSERVED":"NOT_OBSERVED";
        out.append("dns_tcp53_passthrough=").append(tcpPass).append('\n');
        out.append("physical_dns_truncated_reply=").append(
            has(session,"ORIGINAL_RUST_DNS_PHYSICAL_TC_REPLY_TUN_WRITTEN")
            ?"TC1_REPLY_INSERTED_IN_APP_TUN_TCP_RETRY_NOT_PROVEN":"NOT_OBSERVED").append('\n');
        String ipv6AppEgress="NOT_OBSERVED";
        for(String event:session){
            if(event.endsWith("|IPV6_APP_EGRESS_GUARD_READY"))ipv6AppEgress="ACTIVE_SELECTED_UIDS";
            else if(event.endsWith("|IPV6_APP_EGRESS_GUARD_REMOVED"))ipv6AppEgress="REMOVED_AFTER_ACTIVE";
        }
        out.append("ipv6_app_egress_guard=").append(ipv6AppEgress).append('\n');
        String localDnsRoute="NOT_OBSERVED";
        for(String event:session){
            if(event.endsWith("|LOCAL_DNS_ROUTE_APPLIED"))localDnsRoute="APPLIED_SELECTED_LOCAL_RULE_ONLY";
            else if(event.endsWith("|LOCAL_DNS_ROUTE_REMOVED"))localDnsRoute="REMOVED";
            else if(event.endsWith("|LOCAL_DNS_ROUTE_UNAVAILABLE"))localDnsRoute="UNAVAILABLE";
        }
        out.append("selected_local_dns_route=").append(localDnsRoute).append('\n');
        String managedDNS="NOT_OBSERVED";
        for(String event:session){
            if(event.endsWith("|MANAGED_DNS_TUNNEL_READY"))managedDNS="TUNNEL";
            else if(event.endsWith("|MANAGED_DNS_DIRECT_READY"))managedDNS="DIRECT";
            else if(event.endsWith("|MANAGED_DNS_DOMAIN_READY"))managedDNS="DOMAIN";
            else if(event.endsWith("|MANAGED_DNS_REMOVED"))managedDNS="REMOVED";
        }
        out.append("managed_app_dns=").append(managedDNS).append('\n');
        String dns6="NOT_OBSERVED",admission="NOT_OBSERVED";
        for(String event:session){
            if(event.endsWith("|DNS6_READY"))dns6="LOCAL_ONLY";
            if(event.endsWith("|DNS6_UNAVAILABLE"))dns6="UNAVAILABLE";
            if(event.endsWith("|MANAGED_DNS_REMOVED"))dns6="REMOVED";
            if(event.contains("|ADMISSION_RETURNED_"))admission=event.substring(event.indexOf('|')+1);
            if(event.endsWith("|ORIGINAL_GO_ADMISSION_VERIFIED"))admission="VERIFIED";
        }
        out.append("app_ipv6_route=").append(has(session,"APP_FAMILY_FALLBACK")?"FILTER_ONLY":
            has(session,"APP_FAMILY_READY")?"EARLY_UNREACHABLE":"NOT_OBSERVED").append('\n');
        out.append("system_dns_scope=").append(systemDNS).append('\n');
        out.append("system_dns_cache=").append(systemDNSCache).append('\n');
        out.append("managed_dns6_transport=").append(dns6).append('\n');
        out.append("last_admission_result=").append(admission).append('\n');
        for(String family:new String[]{"4","6"}){
            String prefix="DNS"+family+"_";
            out.append("managed_dns").append(family).append("_reply_seen=")
                .append(has(session,prefix+"A_REPLY")?"A ":"")
                .append(has(session,prefix+"AAAA_EMPTY")?"AAAA_EMPTY ":"")
                .append(has(session,prefix+"ERROR_REPLY")?"ERROR":"").append('\n');
        }
        out.append("system_netd_dns_capture=").append(has(session,"SYSTEM_DNS_READY")?"LOCAL_POLICY_READBACK":"NOT_CLAIMED").append('\n');
        out.append("device_real_business_tcp_udp=NOT_PROVEN_BY_THIS_REPORT\n");
        out.append("android_netd_physical_bypass=NOT_PROVEN_BY_THIS_REPORT\n");
        out.append("receipt_event_count=").append(events.size()).append('\n');
        appendGameAttempts(out,events);
        out.append("events_timestamp_ms_and_fixed_stage_only:\n");
        int from=Math.max(0,events.size()-MAX_LINES);
        for(int i=from;i<events.size();i++)out.append(events.get(i)).append('\n');
        // Older releases could persist optional debug payloads. Do not
        // forward any of them in this app's user-shareable receipt.
        out.append("native_legacy_debug_export=OMITTED_STAGE_ONLY\n");
        if(!cold6.previous.isEmpty()||!cold6.currentSamples().isEmpty())
            out.append("cold_ipv6_dev_counters=SELECTED_INTERFACE_IPV6_BASE_HEADER_KERNEL_COPY_NOT_WIRE_PROOF\n");
        cold6.appendEarlier(out);
        out.append("cold_ipv6_samples_current_start_only=").append(cold6.currentSamples().size()).append('\n');
        for(String fields:cold6.currentSamples())out.append(fields).append('\n');
        out.append("postauth_stage_samples_current_start_only=").append(postauth.size()).append('\n');
        for(String fields:postauth)out.append(fields).append('\n');
        fecBrief.append(out);
        out.append("END_OF_SAFE_DIAGNOSTIC\n");
        return out.toString();
    }
}
