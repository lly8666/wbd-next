#!/usr/bin/env python3
"""Actual dual Rust TCP Normal product over four native Linux namespaces; scoped functional and controlled recovery."""
import hashlib,json,os,pathlib,re,signal,subprocess,sys,time
O=pathlib.Path(os.environ.get("DUAL_TCP_OUT","dual-tcp-out")).resolve(); O.mkdir(parents=True,exist_ok=True)
ROOT=pathlib.Path("linux-plan029-public-bundle").resolve()
C,R,S,T="h21client","h21router","h21server","h21origin"
N=(C,R,S,T)
LOSS=0
DELAY=0
RATE=0
def run(*args):
    try:return subprocess.check_output(args,stderr=subprocess.STDOUT,text=True)
    except subprocess.CalledProcessError as e:
        print(f"COMMAND_FAILED {args[0]} rc={e.returncode}: {e.output}",file=sys.stderr,flush=True)
        raise
def ns(n,*args):return run("ip","netns","exec",n,*args)
def save(p,d):p.write_text(json.dumps(d,indent=2)+"\n")
def spawn(n,path,*args):
    with path.open("w") as f:
        p=subprocess.Popen(["ip","netns","exec",n,*map(str,args)],stdout=f,stderr=subprocess.STDOUT)
    p.fixture_log=path
    return p
def until(p,pred):
    for i in range(240):
        if p.poll() is not None:
            raise RuntimeError(f"early exit {p.returncode}: {p.fixture_log}\n{p.fixture_log.read_text()[-3500:]}")
        if pred():return
        time.sleep(.25)
    raise RuntimeError(f"readiness timeout: {p.fixture_log}\n{p.fixture_log.read_text()[-3500:]}")
def stop(p):
    if p and p.poll() is None:
        p.send_signal(signal.SIGTERM)
        try:p.wait(20)
        except subprocess.TimeoutExpired:
            if p.fixture_log.name in ("server.log","client.log"):
                with p.fixture_log.open("a") as f:print("FIXTURE_STOP_TIMEOUT_20S_SIGQUIT",file=f,flush=True)
                p.send_signal(signal.SIGQUIT)
                try:p.wait(3)
                except subprocess.TimeoutExpired:pass
            if p.poll() is None:p.kill();p.wait()
            raise RuntimeError("Stop timeout")
def make():
    run("modprobe","tcp_bbr")
    for n in N:
        run("ip","netns","add",n);ns(n,"ip","link","set","lo","up")
        for key in ("net.ipv4.conf.all.rp_filter=0","net.ipv4.conf.default.rp_filter=0","net.ipv4.tcp_congestion_control=bbr","net.ipv4.tcp_rmem=4096 87380 67108864","net.ipv4.tcp_wmem=4096 65536 67108864","net.core.rmem_max=67108864","net.core.wmem_max=67108864"):
            ns(n,"sysctl","-qw",key)
    for n,a,ip,m,b,jp in [(C,"wan0","10.248.81.2/24",R,"rc0","10.248.81.1/24"),(S,"wan0","10.248.82.2/24",R,"rs0","10.248.82.1/24"),(S,"exit0","198.18.77.1/24",T,"app0","198.18.77.2/24")]:
        run("ip","link","add","h21v1","type","veth","peer","name","h21v2")
        for dev,name,space,addr in (("h21v1",a,n,ip),("h21v2",b,m,jp)):
            run("ip","link","set",dev,"netns",space)
            ns(space,"ip","link","set",dev,"name",name)
            ns(space,"ip","addr","add",addr,"dev",name)
            ns(space,"ip","link","set",name,"mtu","1500","up")
            ns(space,"sysctl","-qw","net.ipv4.conf."+name+".rp_filter=0")
            # One netem event per actual L3 datagram, not a GSO train.
            ns(space,"ethtool","-K",name,"gro","off","gso","off","tso","off")
    ns(C,"ip","route","add","10.248.82.0/24","via","10.248.81.1")
    ns(S,"ip","route","add","10.248.81.0/24","via","10.248.82.1")
    ns(T,"ip","route","add","10.66.0.0/24","via","198.18.77.1")
    for n in (R,S):ns(n,"sysctl","-qw","net.ipv4.ip_forward=1")
    for n,flag in ((C,"--dport"),(S,"--sport")):
        ns(n,"iptables","-A","OUTPUT","-o","wan0","-p","tcp",flag,"443","--tcp-flags","RST","RST","-j","DROP")
    ns(S,"iptables","-t","nat","-A","POSTROUTING","-o","exit0","-s","10.66.0.0/24","-j","MASQUERADE")
    ns(T,"tc","qdisc","replace","dev","app0","root","fq","maxrate","600mbit")
    if os.environ.get("DUAL_TCP_MODE_SMOKE") or os.environ.get("WBD_M0_NATIVE_EDT") in ("1","linux","train8"):
        for endpoint in (C,S):
            ns(endpoint,"tc","qdisc","replace","dev","wan0","root","fq")
    save(O/"topology.json",{n:{"routes":ns(n,"ip","route"),"links":json.loads(ns(n,"ip","-j","link")),"cc":ns(n,"sysctl","-n","net.ipv4.tcp_congestion_control")} for n in N})
def shape(active):
    for dev in ("rc0","rs0"):
        args=["tc","qdisc","replace","dev",dev,"root","netem","delay",str(DELAY if active else 0)+"ms","loss","random",str(LOSS if active else 0)+"%","limit","65536"]
        if active and RATE:
            args[args.index("limit")+1]="3000"
            args+=["rate",str(RATE)+"mbit"]
        ns(R,*args)

