"""Integration-ready ordinary Android business witness; CLI performs direct controls only."""
import argparse,json,hashlib,ipaddress,os,re,secrets,struct,subprocess,sys,time
from contextlib import ExitStack,contextmanager
from dataclasses import dataclass
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/"tools"))
sys.path.insert(0,str(ROOT/"tools/android16-original-peer-fixture"))
from m0_android_root_fixture import (adb,guest,ns,call,wait_for,SERVER,ORIGIN,SERVER4,CLIENT4,ORIGIN4,SERIAL)
from m0_android_root_business import terminate,stop_counts
from peer_fixture import stock_network,Session,PRODUCT
from wire_observation import outer_headers,outer_weak_arm
PACKAGE="org.wbdnext.ordinarybusiness"
INSTRUMENT=PACKAGE+"/.BusinessTraffic"
HERE=Path(__file__).resolve().parent
def proc_uid(pkg):
    assert re.fullmatch(r"[A-Za-z0-9_.]+",pkg)
    s=guest("cmd","package","list","packages","-U",pkg)
    m=re.fullmatch(r"package:"+re.escape(pkg)+r" uid:(\d+)",s)
    assert m and int(m[1])>=10000,s
    return int(m[1])
def fields(raw):
    return dict(re.findall(r"(?m)^INSTRUMENTATION_RESULT: ([a-z][a-z0-9_]*)=([^\r\n]+)$",raw.replace("\r","")))
@contextmanager
def endpoint(out,namespace,tag,script,*args,ready=""):
    log=out/(tag+".log")
    with log.open("w") as f,subprocess.Popen(["sudo","-n","ip","netns","exec",namespace,
        sys.executable,"-u",str(script),*map(str,args)],stdout=f,stderr=subprocess.STDOUT) as proc:
        try:
            wait_for(lambda:proc.poll() is None and ready in log.read_text(),8,f"{tag} not bound")
            yield proc
        finally:terminate(proc)
def install_app(apk):
    adb("install",apk.resolve(),timeout=70)
    return proc_uid(PACKAGE)
def run_app(out,mode,lease,nonce,salt,mtu,*,tun_iface=None,vpn_handle=None,wire_control=False):
    cmd=["shell","am","instrument","-w","-r","-e","mode",mode,"-e","lease",lease,
         "-e","nonce",nonce,"-e","salt",str(salt),"-e","udp_mtu",str(mtu)]
    if mode=="business":
        assert tun_iface and vpn_handle
        cmd+=["-e","tun_iface",tun_iface,"-e","vpn_handle",str(vpn_handle)]
    if wire_control:cmd+=["-e","wire_control","true"]
    proc=call(["adb","-s",SERIAL,*cmd,INSTRUMENT],timeout=75,check=False)
    raw=proc.stdout+proc.stderr
    (out/"ordinary-app.log").write_text(raw)
    assert proc.returncode==0,raw[-3500:]
    f=fields(raw)
    assert "INSTRUMENTATION_CODE: -1" in raw and f.get("result")=="PASS",raw[-3500:]
    assert int(f["uid"])==proc_uid(PACKAGE) and f["socket_path"]=="default-unbound",f
    assert f["udp_source"]==f["tcp_source"]==f["nonce_udp_source"]==lease and f["nonce_ids"]=="0,1,2" and f["foreground"]=="true",f
    assert f["before_network_handle"]==f["after_network_handle"] and f["before_iface"]==f["after_iface"],f
    return f
def verify_receipts(out,app,origin_tag="origin"):
    peer=json.loads((out/(origin_tag+".log")).read_text().splitlines()[-1])
    for field in ("udp_up","udp_down","udp_datagrams","tcp_up","tcp_down","tcp_eof"):assert app[field]==peer[field],(field,app,peer)
    assert peer["udp_datagrams"]=="4" and peer["tcp_bytes"]==[65573,131101]
    events=[json.loads(x) for x in (out/"nonce.log").read_text().splitlines() if x.startswith("{")]
    got=[e for e in events if e.get("event")=="rx_reply"]
    assert sorted({e["id"] for e in got})==[0,1,2] and events[-1]["event"]=="complete",events
    assert len(got)==3,got
    return {"app":app,"original_origin":peer,"nonce_peer":got}
def pcap_summary(path):
    raw=path.read_bytes();assert len(raw)>=24
    magic=raw[:4];end="<" if magic in (b"\xd4\xc3\xb2\xa1",b"\x4d\x3c\xb2\xa1") else ">" if magic in (b"\xa1\xb2\xc3\xd4",b"\xa1\xb2\x3c\x4d") else None
    assert end and struct.unpack_from(end+"I",raw,20)[0]==1
    snap=struct.unpack_from(end+"I",raw,16)[0];assert snap==54
    count=up=down=0;off=24
    while off+16<=len(raw):
        sec,frac,caplen,wirelen=struct.unpack_from(end+"IIII",raw,off);off+=16;b=raw[off:off+caplen];off+=caplen
        assert caplen<=54
        if len(b)<54 or b[12:14]!=b"\x08\x00" or b[23]!=6:continue
        import socket
        a,z=socket.inet_ntoa(b[26:30]),socket.inet_ntoa(b[30:34])
        if a==CLIENT4 and z==SERVER4:up+=1
        elif a==SERVER4 and z==CLIENT4:down+=1
        else:raise AssertionError("nonowned tuple")
        count+=1
    assert count and up and down
    return {"snaplen":snap,"matched_header_frames":count,"up":up,"down":down,"protected_payload_capture":False}
