#!/usr/bin/env python3
"""H2592 native lane promotion with continuous TCP and UDP. Functional scope only."""
import hashlib,json,os,pathlib,re,signal,struct,subprocess,sys,time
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
        except subprocess.TimeoutExpired:p.kill();p.wait();raise RuntimeError("Stop timeout")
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
    ns(T,"tc","qdisc","replace","dev","app0","root","fq","maxrate","50mbit")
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

def cpu_seconds(p):
    fields=pathlib.Path(f"/proc/{p.pid}/stat").read_text().rsplit(")",1)[1].split()
    return (int(fields[11])+int(fields[12]))/os.sysconf("SC_CLK_TCK")

def mode_smoke(mode,case=None,scheduler="small-strict",offer=50):
    global LOSS
    assert mode in ("normal","fec-fixed","fec-auto","game2","game4")
    outer=int(os.environ['DUAL_TCP_OUTER_MTU'])
    game_off=mode.startswith('game') and os.environ['DUAL_TCP_GAME_FEC']=='off'
    auto_wave=False
    fault=os.environ.get('DUAL_TCP_CANDIDATE_FAULT')=='1'
    LOSS=0
    d=O/(case or mode);d.mkdir()
    ns(T,"tc","qdisc","replace","dev","app0","root","fq","maxrate",str(offer)+"mbit")
    small=str(scheduler=="small-strict").lower()
    server=client=origin=app=capture=udp_origin=udp_app=None
    game=mode.startswith("game")
    mode_flags=["--mode",mode]+(["--game-fec","off" if game_off else "fixed6"] if game else ["--fec-profile","6"] if mode=="fec-fixed" else [])
    expected_mtu=outer-40-(47 if game_off else 62 if game else 45 if mode.startswith("fec-") else 31)
    common=["--server-name","wbd-h2228.example.test","--route-key-hex-file",O/"route-key.hex",
            *mode_flags,"--outer-mtu",str(outer)]
    # No algorithm setting or --dual-rust-tcp flag: qualify actual product defaults.
    shared=["WBD_M0_ACK_PROBE=2","WBD_M0_RX_PACKET_STATS=1"]
    target="198.18.77.2";port=5300
    udp_path=pathlib.Path("tools/m0_dual_tcp_lane_udp.py").resolve()
    row={"mode":mode,"profile":"off" if game_off else 6 if game or mode=="fec-fixed" else "auto" if mode=="fec-auto" else "off","source":os.environ["WBD_PRODUCT_SOURCE"],"harness_source":os.environ["GITHUB_SHA"],"loss_pct_each_direction":LOSS,"loss_waveform":"constant","candidate_fault":fault,"rotation_interval_s":5,"application_offer_mbps":offer,"scheduler":scheduler,"outer_mtu":outer,"expected_business_mtu":expected_mtu,"source_seconds":60,"status":"INCOMPLETE"}
    try:
        server=spawn(S,d/"server.log","env",*shared,"LD_LIBRARY_PATH="+str(ROOT),ROOT/"wbd-v4-server",
            "--raw-interface","wan0","--local-ip","10.248.82.2","--local-port","443","--tun-name","wbds0","--tun-ipv4","10.66.0.1/24","--users-file",O/"users.json",
            "--lease-pool","10.66.0.128/25","--tls-cert",O/"cert.pem","--tls-key",O/"key.pem",*common,*(["--qos-egress-fq"] if os.environ.get("WBD_QOS_SMOKE")=="1" else []))
        server_ready="V4_PUBLIC_GAME_MULTI_SERVER_READY role=server port=443" if game else "V4_PUBLIC_MULTI_SERVER_READY role=server port=443"
        until(server,lambda:server_ready in (d/"server.log").read_text())
        client=spawn(C,d/"client.log","env",*shared,"LD_LIBRARY_PATH="+str(ROOT),ROOT/"wbd-v4-client",
            "--raw-interface","wan0","--local-ip","10.248.81.2","--local-port","44100","--peer-ip","10.248.82.2","--peer-port","443","--tun-name","wbdc0",
            "--username","bench","--password","DUAL-TCP-FIXTURE","--auto-ip","--installation-id-file",d/"install","--rotation-interval","5s","--rotation-jitter","0s",*common,*(["--client-priority","high","--packet-scheduler",scheduler] if os.environ.get("WBD_QOS_SMOKE")=="1" else []))
        ready="V4_ORIGINAL_GO_GAME_NATIVE_READY role=client" if game else "V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client"
        until(client,lambda:ready in (d/"client.log").read_text())
        until(server,lambda:"WBD_DUAL_RUST_TCP_OWNER_START" in (d/"server.log").read_text())
        assert "WBD_DUAL_RUST_TCP_OWNER_START" in (d/"client.log").read_text()
        if os.environ.get("WBD_QOS_SMOKE")=="1":
            for role,serverflag in (("client","false"),("server","true")):
                assert f"WBD_CLIENT_QOS_APPLIED server={serverflag} priority=2 small={small}" in (d/(role+".log")).read_text()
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
        udp_origin=spawn(T,d/"udp-origin.log",sys.executable,udp_path,"origin",target,"5301")
        until(udp_origin,lambda:"UDP_READY" in (d/"udp-origin.log").read_text())
        if fault:
            ns(R,"tc","qdisc","add","dev","rc0","clsact")
            ns(R,"tc","filter","add","dev","rc0","ingress","protocol","ip","pref","1","flower","ip_proto","tcp","dst_port","443","tcp_flags","0x02/0x12","action","drop")
        shape(True)
        save(d/"qdisc-before.json",{dev:json.loads(ns(R,"tc","-s","-j","qdisc","show","dev",dev)) for dev in ("rc0","rs0")})
        capture=spawn(R,d/"wire-capture.log","tcpdump","-i","rc0","-s","96","-c","4096","-w",d/"wire.pcap","ip and tcp port 443")
        until(capture,lambda:"listening on" in (d/"wire-capture.log").read_text())
        cpu_start={role:cpu_seconds(p) for role,p in (("client",client),("server",server))}
        udp_app=spawn(C,d/"udp-client.json",sys.executable,udp_path,"client",target,"5301",str(.01 if case else .1))
        app=spawn(C,d/"client.json",sys.executable,app_path,"client",str(port),target,"60")
        if fault:
            marker="V4_PUBLIC_GAME_SINGLE_LANE_COLD_DEFERRED role=client" if game else "V4_PUBLIC_PATH_CANDIDATE_FAILED role=client generation=2"
            until(app,lambda:marker in (d/"client.log").read_text())
            pre=(d/"client.log").read_text()
            if game:assert "V4_PUBLIC_GAME_SINGLE_LANE_READY role=client" not in pre
            else:assert "V4_PUBLIC_PATH_NEW_GENERATION_READY role=client generation=2" not in pre and "old_untouched=true" in pre
            drops=json.loads(ns(R,"tc","-s","-j","filter","show","dev","rc0","ingress"))
            save(d/"candidate-drop.json",drops)
            def packet_counts(x):
                if isinstance(x,dict):return sum((v if k=="packets" and isinstance(v,int) else packet_counts(v)) for k,v in x.items())
                if isinstance(x,list):return sum(map(packet_counts,x))
                return 0
            assert packet_counts(drops)>0,drops
            ns(R,"tc","filter","del","dev","rc0","ingress","protocol","ip","pref","1")
            row["failed_candidate_proven"]=True
        if auto_wave:
            time.sleep(15)
            save(d/"qdisc-high-end.json",{dev:json.loads(ns(R,"tc","-s","-j","qdisc","show","dev",dev)) for dev in ("rc0","rs0")})
            for dev in ("rc0","rs0"):
                ns(R,"tc","qdisc","change","dev",dev,"root","netem","delay","0ms","loss","random","0%","limit","65536")
            save(d/"qdisc-low-start.json",{dev:json.loads(ns(R,"tc","-s","-j","qdisc","show","dev",dev)) for dev in ("rc0","rs0")})
        app.wait(timeout=180);assert app.returncode==0
        origin.wait(timeout=45);assert origin.returncode==0
        udp_app.wait(timeout=15);assert udp_app.returncode==0
        row["udp"]=json.loads((d/"udp-client.json").read_text())
        if case:
            # Saturated policy comparison retains actual missing probes as results.
            assert row["udp"]["sent"]>=100 and row["udp"]["received"]>0,row["udp"]
        else:assert row["udp"]["sent"]>=500 and row["udp"]["received"]==row["udp"]["sent"] and row["udp"]["max_gap_s"]<1,row["udp"]
        stop(udp_origin)
        after={dev:json.loads(ns(R,"tc","-s","-j","qdisc","show","dev",dev)) for dev in ("rc0","rs0")}
        save(d/"qdisc-after.json",after)
        before=json.loads((d/"qdisc-before.json").read_text())
        phases=[("constant",before,after)] if not auto_wave else [("high",before,json.loads((d/"qdisc-high-end.json").read_text())),("low",json.loads((d/"qdisc-low-start.json").read_text()),after)]
        observed={}
        for label,start,end in phases:
            observed[label]={}
            for dev in end:
                old=next(q for q in start[dev] if q["kind"]=="netem")
                new=next(q for q in end[dev] if q["kind"]=="netem")
                emitted=new["packets"]-old["packets"];dropped=new["drops"]-old["drops"]
                observed[label][dev]={"emitted":emitted,"dropped":dropped,"actual_loss_pct":100*dropped/(emitted+dropped) if emitted+dropped else None}
                assert emitted>0 and dropped>=0,observed
        row["observed_loss"]=observed
        stop(capture)
        raw=(d/"wire.pcap").read_bytes()
        endian="<" if raw[:4] in (b"\xd4\xc3\xb2\xa1",b"\x4d\x3c\xb2\xa1") else ">"
        assert struct.unpack_from(endian+"I",raw,20)[0]==1,"expected Ethernet pcap"
        at=24;lengths=[];fragments=0
        while at+16<=len(raw):
            caplen=struct.unpack_from(endian+"I",raw,at+8)[0];at+=16
            frame=raw[at:at+caplen];at+=caplen
            if len(frame)>=34 and frame[12:14]==b"\x08\x00":
                lengths.append(int.from_bytes(frame[16:18],"big"));fragments+=bool(int.from_bytes(frame[20:22],"big")&0x3fff)
        row["wire_sample"]={"ipv4_packets":len(lengths),"max_ipv4_len":max(lengths,default=0),"fragmented":fragments,"over_ceiling":sum(x>outer for x in lengths)}
        assert lengths and max(lengths)<=outer,row["wire_sample"]
        received=json.loads((d/"client.json").read_text());sent=json.loads((d/"origin.json").read_text())
        row.update(received=received,sent=sent)
        row["product_cpu_s"]={role:cpu_seconds(p)-cpu_start[role] for role,p in (("client",client),("server",server))}
        row["product_cpu_s_per_gib"]={role:cpu/(received["received_bytes"]/(1024**3)) for role,cpu in row["product_cpu_s"].items()}
        assert received["eof"] and sent["sent_bytes"]==received["received_bytes"]>0 and sent["sha256"]==received["sha256"] and sent["seconds"]>=60
        cl=(d/"client.log").read_text();sl=(d/"server.log").read_text()
        if game:
            swaps=re.findall(r"V4_PUBLIC_GAME_SINGLE_LANE_READY role=client generation=1 lane=(\d+) cycle=\d+ old_client_port=(\d+) new_client_port=(\d+)",cl)
            assert swaps and all(old!=new for lane,old,new in swaps),swaps
            # Freeze the client promotion set at the end of application work.
            # Both original endpoints may finish that last promotion at different
            # instants; require every frozen client tuple to appear on the server.
            def matched():
                server_log=(d/"server.log").read_text()
                return all(re.search(r"V4_PUBLIC_GAME_SINGLE_LANE_READY role=server lane="+lane+r" .*client_port="+new+r" server_port=443",server_log) for lane,old,new in swaps)
            deadline=time.monotonic()+5
            while not matched() and time.monotonic()<deadline and server.poll() is None:
                time.sleep(.05)
            assert matched(),swaps
            sl=(d/"server.log").read_text()
            assert "V4_PUBLIC_PATH_NEW_GENERATION_READY role=client generation=2" not in cl,cl[-4000:]
            assert "V4_PUBLIC_GAME_OLD_COLD_TUPLE_RETIRE_SCHEDULED" in cl and "V4_PUBLIC_GAME_OLD_COLD_TUPLE_RETIRE_SCHEDULED" in sl
            row["lane_swaps"]=swaps
        else:
            promoted=re.findall(r"V4_PUBLIC_PATH_NEW_GENERATION_READY role=client generation=(\d+) old_generation=true",cl)
            assert promoted and (not fault or all(int(g)>=3 for g in promoted)),promoted
            assert "V4_PUBLIC_NORMAL_TUN_PROMOTED_AFTER_AUTH_RX" in cl and "V4_PUBLIC_NORMAL_SERVER_TUN_PROMOTED_AFTER_CLIENT_AUTH_RX" in sl
            assert "V4_PUBLIC_PATH_OLD_RETIRE_SCHEDULED" in cl
            row["promoted_generations"]=promoted
            row["old_exact_stops_before_app_end"]=cl.count("V4_PUBLIC_PATH_OLD_EXACT_STOP role=client")
        for role,log in (("client",cl),("server",sl)):
            if os.environ.get("WBD_QOS_SMOKE")=="1":
                applied=[x for x in log.splitlines() if "WBD_CLIENT_QOS_APPLIED" in x]
                assert applied and all(f"priority=2 small={small}" in x for x in applied),applied
            assert log.count("WBD_DUAL_RUST_TCP_OWNER_START")==1,(role,log[-6000:])
            assert "WBD_DUAL_RUST_TCP_OWNER_STOP" not in log,(role,log[-6000:])
            if not game:assert "WBD_DUAL_RUST_TCP_OWNER_ATTACH" in log and log.count("WBD_DUAL_RUST_TCP_OWNER_TAKE")>=2,(role,log[-6000:])
            assert "WBD_M0_TCP_RESET_NO_FLOW" not in log,(role,log[-6000:])
        stop(client);stop(server)
        assert client.returncode==server.returncode==0
        for role in ("client","server"):
            log=(d/(role+".log")).read_text()
            assert "WBD_DUAL_RUST_TCP_OWNER_STOP" in log and "WBD_DUAL_TCP_WIRE role=" in log and "WBD_M0_TCP_INFO " in log,role
            assert "V4_PUBLIC_SHARED_TUN_STOP" in log and "reader_joined=1" in log,role
            # Go log and Rust stderr can interleave in the same physical line.
            # Only complete TCP_INFO records are policy readback, not prefixes.
            middle=[x for x in log.splitlines() if "WBD_M0_TCP_INFO " in x and re.search(r"leg="+role+r"-middle id=\d+ ack3=",x) and " info=TcpInfo {" in x and x.endswith(" }")]
            assert middle and all("sack_compress=true" in x and "sack_linux="+str(role=="client").lower() in x and "sack_no_reregister="+str(role=="client").lower() in x and "native_feedback_mode="+("2" if role=="server" else "0") in x for x in middle),role
            assert any("WBD_M0_ACK2 " in x and "leg="+role+"-middle " in x and "enabled=true" in x for x in log.splitlines()),role
            assert any("WBD_M0_PAWS " in x and "leg="+role+"-middle " in x and "exception_enabled=true" in x for x in log.splitlines()),role
            clocks={}
            for clock in (x for x in log.splitlines() if "WBD_M0_TCP_M4_CLOCK " in x):
                for k,v in re.findall(r"(\w+)=(\d+)",clock):clocks[k]=clocks.get(k,0)+int(v)
            if role=="server":assert clocks.get("copied",0)>0,clocks
            row.setdefault("native_m4_clock",{})[role]=clocks
            if not game:
                assert any("WBD_M0_TCP_EDT " in x and "mode=8 " in x for x in log.splitlines()),role
                if role=="client":assert "WBD_M0_LOCAL_READY_GROUP " in log
            if game:
                receipt=next(x for x in log.splitlines() if "WBD_M0_GAME_TCP_OWNER admitted_middle=" in x)
                counters={k:int(v) for k,v in re.findall(r"(\w+)=(\d+)",receipt)}
                assert counters["admitted_middle"]>0 and counters["source_admitted"]>0,receipt
                row.setdefault("game_tcp",{})[role]=counters
                assert f"V4_PUBLIC_GAME_FEC_APPLIED role={role} lanes={mode[-1]} mode="+("off profile=0" if game_off else "fixed profile=6") in log,role
            elif mode.startswith("fec-"):
                readback="V4_PUBLIC_FEC2_READBACK role=client" if role=="client" else "V4_PUBLIC_MULTI_NATIVE_FEC_EFFECTIVE role=server"
                rows=[x for x in log.splitlines() if readback in x]
                if mode=="fec-fixed":
                    assert any("mode=fixed" in x and "profile=6" in x and "applied=1" in x and "pending=false" in x for x in rows),role
                else:
                    assert any("mode=auto" in x and (m:=re.search(r"\bapplied=(\d+)",x)) and int(m.group(1))>0 for x in rows),role
                    row.setdefault("auto_readbacks",{})[role]=rows
        sl=(d/"server.log").read_text();cl=(d/"client.log").read_text()
        if game and not game_off:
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
        for p in (capture,app,origin,udp_app,udp_origin,client,server):
            if p and p.poll() is None:stop(p)
        save(d/"result.json",row)
        print("DUAL_TCP_MODE_SMOKE "+json.dumps(row),flush=True)


