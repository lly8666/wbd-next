"""Exact frozen native owner; one stock Android profile and one owned mixed peer."""
from contextlib import ExitStack, contextmanager
import hashlib
import json
import os
from pathlib import Path
import re
import selectors
import shlex
import socket
import struct
import subprocess
import sys
import tempfile
import time
import zipfile

from m0_android_root_business import PORT, SERVER_TUN, TRAFFIC_CLASS, TUN, android_network, rst, terminate
from m0_android_root_fixture import (CLIENT4, ORIGIN, ORIGIN4, SERIAL, SERVER, SERVER4, adb, build_identity,
    emulator, guest, hosted, native_products, owned_dhcp, root_guest, wait_for, witness_links)
from m0_android_root_managed_dns_check import EXCLUDED_PACKAGE, LOCAL_DNS, TUNNEL_DNS, ManagedZone, managed_wire
from m0_android_root_route_qualification import stock_identity
from m0_outer_listen_linux import NAME as TLS_NAME, keys

SOURCE=os.environ.get("WBD_ANDROID_ARTIFACT_SOURCE")
NAT="wbd-managed-dns-v1"
OWNER_APK=os.environ.get("WBD_ANDROID_OWNER_PKG","org.wbdnext.rootclient.h3076qual")
APP_TRACE_TEST=os.environ.get("WBD_H3088_APPTRACE")=="1"
if APP_TRACE_TEST:TUN="wbdv40"
ANSWER={-3:"WRONG_REPLY",-2:"PORT_UNREACHABLE",-1:"TIMEOUT",41:"PHYSICAL_A",42:"TUNNEL_A"}


def sink(trace_delay=False):
    with selectors.DefaultSelector() as poll, socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as udp, socket.socket() as tcp, socket.socket() as short:
        udp.bind((ORIGIN4,45923))
        tcp.bind((ORIGIN4,45924))
        short.bind((ORIGIN4,45925))
        tcp.listen(4)
        short.listen(4)
        poll.register(udp,selectors.EVENT_READ)
        poll.register(tcp,selectors.EVENT_READ)
        poll.register(short,selectors.EVENT_READ)
        print("OWNED_ORIGIN_READY",flush=True)
        while True:
            for key,_ in poll.select(timeout=3):
                if key.fileobj is udp:
                    data,peer=udp.recvfrom(2048)
                    if len(data) in (47,1200,1232):
                        if trace_delay:time.sleep(.55)
                        udp.sendto(data,peer)
                else:
                    short_probe=key.fileobj is short
                    want=137 if short_probe else 6553
                    conn,_=key.fileobj.accept()
                    count=0
                    status="accepted"
                    with conn:
                        conn.settimeout(3)
                        try:
                            data=bytearray()
                            while len(data)<=want:
                                maximum=want-len(data) if short_probe else 8192
                                if maximum==0:break
                                chunk=conn.recv(maximum)
                                if not chunk:break
                                data.extend(chunk)
                                count=len(data)
                            if count==want:
                                status="received"
                                if trace_delay:time.sleep(.65)
                                conn.sendall(data)
                                conn.shutdown(socket.SHUT_WR)
                                status="echo_closed"
                            else:status="short_upload"
                        except TimeoutError:status="timeout_"+status
                        except OSError:status="io_"+status
                    print(f"OWNED_TCP want={want} received={count} status={status}",flush=True)


def start(owners,command,log):
    f=owners.enter_context(log.open("w"))
    child=subprocess.Popen(command,stdout=f,stderr=subprocess.STDOUT)
    owners.callback(terminate,child)
    return child


def ready(child,log,marker,seconds=30):
    def entered():
        if child.poll() is not None:
            raise RuntimeError("owned process exited before expected readiness")
        return marker in log.read_text()
    wait_for(entered,seconds,"owned process did not become ready")


def owned_port():
    rows=[r for r in guest("iptables","-w","3","-t","nat","-S","OUTPUT").splitlines() if NAT in r]
    if not rows:return None
    ports={int(m) for row in rows for m in re.findall(r" --to-ports (\d+)(?: |$)",row)}
    assert len(rows)==2 and len(ports)==1, "exact owned loopback listener not witnessed"
    return ports.pop()