def mode_smoke(mode):
    global LOSS
    assert mode in ("normal","fec-fixed","fec-auto","game2","game4")
    LOSS=3 if mode=="normal" else 20
    d=O/mode;d.mkdir()
    server=client=origin=app=None
    game=mode.startswith("game")
    mode_flags=["--mode",mode]+(["--game-fec","fixed6"] if game else ["--fec-profile","6"] if mode=="fec-fixed" else [])
    outer=1160 if mode=="normal" else 1460
    expected_mtu=outer-40-(62 if game else 45 if mode.startswith("fec-") else 31)
    common=["--server-name","wbd-h2228.example.test","--route-key-hex-file",O/"route-key.hex",
            *mode_flags]+(["--outer-mtu",str(outer)] if mode=="normal" else [])
    # No algorithm setting or --dual-rust-tcp flag: qualify actual product defaults.
    shared=["WBD_M0_ACK_PROBE=2","WBD_M0_RX_PACKET_STATS=1"]
    target="198.18.77.2";port=5300
    row={"mode":mode,"profile":6 if game or mode=="fec-fixed" else "auto" if mode=="fec-auto" else "off","source":os.environ["GITHUB_SHA"],"loss_pct_each_direction":LOSS,"outer_mtu":outer,"expected_business_mtu":expected_mtu,"source_seconds":60,"status":"INCOMPLETE"}
    try:
        server=spawn(S,d/"server.log","env",*shared,"LD_LIBRARY_PATH="+str(ROOT),ROOT/"wbd-v4-server",
            "--raw-interface","wan0","--local-ip","10.248.82.2","--local-port","443","--tun-name","wbds0","--tun-ipv4","10.66.0.1/24","--users-file",O/"users.json",
            "--lease-pool","10.66.0.128/25","--tls-cert",O/"cert.pem","--tls-key",O/"key.pem",*common)
        server_ready="V4_PUBLIC_GAME_MULTI_SERVER_READY role=server port=443" if game else "V4_PUBLIC_MULTI_SERVER_READY role=server port=443"
        until(server,lambda:server_ready in (d/"server.log").read_text())
        client=spawn(C,d/"client.log","env",*shared,"LD_LIBRARY_PATH="+str(ROOT),ROOT/"wbd-v4-client",
            "--raw-interface","wan0","--local-ip","10.248.81.2","--local-port","44100","--peer-ip","10.248.82.2","--peer-port","443","--tun-name","wbdc0",
            "--username","bench","--password","DUAL-TCP-FIXTURE","--auto-ip","--installation-id-file",d/"install",*common)
        ready="V4_ORIGINAL_GO_GAME_NATIVE_READY role=client" if game else "V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client"
        until(client,lambda:ready in (d/"client.log").read_text())
        until(server,lambda:"WBD_DUAL_RUST_TCP_OWNER_START" in (d/"server.log").read_text())
        assert "WBD_DUAL_RUST_TCP_OWNER_START" in (d/"client.log").read_text()
        mtus={}
        for role,namespace,dev in (("client",C,"wbdc0"),("server",S,"wbds0")):
            log=(d/(role+".log")).read_text()
            owner=next(x for x in log.splitlines() if "WBD_DUAL_RUST_TCP_OWNER_START" in x)
            mtu=int(re.search(r"\bmtu=(\d+)",owner).group(1))
            tun=json.loads(ns(namespace,"ip","-j","link","show","dev",dev))[0]["mtu"]
            mtus[role]={"owner":mtu,"tun":tun}
            assert mtu==tun==expected_mtu,mtus
        row["mtu_readback"]=mtus
        ns(C,"ip","route","replace",target+"/32","dev","wbdc0")
        app_path=pathlib.Path("tools/m0_dual_tcp_weak_history_60_app.py").resolve()
        origin=spawn(T,d/"origin.json",sys.executable,app_path,"origin",str(port),target,"60")
        until(origin,lambda:f":{port} " in ns(T,"ss","-ltn"))
        shape(True)
        save(d/"qdisc-before.json",{dev:json.loads(ns(R,"tc","-s","-j","qdisc","show","dev",dev)) for dev in ("rc0","rs0")})
        app=spawn(C,d/"client.json",sys.executable,app_path,"client",str(port),target,"60")
        app.wait(timeout=180);assert app.returncode==0
        origin.wait(timeout=45);assert origin.returncode==0
        after={dev:json.loads(ns(R,"tc","-s","-j","qdisc","show","dev",dev)) for dev in ("rc0","rs0")}
        save(d/"qdisc-after.json",after)
        before=json.loads((d/"qdisc-before.json").read_text())
        observed={}
        for dev in after:
            old=next(q for q in before[dev] if q["kind"]=="netem")
            new=next(q for q in after[dev] if q["kind"]=="netem")
            emitted=new["packets"]-old["packets"];dropped=new["drops"]-old["drops"]
            observed[dev]={"emitted":emitted,"dropped":dropped,"actual_loss_pct":100*dropped/(emitted+dropped) if emitted+dropped else None}
            assert emitted>0 and dropped>0,observed
        row["observed_loss"]=observed
        received=json.loads((d/"client.json").read_text());sent=json.loads((d/"origin.json").read_text())
        row.update(received=received,sent=sent)
        assert received["eof"] and sent["sent_bytes"]==received["received_bytes"]>0 and sent["sha256"]==received["sha256"] and sent["seconds"]>=60
        stop(client);stop(server)
        assert client.returncode==server.returncode==0
        for role in ("client","server"):
            log=(d/(role+".log")).read_text()
            assert "WBD_DUAL_RUST_TCP_OWNER_STOP" in log and "WBD_DUAL_TCP_WIRE role=" in log and "WBD_M0_TCP_INFO " in log,role
            assert "V4_PUBLIC_SHARED_TUN_STOP" in log and "reader_joined=1" in log,role
            middle=[x for x in log.splitlines() if "WBD_M0_TCP_INFO " in x and "leg="+role+"-middle " in x]
            assert middle and all("sack_compress=true" in x and "sack_linux=true" in x and "sack_no_reregister=true" in x and "native_feedback_mode="+("2" if os.environ.get("WBD_M0_NATIVE_FEEDBACK")=="service" else "0")+" " in x and "native_pace_ceiling_bytes_s=62500000" in x for x in middle),role
            assert any("WBD_M0_ACK2 " in x and "leg="+role+"-middle " in x and "enabled=true" in x for x in log.splitlines()),role
            assert any("WBD_M0_PAWS " in x and "leg="+role+"-middle " in x and "exception_enabled=true" in x for x in log.splitlines()),role
            clock=next(x for x in log.splitlines() if "WBD_M0_TCP_M4_CLOCK " in x)
            clocks={k:int(v) for k,v in re.findall(r"(\w+)=(\d+)",clock)}
            if role=="server":assert clocks["copied"]>0,clock
            row.setdefault("native_m4_clock",{})[role]=clocks
            if not game:
                assert any("WBD_M0_TCP_EDT " in x and "mode=8 " in x for x in log.splitlines()),role
                if role=="client":assert "WBD_M0_LOCAL_READY_GROUP " in log
            if game:
                receipt=next(x for x in log.splitlines() if "WBD_M0_GAME_TCP_OWNER admitted_middle=" in x)
                counters={k:int(v) for k,v in re.findall(r"(\w+)=(\d+)",receipt)}
                assert counters["admitted_middle"]>0 and counters["source_admitted"]>0,receipt
                row.setdefault("game_tcp",{})[role]=counters
                assert f"V4_PUBLIC_GAME_FEC_APPLIED role={role} lanes={mode[-1]} mode=fixed profile=6" in log,role
            elif mode.startswith("fec-"):
                readback="V4_PUBLIC_FEC2_READBACK role=client" if role=="client" else "V4_PUBLIC_MULTI_NATIVE_FEC_EFFECTIVE role=server"
                rows=[x for x in log.splitlines() if readback in x]
                if mode=="fec-fixed":
                    assert any("mode=fixed" in x and "profile=6" in x and "applied=1" in x and "pending=false" in x for x in rows),role
                else:
                    assert any("mode=auto" in x and (m:=re.search(r"\bapplied=(\d+)",x)) and int(m.group(1))>0 for x in rows),role
        sl=(d/"server.log").read_text();cl=(d/"client.log").read_text()
        if game:
            parity=[int(m.group(1)) for line in sl.splitlines() if "V4_PUBLIC_GAME_FEC_COUNTERS role=server" in line and (m:=re.search(r"\brsent=(\d+)",line))]
            assert parity and max(parity)>0,"No actual server Game FEC parity copies"
            row["server_parity_copied"]=max(parity)
        elif mode.startswith("fec-"):
            # The multi-server emits its applied readback, not the single-owner TX snapshot.
            # Client's authenticated parity RX is direct evidence that server parity reached the wire.
            parity=[int(m.group(1)) for line in cl.splitlines() if "V4_PUBLIC_FEC2_RX_PROOF role=client" in line and (m:=re.search(r"\bparity_accepted=(\d+)",line))]
            assert parity and max(parity)>0,"No authenticated server parity received"
            row["server_parity_accepted_by_client"]=max(parity)
        row["status"]="PASS"
    except Exception as err:
        row["error"]=repr(err)
        raise
    finally:
        for p in (app,origin,client,server):
            if p and p.poll() is None:stop(p)
        save(d/"result.json",row)
        print("DUAL_TCP_MODE_SMOKE "+json.dumps(row),flush=True)

