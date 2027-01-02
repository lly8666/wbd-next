"""Read-only ICMP and protected-record consistency observations after actual H3452 READY.
Only the owned synthetic flow/captures. No protected-data decoding or product changes.
"""
import base64,contextlib,json,os,re,signal,socket,struct,subprocess,time
from pathlib import Path
from h3454_no_hol import wait
from harness import fields,proc_uid,validate_product_ready
from m0_android_root_fixture import adb,SERVER,ORIGIN,SERVER4,ORIGIN4,SERIAL
PACKAGE="org.wbdnext.icmpwitness"
GATEWAY="10.66.0.1"

@contextlib.contextmanager
def icmp_capture(ns,dev,out,flt):
    log=out.with_suffix(".stderr")
    with out.open("w") as f,log.open("w") as err:
        p=subprocess.Popen(["sudo","-n","ip","netns","exec",ns,"tcpdump","--immediate-mode","-n","-l","-tt","-p","-s","96","-i",dev,flt],stdout=f,stderr=err)
        try:wait(log,"listening on",p);yield
        finally:
            if p.poll() is None:p.send_signal(signal.SIGINT);p.wait(timeout=8)
    assert re.search(r"(?m)^0 packets dropped by kernel$",log.read_text()),log.read_text()

PAT=re.compile(r"(?m)^(\d+(?:\.\d+)?) IP (\d+\.\d+\.\d+\.\d+) > (\d+\.\d+\.\d+\.\d+): ICMP echo (request|reply), id (\d+), seq (\d+), length (\d+)")
def echo_rows(path):
    return [{"host_epoch":float(t),"src":a,"dst":b,"type":k,"id":int(i),"seq":int(s),"length":int(n)} for t,a,b,k,i,s,n in PAT.findall(path.read_text())]
def pairs(rows,src,dst):
    req=[r for r in rows if (r["src"],r["dst"],r["type"])==(src,dst,"request")]
    rep=[r for r in rows if (r["src"],r["dst"],r["type"])==(dst,src,"reply")]
    def keys(v):return sorted((x["id"],x["seq"]) for x in v)
    valid=len(req)==len(rep)==3 and keys(req)==keys(rep) and len(set(keys(req)))==3
    return {"requests":req,"replies":rep,"exact_three_matched":valid}
def app_ping_status(f,tag):
    raw=base64.b64decode(f.get(tag+"_stdout_b64","")).decode("utf-8",errors="replace")
    launch=f.get(tag+"_launch","UNOBSERVED")
    exit=f.get(tag+"_exit","UNOBSERVED")
    # No unsupported/policy-denied binary result is counted as tunneled ICMP.
    if launch=="UNAVAILABLE" or re.search(r"permission denied|operation not permitted|not allowed|unknown option|invalid option",raw,re.I):state="PLATFORM_PING_UNAVAILABLE_OR_DENIED"
    elif exit=="0" and re.search(r"3 packets transmitted,\s*3 (?:packets )?received",raw):state="PING_OUTPUT_COMPLETE"
    else:state="PING_FAILED_OR_INCONCLUSIVE"
    return {"state":state,"launch":launch,"exit":exit,"child_uids":f.get(tag+"_child_uids","UNOBSERVED"),"stdout":raw}