@contextmanager
def old_port_witness(source_port,old_port):
    label="wbd-owned-old-listener-test"
    rule=["INPUT","-p","udp","-d","127.0.0.1","--sport",str(source_port),"--dport",str(old_port),
          "-m","comment","--comment",label]
    # No verdict: account one exact tuple only, before the existing product rules.
    guest("iptables","-w","3","-I",*rule)
    try:
        def count():
            rows=[r for r in guest("iptables","-w","3","-L","INPUT","-v","-x","-n").splitlines() if label in r]
            assert len(rows)==1, "exact witness not found"
            return int(rows[0].split()[0])
        yield count
    finally:
        guest("iptables","-w","3","-D",*rule)


def read_n(sock,n):
    value=bytearray()
    while len(value)<n:
        more=sock.recv(n-len(value))
        if not more:raise EOFError("ordinary App fixture control closed")
        value.extend(more)
    return value


class Probes:
    def __init__(self,sock):
        self.sock=sock

    def dns(self,operation):
        self.sock.sendall(bytes([operation]))
        port,verdict=struct.unpack("!ii",read_n(self.sock,8))
        assert 1024<port<=65535 and verdict in ANSWER
        return port,ANSWER[verdict]

    def data(self, trace=None, *, short_tcp=False):
        self.sock.sendall(bytes([7 if short_tcp else 5]))
        verdict,phase,fault,received,elapsed=struct.unpack("!5i",read_n(self.sock,20))
        assert 0<=verdict<=15 and 1<=phase<=5 and 0<=fault<=4 and 0<=received<=6553 and 0<=elapsed<=30000
        if trace is not None:
            trace["tcp_probe"]={"phase":("", "CONNECT", "UPLOAD", "REPLY_BODY", "REPLY_EOF", "COMPLETE")[phase],
                "fault":("NONE","TIMEOUT","EARLY_EOF","IO","WRONG_REPLY")[fault],
                "received_bytes":received,"tcp_ms":elapsed}
        if short_tcp:
            return bool(verdict&8)
        return {"udp47":bool(verdict&1),"udp1200":bool(verdict&2),"udp1232":bool(verdict&4),"tcp_hash_equivalent_eof":bool(verdict&8)}


@contextmanager
def probe_app(owners,log,net,nonce):
    inst=start(owners,["adb","-s",SERIAL,"shell","am","instrument","-w","-r","-e","phase","fec-switch-probe",
        "-e","dns_handle",net["network_handle"],"-e","dns_nonce",nonce,TRAFFIC_CLASS],log)
    forward=adb("forward","tcp:0","tcp:45979").strip()
    assert forward.isdecimal()
    try:
        ready(inst,log,"INSTRUMENTATION_STATUS: owned_fec_control=LISTENING")
        with socket.create_connection(("127.0.0.1",int(forward)),timeout=7) as control:
            control.settimeout(20)
            yield Probes(control)
            control.sendall(b"\0")
        assert inst.wait(10)==0
        assert "INSTRUMENTATION_RESULT: result=PASS" in log.read_text()
    finally:
        adb("forward","--remove","tcp:"+forward)