def verify_weak_match(stats):
    matches={}
    for dev,d in stats["during"].items():
        m=re.search(r"qdisc netem 30:.*?\n\s*Sent \d+ bytes (\d+) pkt",d["qdisc_stats"],re.S)
        assert m and int(m[1])>0,d["qdisc_stats"]
        matches[dev]=int(m[1])
    return matches
def control_arm(out,weak=False):
    out.mkdir(parents=True);salt=secrets.randbelow(192);nonce=secrets.token_hex(16);mtu=1200
    with ExitStack() as st:
        original=st.enter_context(endpoint(out,SERVER,"origin",ROOT/"tools/m0_android_root_business.py","wifi-control",salt,mtu,ready="ANDROID_OWNED_ORIGIN_BOUND"))
        n=st.enter_context(endpoint(out,SERVER,"nonce",HERE/"nonce_origin.py",SERVER4,nonce,CLIENT4,ready='"event": "bound"'))
        standard=st.enter_context(endpoint(out,SERVER,"standard-wire",HERE/"wire_control.py",nonce,ready='"event": "bound"'))
        st.enter_context(outer_headers(out,"standard-wire-headers"))
        stats=st.enter_context(outer_weak_arm(out)) if weak else None
        app=run_app(out,"control",CLIENT4,nonce,salt,mtu,wire_control=True)
        for q in (original,n,standard):assert q.wait(timeout=12)==0
        assert app["standard_wire_control"]=="PASS_NOT_WBD"
        # Only a normal shell ping to the isolated peer. Never count as WBD.
        try:
            ping=call(["adb","-s",SERIAL,"shell","ping","-c","2","-W","2",SERVER4],timeout=8,check=False)
            (out/"ordinary-ping.txt").write_text(ping.stdout+ping.stderr);ping_ok=ping.returncode==0
        except subprocess.TimeoutExpired:
            (out/"ordinary-ping.txt").write_text("STANDARD PING TIMEOUT\n");ping_ok=False
    result=verify_receipts(out,app)
    result["scope"]="STOCK_ORDINARY_DIRECT_SOCKET_CONTROL_NOT_WBD";result["header_capture"]=pcap_summary(out/"standard-wire-headers.pcap")
    result["standard_wire_peer"]=json.loads((out/"standard-wire.log").read_text().splitlines()[-1])
    result["icmp_control"]="PASS_STANDARD_DIRECT" if ping_ok else "NOT_AVAILABLE_OR_NOT_RETURNED"
    result["weak_config_matched_frames"]=verify_weak_match(stats) if weak else {}
    (out/"control-result.json").write_text(json.dumps(result,indent=2)+"\n")
    return result

@dataclass(frozen=True)
class ClientReady:
    # Integration owner supplies actual, source-associated client-native
    # receipts and live OS VPN parameters; no fixture-generated READY accepted.
    client_source_sha:str
    client_log:Path
    client_ready_receipt:str
    client_auth_lease_receipt:str
    client_package:str
    lease:str
    vpn_iface:str
    vpn_handle:int

def validate_product_ready(session:Session,ready:ClientReady):
    """Requires actual *client* ready and matching original server authentication, not server LISTENER READY."""
    assert session.process.poll() is None
    assert re.fullmatch(r"[0-9a-f]{40}",ready.client_source_sha)
    lease=ipaddress.ip_address(ready.lease)
    assert lease in ipaddress.ip_network("10.66.0.128/25") and int(lease)!=int(ipaddress.ip_address("10.66.0.255"))
    assert re.fullmatch(r"tun[0-9]+",ready.vpn_iface) and ready.vpn_handle>0
    path=ready.client_log.resolve();assert path.is_relative_to(session.out.resolve()) and path.is_file()
    text=path.read_text(errors="replace")
    # Both are exact actual production receipts, distinct and not merely
    # server listener READY; integration must use its source's real markers.
    assert ready.client_ready_receipt and ready.client_auth_lease_receipt and ready.client_ready_receipt!=ready.client_auth_lease_receipt
    assert "READY" in ready.client_ready_receipt and ready.lease in ready.client_auth_lease_receipt
    assert ready.client_ready_receipt in text.splitlines() and ready.client_auth_lease_receipt in text.splitlines()
    assert "V4_PUBLIC_MULTI_SERVER_READY" not in ready.client_ready_receipt
    server_log=(session.out/"linux-server.log").read_text(errors="replace")
    matches=[l for l in server_log.splitlines() if re.search(r"V4_PUBLIC_CLIENT_QOS_AUTHENTICATED role=server lease="+re.escape(ready.lease)+r"/32 client_ip="+re.escape(CLIENT4)+r" client_port=\d+ .*carrier=normal",l)]
    assert len(matches)==1,matches
    client_uid=proc_uid(ready.client_package);business_uid=proc_uid(PACKAGE)
    assert client_uid!=business_uid
    # Independent actual network readback; app separately verifies the
    # same VPN interface, handle, authenticated /32 and ordinary source.
    conn=guest("dumpsys","connectivity",timeout=20)
    (session.out/"product-vpn-readback.txt").write_text(conn)
    assert any("InterfaceName: "+ready.vpn_iface in l and ready.lease+"/32" in l and "VPN" in l and str(ready.vpn_handle) in l for l in conn.splitlines()),"live VPN handle/TUN/auth lease readback not found"
    return {"client_source_sha":ready.client_source_sha,"client_uid":client_uid,"business_uid":business_uid,"client_ready_receipt":ready.client_ready_receipt,"client_auth_lease_receipt":ready.client_auth_lease_receipt,"server_auth_receipt":matches[0],"vpn_iface":ready.vpn_iface,"vpn_handle":ready.vpn_handle,"lease":ready.lease}