def functional():
    d=O/"normal";d.mkdir()
    server=client=app=None
    port=5300
    common=["--server-name","wbd-h2228.example.test","--route-key-hex-file",O/"route-key.hex",
        "--mode","normal","--outer-repair","on","--outer-mtu","1460","--dual-rust-tcp"]
    try:
        server=spawn(S,d/"server.log","env","LD_LIBRARY_PATH="+str(ROOT),ROOT/"wbd-v4-server",
            "--raw-interface","wan0","--local-ip","10.248.82.2","--local-port","443",
            "--tun-name","wbds0","--tun-ipv4","10.66.0.1/24","--users-file",O/"users.json",
            "--lease-pool","10.66.0.128/25","--tls-cert",O/"cert.pem","--tls-key",O/"key.pem",*common)
        until(server,lambda:"V4_PUBLIC_MULTI_SERVER_READY role=server port=443" in (d/"server.log").read_text())
        client=spawn(C,d/"client.log","env","LD_LIBRARY_PATH="+str(ROOT),ROOT/"wbd-v4-client",
            "--raw-interface","wan0","--local-ip","10.248.81.2","--local-port","44100",
            "--peer-ip","10.248.82.2","--peer-port","443","--tun-name","wbdc0",
            "--username","bench","--password","DUAL-TCP-FIXTURE","--auto-ip","--installation-id-file",d/"install",*common)
        until(client,lambda:"V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client" in (d/"client.log").read_text())
        until(server,lambda:"WBD_DUAL_RUST_TCP_OWNER_START" in (d/"server.log").read_text())
        assert "WBD_DUAL_RUST_TCP_OWNER_START" in (d/"client.log").read_text()
        ns(C,"ip","route","replace","198.18.77.2/32","dev","wbdc0")
        (d/"client-route.txt").write_text(ns(C,"ip","route","get","198.18.77.2"))
        assert "dev wbdc0" in (d/"client-route.txt").read_text()
        app_path=pathlib.Path("tools/m0_dual_rust_tcp_app.py").resolve()
        app=spawn(T,d/"app-origin.log",sys.executable,app_path,"origin",str(port))
        until(app,lambda:f":{port} " in ns(T,"ss","-ltn"))
        raw=ns(C,sys.executable,str(app_path),"client",str(port))
        (d/"app-client.json").write_text(raw)
        app.wait(40);assert app.returncode==0
        row=json.loads(raw);origin=json.loads((d/"app-origin.log").read_text())
        assert row["upload_sha256"]==origin["upload_sha256"]
        assert row["received_bytes"]==3*1024*1024 and row["upload_bytes"]==2*1024*1024
        assert row["tcp_halfclose"] and row["udp_nat_echo"] and origin["udp"]
        assert row["concurrent_connections"]==8
        stop(client);stop(server)
        sl=(d/"server.log").read_text();cl=(d/"client.log").read_text()
        for log in (sl,cl):
            assert "WBD_DUAL_RUST_TCP_OWNER_STOP" in log
            assert "V4_PUBLIC_SHARED_TUN_STOP" in log and "reader_joined=1" in log
        if os.environ.get("WBD_M0_LINUX_PARITY")!="0" and os.environ.get("WBD_M0_LOCAL_TUN_GSO")!="0":
            assert "WBD_M0_LOCAL_TUN_VNET" in cl and "WBD_M0_LOCAL_TUN_VNET" not in sl
            gso=next(x for x in cl.splitlines() if "WBD_M0_LOCAL_TUN_GSO groups=" in x)
            parts=dict(x.split("=",1) for x in gso.split() if "=" in x)
            assert int(parts["groups"])>0 and int(parts["segments"])>=2*int(parts["groups"]),gso
            row["local_gso"]={k:int(v) for k,v in parts.items()}
        if os.environ.get("WBD_M0_LINUX_PARITY")!="0":
            client_first=os.environ.get("WBD_M0_CLIENT_INGRESS_FIRST")!="0"
            for log,expected in ((sl,"true"),(cl,"true" if client_first else "false")):
                pub=next(s for s in log.splitlines() if "WBD_M0_TCP_PUBLISH " in s)
                assert " ingress_first="+expected+" " in pub and "admission_drain_before_service=true" in pub,pub
                turns=int(re.search(r"\bingress_first_service_turns=(\d+)",pub).group(1))
                assert (turns>0)==(expected=="true"),pub
                m4=next(s for s in log.splitlines() if "WBD_M0_TCP_M4_CLOCK " in s)
                vals=dict(x.split("=",1) for x in m4.split() if "=" in x)
                assert int(vals["copied"])>0,m4
            row["selected_default_receipts"]=True
        if os.environ.get("WBD_M0_LINUX_PARITY")!="0":
            pending_limit=0 if os.environ.get("WBD_M0_RELAY_PENDING_CREDIT")=="0" else 131072
            credit=[]
            for role,log in (("server",sl),("client",cl)):
                samples=[(int(m.group(1)),int(m.group(2))) for x in log.splitlines() if "WBD_M0_TCP_INFO " in x and (m:=re.search(r" relay_pending_limit=(\d+) relay_pending_bytes=(\d+) ",x))]
                assert samples and all(l==pending_limit and (not l or p<=l) for l,p in samples),role
                credit.append({"role":role,"samples":len(samples),"max_pending":max(p for l,p in samples)})
            row["relay_credit_receipts"]=credit
        if os.environ.get("WBD_M0_NATIVE_FEEDBACK") =="service":
            expected_mode=2
            for role,log in (("server",sl),("client",cl)):
                middle=[x for x in log.splitlines() if "WBD_M0_TCP_INFO " in x and f"leg={role}-middle " in x]
                assert middle and all(f" native_feedback_mode={expected_mode} " in x for x in middle),role
                ack3="true" if os.environ.get("WBD_M0_ACK_PROBE")=="3" else "false"
                assert all(f" ack3={ack3} " in x for x in middle),role
            row["native_feedback_mode"]=expected_mode
        drain_expected=os.environ.get("WBD_M0_CLIENT_RX_DRAIN")=="1"
        for log,enabled in ((sl,False),(cl,drain_expected)):
            receipt=next(x for x in log.splitlines() if "WBD_M0_CLIENT_RX_DRAIN " in x)
            assert " enabled="+str(enabled).lower()+" " in receipt,receipt
        expected_slots=2048 if os.environ.get("WBD_M0_NATIVE_INBOX_DOUBLE")=="1" else 1024
        for log in (sl,cl):
            receipt=next(s for s in log.splitlines() if "M0_PLAN029_NATIVE_INBOX_BOUND " in s)
            assert " slots="+str(expected_slots)+" " in receipt,receipt
        row["inbox_slots"]=expected_slots
        if os.environ.get("WBD_M0_NATIVE_PACE_QUANTUM8")=="1":
            assert "WBD_M0_TCP_PACE_QUANTUM mss=8" in sl and "WBD_M0_TCP_PACE_QUANTUM mss=8" in cl
            row["native_pace_quantum_mss"]=8
        if os.environ.get("WBD_M0_RX_PACKET_STATS")=="1":
            row["packet_rx_stats"]={}
            for log,role in ((sl,"server"),(cl,"client")):
                rec=next(s for s in log.splitlines() if "WBD_M0_RAW_RX_PACKET_STATS " in s)
                row["packet_rx_stats"][role]=rec
        if os.environ.get("WBD_M0_LOCAL_READY_GROUP")=="1":
            rec=next(x for x in cl.splitlines() if "WBD_M0_LOCAL_READY_GROUP " in x)
            values=dict(re.findall(r"(\w+)=(\d+)",rec))
            row["local_ready_group"]={k:int(values[k]) for k in ("joins","flushes","segments")}
            assert row["local_ready_group"]["joins"]>0 and row["local_ready_group"]["segments"]>0,row["local_ready_group"]
            assert "WBD_M0_LOCAL_READY_GROUP " not in sl
        if os.environ.get("WBD_M0_NATIVE_EDT") in ("1","linux","train8"):
            row["edt"]={}
            for role,log in (("server",sl),("client",cl)):
                receipt=next(x for x in log.splitlines() if "WBD_M0_TCP_EDT " in x)
                values=dict(w.split("=",1) for w in receipt.split() if "=" in w)
                row["edt"][role]={k:int(values[k]) for k in ("timed_copied","max_delay_ns","mode","planned_copied","group_heads","max_group")}
            edt_mode={"1":1,"linux":2,"train8":8}[os.environ["WBD_M0_NATIVE_EDT"]]
            assert all(v["mode"]==edt_mode and v["max_delay_ns"]<=1_000_000 for v in row["edt"].values()),row["edt"]
            if edt_mode==1:assert row["edt"]["server"]["timed_copied"]>0,row["edt"]
            else:assert row["edt"]["server"]["planned_copied"]>0 and row["edt"]["server"]["max_group"]>=2,row["edt"]
            row["edt_qdisc"]={n:json.loads(ns(n,"tc","-s","-j","qdisc","show","dev","wan0")) for n in (C,S)}
        if os.environ.get("WBD_M0_ACK_PROBE") in ("4","8"):
            ratio=os.environ["WBD_M0_ACK_PROBE"]
            for role,log in (("server",sl),("client",cl)):
                rows=[x for x in log.splitlines() if "WBD_M0_TCP_INFO " in x and f"leg={role}-middle " in x]
                assert rows and all(f" ack_ratio={ratio} " in x for x in rows),role
            local=[x for x in cl.splitlines() if "WBD_M0_TCP_INFO " in x and "leg=client-local " in x]
            assert local and all(" ack_ratio=2 " in x for x in local)
            row["middle_ack_ratio"]=int(ratio)
        assert "V4_PUBLIC_SERVER_MASQUERADE_STOP_DRAINED" in sl
        assert "WBD_TCP_SPLICE_READY" not in sl
        assert server.returncode==0 and client.returncode==0
        assert "TPROXY" not in ns(S,"iptables","-t","mangle","-S")
        row.update(status="FUNCTIONAL_PASS",server_exit=server.returncode,client_exit=client.returncode,
            source_sha=os.environ["GITHUB_SHA"],run_id=os.environ["GITHUB_RUN_ID"],
            scope="Native original Go TLS/Rust Normal paired TCP, real four kernel netns, app bytes/hash and UDP/owned Stop; no performance or physical claim",
            manifest=json.loads((ROOT/"manifest.json").read_text()),origin=origin)
        save(O/"summary.json",row);print(json.dumps(row),flush=True)
    finally:
        for p in (app,client,server):
            if p and p.poll() is None:stop(p)
        (d/"install").unlink(missing_ok=True)

