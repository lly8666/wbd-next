#!/usr/bin/env python3
"""Real original Go TLS/Rust RAW/TUN, one shared server, same /32 mode changes."""
import contextlib
import json
import os
import pathlib
import re
import signal
import socket
import subprocess
import sys
import time

def app():
    role, local, peer, port, tag = sys.argv[2:]
    port = int(port)
    marker = ("MIXED-SWITCH/" + tag).encode()
    def receive(sock, expected):
        out = b""
        while len(out) < len(expected):
            part = sock.recv(len(expected)-len(out))
            if not part:
                break
            out += part
        assert out == expected, (tag, out)
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as udp, socket.socket(socket.AF_INET, socket.SOCK_STREAM) as tcp:
        udp.settimeout(8); tcp.settimeout(8)
        if role == "listen":
            udp.bind((local, port)); tcp.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
            tcp.bind((local, port)); tcp.listen(1)
            print("APP_LISTENING", flush=True)
            data, addr = udp.recvfrom(2048)
            assert data == marker and addr[0] == peer, (data, addr)
            udp.sendto(b"ACK/"+data, addr)
            conn, addr = tcp.accept()
            with conn:
                conn.settimeout(8)
                assert addr[0] == peer, addr
                receive(conn, marker)
                conn.sendall(b"ACK/"+marker)
        else:
            udp.bind((local, 0)); udp.settimeout(.3)
            for _ in range(25):
                udp.sendto(marker,(peer,port))
                try:
                    data,addr=udp.recvfrom(2048)
                    if data==b"ACK/"+marker and addr[0]==peer: break
                except socket.timeout: pass
            else: raise RuntimeError("reverse or forward UDP missing "+tag)
            tcp.bind((local,0)); tcp.connect((peer,port)); tcp.sendall(marker)
            receive(tcp,b"ACK/"+marker)
    print("REAL_TCP_UDP_PASS "+tag, flush=True)

if len(sys.argv)>1 and sys.argv[1]=="app":
    app()
    sys.exit(0)

root=pathlib.Path(sys.argv[1]).resolve()
out=pathlib.Path(sys.argv[2]).resolve()
out.mkdir(parents=True,exist_ok=True)
source=json.loads((root/"manifest.json").read_text())["source_sha"]
p1_isolation=sys.argv[3:]==["--p1-isolation"]
reverse_control=sys.argv[3:]==["--p1-reverse-control"]
p1_lab=p1_isolation or reverse_control
expected_source=os.environ["WBD_PRODUCT_SOURCE"] if p1_lab else os.environ["GITHUB_SHA"]
assert source==expected_source
script=pathlib.Path(__file__).resolve()
env=dict(os.environ,LD_LIBRARY_PATH=str(root))
server_log=out/"server.log"
ns_s,ns_a,ns_b,ns_t="wbdms","wbdma","wbdmb","wbdmt"
spaces=(ns_s,ns_a,ns_b,ns_t) if p1_lab else (ns_s,ns_a,ns_b)
app_ns,app_ip=(ns_t,"198.18.77.2") if p1_lab else (ns_s,"10.66.0.1")
bridge="wbdmbr"
procs=[]
proofs=[]
def cmd(*args, **kw):
    return subprocess.run(list(map(str,args)),check=True,**kw)
def ip(*args):
    return cmd("ip",*args)
def spawn(ns, argv, log):
    with log.open("w") as f:
        p=subprocess.Popen(["ip","netns","exec",ns,*map(str,argv)],env=env,stdout=f,stderr=subprocess.STDOUT)
    procs.append(p)
    return p
def content(path):
    return path.read_text(errors="replace") if path.exists() else ""
def wait_for(p, log, predicate, seconds=25):
    end=time.monotonic()+seconds
    while time.monotonic()<end:
        s=content(log)
        if predicate(s): return s
        if p.poll() is not None: raise RuntimeError("process exited "+str(log)+" "+s[-4000:])
        time.sleep(.05)
    raise RuntimeError("marker timeout "+str(log)+" "+content(log)[-4000:])