def run_icmp(session,ready,apk,out):
    readiness=validate_product_ready(session,ready)
    out.mkdir(parents=True)
    adb("install",apk,timeout=70)
    try:
        uid=proc_uid(PACKAGE);assert uid not in (readiness["client_uid"],readiness["business_uid"])
        lease=ready.lease
        with icmp_capture(SERVER,"wbds0",out/"server-tun.txt",f"icmp and host {lease} and (host {GATEWAY} or host {ORIGIN4})"),icmp_capture(ORIGIN,"wan0",out/"origin-peer.txt",f"icmp and host {ORIGIN4}"):
            p=subprocess.run(["adb","-s",SERIAL,"shell","am","instrument","-w","-r","-e","lease",lease,"-e","tun_iface",ready.vpn_iface,"-e","vpn_handle",str(ready.vpn_handle),PACKAGE+"/.IcmpTraffic"],capture_output=True,text=True,timeout=60)
            raw=p.stdout+p.stderr;(out/"ordinary-icmp.log").write_text(raw);time.sleep(.1)
        f=fields(raw)
        assert p.returncode==0 and "INSTRUMENTATION_CODE: -1" in raw and f["result"]=="COMPLETE",raw
        assert int(f["uid"])==uid and f["socket_path"]=="system-ping-default-unbound" and f["foreground"]=="true",f
        assert f["before_network_handle"]==f["after_network_handle"]==str(ready.vpn_handle)
        rows=echo_rows(out/"server-tun.txt");peer=echo_rows(out/"origin-peer.txt")
        gw=pairs(rows,lease,GATEWAY);orig=pairs(rows,lease,ORIGIN4)
        origins=[pairs(peer,src,ORIGIN4) for src in (lease,SERVER4)]
        # NAT may legitimately change ICMP id and source; compare exact request/reply
        # within each layer and same sequence set across layers, not forced equality of NAT IDs.
        matched=[x for x in origins if x["exact_three_matched"]]
        across=bool(len(matched)==1 and sorted(r["seq"] for r in matched[0]["requests"])==sorted(r["seq"] for r in orig["requests"]))
        report={"scope":"ordinary app launches real Android system ping; no physical bind, no shell UID, actual private authenticated IPv4","app":f,
                "gateway":{"app_ping":app_ping_status(f,"gateway"),"server_tun":gw},
                "origin":{"app_ping":app_ping_status(f,"origin"),"server_tun":orig,"origin_peer_candidates":origins,"origin_rows":peer,"same_seq_across_nat":across}}
        for kind in ("gateway","origin"):
            a=report[kind];ok=a["server_tun"]["exact_three_matched"] and (kind=="gateway" or across)
            if a["app_ping"]["state"]=="PING_OUTPUT_COMPLETE" and ok:a["verdict"]="PASS_ACTUAL_ORDINARY_APP_ECHO"
            elif a["app_ping"]["state"]=="PLATFORM_PING_UNAVAILABLE_OR_DENIED":a["verdict"]="PLATFORM_UNAVAILABLE_NOT_TUNNEL_FAILURE"
            else:a["verdict"]="FAIL_OR_INCONCLUSIVE_ACTUAL_ECHO"
        (out/"icmp-result.json").write_text(json.dumps(report,indent=2)+"\n");return report
    finally:adb("uninstall",PACKAGE)