def controlled_recovery():
    # Diagnostic, not peak or CPU parity qualification. Same machine, actual
    # sockets and original carrier, no tailnet. Each case gets fresh netem.
    global DELAY,LOSS,ROOT
    DELAY=200
    rows=[]
    common=["--server-name","wbd-h2228.example.test","--route-key-hex-file",O/"route-key.hex",
            "--mode","normal","--outer-repair","on","--outer-mtu","1160","--dual-rust-tcp"]
    # Selected candidate clean and pause controls, then isolate the weak
    # signal on this SAME host using the exact pre-DRS and current builds.
    current=ROOT
    baseline=os.environ.get("DUAL_TCP_DRS_BASELINE")
    cases=[
        ("normal-selected",True,600_000_000,{},0,0,512,"B"),
        ("pause-selected",True,600_000_000,{},0,0,512,"B"),
    ]
    path_profile=os.environ.get("DUAL_TCP_PATH_PROFILE")
    if path_profile:
        assert path_profile in ("clean","jitter","queue12","queue40")
        queue_limit={"queue12":18500,"queue40":21000}.get(path_profile)
        order=os.environ["DUAL_TCP_PATH_ORDER"]
        assert order in ("ABBA","BAAB")
        manifest=(current/"manifest.json").read_bytes()
        assert hashlib.sha256(manifest).hexdigest()=="03801dfeffc36d8a7615b2b63b02920a1c12c73c0b1384a446c2d6497bd45241"
        assert json.loads(manifest)["source_sha"]=="12b17ccfd4dc3354fa7dddecd0450bd1552cc540"
        bundles={"A":current,"B":current}
        cases=[(f"path-{i}-{arm}",arm=="B",600_000_000,{"WBD_M0_NATIVE_FEEDBACK":"service","WBD_M0_ACK_PROBE":"2"} if arm=="B" else {},5 if path_profile=="jitter" else 0,0,1024,arm) for i,arm in enumerate(order)]
        save(O/"path-config.json",{"profile":path_profile,"order":order,"manifest":json.loads(manifest),"manifest_sha256":hashlib.sha256(manifest).hexdigest(),"cpu":run("lscpu"),"kernel":run("uname","-a"),"nproc":run("nproc"),"memory":pathlib.Path("/proc/meminfo").read_text(),"cgroup_cpu_max":pathlib.Path("/sys/fs/cgroup/cpu.max").read_text() if pathlib.Path("/sys/fs/cgroup/cpu.max").exists() else None,"scope":"single native x86 host; A bare kernel BBR, B frozen C; no physical equivalence","forward_rate_mbps":800 if queue_limit else None,"forward_netem_limit_packets":queue_limit,"bare_path_mtu":1160 if queue_limit else 1500,"retransmission_receipt":"bare fully ACKed kernel socket and retired Rust bulk flow required for threshold qualification"})
    elif baseline:
        previous=pathlib.Path(baseline).resolve()
        sources={"A":"db760553eaf5b20e01d1c9c6452ab45281cc3812","B":os.environ["GITHUB_SHA"]}
        bundles={"A":previous,"B":current}
        builds={}
        for leg,bundle in bundles.items():
            manifest=json.loads((bundle/"manifest.json").read_text())
            assert manifest["source_sha"]==sources[leg]
            builds[leg]={"manifest":manifest,"manifest_sha256":hashlib.sha256((bundle/"manifest.json").read_bytes()).hexdigest()}
        save(O/"builds.json",builds)
        cases.extend((f"loss-{i}-{leg}",True,120_000_000,{},0,0.5,96,leg) for i,leg in enumerate(("A","B","B","A")))
    else:
        bundles={"B":current}
        cases.append(("loss-selected",True,120_000_000,{},0,0.5,96,"B"))
    for label,paired,offered,profile,jitter,loss,mib,leg in cases:
        ROOT=bundles[leg]
        target_bytes=mib*1024*1024
        d=O/label;d.mkdir()
        server=client=origin=app=None
        row={"case":label,"leg":leg,"product_source_sha":json.loads((ROOT/"manifest.json").read_text())["source_sha"],"paired":paired,"offered_bps":offered,"target_bytes":target_bytes,"added_rtt_ms":400,"injected_loss_pct":loss,"forward_jitter_ms":jitter,"profile":profile,"status":"INCOMPLETE"}
        if path_profile:
            row.update(path_profile=path_profile,reverse_jitter_ms=jitter,product_source_sha=row["product_source_sha"] if paired else None,forward_rate_mbps=800 if queue_limit else None,forward_netem_limit_packets=queue_limit,bare_path_mtu=1160 if queue_limit else 1500)
        try:
            # Establish the product/control connection on the clean
            # 400ms path, then apply the requested data-phase impairment.
            LOSS=0
            shape(True)
            if path_profile:
                # Match full L3 packet budget for the bare capacity reference
                # in the new finite-queue scenes; keep the product WAN unchanged.
                mtu=1160 if queue_limit and not paired else 1500
                ns(C,"ip","route","replace","10.248.82.0/24","via","10.248.81.1","mtu",str(mtu))
                ns(S,"ip","route","replace","10.248.81.0/24","via","10.248.82.1","mtu",str(mtu))
            if paired:
                server=spawn(S,d/"server.log","env",*[k+"="+v for k,v in profile.items() if k!="WBD_M0_ACK_PROBE"],"LD_LIBRARY_PATH="+str(ROOT),ROOT/"wbd-v4-server",
                    "--raw-interface","wan0","--local-ip","10.248.82.2","--local-port","443",
                    "--tun-name","wbds0","--tun-ipv4","10.66.0.1/24","--users-file",O/"users.json",
                    "--lease-pool","10.66.0.128/25","--tls-cert",O/"cert.pem","--tls-key",O/"key.pem",*common)
                until(server,lambda:"V4_PUBLIC_MULTI_SERVER_READY role=server port=443" in (d/"server.log").read_text())
                client=spawn(C,d/"client.log","env",*[k+"="+v for k,v in profile.items() if k in ("WBD_M0_MIDDLE_CC","WBD_M0_RELAY_PENDING_CREDIT","WBD_M0_CLIENT_INGRESS_FIRST","WBD_M0_CLIENT_RX_DRAIN","WBD_M0_ACK_PROBE")],"LD_LIBRARY_PATH="+str(ROOT),ROOT/"wbd-v4-client",
                    "--raw-interface","wan0","--local-ip","10.248.81.2","--local-port","44100",
                    "--peer-ip","10.248.82.2","--peer-port","443","--tun-name","wbdc0",
                    "--username","bench","--password","DUAL-TCP-FIXTURE","--auto-ip","--installation-id-file",d/"install",*common)
                until(client,lambda:"V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client" in (d/"client.log").read_text())
                until(server,lambda:"WBD_DUAL_RUST_TCP_OWNER_START" in (d/"server.log").read_text())
                ns(C,"ip","route","replace","198.18.77.2/32","dev","wbdc0")
            where=T if paired else S
            host="198.18.77.2" if paired else "10.248.82.2"
            port=5400 if paired else 5202
            route=ns(C,"ip","route","get",host)
            (d/"client-route.txt").write_text(route)
            assert ("dev wbdc0" in route) if paired else ("dev wan0" in route)
            app_path=pathlib.Path("tools/m0_dual_rust_tcp_app.py").resolve()
            pause=15 if label.startswith("pause-") else 0
            args=[host,str(target_bytes),str(offered),str(pause)]
            origin_argv=[sys.executable,str(app_path),"recovery-origin",str(port),*args]
            argv=[sys.executable,str(app_path),"recovery-client",str(port),*args]
            origin=spawn(where,d/"origin.json",*(["env","DUAL_TCP_KERNEL_FINAL=1"] if path_profile and not paired else []),*origin_argv)
            until(origin,lambda:f":{port} " in ns(where,"ss","-ltn"))
            save(d/"argv.json",{"origin":origin_argv,"client":argv})
            def path_counts():
                return {dev:json.loads(ns(R,"tc","-s","-j","qdisc","show","dev",dev)) for dev in ("rc0","rs0")}
            seed_receipts={}
            for index,dev in enumerate(("rc0","rs0")):
                terms=["delay","200ms"]
                if jitter and (dev=="rc0" or path_profile):terms+= [str(jitter)+"ms","distribution","normal"]
                args=["ip","netns","exec",R,"tc","qdisc","replace","dev",dev,"root","netem",*terms,"loss","random",str(loss)+"%","limit","65536"]
                if path_profile and queue_limit and dev=="rc0":
                    args[args.index("limit")+1]=str(queue_limit)
                    args+=["rate","800mbit"]
                if loss or jitter:
                    seed=20261126+index
                    trial=subprocess.run([*args,"seed",str(seed)],capture_output=True,text=True)
                    if trial.returncode:
                        # Match existing relay fixture's kernel compatibility
                        # behavior; record unavailable seed, never claim matched random outcomes.
                        seed_receipts[dev]={"seed":None,"reason":trial.stderr[-300:]}
                        run(*args)
                    else:seed_receipts[dev]={"seed":seed}
                else:
                    run(*args);seed_receipts[dev]={"seed":None,"reason":"no random impairment"}
            row["seed_receipts"]=seed_receipts
            row["qdisc_before"]=path_counts()
            save(d/"links-before.json",{n:json.loads(ns(n,"ip","-s","-j","link")) for n in N})
            def endpoint_cpu():
                result={}
                for role,p in (("client",client),("server",server),("origin",origin)):
                    if p and p.poll() is None:
                        stat=pathlib.Path("/proc",str(p.pid),"stat").read_text().rsplit(")",1)[1].split()
                        result[role]=int(stat[11])+int(stat[12])
                return result
            cpu_before=endpoint_cpu()
            if path_profile:
                save(d/"host-before.json",{"stat":pathlib.Path("/proc/stat").read_text(),"softirqs":pathlib.Path("/proc/softirqs").read_text(),"sender_qdisc":ns(S,"tc","-s","qdisc","show","dev","wan0")})
            app=spawn(C,d/"app-client.json",*argv)
            samples=[]
            deadline=time.monotonic()+180
            while app.poll() is None:
                try:app.wait(timeout=2)
                except subprocess.TimeoutExpired:
                    samples.append({"wall_ns":time.time_ns(),"sender_ss":ns(where,"ss","-tinm"),"receiver_ss":ns(C,"ss","-tinm")})
                    save(d/"kernel-samples.json",samples)
                    if time.monotonic()>deadline:raise RuntimeError("controlled transfer timeout")
            origin.wait(25)
            assert app.returncode==0 and origin.returncode==0
            received=json.loads((d/"app-client.json").read_text())
            sent=json.loads((d/"origin.json").read_text())
            row.update(sender_bytes=sent["sent_bytes"],received_bytes=received["received_bytes"],mbps=received["mbps"],
                seconds=received["seconds"],first_data_seconds=received["first_data_seconds"],
                first_data_from_connect_seconds=received["first_data_from_connect_seconds"],
                sender_sha256=sent["sha256"],receiver_sha256=received["sha256"],
                byte_match=sent["sent_bytes"]==received["received_bytes"]==target_bytes,
                hash_match=sent["sha256"]==received["sha256"],eof=received["eof"],
                paused_seconds=received["paused_seconds"],origin_max_sendall_seconds=sent["max_sendall_seconds"],origin_sendall_over_250ms_seconds=sent["sendall_over_250ms_seconds"])
            assert received["paused_seconds"]>=pause
            if path_profile and not paired:
                row["kernel_tcp_final"]=sent.get("kernel_tcp_final")
                row["kernel_final_valid"]=sent.get("kernel_final_valid",False)
                if row["kernel_final_valid"]:
                    k=sent["kernel_tcp_final"]
                    row["kernel_final_retrans_ratio"]=k["bytes_retrans"]/k["bytes_sent"]
            # CPU snapshots bracket actual app completion, not process teardown.
            cpu_after=endpoint_cpu()
            if path_profile:
                save(d/"host-after.json",{"stat":pathlib.Path("/proc/stat").read_text(),"softirqs":pathlib.Path("/proc/softirqs").read_text(),"sender_qdisc":ns(S,"tc","-s","qdisc","show","dev","wan0")})
            row["endpoint_product_cpu_s_per_gib"]={role:(cpu_after[role]-cpu_before[role])/os.sysconf("SC_CLK_TCK")/(target_bytes/2**30)
                for role in ("client","server") if role in cpu_before and role in cpu_after}
            save(d/"application-result.json",row)
            # Preserve both the application completion and later owner state.
            row["qdisc_after_app"]=path_counts()
            if loss or path_profile:
                observed={}
                for dev in ("rc0","rs0"):
                    before=next(q for q in row["qdisc_before"][dev] if q["kind"]=="netem")
                    after=next(q for q in row["qdisc_after_app"][dev] if q["kind"]=="netem")
                    emitted=after["packets"]-before["packets"]
                    drops=after["drops"]-before["drops"]
                    observed[dev]={"emitted":emitted,"drops":drops,"ratio":drops/(emitted+drops) if emitted+drops else None}
                row["actual_netem"]=observed
                assert all(v["emitted"]>0 and (not loss or v["drops"]>0) for v in observed.values()),observed
            save(d/"links-after-app.json",{n:json.loads(ns(n,"ip","-s","-j","link")) for n in N})
            if paired:
                if path_profile:
                    # Application EOF precedes the final ACK over the delayed
                    # path. Wait for the existing natural flow-final receipt;
                    # never relabel a Stop snapshot as retired.
                    deadline=time.monotonic()+15
                    while time.monotonic()<deadline:
                        log=(d/"server.log").read_text()
                        if any("WBD_M0_TCP_FLOW_FINAL " in line and "leg=server-middle" in line for line in log.splitlines()):break
                        if server.poll() is not None or client.poll() is not None:break
                        time.sleep(.1)
                stop(client);stop(server)
                sl=(d/"server.log").read_text();cl=(d/"client.log").read_text()
                row["joined_stop"]=client.returncode==server.returncode==0 and all("WBD_DUAL_RUST_TCP_OWNER_STOP" in x and "reader_joined=1" in x for x in (sl,cl))
                row["endpoint_receipts"]={role:[line for line in log.splitlines() if any(tag in line for tag in (
                    "WBD_M0_TCP_INGRESS ","WBD_M0_RAW_RX_PACKET_STATS ","WBD_M0_TCP_M4_CLOCK ","WBD_M0_TCP_PUBLISH ","WBD_M0_LOCAL_TUN_GSO ","V4_PUBLIC_SHARED_TUN_STOP ","WBD_DUAL_TCP_WIRE role="))]
                    for role,log in (("client",cl),("server",sl))}
                row["reset_events"]={role:sum("WBD_M0_TCP_RESET_" in line for line in log.splitlines()) for role,log in (("client",cl),("server",sl))}
                latest={}
                for line in sl.splitlines():
                    if "WBD_M0_TCP_INFO " not in line or "leg=server-middle " not in line:continue
                    ident=re.search(r"\bid=(\d+)",line)
                    if not ident:continue
                    fields={key:int(m.group(1)) for key in ("bytes_sent","bytes_retrans","dsack_dups","reord_seen","timeouts")
                        if (m:=re.search(r"\b"+key+r": (\d+)\b",line))}
                    if "bytes_sent" in fields and "bytes_retrans" in fields:
                        latest[ident.group(1)]={"flow_id":int(ident.group(1)),**fields,"sample_line":line}
                if latest:
                    bulk=max(latest.values(),key=lambda x:x["bytes_sent"])
                    row["bulk_tcp_sample"]=bulk
                    row["bulk_retired"]=any("WBD_M0_TCP_FLOW_FINAL " in x and (" id="+str(bulk["flow_id"])+" ") in x and "leg=server-middle" in x for x in sl.splitlines())
                    row["bulk_stop_sample"]=any("WBD_M0_TCP_FLOW_STOP " in x and (" id="+str(bulk["flow_id"])+" ") in x and "leg=server-middle" in x for x in sl.splitlines())
                    row["bulk_snapshot_retrans_ratio"]=bulk["bytes_retrans"]/bulk["bytes_sent"] if bulk["bytes_sent"] else None
                info=[x for x in sl.splitlines() if "WBD_M0_TCP_INFO " in x and "leg=server-middle " in x]
                origin_info=[x for x in sl.splitlines() if "WBD_M0_TCP_ORIGIN " in x]
                expected_ack="true" if profile.get("WBD_M0_SERVER_ACK_DRAIN")=="1" else "false"
                expected_rack="true" if profile.get("WBD_M0_RACK_KEEP_WINDOW")=="1" else "false"
                expected_cc=profile.get("WBD_M0_MIDDLE_CC","bbr1")
                actual_grants=[int(m.group(1)) for x in info if (m:=re.search(r"\bnative_ack_grant_deferred=(\d+)",x))]
                row["ack_grant_deferred_max_sample"]=max(actual_grants,default=0)
                ceiling=int(profile.get("WBD_M0_NATIVE_PACE_MBPS","0"))*125_000
                gentle=profile.get("WBD_M0_BBR1_STARTUP15")=="1"
                bbr=[x for x in sl.splitlines() if "WBD_M0_BBR1 " in x and "leg=server-middle " in x]
                gain="1.5" if gentle else "2.88671875"
                gain_ok=bool(bbr) and all(" startup_pacing_gain="+gain+" " in x for x in bbr) and any(" phase=Startup " in x and " pacing_gain="+gain+" " in x for x in bbr)
                rates=[int(m.group(1)) for x in info if (m:=re.search(r"\bpacing_rate: Some\((\d+)\)",x))]
                row["actual_pacing_max_bytes_s"]=max(rates,default=0)
                pending_limit=0 if profile.get("WBD_M0_RELAY_PENDING_CREDIT")=="0" else 131072
                expected_first=profile.get("WBD_M0_CLIENT_INGRESS_FIRST")=="1"
                pub=next(x for x in cl.splitlines() if "WBD_M0_TCP_PUBLISH " in x)
                row["client_ingress_first_service_turns"]=int(re.search(r"\bingress_first_service_turns=(\d+)",pub).group(1))
                first_ok=(" ingress_first="+str(expected_first).lower()+" ") in pub and ((row["client_ingress_first_service_turns"]>0)==expected_first)
                all_info=info+[x for x in cl.splitlines() if "WBD_M0_TCP_INFO " in x and ("leg=client-middle " in x or "leg=client-local " in x)]
                credit_samples=[(int(m.group(1)),int(m.group(2)),int(m.group(3))) for x in all_info if (m:=re.search(r" relay_pending_limit=(\d+) relay_pending_bytes=(\d+) relay_available=(\d+) ",x))]
                row["relay_credit_samples"]=len(credit_samples)
                row["relay_pending_max_sample"]=max((p for _,p,_ in credit_samples),default=None)
                row["relay_credit_full_samples"]=sum(p==pending_limit and a==0 for _,p,a in credit_samples) if pending_limit else 0
                credit_ok=bool(credit_samples) and len(credit_samples)==len(all_info) and all(l==pending_limit and (not l or p<=l) for l,p,a in credit_samples)
                drain_expected=profile.get("WBD_M0_CLIENT_RX_DRAIN")=="1"
                rx_drain=next(x for x in cl.splitlines() if "WBD_M0_CLIENT_RX_DRAIN " in x)
                drain_values=dict(w.split("=",1) for w in rx_drain.split() if "=" in w)
                row["client_rx_drain"]={k:int(drain_values[k]) for k in ("skipped_polls","packets","full_batches","empty")}
                drain_ok=drain_values["enabled"]==str(drain_expected).lower() and (drain_expected or row["client_rx_drain"]["skipped_polls"]==0)
                # Actual intervention mandatory for sustained normal candidate.
                if drain_expected and label=="normal-C":drain_ok=drain_ok and row["client_rx_drain"]["packets"]>0
                row["profile_valid"]=drain_ok and first_ok and credit_ok and gain_ok and bool(info and origin_info and rates) and all(" rack_keep_reo_window="+expected_rack+" " in x and 'congestion: "'+expected_cc+'"' in x and " native_pace_ceiling_bytes_s="+str(ceiling)+" " in x for x in info) and all(" ack_drain="+expected_ack in x for x in origin_info) and bool(actual_grants) and ((row["ack_grant_deferred_max_sample"]>0)==(expected_ack=="true")) and (not ceiling or row["actual_pacing_max_bytes_s"]<=ceiling)
                if path_profile:
                    client_middle=[x for x in cl.splitlines() if "WBD_M0_TCP_INFO " in x and "leg=client-middle " in x]
                    row["profile_valid"]=row["profile_valid"] and bool(client_middle) and all(" native_feedback_mode=2 " in x and " ack3=false " in x for x in info) and all(" native_feedback_mode=0 " in x and " ack3=false " in x for x in client_middle)
                row["receipt_present"]=all(any("WBD_M0_RAW_RX_PACKET_STATS " in line and " drops=" in line for line in log.splitlines()) and
                    "WBD_M0_TCP_INGRESS " in log for log in (cl,sl)) and "WBD_M0_TCP_M4_CLOCK " in sl and "WBD_M0_LOCAL_TUN_GSO " in cl and bool(latest)
            row["qdisc_after_stop"]=path_counts()
            row["status"]="MEASURED" if row["byte_match"] and row["hash_match"] and row["eof"] and (not paired or (row.get("joined_stop") and row.get("receipt_present") and row.get("profile_valid"))) else "INCOMPLETE"
            if path_profile and row["status"]=="MEASURED" and not (row.get("bulk_retired") if paired else row.get("kernel_final_valid")):row["status"]="INCOMPLETE_FINAL_RETRANS"
        except Exception as e:
            row["error"]=repr(e)
        finally:
            for p in (app,origin,client,server):
                if p and p.poll() is None:stop(p)
            (d/"install").unlink(missing_ok=True)
            save(d/"result.json",row)
            print("LOCAL_RECOVERY_RESULT "+json.dumps(row),flush=True)
            rows.append(row)
    ROOT=current
    summary={"source_sha":os.environ["GITHUB_SHA"],"run_id":os.environ["GITHUB_RUN_ID"],"scope":("Frozen C versus bare kernel TCP, one native x86 host, matched path profile/order, actual qdisc/host/app evidence; not physical internet equivalence" if path_profile else "One native host, selected clean/pause and weak controls; live/Stop sample not necessarily retired"),"rows":rows,
        "status":"MEASURED_REQUIRES_RECOVERY_REVIEW" if all(x["status"]=="MEASURED" for x in rows) else "INCOMPLETE"}
    if path_profile:
        summary["path_profile"]=path_profile
        summary["order"]=order
        # Predeclared diagnostic screen, not product acceptance. Every
        # measured leg remains in the receipt, including negative results.
        bare=[r for r in rows if not r["paired"]]
        product=[r for r in rows if r["paired"]]
        qualified=all(r["status"]=="MEASURED" for r in rows)
        summary["threshold_screen"]={"kernel_max_ratio":0.0005,"rust_min_ratio":0.005,"minimum_bare_mbps":400,
            "matched_positive":qualified and all(r["kernel_final_retrans_ratio"]<=0.0005 and r["mbps"]>=400 for r in bare) and all(r["bulk_snapshot_retrans_ratio"]>=0.005 for r in product)}
    save(O/"summary.json",summary)
    if summary["status"]=="INCOMPLETE":raise SystemExit(2)

if __name__=="__main__":
  try:
    make()
    (O/"route-key.hex").write_text(hashlib.sha256(("DUAL-TCP"+os.environ["GITHUB_RUN_ID"]).encode()).hexdigest()+"\n")
    (O/"users.json").write_text(json.dumps({"bench":"DUAL-TCP-FIXTURE"}))
    for name in ("route-key.hex","users.json"):(O/name).chmod(0o600)
    run("openssl","req","-x509","-newkey","rsa:2048","-sha256","-days","1","-nodes","-keyout",str(O/"key.pem"),"-out",str(O/"cert.pem"),"-subj","/CN=wbd-h2228.example.test","-addext","subjectAltName=DNS:wbd-h2228.example.test")
    (O/"key.pem").chmod(0o600)
    shape(False)
    if os.environ.get("DUAL_TCP_MODE_SMOKE"):mode_smoke(os.environ["DUAL_TCP_MODE_SMOKE"])
    elif os.environ.get("DUAL_TCP_RECOVERY")=="1":controlled_recovery()
    else:functional()
  finally:
    for name in ("route-key.hex","users.json","key.pem","cert.pem"):
        (O/name).unlink(missing_ok=True)
    for n in reversed(N):subprocess.run(["ip","netns","del",n],check=False)