def run_authenticated_business(session:Session,ready:ClientReady,out:Path,mtu=1200,weak=False):
    """Library entry for the future genuine rootless client integration only.
    No product is started or mocked by this module.
    """
    out.mkdir(parents=True);proof=validate_product_ready(session,ready);salt=secrets.randbelow(192);nonce=secrets.token_hex(16)
    with ExitStack() as st:
        # Session.origin is the original actual deterministic endpoint.
        origin_tag=out.name+"-origin"
        peer=st.enter_context(session.origin(salt,mtu,origin_tag))
        n=st.enter_context(endpoint(out,ORIGIN,"nonce",HERE/"nonce_origin.py",ORIGIN4,nonce,SERVER4,ready='"event": "bound"'))
        st.enter_context(outer_headers(out,"actual-product-headers"))
        stats=st.enter_context(outer_weak_arm(out)) if weak else None
        app=run_app(out,"business",ready.lease,nonce,salt,mtu,tun_iface=ready.vpn_iface,vpn_handle=ready.vpn_handle)
        assert peer.wait(timeout=12)==n.wait(timeout=12)==0
    (out/"origin.log").write_text((session.out/(origin_tag+".log")).read_text())
    result=verify_receipts(out,app)
    result["readiness"]=proof
    (out/"business-payload-result.json").write_text(json.dumps(result,indent=2)+"\n")
    result["wire_header_summary"]=pcap_summary(out/"actual-product-headers.pcap")
    result["weak_readback_actual_traffic"]=verify_weak_match(stats) if weak else {}
    result["hol"]="NOT_PROVEN_BY_BASELINE_OR_AGGREGATE_COUNTERS"
    result["icmp"]="NOT_RUN_WITHOUT_INDEPENDENT_PRODUCT_PATH_EVIDENCE"
    (out/"business-result.json").write_text(json.dumps(result,indent=2)+"\n");return result

def verify_native_owner_stop(client_log,server_log):
    """Only after real client and server Stop; original generation receipts."""
    c=client_log.read_text(errors="replace");s=server_log.read_text(errors="replace")
    return {"client":stop_counts(c),"server":stop_counts(s)}

def main():
    a=argparse.ArgumentParser();a.add_argument("--out",type=Path,required=True);a.add_argument("--apk",type=Path,required=True);x=a.parse_args();out=x.out.resolve();out.mkdir(parents=True,exist_ok=True)
    assert os.environ.get("GITHUB_ACTIONS")=="true" and os.environ.get("RUNNER_ENVIRONMENT")=="github-hosted" and os.environ.get("GITHUB_REF")=="refs/heads/experiment/h3450-android16-ordinary-business-harness"
    rec={"scope":"DIRECT_ORDINARY_APP_CONTROL_ONLY","product_source":PRODUCT,"harness_sha":os.environ["GITHUB_SHA"],"rootless_client":"NOT_RUN","wbd_business":"NOT_RUN","hol":"NOT_RUN"}
    try:
        with stock_network(out,rec,True):
            rec["ordinary_app_uid"]=install_app(x.apk)
            try:
                rec["baseline"]=control_arm(out/"baseline",False)
                rec["weak_config_control"]=control_arm(out/"weak-control",True)
            finally:adb("uninstall",PACKAGE)
        rec["verdict"]="PASS_DIRECT_APP_AND_HOST_WEAK_CONFIGURATION_CONTROL_NOT_WBD"
    except Exception as e:rec["error"]=repr(e);raise
    finally:(out/"result.json").write_text(json.dumps(rec,indent=2)+"\n");print(json.dumps(rec,indent=2))
if __name__=="__main__":main()