@contextmanager
def client_owner(private,guest_dir,net,owner_uid,mode,seq,summary,installation="install"):
    lanes={"game2":2,"game4":4}.get(mode,0)
    base=["env",f"LD_LIBRARY_PATH={guest_dir}",guest_dir+"/wbd-v4-client",
          "--raw-interface",net["network_ifname"],"--local-ip",CLIENT4,"--local-port",str(44100+seq),
          "--peer-ip",SERVER4,"--peer-port",str(PORT),"--tun-name",TUN,"--auto-ip","--username","bench",
          "--password-file",guest_dir+"/password","--route-key-hex-file",guest_dir+"/route-key.hex",
          "--installation-id-file",guest_dir+"/"+installation,"--tls-verify-server","--tls-ca-pem",guest_dir+"/cert.pem",
          "--server-name",TLS_NAME,"--android-network-handle",net["network_handle"],"--android-route-all-apps",
          "--android-route-exclude-appids",net["exclusions"],"--android-app-dns-mode","tunnel",
          "--android-app-dns-user","0","--android-app-dns-tunnel",TUNNEL_DNS,
          "--outer-repair","off","--mode",mode]
    if mode=="fec-fixed":base+=["--fec-profile","6"]
    if lanes:base+=["--game-fec","off"]
    pid=guest_dir+"/pid"
    log=private/f"client-{seq}.log"
    with log.open("w") as stdout:
        child=subprocess.Popen(["adb","-s",SERIAL,"shell",f"echo $$ > {pid}; exec "+shlex.join(base)],stdout=stdout,stderr=subprocess.STDOUT)
        try:
            marker=(f"V4_ORIGINAL_GO_GAME_NATIVE_READY role=client lanes={lanes} " if lanes
                    else "V4_ORIGINAL_GO_CLIENT_NATIVE_READY")
            warm_game=lanes and installation=="install" and os.environ.get("WBD_ANDROID_MODE_CASE")=="game-switch"
            ready(child,log,marker,seconds=62 if warm_game else 30)
            mtu=re.search(r"\bmtu (\d+)\b",guest("ip","-o","link","show","dev",TUN))
            lease=re.search(r"\binet (10\.66\.0\.\d+)/32\b",guest("ip","-4","-o","addr","show","dev",TUN))
            lease_path=private/"first-lease"
            assert mtu and lease and owned_port(), "TUN lease, MTU and actual DNS REDIRECT are all required"
            if not lease_path.exists():lease_path.write_text(lease[1])
            summary.update(tun_mtu=int(mtu[1]),same_lease=lease_path.read_text()==lease[1],native_ready=True)
            yield owned_port()
        finally:
            if child.poll() is None:
                runner_pid=guest("cat",pid)
                assert runner_pid.isdecimal()
                guest("kill","-TERM",runner_pid)
                child.wait(timeout=25)
            raw=log.read_text(errors="replace")
            summary["family_markers"]=re.findall(r"V4_PUBLIC_ANDROID_APP_FAMILY_(READY|FALLBACK)",raw)
            summary["route_errors"]=[kind for kind in ("IPv6 egress","managed DNS","app family","journal","permission denied","not effective","rule priority","mismatch","invalid argument","operation not permitted","already exists","no such file","address already in use") if kind.lower() in raw.lower()]
            summary["last_start_markers"]=[
                "/".join(filter(None,(event,error))) for event,error in
                re.findall(r"V4_PUBLIC_ANDROID_([A-Z_0-9]+) role=client(?: class=([a-zA-Z_0-9]+))?",raw) if event!="POSTAUTH_STAGE"][-22:]
            summary["postauth"]=[
                phase+"/"+outcome for phase,outcome in re.findall(
                    r"V4_PUBLIC_ANDROID_POSTAUTH_STAGE role=client phase=([A-Z_]+) outcome=(begin|ok|fail)",raw)][-22:]
            summary["dns4_retired"]=[int(n) for n in re.findall(
                r"V4_PUBLIC_ANDROID_DNS4_UDP_STOP_FLOW_RETIRED count=(\d+)",raw)]
            summary["dns4_retirement_unavailable"]="V4_PUBLIC_ANDROID_DNS4_UDP_STOP_FLOW_UNAVAILABLE" in raw
            summary["managed_dns_ready"]="V4_PUBLIC_ANDROID_MANAGED_DNS_READY" in raw
            summary["admission_kind"]=re.findall(
                r"V4_PUBLIC_NATIVE_COLD_TLS_RESULT role=client attempt=\d+ class=(timeout|cancelled|eof|other) retry=(?:true|false)",raw)
        text=log.read_text()
        if lanes:
            summary["off_applied"]=f"V4_PUBLIC_GAME_FEC_APPLIED role=client lanes={lanes} mode=off profile=0" in text
            summary["lane_ids"]=sorted(set(map(int,re.findall(
                r"V4_PUBLIC_GAME_GROUP_LANE_READY role=client group_generation=\d+ lane=(\d+) [^\n]*grouped_commit=1",text))))
            summary["game_stop"]=f"V4_PUBLIC_GAME_NATIVE_STOP_DRAINED role=client lanes={lanes}" in text
        if mode=="fec-fixed":
            rx=re.search(r"V4_PUBLIC_FEC2_RX_PROOF role=client source_seen=(\d+) source_accepted=(\d+) parity_seen=(\d+) parity_accepted=(\d+) systematic_candidate=(\d+) recovered_candidate=(\d+) systematic_tun=(\d+) recovered_tun=(\d+) tun_failed=(\d+) decoder_rejected=(\d+)",text)
            summary["fec6_applied"]=bool(re.search(r"V4_PUBLIC_FEC2_READBACK role=client mode=fixed requested=1 applied=1 profile=6 pending=false",text))
            if rx:
                summary["fec6_rx"]=dict(zip(("source_seen","source_accepted","parity_seen","parity_accepted","systematic_candidates","recovered_candidates","systematic_tun","recovered_tun","tun_failed","decoder_rejected"),map(int,rx.groups())))
        summary["stop_exit_zero"]=child.returncode==0
        summary["redirect_removed"]=owned_port() is None
        summary["tun_removed"]=TUN not in guest("ip","-o","link","show")
        assert summary["stop_exit_zero"] and summary["redirect_removed"] and summary["tun_removed"],"owned Stop did not complete"