def qos_contention():
    c2="h21client2"
    run("ip","netns","add",c2)
    try:
        ns(c2,"ip","link","set","lo","up")
        ns(c2,"sysctl","-qw","net.ipv4.conf.all.rp_filter=0","net.ipv4.conf.default.rp_filter=0")
        run("ip","link","add","h21v1","type","veth","peer","name","h21v2")
        for dev,name,space,addr in (("h21v1","wan0",c2,"10.248.83.2/24"),("h21v2","rc1",R,"10.248.83.1/24")):
            run("ip","link","set",dev,"netns",space)
            ns(space,"ip","link","set",dev,"name",name)
            ns(space,"ip","addr","add",addr,"dev",name)
            ns(space,"ip","link","set",name,"mtu","1500","up")
            ns(space,"sysctl","-qw","net.ipv4.conf."+name+".rp_filter=0")
            ns(space,"ethtool","-K",name,"gro","off","gso","off","tso","off")
        ns(c2,"ip","route","add","10.248.82.0/24","via","10.248.83.1")
        ns(S,"ip","route","add","10.248.83.0/24","via","10.248.82.1")
        ns(c2,"iptables","-A","OUTPUT","-o","wan0","-p","tcp","--dport","443","--tcp-flags","RST","RST","-j","DROP")
        common=["--server-name","wbd-h2228.example.test","--route-key-hex-file",O/"route-key.hex","--mode","normal","--outer-mtu","1460"]
        rxcode="""import socket,sys,time,json,struct
s=socket.socket(socket.AF_INET,socket.SOCK_DGRAM);s.bind((sys.argv[1],5302));s.settimeout(.2)
token=int(sys.argv[2]);seen=set();bad=0
end=time.monotonic()+22
print("READY",flush=True)
while time.monotonic()<end:
    try:p,_=s.recvfrom(2048)
    except socket.timeout:continue
    if len(p)!=1200 or p[4:]!=bytes([token])*1196:bad+=1;continue
    seen.add(struct.unpack("!I",p[:4])[0])
print(json.dumps({"unique":len(seen),"bad":bad}),flush=True)
"""
        txcode="""import socket,sys,time,struct,json
s=socket.socket(socket.AF_INET,socket.SOCK_DGRAM);start=time.monotonic();seq=0
while time.monotonic()-start<15:
    for _ in range(16):
        for j,ip in enumerate(sys.argv[1:]):
            s.sendto(struct.pack("!I",seq)+bytes([j+1])*1196,(ip,5302))
        seq+=1
    time.sleep(max(0,start+seq*1200*8/30000000-time.monotonic()))
print(json.dumps({"offered_each":seq}),flush=True)
"""
        rows=[]
        for arm,ranks in enumerate((("high","low"),("low","high"))):
            d=O/f"contention-{arm}";d.mkdir();procs=[];server=None
            try:
                ns(S,"tc","qdisc","replace","dev","wan0","root","handle","1:","tbf","rate","20mbit","burst","64kb","latency","100ms")
                ns(S,"tc","qdisc","replace","dev","wan0","parent","1:1","handle","10:","fq","limit","4096","flow_limit","1024")
                server=spawn(S,d/"server.log","env","LD_LIBRARY_PATH="+str(ROOT),ROOT/"wbd-v4-server","--raw-interface","wan0","--local-ip","10.248.82.2","--local-port","443","--tun-name","wbds0","--tun-ipv4","10.66.0.1/24","--users-file",O/"users.json","--lease-pool","10.66.0.128/25","--tls-cert",O/"cert.pem","--tls-key",O/"key.pem",*common)
                procs.append(server);until(server,lambda:"V4_PUBLIC_MULTI_SERVER_READY" in (d/"server.log").read_text())
                clients=[];ips=[]
                for j,(space,addr,rank) in enumerate(zip((C,c2),("10.248.81.2","10.248.83.2"),ranks)):
                    log=d/f"client{j}.log"
                    p=spawn(space,log,"env","LD_LIBRARY_PATH="+str(ROOT),ROOT/"wbd-v4-client","--raw-interface","wan0","--local-ip",addr,"--local-port",str(44100+j),"--peer-ip","10.248.82.2","--peer-port","443","--tun-name","wbdc0","--username","bench","--password","DUAL-TCP-FIXTURE","--auto-ip","--installation-id-file",d/f"install{j}","--client-priority",rank,"--packet-scheduler","flow-fair",*common)
                    clients.append(p);procs.append(p);until(p,lambda:"V4_ORIGINAL_GO_CLIENT_NATIVE_READY" in log.read_text())
                    ips.append(json.loads(ns(space,"ip","-j","-4","addr","show","dev","wbdc0"))[0]["addr_info"][0]["local"])
                assert ips[0]!=ips[1],ips
                sl=(d/"server.log").read_text()
                for rank in (1,2):assert f"WBD_CLIENT_QOS_APPLIED server=true priority={rank} small=false" in sl,sl[-4000:]
                rx=[]
                for j,space in enumerate((C,c2)):
                    log=d/f"rx{j}.json";p=spawn(space,log,sys.executable,"-u","-c",rxcode,ips[j],j+1);rx.append(p);procs.append(p);until(p,lambda:"READY" in log.read_text())
                (d/"qdisc-before.txt").write_text(ns(S,"tc","-s","-d","qdisc","show","dev","wan0"))
                p=spawn(T,d/"tx.json",sys.executable,"-u","-c",txcode,*ips);procs.append(p);p.wait(timeout=25);assert p.returncode==0
                for p in rx:p.wait(timeout=30);assert p.returncode==0
                (d/"qdisc-after.txt").write_text(ns(S,"tc","-s","-d","qdisc","show","dev","wan0"))
                offered=json.loads((d/"tx.json").read_text())["offered_each"]
                got=[json.loads((d/f"rx{j}.json").read_text().splitlines()[-1]) for j in range(2)]
                hi=got[ranks.index("high")]["unique"];lo=got[ranks.index("low")]["unique"]
                row={"ranks":ranks,"offered_each":offered,"received":got,"high_low_ratio":hi/max(1,lo)}
                rows.append(row);save(O/"contention.json",rows)
                assert offered>30000 and all(x["bad"]==0 and x["unique"]>0 for x in got) and hi>1.25*lo,row
                for p in clients:stop(p);assert p.returncode==0
                stop(server);assert server.returncode==0
            finally:
                for p in reversed(procs):
                    if p.poll() is None:stop(p)
        print("QOS_CONTENTION_PASS "+json.dumps(rows),flush=True)
    finally:subprocess.run(["ip","netns","del",c2],check=False)


