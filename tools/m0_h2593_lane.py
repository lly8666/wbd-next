#!/usr/bin/env python3
"""H2593 frozen native A/B: zero-loss 200ms each-way, independent pipelined UDP echo and continuous TCP."""
import hashlib,json,os,pathlib,re,signal,struct,subprocess,sys,time
O=pathlib.Path(os.environ.get("DUAL_TCP_OUT","dual-tcp-out")).resolve(); O.mkdir(parents=True,exist_ok=True)
ROOT=pathlib.Path(os.environ["H2593_BUNDLE"]).resolve()
C,R,S,T="h21client","h21router","h21server","h21origin"
N=(C,R,S,T)
LOSS=0
DELAY=200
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


def mode_smoke(mode):
    assert mode in ("normal","fec-fixed","fec-auto")
    candidate=os.environ["H2593_ROLE"]=="B"
    fault=os.environ.get("H2593_FAULT")=="1"
    duration=120
    d=O/mode;d.mkdir()
    server=client=origin=app=udp_origin=udp_app=None
    common=["--server-name","wbd-h2228.example.test","--route-key-hex-file",O/"route-key.hex",
            "--mode",mode,"--outer-mtu","1460"]+(["--fec-profile","6"] if mode=="fec-fixed" else [])
    shared=["WBD_M0_ACK_PROBE=2","WBD_M0_RX_PACKET_STATS=1"]
    target="198.18.77.2";port=5300
    udp_path=pathlib.Path("tools/m0_h2593_udp.py").resolve()
    row={"mode":mode,"source":os.environ["WBD_PRODUCT_SOURCE"],"harness_source":os.environ["GITHUB_SHA"],
        "role":os.environ["H2593_ROLE"],"candidate_fault":fault,"oneway_ms":200,"rtt_ms":400,
        "netem_loss_pct":0,"rotation_interval_s":18,"rotation_jitter_s":3,"duration_s":duration,
        "udp_interval_ms":2,"udp_payload_bytes":256,"tcp_fixture_ceiling_mbps":50,"status":"INCOMPLETE"}
    try:
        # Do not change qdisc at business start: cold handshake and every packet see the same 200ms.
        shape(True)
        save(d/"qdisc-before.json",{dev:json.loads(ns(R,"tc","-s","-j","qdisc","show","dev",dev)) for dev in ("rc0","rs0")})
        server=spawn(S,d/"server.log","env",*shared,"LD_LIBRARY_PATH="+str(ROOT),ROOT/"wbd-v4-server",
            "--raw-interface","wan0","--local-ip","10.248.82.2","--local-port","443","--tun-name","wbds0","--tun-ipv4","10.66.0.1/24","--users-file",O/"users.json",
            "--lease-pool","10.66.0.128/25","--tls-cert",O/"cert.pem","--tls-key",O/"key.pem",*common)
        until(server,lambda:"V4_PUBLIC_MULTI_SERVER_READY role=server port=443" in (d/"server.log").read_text())
        client=spawn(C,d/"client.log","env",*shared,"LD_LIBRARY_PATH="+str(ROOT),ROOT/"wbd-v4-client",
            "--raw-interface","wan0","--local-ip","10.248.81.2","--local-port","44100","--peer-ip","10.248.82.2","--peer-port","443","--tun-name","wbdc0",
            "--username","bench","--password","DUAL-TCP-FIXTURE","--auto-ip","--installation-id-file",d/"install",
            "--rotation-interval","18s","--rotation-jitter","3s",*common)
        until(client,lambda:"V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client" in (d/"client.log").read_text())
        if candidate:
            until(server,lambda:"WBD_DUAL_RUST_TCP_OWNER_START" in (d/"server.log").read_text())
        row["tun_mtu"]={role:json.loads(ns(n,"ip","-j","link","show","dev",dev))[0]["mtu"] for role,n,dev in (("client",C,"wbdc0"),("server",S,"wbds0"))}
        ns(C,"ip","route","replace",target+"/32","dev","wbdc0")
        app_path=pathlib.Path("tools/m0_h2593_tcp.py").resolve()
        origin=spawn(T,d/"origin.json",sys.executable,app_path,"origin",str(port),target,str(duration))
        until(origin,lambda:f":{port} " in ns(T,"ss","-ltn"))
        udp_origin=spawn(T,d/"udp-origin.log",sys.executable,udp_path,"origin",target,"5301",str(duration),d/"udp-origin.json")
        until(udp_origin,lambda:"UDP_READY" in (d/"udp-origin.log").read_text())
        if fault:
            ns(R,"tc","qdisc","add","dev","rc0","clsact")
            ns(R,"tc","filter","add","dev","rc0","ingress","protocol","ip","pref","1","flower","ip_proto","tcp","dst_port","443","tcp_flags","0x02/0x12","action","drop")
        udp_app=spawn(C,d/"udp-client.log",sys.executable,udp_path,"client",target,"5301",str(duration),d/"udp-client.json")
        app=spawn(C,d/"client.json",sys.executable,app_path,"client",str(port),target,str(duration))
        if fault:
            until(app,lambda:"V4_PUBLIC_PATH_CANDIDATE_FAILED role=client generation=2" in (d/"client.log").read_text())
            pre=(d/"client.log").read_text()
            assert "old_untouched=true" in pre and "V4_PUBLIC_PATH_NEW_GENERATION_READY role=client generation=2" not in pre
            drops=json.loads(ns(R,"tc","-s","-j","filter","show","dev","rc0","ingress"))
            save(d/"candidate-drop.json",drops)
            def packets(x):
                if isinstance(x,dict):return sum(v if k=="packets" and isinstance(v,int) else packets(v) for k,v in x.items())
                if isinstance(x,list):return sum(map(packets,x))
                return 0
            assert packets(drops)>0,drops
            ns(R,"tc","filter","del","dev","rc0","ingress","protocol","ip","pref","1")
            row["failed_candidate_proven"]=True
        udp_app.wait(timeout=duration+30);assert udp_app.returncode==0
        stop(udp_origin);assert udp_origin.returncode==0
        app.wait(timeout=180);assert app.returncode==0
        origin.wait(timeout=45);assert origin.returncode==0
        received=json.loads((d/"client.json").read_text());sent=json.loads((d/"origin.json").read_text())
        row["tcp"]={"bytes":received["received_bytes"],"sent":sent["sent_bytes"],"sha_equal":sent["sha256"]==received["sha256"],"eof":received["eof"],"seconds":sent["seconds"],"receiver_second_bytes":received["receiver_second_bytes"]}
        u=json.loads((d/"udp-client.json").read_text());v=json.loads((d/"udp-origin.json").read_text())
        # Same-host monotonic_ns. No request waits for reply, no retries.
        sends={int(k):t for k,t in u["send"].items()}
        up={int(k):t for k,t in v["receive"].items()}
        down={int(k):t for k,t in u["receive"].items()}
        assert set(down)<=set(up)<=set(sends)
        def metrics(receipts):
            ts=sorted(receipts.values())
            gaps=[b-a for a,b in zip(ts,ts[1:])]
            # Match historical 10ms active-receive empty-bin metric, exclude
            # start/end transient only; also keep full raw maximum interarrival.
            lo=(ts[0]+1_000_000_000)//10_000_000
            hi=(ts[-1]-1_000_000_000)//10_000_000
            bins={t//10_000_000 for t in ts}
            longest=cur=0
            for i in range(lo,hi+1):
                cur=0 if i in bins else cur+1
                longest=max(longest,cur)
            return {"received":len(ts),"max_gap_ms":max(gaps,default=0)/1e6,"max_empty_10ms_bins_ms":longest*10}
        row["udp"]={"sent":len(sends),"origin_echo_sent":v["echo_sent"],"up":metrics(up),"down":metrics(down),
            "up_missing":len(set(sends)-set(up)),"down_missing":len(set(up)-set(down)),
            "send_max_gap_ms":metrics(sends)["max_gap_ms"],"duplicates":[v["duplicates"],u["duplicates"]],
            "rtt_median_ms":sorted((down[k]-sends[k])/1e6 for k in down)[len(down)//2]}
        after={dev:json.loads(ns(R,"tc","-s","-j","qdisc","show","dev",dev)) for dev in ("rc0","rs0")}
        save(d/"qdisc-after.json",after)
        before=json.loads((d/"qdisc-before.json").read_text())
        row["qdisc"]={}
        for dev in after:
            a=next(q for q in before[dev] if q["kind"]=="netem");b=next(q for q in after[dev] if q["kind"]=="netem")
            row["qdisc"][dev]={"packets":b["packets"]-a["packets"],"drops":b["drops"]-a["drops"],"options":b.get("options")}
        cl=(d/"client.log").read_text();sl=(d/"server.log").read_text()
        row["promoted"]=re.findall(r"V4_PUBLIC_PATH_NEW_GENERATION_READY role=client generation=(\d+) old_generation=true",cl)
        row["old_exact_stops"]=cl.count("V4_PUBLIC_PATH_OLD_EXACT_STOP role=client")
        row["server_grace"]=sl.count("V4_PUBLIC_MULTI_OLD_RETIRE_SCHEDULED role=server")
        row["owner_starts"]=[cl.count("WBD_DUAL_RUST_TCP_OWNER_START"),sl.count("WBD_DUAL_RUST_TCP_OWNER_START")]
        row["owner_stopped_live"]="WBD_DUAL_RUST_TCP_OWNER_STOP" in cl or "WBD_DUAL_RUST_TCP_OWNER_STOP" in sl
        row["owner_takes"]=[cl.count("WBD_DUAL_RUST_TCP_OWNER_TAKE"),sl.count("WBD_DUAL_RUST_TCP_OWNER_TAKE")]
        row["reset_no_flow"]="WBD_M0_TCP_RESET_NO_FLOW" in cl or "WBD_M0_TCP_RESET_NO_FLOW" in sl
        row["proof"]=["V4_PUBLIC_NORMAL_TUN_PROMOTED_AFTER_AUTH_RX" in cl,"V4_PUBLIC_NORMAL_SERVER_TUN_PROMOTED_AFTER_CLIENT_AUTH_RX" in sl]
        stop(client);stop(server)
        cl=(d/"client.log").read_text();sl=(d/"server.log").read_text()
        row["stop"]=[client.returncode,server.returncode]
        row["shared_stop"]=all("V4_PUBLIC_SHARED_TUN_STOP" in x and "reader_joined=1" in x for x in (cl,sl))
        row["logical_stop"]=all("WBD_DUAL_RUST_TCP_OWNER_STOP" in x for x in (cl,sl))
        row["checks"]={
            "tcp":row["tcp"]["sha_equal"] and row["tcp"]["eof"] and row["tcp"]["sent"]==row["tcp"]["bytes"]>0 and row["tcp"]["seconds"]>=duration,
            "netem_zero":all(x["drops"]==0 and x["packets"]>0 for x in row["qdisc"].values()),
            "udp_zero":row["udp"]["up_missing"]==row["udp"]["down_missing"]==0 and v["echo_sent"]==len(up) and u["duplicates"]==v["duplicates"]==0,
            "udp_supply":len(sends)>=duration*450 and row["udp"]["send_max_gap_ms"]<=20,
            "historical_10ms_gap":max(row["udp"][x]["max_empty_10ms_bins_ms"] for x in ("up","down"))<=10,
            "rtt":390<=row["udp"]["rtt_median_ms"]<=450,
            "promotion":len(row["promoted"])>= (2 if fault else 3) and row["old_exact_stops"]>=2 and all(row["proof"]),
            "stop":row["stop"]==[0,0] and row["shared_stop"],
            "owner":not candidate or (row["owner_starts"]==[1,1] and min(row["owner_takes"])>=3 and not row["owner_stopped_live"] and not row["reset_no_flow"] and row["logical_stop"]),
        }
        row["status"]="PASS" if all(row["checks"].values()) else "FAIL"
    except Exception as e:
        row["error"]=repr(e)
        raise
    finally:
        for p in (app,origin,udp_app,udp_origin,client,server):
            if p and p.poll() is None:stop(p)
        save(d/"result.json",row)
        print("H2593 "+json.dumps({k:v for k,v in row.items() if k!="tcp"}),flush=True)

try:
    make()
    (O/"route-key.hex").write_text(hashlib.sha256(("H2593"+os.environ["GITHUB_RUN_ID"]).encode()).hexdigest()+"\n")
    (O/"users.json").write_text(json.dumps({"bench":"DUAL-TCP-FIXTURE"}))
    for name in ("route-key.hex","users.json"):(O/name).chmod(0o600)
    run("openssl","req","-x509","-newkey","rsa:2048","-sha256","-days","1","-nodes","-keyout",str(O/"key.pem"),"-out",str(O/"cert.pem"),"-subj","/CN=wbd-h2228.example.test","-addext","subjectAltName=DNS:wbd-h2228.example.test")
    (O/"key.pem").chmod(0o600)
    mode_smoke(os.environ["DUAL_TCP_MODE_SMOKE"])
finally:
    for name in ("route-key.hex","users.json","key.pem","cert.pem"):(O/name).unlink(missing_ok=True)
    for n in reversed(N):subprocess.run(["ip","netns","del",n],check=False)