def read_server_stages(log):
    if log is None or not log.is_file():
        return {}
    text=log.read_text(errors="replace")
    return {
        "reject_stages":re.findall(r"V4_PUBLIC_GAME_MULTI_ADMISSION_REJECT stage=([a-z0-9_]+) class=([a-z0-9_]+) ",text)[-25:],
        "normal_replacement_promoted":text.count("V4_PUBLIC_MIXED_NORMAL_B_CLIENT_READY "),
        "business_tcp_owner_starts":[{"generation":int(g),"mtu":int(m),"carrier":c} for g,m,c in re.findall(
            r"WBD_DUAL_RUST_TCP_OWNER_START generation=(\d+) server=true mtu=(\d+) carrier=(normal|game)\b",text)][-12:],
        "business_tcp_owner_attaches":[{"logical":int(l),"generation":int(g),"mtu":int(m),"carrier":c}
            for l,g,m,c in re.findall(r"WBD_DUAL_RUST_TCP_OWNER_ATTACH logical_generation=(\d+) generation=(\d+) server=true mtu=(\d+) carrier=(normal|game)\b",text)][-12:],
        "new_tcp_flow_budget":[{"generation":int(g),"from":int(a),"to":int(b)} for g,a,b in re.findall(
            r"WBD_DUAL_RUST_TCP_NEW_FLOW_MTU generation=(\d+) from=(\d+) to=(\d+)\b",text)][-12:],
        "normal_predecessors_scheduled":text.count("V4_PUBLIC_NORMAL_OLD_SERVER_RETIRE_SCHEDULED "),
        "normal_predecessors_retired":text.count("V4_PUBLIC_MIXED_NORMAL_STOP_DRAINED reason=same-protected-normal-grace-expired "),
        "game_off_lanes":sorted(set(map(int,re.findall(
            r"V4_PUBLIC_GAME_FEC_APPLIED role=server lanes=([24]) mode=off profile=0",text))))
    }


def wait_for_normal_predecessor(server, server_log, count):
    wait_for(lambda: server.poll() is None and
             read_server_stages(server_log).get("normal_predecessors_retired",0)>=count,
             48,"existing server predecessor did not retire")


def check_game_off(app, private, guest_dir, net, owner_uid, proof, server_log, switching=False):
    # Independent client installations under the same already-started owned
    # service. One mode failure must not conceal the other mode's observation.
    for mode,lanes in (("game2",2),("game4",4)):
        stage=proof["stages"].setdefault(mode,{})
        try:
            assert app.dns(4)[1]=="PHYSICAL_A","fresh physical DNS control"
            installation="install" if switching else "install-"+mode
            with client_owner(private,guest_dir,net,owner_uid,mode,lanes,stage,installation=installation):
                stage["fresh_dns"]=app.dns(4)[1]
                stage["fresh_ip"]=app.data()
            stage["pass"]=(stage["off_applied"] and stage["game_stop"] and
                stage["lane_ids"]==list(range(1,lanes+1)) and
                stage["fresh_dns"]=="TUNNEL_A" and all(stage["fresh_ip"].values()))
        except (AssertionError,RuntimeError,TimeoutError,EOFError) as e:
            stage["pass"]=False
            stage["fixture_error_class"]=type(e).__name__
    proof["server"]=read_server_stages(server_log)
    ok=all(proof["stages"][m]["pass"] for m in ("game2","game4")) and proof["server"].get("game_off_lanes")==[2,4]
    proof["result"]="PASS" if ok else "FAIL"
    assert ok,"Game Off cold-start control failed; see typed receipt"