if __name__ == '__main__':
    try:
        make()
        (O/"route-key.hex").write_text(hashlib.sha256(("DUAL-TCP"+os.environ["GITHUB_RUN_ID"]).encode()).hexdigest()+"\n")
        (O/"users.json").write_text(json.dumps({"bench":"DUAL-TCP-FIXTURE"}))
        for name in ("route-key.hex","users.json"):(O/name).chmod(0o600)
        run("openssl","req","-x509","-newkey","rsa:2048","-sha256","-days","1","-nodes","-keyout",str(O/"key.pem"),"-out",str(O/"cert.pem"),"-subj","/CN=wbd-h2228.example.test","-addext","subjectAltName=DNS:wbd-h2228.example.test")
        (O/"key.pem").chmod(0o600)
        shape(False)
        if os.environ.get("WBD_QOS_CONTENTION")=="1":qos_contention()
        elif os.environ.get("WBD_QOS_BASELINE")=="1":
            mode=os.environ["DUAL_TCP_MODE_SMOKE"]
            rows=[]
            for arm,which in enumerate(("baseline","candidate","candidate","baseline")):
                ROOT=pathlib.Path(os.environ["WBD_QOS_"+which.upper()+"_BUNDLE"]).resolve()
                source=json.loads((ROOT/"manifest.json").read_text())["source_sha"]
                os.environ["WBD_PRODUCT_SOURCE"]=source
                os.environ["WBD_QOS_SMOKE"]="1" if which=="candidate" else "0"
                case=f"baseline-{arm}-{which}"
                mode_smoke(mode,case,"flow-fair",500)
                r=json.loads((O/case/"result.json").read_text())
                rows.append({"arm":arm,"variant":which,"source":source,"tcp_mbps":r["received"]["mbps"],
                             "tcp_bytes":r["received"]["received_bytes"],"cpu_s_per_gib":r["product_cpu_s_per_gib"],
                             "udp_sent":r["udp"]["sent"],"udp_received":r["udp"]["received"],
                             "udp_rtt_p99_ms":r["udp"]["rtt_p99_ms"],"udp_max_gap_s":r["udp"]["max_gap_s"]})
                save(O/"qos-baseline.json",rows)
            print("QOS_BASELINE_RESULT "+json.dumps(rows),flush=True)
        elif os.environ.get("WBD_QOS_PAIRED")=="1":
            mode=os.environ["DUAL_TCP_MODE_SMOKE"]
            rows=[]
            for arm,scheduler in enumerate(("flow-fair","small-strict","small-strict","flow-fair")):
                case=f"paired-{arm}-{scheduler}"
                mode_smoke(mode,case,scheduler,500)
                r=json.loads((O/case/"result.json").read_text())
                rows.append({"arm":arm,"scheduler":scheduler,"tcp_mbps":r["received"]["mbps"],
                             "tcp_bytes":r["received"]["received_bytes"],"cpu_s_per_gib":r["product_cpu_s_per_gib"],
                             "udp_sent":r["udp"]["sent"],"udp_received":r["udp"]["received"],
                             "udp_rtt_p99_ms":r["udp"]["rtt_p99_ms"],"udp_max_gap_s":r["udp"]["max_gap_s"]})
                save(O/"qos-paired.json",rows)
            print("QOS_PAIRED_RESULT "+json.dumps(rows),flush=True)
        else:mode_smoke(os.environ["DUAL_TCP_MODE_SMOKE"])
    finally:
        for name in ("route-key.hex","users.json","key.pem","cert.pem"):
            (O/name).unlink(missing_ok=True)
        for n in reversed(N):subprocess.run(["ip","netns","del",n],check=False)