def checksum(data):
    if len(data)&1:data+=b"\0"
    s=sum(struct.unpack("!"+str(len(data)//2)+"H",data))
    while s>>16:s=(s&0xffff)+(s>>16)
    return s==0xffff

def audit_record_capture(path,link_cap,peer_mss):
    data=path.read_bytes()
    endian={b"\xd4\xc3\xb2\xa1":"<",b"\xa1\xb2\xc3\xd4":">",b"\x4d\x3c\xb2\xa1":"<",b"\xa1\xb2\x3c\x4d":">"}[data[:4]]
    assert struct.unpack_from(endian+"I",data,20)[0]==1
    rows={"frames":0,"data_frames":0,"pure_acks":0,"other_flags":0,"invalid_lengths":0,"fragmented":0,"bad_ipv4_checksum":0,"bad_tcp_checksum":0,"record_length_mismatch":0,"over_outer_mtu":0,"over_peer_mss":0,"same_seq_replays":0,"same_seq_conflicts":0,"max_ip_length":0,"max_tcp_payload":0,"ipv4_header_lengths":[],"tcp_header_lengths":[]}
    seen={};off=24
    while off<len(data):
        _,_,n,wire=struct.unpack_from(endian+"IIII",data,off);off+=16;p=data[off:off+n];off+=n;rows["frames"]+=1
        if n!=wire or len(p)!=n or len(p)<54 or p[12:14]!=b"\x08\x00":rows["invalid_lengths"]+=1;continue
        ip=p[14:];ihl=(ip[0]&15)*4;tot=int.from_bytes(ip[2:4],"big")
        if ip[0]>>4!=4 or ihl<20 or ihl>60 or tot<ihl+20 or tot>len(ip) or ip[9]!=6:rows["invalid_lengths"]+=1;continue
        tcp=ip[ihl:tot];thl=(tcp[12]>>4)*4
        if thl<20 or thl>60 or thl>len(tcp):rows["invalid_lengths"]+=1;continue
        payload=tcp[thl:];flags=tcp[13]
        rows["ipv4_header_lengths"].append(ihl);rows["tcp_header_lengths"].append(thl)
        rows["max_ip_length"]=max(tot,rows["max_ip_length"]);rows["max_tcp_payload"]=max(len(payload),rows["max_tcp_payload"])
        if int.from_bytes(ip[6:8],"big")&0x3fff:rows["fragmented"]+=1
        if not checksum(ip[:ihl]):rows["bad_ipv4_checksum"]+=1
        pseudo=ip[12:20]+b"\0\x06"+struct.pack("!H",len(tcp))
        if not checksum(pseudo+tcp):rows["bad_tcp_checksum"]+=1
        if link_cap is not None and tot>link_cap:rows["over_outer_mtu"]+=1
        if peer_mss is not None and len(payload)>peer_mss:rows["over_peer_mss"]+=1
        if payload:
            rows["data_frames"]+=1
            if flags!=0x18:rows["other_flags"]+=1
            if len(payload)<5 or payload[:3]!=b"\x17\x03\x03" or int.from_bytes(payload[3:5],"big")!=len(payload)-5:rows["record_length_mismatch"]+=1
            seq=int.from_bytes(tcp[4:8],"big")
            if seq in seen:
                rows["same_seq_replays"]+=1
                if seen[seq]!=payload:rows["same_seq_conflicts"]+=1
            else:seen[seq]=payload
        elif flags==0x10:rows["pure_acks"]+=1
        else:rows["other_flags"]+=1
    for k in ("ipv4_header_lengths","tcp_header_lengths"):rows[k]=sorted(set(rows[k]))
    return rows
def structural_audit(out):
    # Read only the original client's two known safe receipts from the live owned session.
    # Host TAP and Linux peer captures are after Android tether NAT; guest-side wire
    # and cold SYN are NOT captured. Checksum indicators are capture-layer facts.
    raw=adb("logcat","-v","raw","-d","-s","H3452Native:I","*:S",timeout=15)
    b=set(re.findall(r"WBD_ANDROID_VIRTUAL_OUTER_BUDGET observed_link=(\d+) configured_outer=(\d+) advertised_mss=(\d+) record_offer=(\d+)",raw))
    p=set(re.findall(r"V4_PUBLIC_ACTUAL_PEER_SYNACK_MSS_V1 side=client peer_advertised_mss=(\d+)",raw))
    bound=int(next(iter(b))[1]) if len(b)==1 else None
    peer=int(next(iter(p))) if len(p)==1 else None
    report={"scope":"bounded authenticated Normal Off C2S private synthetic records; same two host capture layers after Android NAT; no cold SYN capture, no external filtering or recognition test",
            "actual_budget_receipts":sorted(b),"actual_peer_mss_receipts":sorted(p),"bound_from_native_receipt":bound,"mss_from_native_receipt":peer,
            "before":audit_record_capture(out/"before.pcap",bound,peer),"after":audit_record_capture(out/"after.pcap",bound,peer),
            "note":"A checksum observation may depend on offload/capture location. NAT may change addresses, TTL and checksums relative to guest; guest packet layer is unobserved."}
    (out/"structural-audit.json").write_text(json.dumps(report,indent=2)+"\n")
    return report