def main():
    hosted()
    case=os.environ.get("WBD_ANDROID_MODE_CASE","normal-switch")
    assert case in ("normal-switch","normal-switch-drained","game-off","game-switch")
    android=Path("android-root-native").resolve()
    linux=Path("linux-peer").resolve()
    replay=Path(os.environ["RUNNER_TEMP"])/"fec-switch-provenance"
    proof={"schema":"M0_ANDROID_NORMAL_MODE_SWITCH_V1","source":SOURCE,"harness":os.environ["GITHUB_SHA"],
           "medium":"STOCK_AOSP36_WIFI_NOT_CELLULAR","root_manager":"NOT_RUN","http3":"NOT_RUN","result":"INCOMPLETE","stages":{}}
    private=Path(os.environ["RUNNER_TEMP"])/"fec-switch-private"
    private.mkdir(mode=0o700)
    path=Path("fec-switch-receipt.json")
    proof["case"]=case
    server_log=None
    origin_log=None
    step="SOURCE"
    try:
        native=native_products(android,linux,SOURCE,replay_inputs=None if SOURCE==os.environ["GITHUB_SHA"] else replay)
        with zipfile.ZipFile(android/"wbd-root-debug.apk") as z:
            prefix="assets/native-amd64/"
            assert z.read(prefix+"SOURCE").decode().strip()==SOURCE
            for name,entry in (("wbd-v4-client","wbd-v4-client-amd64"),("libwbd_engine.so","libwbd_engine-amd64.so")):
                with z.open(prefix+entry) as f:
                    assert hashlib.file_digest(f,"sha256").hexdigest()==native["android"][name]
        with managed_wire(),ExitStack() as owners:
            stage=proof["stages"]
            step="OWNED_AUTHORITIES_AND_STOCK_AVD"
            zone=ManagedZone(private,"tunnel")
            owners.enter_context(zone.authorities())
            lease=owners.enter_context(owned_dhcp(private,dns=LOCAL_DNS))
            owners.enter_context(emulator(private,medium="wifi",classic_wifi=True,api=36))
            ident=build_identity(api=36)
            assert ident["ro.build.version.sdk"]=="36" and ident["ro.product.cpu.abi"]=="x86_64"
            adb("install","-r",android/"wbd-root-debug.apk",timeout=65)
            owner_uid=stock_identity(OWNER_APK)
            with root_guest() as enforce,ExitStack() as session:
                assert enforce=="Enforcing"
                step="ORDINARY_FOREGROUND_APP_AND_OWNED_PEER"
                tap=witness_links({},lease,require_ipv6=False,medium="wifi")
                with tempfile.TemporaryDirectory() as tmp:
                    net=android_network(private,Path(tmp),tap["guest_iface"],"wifi")
                    # Match the two distinct exclusions required by ValidAllAppExclusions.
                    other=private/"excluded"
                    other.mkdir()
                    work=Path(tmp)/"second"
                    work.mkdir()
                    excluded=android_network(other,work,tap["guest_iface"],"wifi",EXCLUDED_PACKAGE)
                    assert len({int(net["uid"]),int(excluded["uid"]),owner_uid})==3
                    net["exclusions"]=",".join(map(str,sorted((owner_uid,int(excluded["uid"])))))
                if APP_TRACE_TEST:
                    from m0_android_apptrace_avd import ui
                    from m0_android_root_business import TRAFFIC_PKG
                    try:
                        ui(TRAFFIC_PKG,net["uid"])
                        proof["apptrace_ui"]="PASS"
                    except Exception:
                        import traceback
                        traceback.print_exc()
                        proof["apptrace_ui"]="FAIL"
                lease_path=private/"keys"
                lease_path.mkdir(mode=0o700)
                keys(lease_path)
                guest_dir="/data/local/tmp/wbd-h3077-switch"
                guest("mkdir","-m","700",guest_dir)
                session.callback(guest,"rm","-rf",guest_dir)
                for src,name in ((android/"wbd-v4-client","wbd-v4-client"),(android/"libwbd_engine.so","libwbd_engine.so"),
                    *( (lease_path/name,name) for name in ("route-key.hex","password","cert.pem"))):
                    adb("push",src,guest_dir+"/"+name,timeout=35)
                guest("chmod","700",guest_dir+"/wbd-v4-client")
                guest("chmod","600",*(guest_dir+"/"+n for n in ("route-key.hex","password","cert.pem")))
                session.enter_context(rst(4))
                server_log=private/"linux-peer.log"
                server=start(session,["sudo","-n","ip","netns","exec",SERVER,"env","LD_LIBRARY_PATH="+str(linux),
                    str(linux/"wbd-v4-server"),"--raw-interface","wan0","--local-ip",SERVER4,"--local-port",str(PORT),
                    "--tun-name",SERVER_TUN,"--tun-ipv4","10.66.0.1/24","--lease-pool","10.66.0.128/25",
                    "--route-key-hex-file",str(lease_path/"route-key.hex"),"--users-file",str(lease_path/"users.json"),
                    "--tls-cert",str(lease_path/"cert.pem"),"--tls-key",str(lease_path/"key.pem"),
                    "--server-name",TLS_NAME,"--mode","shared"],server_log)
                ready(server,server_log,"V4_PUBLIC_MIXED_MULTI_SERVER_READY")
                origin_log=private/"origin.log"
                owned_sink=["sudo","-n","ip","netns","exec",ORIGIN,sys.executable,"-u",__file__,"--owned-sink"]
                if APP_TRACE_TEST:owned_sink.append("--trace-delay")
                origin=start(session,owned_sink,origin_log)
                ready(origin,origin_log,"OWNED_ORIGIN_READY")
                control=private/"foreground-app.log"
                with probe_app(session,control,net,zone.selected_nonce) as app:
                    if case in ("game-off","game-switch"):
                        step="GAME_OFF_COLD"
                        if case=="game-switch":
                            step="NORMAL_BEFORE_GAME"
                            before=stage.setdefault("warm_normal",{})
                            with client_owner(private,guest_dir,net,owner_uid,"normal",0,before):
                                before["fresh_dns"]=app.dns(4)[1]
                                before["fresh_ip"]=app.data()
                            assert before["fresh_dns"]=="TUNNEL_A" and all(before["fresh_ip"].values())
                            step="GAME_OFF_AFTER_NORMAL_SAME_INSTALLATION"
                        check_game_off(app,private,guest_dir,net,owner_uid,proof,server_log,switching=case=="game-switch")
                        step="COMPLETE"
                        return
                    step="INITIAL_OFF"
                    assert app.dns(4)[1]=="PHYSICAL_A","missing clean physical DNS control"
                    off=stage.setdefault("initial_off",{})
                    with client_owner(private,guest_dir,net,owner_uid,"normal",0,off) as old:
                        a,off["retained_dns"]=app.dns(1)
                        s,off["separate_retained_dns"]=app.dns(2)
                        off["fresh_dns"]=app.dns(4)[1]
                        if APP_TRACE_TEST:
                            from m0_android_apptrace_avd import tap as capture
                            with capture(private,net["uid"]):
                                off["fresh_ip"]=app.data(off)
                        else:off["fresh_ip"]=app.data()
                    if APP_TRACE_TEST:
                        assert off["fresh_dns"]=="TUNNEL_A" and all(off["fresh_ip"].values()),off
                        proof["apptrace_native"]="PASS"
                        assert proof["apptrace_ui"]=="PASS","signed APK UI/ZIP verification did not pass"
                        proof["result"]="MEASURED_APPTRACE_ONLY"
                        step="H3088_APPTRACE_COMPLETE"
                        return
                    step="STOP_RETAINED_VS_FRESH"
                    gap=stage.setdefault("first_stop",{})
                    with old_port_witness(s,old) as count:
                        initial=count()
                        port,gap["retained_dns"]=app.dns(2)
                        assert port==s
                        gap["packets_seen_on_old_port"]=count()-initial
                    gap["fresh_dns"]=app.dns(4)[1]
                    step="OFF_AFTER_OFF"
                    off2=stage.setdefault("repeat_off",{})
                    with client_owner(private,guest_dir,net,owner_uid,"normal",1,off2) as repeat_port:
                        off2["distinct_listener"]=repeat_port!=old
                        with old_port_witness(a,old) as count:
                            initial=count()
                            port,off2["retained_dns"]=app.dns(1)
                            assert port==a
                            off2["packets_seen_on_old_port"]=count()-initial
                        c,off2["newly_retained_dns"]=app.dns(6)
                        off2["fresh_dns"]=app.dns(4)[1]
                        off2["fresh_ip"]=app.data()
                    if case=="normal-switch-drained":
                        step="WAIT_FOR_ACTUAL_OLD_NORMAL_RETIREMENT"
                        wait_for_normal_predecessor(server,server_log,1)
                    step="FIXED6_AFTER_OFF"
                    fixed=stage.setdefault("fixed6",{})
                    with client_owner(private,guest_dir,net,owner_uid,"fec-fixed",2,fixed) as fixed_port:
                        fixed["distinct_listener"]=fixed_port!=repeat_port
                        with old_port_witness(c,repeat_port) as count:
                            initial=count()
                            port,fixed["retained_dns"]=app.dns(6)
                            assert port==c
                            fixed["packets_seen_on_old_port"]=count()-initial
                        b,fixed["newly_retained_dns"]=app.dns(3)
                        fixed["fresh_dns"]=app.dns(4)[1]
                        fixed["fresh_ip"]=app.data(fixed)
                        if not fixed["fresh_ip"]["tcp_hash_equivalent_eof"]:
                            fixed["short_tcp"]={}
                            fixed["short_tcp"]["ok"]=app.data(fixed["short_tcp"],short_tcp=True)
                            fixed["fresh_retry"]={}
                            fixed["fresh_retry"]["business"]=app.data(fixed["fresh_retry"])
                    if case=="normal-switch-drained":
                        step="WAIT_FOR_ACTUAL_FIXED_PREDECESSOR_RETIREMENT"
                        wait_for_normal_predecessor(server,server_log,2)
                    step="OFF_AFTER_FIXED6"
                    again=stage.setdefault("return_off",{})
                    with client_owner(private,guest_dir,net,owner_uid,"normal",3,again) as new_port:
                        again["distinct_listener"]=new_port!=fixed_port
                        with old_port_witness(b,fixed_port) as count:
                            initial=count()
                            port,again["retained_dns"]=app.dns(3)
                            assert port==b
                            again["packets_seen_on_old_port"]=count()-initial
                        again["fresh_dns"]=app.dns(4)[1]
                        again["fresh_ip"]=app.data()
                assert all(s["fresh_dns"]=="TUNNEL_A" for s in (off,off2,fixed,again)) and gap["fresh_dns"]=="PHYSICAL_A"
                step="REQUIRE_PHASE_COMPLETE_TCP_HASH_EOF"
                assert all(all(s["fresh_ip"].values()) for s in (off,off2,fixed,again)) and fixed.get("fec6_applied") is True
                if os.environ.get("WBD_ANDROID_REQUIRE_BUDGET_TRANSITION")=="1":
                    step="REQUIRE_ACTUAL_SERVER_BUDGET_CHANGE"
                    sizes=read_server_stages(server_log)
                    by_gen={r["generation"]:r["mtu"] for r in sizes["business_tcp_owner_attaches"] if r["carrier"]=="normal"}
                    changes=sizes["new_tcp_flow_budget"]
                    assert any(row["from"]>row["to"]==by_gen.get(row["generation"]) for row in changes),(
                        "no decrease observed on reuse: this run cannot validate the candidate repair")
                    assert any(row["from"]<row["to"]==by_gen.get(row["generation"]) for row in changes),(
                        "no return Off increase observed on reuse")
                def stale(stage,expected):
                    return stage["retained_dns"]!=expected and stage["packets_seen_on_old_port"]>0
                proof["app_socket_observation"]="OLD_NAT_ROUTE_PROVEN" if (stale(gap,"PHYSICAL_A") and
                    (stale(off2,"TUNNEL_A") or stale(fixed,"TUNNEL_A") or stale(again,"TUNNEL_A"))) else "NO_OLD_NAT_ROUTE_PROVEN"
                proof["result"]="MEASURED"
                step="COMPLETE"
    finally:
        proof["stage"]=step
        proof["server"]=read_server_stages(server_log)
        if origin_log is not None and origin_log.is_file():
            proof["origin_tcp"]=[{"expected":int(a),"received":int(b),"status":c} for a,b,c in re.findall(
                r"OWNED_TCP want=(\d+) received=(\d+) status=([a-z_]+)",origin_log.read_text(errors="replace"))][-20:]
        path.write_text(json.dumps(proof,indent=2)+"\n")
        print(json.dumps(proof),flush=True)


if __name__=="__main__":
    if sys.argv[1:] in (["--owned-sink"],["--owned-sink","--trace-delay"]):
        sink(trace_delay="--trace-delay" in sys.argv[1:])
    else:main()