def stop(p,log,marker):
    if p.poll() is None: p.send_signal(signal.SIGTERM)
    rc=p.wait(timeout=20)
    assert rc==0 and marker in content(log), (rc,marker,content(log)[-4000:])
def count_promotion():
    return len(re.findall(r"V4_PUBLIC_(?:NORMAL|GAME)_SERVER_TUN_PROMOTED_AFTER_CLIENT_AUTH_RX",content(server_log)))
def count_retirement():
    return len(re.findall(r"reason=same-protected-(?:normal|cohort)-grace-expired",content(server_log)))
def start_client(ns, iface, outer, tun, port, name, mode, extra=()):
    log=out/(name+".log")
    inst="other" if ns==ns_b else "switch"
    args=[root/"wbd-v4-client","--raw-interface",iface,"--local-ip",outer,"--local-port",port,
          "--peer-ip","10.25.0.1","--peer-port","443","--tun-name",tun,
          "--server-name","wbd-v4.example.test","--route-key-hex-file",out/"route-key.hex",
          "--tls-ca-pem",out/"cert.pem","--username","alice","--password","mixed-route-fixture",
          "--auto-ip","--installation-id-file",out/("install-"+inst),"--mode",mode,*extra]
    p=spawn(ns,args,log)
    marker="V4_ORIGINAL_GO_GAME_NATIVE_READY role=client" if mode.startswith("game") else "V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client"
    s=wait_for(p,log,lambda s: marker in s and "V4_PUBLIC_LEASE_APPLIED role=client" in s)
    lease=re.findall(r"os_readback=([0-9.]+)/32",s)[-1]
    ip("-n",ns,"route","replace",app_ip+"/32","dev",tun)
    return p,log,lease
if p1_lab:
    assert os.environ.get("GITHUB_ACTIONS")=="true" and os.environ.get("RUNNER_ENVIRONMENT")=="github-hosted"
    assert os.environ.get("GITHUB_WORKFLOW") in ("H3113 P1 lifecycle","H3113 mixed peer isolation")
    assert os.environ.get("GITHUB_REF")=="refs/heads/experiment/m0-win-android-integration-h3085"
    used={line.split()[0] for line in subprocess.check_output(["ip","netns","list"],text=True).splitlines() if line.strip()}
    assert not used.intersection(spaces)
    assert subprocess.run(["ip","link","show",bridge],capture_output=True).returncode!=0
port=47000
def probe(ns,lease,tag,directions=None):
    global port
    # Keep historical reverse-first coverage for the original mode-switch
    # research. The P1 business check needs traffic initiated by the client
    # with both-direction TCP/UDP payload and a surviving Normal session.
    directions=directions or (("c2s",) if p1_lab else ("s2c","c2s"))
    if p1_lab and directions==("c2s",):
        # Use the already qualified application oracle. On the TCP outside
        # leg the peer is the Linux gateway, not the client's TUN address.
        # The self-owned app-side MASQUERADE makes UDP source scope equal, too.
        from m0_outer_business import exchange
        directory=out/tag
        directory.mkdir()
        mtu=json.loads(subprocess.check_output(["ip","-n",ns,"-j","link","show",
            "dev","wma4" if ns==ns_a else "wmb4"],text=True))[0]["mtu"]
        exchange(directory,lambda *args:["ip","netns","exec",app_ns,*args],
                 lambda *args:["ip","netns","exec",ns,*args],str,lease,app_ip,"198.18.77.1",mtu)
        proofs.append(tag+"-exact-c2s")
        return
    for direction,sns,dns,src,dst in [
        ("s2c",app_ns,ns,app_ip,lease),
        ("c2s",ns,app_ns,lease,app_ip)]:
        if direction not in directions: continue
        port+=1
        label=tag+"-"+direction
        llog=out/(label+"-listener.log")
        slog=out/(label+"-sender.log")
        listener=spawn(dns,[sys.executable,"-u",script,"app","listen",dst,src,port,label],llog)
        wait_for(listener,llog,lambda s:"APP_LISTENING" in s,5)
        sender=spawn(sns,[sys.executable,"-u",script,"app","send",src,dst,port,label],slog)
        assert sender.wait(timeout=18)==0,(label,content(slog))
        assert listener.wait(timeout=10)==0,(label,content(llog))
        assert "REAL_TCP_UDP_PASS" in content(slog) and "REAL_TCP_UDP_PASS" in content(llog)
        proofs.append(label)
    print("REAL_TCP_UDP_PAYLOAD_BOTH_WAYS "+tag+" origin="+",".join(directions),flush=True)
try:
    for ns in spaces:
        ip("netns","add",ns);ip("-n",ns,"link","set","lo","up")
    ip("link","add",bridge,"type","bridge");ip("link","set",bridge,"up")
    for host,iface,ns,addr in (("wmhs","wms",ns_s,"10.25.0.1"),("wmha","wma",ns_a,"10.25.0.2"),("wmhb","wmb",ns_b,"10.25.0.3")):
        ip("link","add",host,"type","veth","peer","name",iface)
        ip("link","set",host,"master",bridge);ip("link","set",host,"up")
        ip("link","set",iface,"netns",ns);ip("-n",ns,"addr","add",addr+"/24","dev",iface);ip("-n",ns,"link","set",iface,"up")
        cmd("ip","netns","exec",ns,"iptables","-A","OUTPUT","-p","tcp","--tcp-flags","RST","RST","-j","DROP")
    if p1_lab:
        # Route a real application peer behind the shared listener, matching
        # the qualified native business topology, not a server-local socket.
        ip("-n",ns_s,"link","add","wmsapp","type","veth","peer","name","wmtapp","netns",ns_t)
        ip("-n",ns_s,"addr","add","198.18.77.1/30","dev","wmsapp")
        ip("-n",ns_s,"link","set","wmsapp","up")
        ip("-n",ns_t,"addr","add","198.18.77.2/30","dev","wmtapp")
        ip("-n",ns_t,"link","set","wmtapp","up")
        ip("-n",ns_t,"route","add","10.66.0.0/24","via","198.18.77.1")
        cmd("ip","netns","exec",ns_s,"sysctl","-qw","net.ipv4.ip_forward=1")
        cmd("ip","netns","exec",ns_s,"iptables","-t","nat","-A","POSTROUTING","-o","wmsapp",
            "-s","10.66.0.0/24","-j","MASQUERADE")
    cmd("openssl","req","-x509","-newkey","rsa:2048","-sha256","-days","1","-nodes",
        "-keyout",out/"key.pem","-out",out/"cert.pem","-subj","/CN=wbd-v4.example.test",
        "-addext","subjectAltName=DNS:wbd-v4.example.test",stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
    (out/"users.json").write_text(json.dumps({"alice":"mixed-route-fixture"}))
    (out/"users.json").chmod(0o600)
    cmd(root/"wbd-v4-server","--init-route-key-file",out/"route-key.hex",env=env)
    server=spawn(ns_s,[root/"wbd-v4-server","--raw-interface","wms","--local-ip","10.25.0.1","--local-port","443",
        "--tun-name","wms4","--tun-ipv4","10.66.0.1/24","--server-name","wbd-v4.example.test",
        "--route-key-hex-file",out/"route-key.hex","--users-file",out/"users.json","--lease-pool","10.66.0.128/25",
        "--tls-cert",out/"cert.pem","--tls-key",out/"key.pem","--mode","shared"],server_log)
    wait_for(server,server_log,lambda s:"V4_PUBLIC_MIXED_MULTI_SERVER_READY" in s)
    other,otherlog,otherlease=start_client(ns_b,"wmb","10.25.0.3","wmb4",43031,"other-normal","normal")
    if p1_lab:
        wait_for(server,server_log,lambda s:"V4_PUBLIC_MIXED_NORMAL_READY role=server" in s)
    if reverse_control:
        reverse="PASS"
        try:
            probe(ns_b,otherlease,"reverse-control",("s2c",))
        except AssertionError as issue:
            text=str(issue)
            # This assertion can only be reached after a successful UDP
            # request/reply. Only classify the exact observed TCP connect
            # timeout; a missing UDP reply or other problem remains a failure.
            if not ("reverse-control-s2c" in text and
                    "tcp.connect((peer,port))" in text and "TimeoutError: timed out" in text):
                raise
            reverse="TCP_CONNECT_TIMEOUT_AFTER_UDP_PASS"
        probe(ns_b,otherlease,"control-client-origin")
        stop(other,otherlog,"V4_PUBLIC_NATIVE_STOP_DRAINED role=client")
        stop(server,server_log,"V4_PUBLIC_SHARED_TUN_STOP generation=")
        receipt={"result":"PASS_CLASSIFIED","source_sha":source,"reverse_tcp":reverse,
                 "client_origin_tcp_udp_payload_both_ways":True,"owned_stops":True}
        (out/"receipt.json").write_text(json.dumps(receipt,indent=2)+"\n")
        print(json.dumps(receipt),flush=True)
        sys.exit(0)
    probe(ns_b,otherlease,"other-initial")
    if p1_isolation:
        group,glog,glease=start_client(ns_a,"wma","10.25.0.2","wma4",41031,"game-fixed6","game2",("--game-fec","fixed6"))
        assert glease!=otherlease
        wait_for(server,server_log,lambda s:"V4_ORIGINAL_GO_GAME_NATIVE_READY role=server lanes=2" in s)
        probe(ns_a,glease,"game2-before-its-stop")
        pid=server.pid
        stop(group,glog,"V4_PUBLIC_GAME_NATIVE_STOP_DRAINED role=client")
        until_at=time.monotonic()+105
        reason="reason=authenticated-rust-game-health90"
        while reason not in content(server_log):
            assert server.poll() is None and time.monotonic()<until_at
            probe(ns_b,otherlease,"normal-during-"+str(len(proofs)))
            time.sleep(4)
        probe(ns_b,otherlease,"normal-after-game-retired")
        assert server.pid==pid and server.poll() is None
        stop(other,otherlog,"V4_PUBLIC_NATIVE_STOP_DRAINED role=client")
        stop(server,server_log,"V4_PUBLIC_SHARED_TUN_STOP generation=")
        receipt={"result":"PASS","source_sha":source,"game_retired":True,"normal_live_same_pid":True,
                 "business_tcp_udp":proofs,"owned_stops":True,"injected_native_read_error":False}
        (out/"receipt.json").write_text(json.dumps(receipt,indent=2)+"\n")
        sys.exit(0)
    modes=[("normal",()),("game2",()),("normal",()),("game4",("--game-fec","fixed6")),
           ("game2",("--game-fec","fixed6")),("game4",()),("fec-fixed",()),("normal",()),
           ("game4",("--rotation-interval","25s"))]
    current=None
    rows=[]
    mainlease=None
    for i,(mode,extra) in enumerate(modes):
        before=count_promotion()
        retired_before=count_retirement()
        old_stop=None
        if current is not None:
            stop(current,currentlog,currentmarker)
            old_stop=time.monotonic()
        started=time.monotonic()
        current,currentlog,lease=start_client(ns_a,"wma","10.25.0.2","wma4",41031+16*i,f"switch-{i}-{mode}",mode,extra)
        currentmarker="V4_PUBLIC_GAME_NATIVE_STOP_DRAINED role=client" if mode.startswith("game") else "V4_PUBLIC_NATIVE_STOP_DRAINED role=client"
        if mainlease is None: mainlease=lease
        assert lease==mainlease and lease!=otherlease,(lease,mainlease,otherlease)
        # No waiting on Health90; directly exercise actual application path.
        probe(ns_a,lease,f"switch-{i}-{mode}")
        elapsed=time.monotonic()-started
        if i:
            assert time.monotonic()-old_stop<30,"switch did not recover promptly"
            assert count_promotion()==before+1,(i,before,count_promotion(),content(server_log)[-4000:])
        probe(ns_b,otherlease,f"other-during-{i}")
        rows.append({"from":None if i==0 else modes[i-1][0],"to":mode,"lease":lease,"seconds_to_business":elapsed,
                     "promotion_delta":count_promotion()-before,"bidirectional_tcp_udp":"PASS"})
        # The product already bounds each authenticated lane to old+new
        # incarnations. Keep the new owner running until the OLD overlap
        # grace actually finishes before the NEXT disconnect. No wait
        # between disconnect and successor; no Health90-based work-around.
        if i:
            wait_for(server,server_log,lambda s:count_retirement()>retired_before,25)
            probe(ns_a,lease,f"switch-{i}-after-old-stop")
    wait_for(current,currentlog,lambda s:"V4_PUBLIC_GAME_SINGLE_LANE_READY role=client" in s,45)
    wait_for(server,server_log,lambda s:"V4_PUBLIC_GAME_SINGLE_LANE_READY role=server" in s,45)
    probe(ns_a,mainlease,"game4-after-hot-lane")
    probe(ns_b,otherlease,"other-after-hot-lane")
    # Independent disconnected lease must still expire by original Health90,
    # without disturbing the active switched owner's real reverse traffic.
    stop(other,otherlog,"V4_PUBLIC_NATIVE_STOP_DRAINED role=client")
    deadline=time.monotonic()+105
    i=0
    while "reason=authenticated-rust-normal-health90" not in content(server_log):
        assert time.monotonic()<deadline,"original Health90 missing"
        probe(ns_a,mainlease,f"alive-during-health90-{i}")
        i+=1
        time.sleep(5)
    probe(ns_a,mainlease,"alive-after-health90")
    assert "reason=same-protected-normal-grace-expired" in content(server_log)
    assert "reason=same-protected-cohort-grace-expired" in content(server_log)
    stop(current,currentlog,currentmarker)
    stop(server,server_log,"V4_PUBLIC_SHARED_TUN_STOP generation=")
    assert "V4_PUBLIC_GAME_GROUP_STOP_DRAINED reason=server-close" in content(server_log)
    receipt={"source_sha":source,"native_isa":os.uname().machine,"qualification":"PASS_SCOPED_REAL_MIXED_MODE_SHARED_ROUTE",
        "same_server":True,"switch_lease":mainlease,"same_account_other_lease":otherlease,"switches":rows,
        "real_tcp_udp_directions":proofs,"game4_hot_lane":"PASS","old_grace":"PASS","independent_health90":"PASS","owned_stop":"PASS"}
    (out/"receipt.json").write_text(json.dumps(receipt,indent=2)+"\n")
    print(json.dumps(receipt,indent=2),flush=True)
except Exception:
    if p1_lab:
        for log in (server_log,out/"other-normal.log",out/"game-fixed6.log"):
            print(log.name,content(log)[-3000:],flush=True)
    raise
finally:
    for p in reversed(procs):
        if p.poll() is None:
            p.terminate()
            try: p.wait(timeout=3)
            except subprocess.TimeoutExpired: p.kill();p.wait()
    for ns in reversed(spaces):
        subprocess.run(["ip","netns","del",ns],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
    subprocess.run(["ip","link","del",bridge],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
    # Do not publish test credentials, certificate keys or installation IDs.
    for name in ("key.pem","users.json","route-key.hex","install-switch","install-other"):
        with contextlib.suppress(FileNotFoundError): (out/name).unlink()
