"""H3218 test-only weak uplink ICMP / UDP / TCP real native qualification, derived from H3207."""
from pathlib import Path
import hashlib,json,os,re,subprocess,sys,tempfile,time,traceback,threading,socket
import m0_h2974_mixed as mixed
from m0_h2974_mixed import h,app

ROOT=Path('linux-plan029-public-bundle').resolve()
SELF=Path(__file__).resolve()
GE=int(os.environ["TRIAL_GE"])
DIRECTION=os.environ.get("TRIAL_DIRECTION","down")
assert DIRECTION in ("up","down")
N=int(os.environ["TRIAL_FLOWS"])
SECONDS=40
app.SECONDS=app.udp_fixture.SECONDS=SECONDS
app.udp_fixture.ROUTED_TAIL_S=4
HZ=os.sysconf("SC_CLK_TCK")
MASK=sorted(os.sched_getaffinity(0))
SERVER_CORES=int(os.environ.get("TRIAL_SERVER_CORES","2"))
MODE=os.environ.get("TRIAL_FEC_MODE","fixed")
TOKEN=os.environ.get("TRIAL_TOKEN","0")
CHECKSUM=os.environ.get("TRIAL_CHECKSUM","default")
CHECKSUM_RX=os.environ.get("TRIAL_RX","0")
CHECKSUM_INNER=os.environ.get("TRIAL_INNER","0")
ALL_SHARED=os.environ.get("TRIAL_ALL_SHARED","0")
CLIENT_A4=os.environ.get("TRIAL_CLIENT_A4","0")
DRIVER=os.environ.get("TRIAL_DRIVER_PROFILE","0")
FEC_HELPER=os.environ.get("TRIAL_FEC_HELPER","0")
FEC_PROFILE=os.environ.get("TRIAL_FEC_PROFILE","0")
ROTATION=os.environ.get("TRIAL_ROTATION","0s")
SETTLE=os.environ.get("TRIAL_SETTLE","0")
CHILD=os.environ.get("TRIAL_CHILD","0")
RESERVE=os.environ.get("TRIAL_RESERVE","default")
WIDE_OFF=os.environ.get("TRIAL_WIDE_OFF","0")
WIDE_FIXED=os.environ.get("TRIAL_WIDE_FIXED","0")
H3192=os.environ.get("TRIAL_H3192","0")
HP=os.environ.get("TRIAL_HP","0")
GAME=MODE.startswith("game")
KICK=os.environ.get("TRIAL_KICK_PROFILE","0")
GAME_OBS=os.environ.get("TRIAL_GAME_OBS","0")
FIXED_GROUP=os.environ.get("TRIAL_FIXED_GROUP","0")
assert MODE in ("fixed","auto","off","game2","game4","game2-fec","game4-fec")
SCHED=os.environ["H3218_PACKET_SCHEDULER"]
assert SCHED=="flow-fair" and ((GE==20 and MODE=="game4-fec") or (GE==0 and MODE=="game4"))
assert N==8 and SERVER_CORES==2
assert app.TCP_RATE==0 and "WBD_M0_NATIVE_PACE_MBPS" not in os.environ and "WBD_M0_BBR1_INITIAL_600M" not in os.environ
assert "WBD_H3227_UPLINK_WIRE_MBIT" not in os.environ and "WBD_H3225_UPLINK_WIRE_MBIT" not in os.environ and "WBD_H3220_UPLINK_WIRE_MBIT" not in os.environ
assert "WBD_H3221_SPARSE_UDP_ADMISSION" not in os.environ, "default sparse witness must use truly unset environment"
assert all(k not in os.environ for k in ("WBD_H3233_GAME_UPLINK_WIRE_MBIT","WBD_H3231_LOCAL_RECV_KIB","WBD_H3239_LOCAL_RELAY_READY","WBD_H3240_TUN_RX_GSO","WBD_H3239_RELAY_OBSERVE","WBD_H3240_TUN_RX_OBSERVE","WBD_H3236_LOCAL_READY","WBD_H3236_PUBLISH_READY","WBD_M0_ACK_PROBE","WBD_M0_ACK_PROBE_PORT","WBD_H3206_CHECKSUM_RX","WBD_H3206_CHECKSUM_INNER"))
assert CLIENT_A4=="0" and os.environ.get("WBD_H3218_UPLINK_PRIORITY")=="0" and CHECKSUM_RX==CHECKSUM_INNER=="default" and ALL_SHARED=="default" and RESERVE in ("default","0")
assert "WBD_H3206_ELASTIC_ALL_SHARED" not in os.environ and "WBD_H3188_ELASTIC_RESERVE" not in os.environ
UP_RATE=DOWN_RATE=None # No external direction shaping rate.
BULK_RATE=0
QUEUE_LIMIT=262144

def shape_unlimited(loss,active):
    for dev in ("rc0","rs0"):
        args=["tc","qdisc","replace","dev",dev,"root","netem","delay","50ms" if active else "0ms","limit",str(QUEUE_LIMIT)]
        if loss:
            assert active and loss==20
            args+=["loss","gemodel","7.10714%","25%","90%","0.1%"]
        h.ns(h.R,*args)

def check_unlimited_qdisc(path):
    actual={}
    for dev in ("rc0","rs0"):
        rows=json.loads(h.ns(h.R,"tc","-j","-s","qdisc","show","dev",dev))
        actual[dev]=rows
        roots=[q for q in rows if q.get("root")]
        assert len(roots)==1 and roots[0]["kind"]=="netem",rows
        opt=roots[0]["options"]
        rate=opt.get("rate",0)
        if isinstance(rate,dict):rate=rate.get("rate",0)
        assert not rate and not any(q["kind"] in ("tbf","htb","cake") for q in rows),rows
        assert opt["limit"]==QUEUE_LIMIT and abs(opt["delay"]["delay"]-.05)<.001,rows
        assert ("loss-gemodel" in opt)==bool(GE),rows
    all_qdisc={}
    for ns in (h.C,h.S,h.R,h.T):
        all_qdisc[ns]=json.loads(h.ns(ns,"tc","-j","-s","qdisc","show"))
        assert not any(q["kind"] in ("tbf","htb","cake") for q in all_qdisc[ns]),all_qdisc[ns]
    h.save(path,{"router":actual,"all_namespaces":all_qdisc})
    return actual

def ping_stats(path):
    txt=path.read_text(errors="replace")
    m=re.search(r"(\d+) packets transmitted,\s*(\d+) received",txt)
    if not m:raise RuntimeError("missing real ping accounting "+str(path))
    sent,recv=map(int,m.groups())
    samples=sorted(float(x) for x in re.findall(r"time[=<]([\d.]+)\s*ms",txt))
    assert len(samples)==recv and recv<=sent
    def percentile(q):
        if not samples:return None
        return samples[max(0,(q*len(samples)+99)//100-1)]
    return dict(sent=sent,received=recv,loss=sent-recv,p50=percentile(50),p95=percentile(95),p99=percentile(99),samples_ms=samples)

def udp_distinct(role,direction,lease,gate,port,token):
    from m0_udp_up_capacity import PORT,await_load_gate,send_connected,receive_bound,ROUTED_TAIL_S
    server_port=PORT+1
    client=role=="client";sender=(direction=="up")==client
    marker=("H3218-BULK-"+token).encode("ascii");ack=marker+b"-ACK"
    with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as s:
        s.setsockopt(socket.SOL_SOCKET,socket.SO_SNDBUF if sender else socket.SO_RCVBUF,1024*1024 if sender else 4*1024*1024)
        s.settimeout(10)
        s.bind((lease,int(port)) if client else (app.HOST,server_port))
        if client:
            s.connect((app.HOST,server_port));assert s.send(marker)==len(marker);assert s.recv(96)==ack
        else:
            print("UDP_READY",flush=True);got,peer=s.recvfrom(96)
            assert got==marker and peer[0]=="198.18.77.1" and 0<peer[1]<=65535
            s.connect(peer);assert s.send(ack)==len(ack)
        locator={"token":token,"local":s.getsockname(),"peer":s.getpeername()}
        await_load_gate()
        gate_ns=int(Path(gate).read_text());time.sleep(max(0,(gate_ns-time.monotonic_ns())/1e9))
        s.settimeout(2 if sender else .5)
        rate=app.UDP_RATE
        report=send_connected(s,app.HOST,seconds=SECONDS,rate_bps=rate,second_bins=True,sample_stride=app.SAMPLE_STRIDE) if sender else receive_bound(
            s,app.HOST,count_limit=rate*SECONDS//(8*app.UDP_SIZE),routed_window=(gate_ns/1e9,SECONDS,rate,ROUTED_TAIL_S),sample_stride=app.SAMPLE_STRIDE)
        print(json.dumps({**report,"native_gate_ns":gate_ns,"fixture_local":s.getsockname(),"fixture_peer":s.getpeername(),"locator":locator}),flush=True)

def ping_gate(gate):
    path=Path(gate)
    deadline=time.monotonic()+75
    while not path.exists():
        assert time.monotonic()<deadline,"ping gate timeout"
        time.sleep(.02)
    when=int(path.read_text())
    time.sleep(max(0,(when-time.monotonic_ns())/1e9))
    os.execvp("ping",["ping","-4","-n","-D","-I","wbdc0","-i","1","-w",str(SECONDS),"-W","1","10.66.0.1"])


def physical_groups():
    z={}
    for cpu in MASK:
        try: key=Path(f"/sys/devices/system/cpu/cpu{cpu}/topology/thread_siblings_list").read_text().strip()
        except OSError:key=str(cpu)
        z.setdefault(key,[]).append(cpu)
    return list(z.values())

def mask():
    # Keep physical siblings together whenever possible; both endpoints have
    # equal two vCPU resources. Record any unavoidable sibling overlap.
    from itertools import combinations
    groups=physical_groups()
    for n in range(1,len(groups)+1):
        for chosen in combinations(groups,n):
            cpus=sorted(cpu for g in chosen for cpu in g)
            if len(cpus)==SERVER_CORES and len(MASK)-len(cpus)>=2:return cpus
    return MASK[:SERVER_CORES]
 
def thread_affinity(pid,threads):
    out={}
    for tid,v in threads.items():
        task=Path(f"/proc/{pid}/task/{tid}")
        try:
            status=task.joinpath("status").read_text()
            m=re.search(r"^Cpus_allowed_list:\s*(.*)$",status,re.M)
            stat=task.joinpath("stat").read_text()
            processor=int(stat[stat.rfind(")")+2:].split()[36])
            out[str(tid)]={"name":v["name"],"allowed":m.group(1) if m else None,"last_cpu":processor}
        except (OSError,ValueError,IndexError):pass
    return out

def worker_intervals(samples):
    out={}
    for a,b in zip(samples,samples[1:]):
        elapsed=(b["ns"]-a["ns"])/1e9
        if elapsed<.5:continue
        for role in ("server","client"):
            left=(a.get(role) or {}).get("threads",{})
            right=(b.get(role) or {}).get("threads",{})
            for tid,v in right.items():
                if tid not in left:continue
                item=out.setdefault(role,{}).setdefault(f"{v['name']}-{tid}",{"cpu_pct":[],"allowed":[],"last_cpus":[]})
                item["cpu_pct"].append(100*(v["ticks"]-left[tid]["ticks"])/HZ/elapsed)
                q=(b.get(role) or {}).get("thread_affinity",{}).get(str(tid),{})
                if q.get("allowed") is not None and q["allowed"] not in item["allowed"]:item["allowed"].append(q["allowed"])
                if q.get("last_cpu") is not None and q["last_cpu"] not in item["last_cpus"]:item["last_cpus"].append(q["last_cpu"])
    return {role:{k:{"samples":len(v["cpu_pct"]),"avg_pct":sum(v["cpu_pct"])/len(v["cpu_pct"]),"max_pct":max(v["cpu_pct"]),"ge95":sum(t>=95 for t in v["cpu_pct"]),"allowed":v["allowed"],"last_cpus":v["last_cpus"]} for k,v in workers.items() if v["cpu_pct"]} for role,workers in out.items()}

def core_ticks():
    return {l.split()[0]:[int(x) for x in l.split()[1:9]] for l in Path("/proc/stat").read_text().splitlines() if re.fullmatch(r"cpu\d+",l.split()[0] if l.split() else "")}

def sample_cpu(server,client,apps):
    def proc(p,threads=False):
        try:
            row={"ticks":app.cpu(p)}
            status=Path(f"/proc/{p.pid}/status").read_text()
            row["rss_kib"]={k:int(v) for k,v in re.findall(r"^(VmRSS|VmHWM):\s+(\d+) kB",status,re.M)}
            if threads:
                row["threads"]=app.thread_cpu(p)
                row["thread_affinity"]=thread_affinity(p.pid,row["threads"])
            return row
        except (OSError,ValueError):return None
    return {"ns":time.monotonic_ns(),"per_core":core_ticks(),"psi":Path("/proc/pressure/cpu").read_text().strip(),
            "server":proc(server,True),"client":proc(client,True),
            "apps":{f"{i}-{p.fixture_log.name}":proc(p) for i,p in enumerate(apps)},"qdisc":app.qdisc()}

def cpu_intervals(samples):
    out={}
    for a,b in zip(samples,samples[1:]):
        if b["ns"]-a["ns"]<500_000_000:continue
        for core,x in a["per_core"].items():
            y=b["per_core"].get(core)
            if y is None:continue
            d=[j-i for i,j in zip(x,y)];n=sum(d)
            if n<=0:continue
            row=out.setdefault(core,{"busy_pct":[],"softirq_pct":[],"steal_pct":[]})
            row["busy_pct"].append(100*(1-(d[3]+d[4])/n))
            row["softirq_pct"].append(100*d[6]/n)
            row["steal_pct"].append(100*d[7]/n)
    return {core:{**r,"saturated_intervals_ge95":sum(v>=95 for v in r["busy_pct"]),"samples":len(r["busy_pct"])} for core,r in out.items()}

def launch(idx,variant,d,certs,procs):
    cores=mask()
    def start(ns,file,*args):
        p=h.spawn(ns,d/file,*args)
        procs.append(p)
        return p
    def wait(p,marker):
        h.until(p,lambda:marker in p.fixture_log.read_text())
    def wait_all(ps,marker,seconds=60):
        deadline=time.monotonic()+seconds
        pending=list(ps)
        while pending:
            for p in list(pending):
                if marker in p.fixture_log.read_text(errors="replace"):pending.remove(p)
                elif p.poll() is not None:raise RuntimeError(f"app exited before {marker}: {p.fixture_log.name}")
            if pending and time.monotonic()>=deadline:raise TimeoutError(f"common {marker} deadline: {len(pending)} pending")
            if pending:time.sleep(.05)
    shape_unlimited(0,False)
    common=["--server-name","wbd-h2228.example.test","--route-key-hex-file",certs/"route-key.hex",
            "--mode","fec-"+MODE if MODE in ("fixed","auto") else "normal","--outer-mtu","1460"]+(["--fec-profile","6"] if MODE=="fixed" else [])
    if GAME:common=["--server-name","wbd-h2228.example.test","--route-key-hex-file",certs/"route-key.hex","--mode",MODE[:5],"--game-fec","fixed6" if MODE.endswith("-fec") else "off","--outer-mtu","1460"]
    env=["env","-u","WBD_H3221_SPARSE_UDP_ADMISSION","-u","WBD_FEC_MAX_PIPELINE","-u","WBD_H3154","-u","WBD_H3182_CHECKSUM","-u","WBD_H3188_ELASTIC_RESERVE","-u","WBD_H3206_CHECKSUM_RX","-u","WBD_H3206_CHECKSUM_INNER","-u","WBD_H3206_ELASTIC_ALL_SHARED","-u","WBD_M0_ACK_PROBE","-u","WBD_M0_ACK_PROBE_PORT","LD_LIBRARY_PATH="+str(ROOT),"WBD_H3185_HP_CORE=0","WBD_H3196_KICK_PROFILE=0","WBD_H3207_A4_CLIENT="+CLIENT_A4]
    if CHECKSUM!="default":env.append("WBD_H3182_CHECKSUM="+CHECKSUM)
    if RESERVE!="default":env.append("WBD_H3188_ELASTIC_RESERVE="+RESERVE)
    if ALL_SHARED=="1":env.append("WBD_H3206_ELASTIC_ALL_SHARED=1")
    server_env=env+["WBD_H3171_ACK_PARALLEL=0","WBD_H3174_SHARDS=0","WBD_H3171_BUDGET=0","WBD_H3179_MAILBOX_BATCH=0","WBD_H3179_ALL_MIDDLE=0","WBD_H3180_FLOW_FAIR=0","WBD_H3178_M4_TOKEN=0","WBD_H3182_DRIVER_PROFILE=0","WBD_H3183_FEC_HELPER=0","WBD_H3186_SETTLE_REUSE=0","WBD_H3187_CHILD_M4=0","WBD_H3190_WIDE_OFF=0","WBD_H3193_WIDE_FIXED6=0","WBD_H3197_M4_WORKER=0"]
    if variant!="default":server_env.append("WBD_H3154="+variant)
    s=start(h.S,"server.log","taskset","-c",",".join(map(str,cores)),*server_env,
            ROOT/"wbd-v4-server","--raw-interface","wan0","--local-ip","10.248.82.2","--local-port","443",
            "--tun-name","wbds0","--tun-ipv4","10.66.0.1/24","--users-file",certs/"users.json",
            "--lease-pool","10.66.0.128/25","--tls-cert",certs/"cert.pem","--tls-key",certs/"key.pem",*common)
    wait(s,"V4_PUBLIC_GAME_MULTI_SERVER_READY role=server port=443" if GAME else "V4_PUBLIC_MULTI_SERVER_READY role=server port=443")
    c=start(h.C,"client.log","taskset","-c",",".join(str(i) for i in MASK if i not in cores),*env,
            ROOT/"wbd-v4-client","--raw-interface","wan0","--local-ip","10.248.81.2","--local-port",str(44100+idx*16),
            "--peer-ip","10.248.82.2","--peer-port","443","--tun-name","wbdc0","--username","bench",
            "--password","DUAL-TCP-FIXTURE","--auto-ip","--installation-id-file",certs/f"install-{idx}","--rotation-interval",ROTATION,*common,"--client-priority","normal","--packet-scheduler",SCHED)
    wait(c,"V4_ORIGINAL_GO_GAME_NATIVE_READY role=client" if GAME else "V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client")
    wait(s,"WBD_DUAL_RUST_TCP_OWNER_START")
    # Read only the relevant flags from the actual live native processes.
    native_env={}
    for role,proc in (("server",s),("client",c)):
        exe=Path(f"/proc/{proc.pid}/exe").resolve(strict=True).name
        argv0=Path(os.fsdecode(Path(f"/proc/{proc.pid}/cmdline").read_bytes().split(b"\0",1)[0])).name
        assert exe=="wbd-v4-"+role or argv0=="wbd-v4-"+role,(role,exe,argv0)
        flags=dict(item.split(b"=",1) for item in Path(f"/proc/{proc.pid}/environ").read_bytes().split(b"\0") if b"=" in item)
        expected={b"WBD_H3188_ELASTIC_RESERVE":None if RESERVE=="default" else b"0",b"WBD_H3206_ELASTIC_ALL_SHARED":None,b"WBD_M0_ACK_PROBE":None,b"WBD_M0_ACK_PROBE_PORT":None}
        assert all(flags.get(k)==v for k,v in expected.items()),(role,{k:flags.get(k) for k in expected})
        native_env[role]={k.decode():flags[k].decode() if k in flags else None for k in expected}
    h.save(d/"game-native-env-readback.json",native_env)
    h.ns(h.C,"ip","route","replace",app.HOST+"/32","dev","wbdc0")
    lease=json.loads(h.ns(h.C,"ip","-j","route","get",app.HOST))[0]["prefsrc"]
    gate=d/"load-go"
    cmd=["env","WBD_M0_FIXTURE_LOAD_GO="+str(gate),"WBD_UDP_RATE_MBPS="+str(app.UDP_RATE//1_000_000),sys.executable,"-u",SELF]
    args=[lease,gate,str(15404+idx),f"{os.environ['GITHUB_RUN_ID']}-{idx}"]
    udp_origin=start(h.T,"udp-origin.log",*cmd,"udp","origin",*args)
    wait(udp_origin,"UDP_READY")
    udp_client=start(h.C,"udp-client.log",*cmd,"udp","client",*args)
    sender,receiver=(udp_origin,udp_client) if DIRECTION=="down" else (udp_client,udp_origin)
    for p in (sender,receiver): wait(p,"LOAD_READY")
    bulk_sender=bulk_receiver=None
    if BULK_RATE:
        cmd2=["env","WBD_M0_FIXTURE_LOAD_GO="+str(gate),"WBD_UDP_RATE_MBPS="+str(BULK_RATE),"H2947_UDP_MBPS="+str(BULK_RATE),sys.executable,"-u",SELF]
        args2=[lease,gate,str(16404+idx),f"{os.environ['GITHUB_RUN_ID']}-{idx}-bulk"]
        bulk_origin=start(h.T,"bulk-udp-origin.log",*cmd2,"udp-bulk","origin",*args2)
        wait(bulk_origin,"UDP_READY")
        bulk_client=start(h.C,"bulk-udp-client.log",*cmd2,"udp-bulk","client",*args2)
        bulk_sender,bulk_receiver=(bulk_client,bulk_origin)
        for p in (bulk_sender,bulk_receiver):wait(p,"LOAD_READY")
    # Already impaired at the first real TCP SYN. Never reset netem after the preface.
    shape_unlimited(GE,True)
    check_unlimited_qdisc(d/"h3234-router-qdisc-before.json")
    h.ns(h.C,"ip","route","replace","10.66.0.1/32","dev","wbdc0")
    route=json.loads(h.ns(h.C,"ip","-j","route","get","10.66.0.1"))[0]
    assert route["dev"]=="wbdc0",route
    h.save(d/"h3218-gateway-route.json",route)
    with (d/"h3218-ping-idle.log").open("w") as pinglog:
        idle=subprocess.run(["ip","netns","exec",h.C,"ping","-4","-n","-D","-I","wbdc0","-i","1","-c","12","-W","1","10.66.0.1"],
            stdout=pinglog,stderr=subprocess.STDOUT,timeout=22,check=False)
    assert idle.returncode in (0,1) and ping_stats(d/"h3218-ping-idle.log")["received"]>0
    setup_deadline=time.monotonic()+70
    origins=[start(h.T,f"origin{flow}.log",*cmd,"tcp","origin",5402+flow*10) for flow in range(N)]
    wait_all(origins,"SOURCE_READY",max(0,setup_deadline-time.monotonic()))
    receivers=[start(h.C,f"client{flow}.log",*cmd,"tcp","client",5402+flow*10) for flow in range(N)]
    pairs=list(zip(origins,receivers)) if DIRECTION=="down" else list(zip(receivers,origins))
    wait_all(origins+receivers,"LOAD_READY",max(0,setup_deadline-time.monotonic()))
    ping=start(h.C,"h3218-ping-loaded.log",sys.executable,"-u",SELF,"ping",gate)
    def snapshot():
        return [app.cpu(s),app.cpu(c),app.thread_cpu(s),app.host_cpu(),app.qdisc(),time.monotonic(),app.thread_cpu(c)]
    pre=snapshot()
    samples=[sample_cpu(s,c,procs[2:])]
    end=threading.Event()
    def monitor():
        while not end.wait(1.0):
            try:samples.append(sample_cpu(s,c,procs[2:]))
            except (OSError,ValueError):pass
    watcher=threading.Thread(target=monitor,daemon=True);watcher.start()
    tmp=gate.with_suffix(".tmp")
    gate_ns=time.monotonic_ns()+200_000_000
    tmp.write_text(str(gate_ns))
    tmp.replace(gate)
    try:
        deadline=time.monotonic()+SECONDS+85
        for p in procs[2:]:p.wait(max(.1,deadline-time.monotonic()))
        post=snapshot()
    finally:
        end.set();watcher.join()
        samples.append(sample_cpu(s,c,procs[2:]))
        h.save(d/"cpu-samples.json",{"hz":HZ,"server_mask":cores,"gate_ns":gate_ns,"samples":samples})
    h.stop(c)
    h.stop(s)
    return pre,post,s,c,pairs,sender,receiver,bulk_sender,bulk_receiver,samples,gate_ns

def measure(idx,variant,certs):
    d=h.O/f"{idx:02}-{variant}"
    d.mkdir()
    procs=[]
    row=dict(direction=DIRECTION,ack_parallel="0",shards=os.environ.get("TRIAL_SHARDS","0"),real_ready="1",mail_batch=os.environ["TRIAL_BATCH"],all_middle=os.environ["TRIAL_ALL"],flow_fair=os.environ["TRIAL_FAIR"],budget=os.environ.get("TRIAL_BUDGET","0"),variant=variant,ge=GE,flows=N,seconds=SECONDS,mask=mask(),source=os.environ["PRODUCT_SOURCE"],udp_size=app.UDP_SIZE,udp_target_mbps=app.UDP_RATE/1e6,tcp_target_mbps_per_flow=app.TCP_RATE,ok=False)
    try:
        pre,post,s,c,pairs,sender,receiver,bulk_sender,bulk_receiver,samples,gate_ns=launch(idx,variant,d,certs,procs)
        results=[]
        for tx,rx in pairs:
            a,b=app.read(tx.fixture_log),app.read(rx.fixture_log)
            exact=(a["sent"]==b["received"]>0 and b["sent"]==a["received"] and a["tx_sha256"]==b["rx_sha256"]
                   and b["tx_sha256"]==a["rx_sha256"] and a["rx_end"]==b["rx_end"]=="eof" and not a["errors"] and not b["errors"])
            assert a.get("native_gate_ns")==b.get("native_gate_ns")==gate_ns
            bins=b["rx_bytes_per_second"]
            results.append(dict(bytes=b["received"],sent_bytes=a["sent"],sent_mbps=a["sent"]*8e-6/SECONDS,sha=b["rx_sha256"],exact=exact,mbps=sum(bins)*8e-6/SECONDS,
                                max_gap=b["mixed_tcp_max_no_rx_s"],zero_s=bins.count(0),active_bins=sum(v>0 for v in bins),rx_bins=bins))
        tx,rx=app.read(sender.fixture_log),app.read(receiver.fixture_log)
        account=mixed.account(tx,rx,require_offer=False)
        assert tx.get("native_gate_ns")==rx.get("native_gate_ns")==gate_ns
        valid_udp_offer=bool(tx.get("offer_qualified")) and tx["offer_mbps"]>=.95*(app.UDP_RATE/1e6)
        bulk=None;valid_bulk_offer=True
        if bulk_sender:
            bt,br=app.read(bulk_sender.fixture_log),app.read(bulk_receiver.fixture_log)
            bulk=mixed.account(bt,br,require_offer=False)
            assert bt.get("native_gate_ns")==br.get("native_gate_ns")==gate_ns
            valid_bulk_offer=bool(bt.get("offer_qualified")) and bt["offer_mbps"]>=.95*BULK_RATE and bulk["receiver_socket_drops"]==0
            bulk["offer_qualified"]=valid_bulk_offer;bulk["p99_ms"]=br["sample_oneway_p99_ms"]
        overlap=[sum(i<len(v["rx_bins"]) and v["rx_bins"][i]>0 for v in results) for i in range(SECONDS)]
        gib=(sum(v["bytes"] for v in results)+(rx["received"]+(bulk["received"] if bulk else 0))*app.UDP_SIZE)/2**30
        elapsed=post[5]-pre[5]
        times=[(post[i]-pre[i])/HZ for i in range(2)]
        diffs=[x-y for x,y in zip(post[3],pre[3])]
        row.update(tcp=results,mbps=sum(v["mbps"] for v in results),udp=account,udp_p99=rx["sample_oneway_p99_ms"],bulk_udp=bulk,
                   udp_offer_qualified=valid_udp_offer,udp_offer_pps=tx["sent"]/tx["elapsed_s"],udp_delivered_pps=rx["received"]/tx["elapsed_s"],
                   udp_sender_app_cpu_s=tx.get("app_cpu_s"),udp_receiver_app_cpu_s=rx.get("app_cpu_s"),
                   concurrent_active_flows_by_second=overlap,seconds_all_flows_delivered=overlap.count(N),cpu_intervals=cpu_intervals(samples),
                   tcp_accepted_mbps=sum(v["sent_mbps"] for v in results),tcp_target_reached=app.TCP_RATE==0 or all(v["sent_mbps"]>=.95*app.TCP_RATE for v in results),
                   udp_offer=tx["offer_mbps"],sender_s_gib=times[0]/gib,total_s_gib=sum(times)/gib,elapsed=elapsed,
                   cores=[v/elapsed for v in times],host_busy=1-(diffs[3]+diffs[4])/sum(diffs),
                   threads={f"{v['name']}-{tid}":(v["ticks"]-pre[2].get(tid,{"ticks":0})["ticks"])/HZ for tid,v in post[2].items()},
                   client_threads={f"{v['name']}-{tid}":(v["ticks"]-pre[6].get(tid,{"ticks":0})["ticks"])/HZ for tid,v in post[6].items()},
                   observed_loss={},qdisc_before=pre[4],qdisc_after=post[4],middle={},stop_codes=[c.returncode,s.returncode])
        a=min(samples,key=lambda q:abs(q["ns"]-gate_ns));b=min(samples,key=lambda q:abs(q["ns"]-gate_ns-SECONDS*1e9))
        window=[q for q in samples if a["ns"]<=q["ns"]<=b["ns"]]
        row["window_cpu_intervals"]=cpu_intervals(window);row["window_worker_intervals"]=worker_intervals(window)
        row["physical_groups"]=physical_groups();row["physical_overlap"]=any(set(g).intersection(mask()) and set(g).difference(mask()) for g in physical_groups())
        row["window_qdisc"]={}
        for dev in ("rc0","rs0"):
            x=a["qdisc"][dev];y=b["qdisc"][dev];drops=y["drops"]-x["drops"];pkts=y["packets"]-x["packets"]
            row["window_qdisc"][dev]={"elapsed_s":(b["ns"]-a["ns"])/1e9,"delivered_mbps":(y["bytes"]-x["bytes"])*8e3/(b["ns"]-a["ns"]),"packets":pkts,"drops":drops,"loss_pct":100*drops/max(1,drops+pkts),"peak_qlen":max(q["qdisc"][dev]["qlen"] for q in window),"peak_backlog":max(q["qdisc"][dev]["backlog"] for q in window),"options":y["options"]}
        for dev,x in pre[4].items():
            y=post[4][dev]
            drops=y["drops"]-x["drops"]
            row["observed_loss"][dev]=100*drops/(drops+y["packets"]-x["packets"])
            if dev in ("rc0","rs0"):
                opt=y["options"];rate=opt.get("rate",0)
                if isinstance(rate,dict):rate=rate.get("rate",0)
                assert not rate and y["kind"]=="netem" and abs(opt["delay"]["delay"]-.05)<.001 and opt["limit"]==QUEUE_LIMIT
                assert ("loss-gemodel" in opt)==bool(GE)
                if GE:assert drops>0
        row.update(sparse_admission_optin=os.environ.get("WBD_H3221_SPARSE_UDP_ADMISSION","unset"),priority_optin=os.environ.get("WBD_H3218_UPLINK_PRIORITY","0"),scheduler=SCHED,ping_idle=ping_stats(d/"h3218-ping-idle.log"),ping_loaded=ping_stats(d/"h3218-ping-loaded.log"),up_rate_mbit=UP_RATE,down_rate_mbit=DOWN_RATE,fec_mode=MODE,checksum=CHECKSUM,checksum_rx=CHECKSUM_RX,checksum_inner=CHECKSUM_INNER,
                   reserve=RESERVE,all_shared=ALL_SHARED,client_a4=CLIENT_A4,client_mask=[i for i in MASK if i not in mask()])
        row["rss_peak_kib"]={role:max((s.get(role,{}).get("rss_kib",{}).get("VmRSS",0) for s in samples if s.get(role)),default=0) for role in ("server","client")}
        row["elastic_reserve"]={};row["a4"]={};row["queue"]={};row["uplink_priority_witness"]={};row["sparse_admission_witness"]={}
        # Actual per-datagram same-host monotonic timestamps, sampled at original stride.
        # Formal receiver window only (ignore tail latency), no RTT/one-way conflation.
        bins=rx.get("sample_oneway_by_local_s")
        assert isinstance(bins,list) and len(bins)==SECONDS and all(isinstance(b,list) for b in bins),rx
        samples=sorted(float(v) for b in bins for v in b)
        assert samples and all(v>=0 for v in samples),samples[:10]
        def percentile(q):return samples[max(0,(q*len(samples)+99)//100-1)]
        row["udp_oneway_window"]={"samples":len(samples),"stride":rx.get("latency_sample_stride"),"p50_ms":percentile(50),"p95_ms":percentile(95),"p99_ms":percentile(99),"max_ms":samples[-1],"same_host_monotonic":True}
        row["udp_window_tail"]={"within_window":rx.get("rx_within_local_window"),"tail_received":rx.get("tail_received"),"sample_bins":bins}
        row["tcp_probe"]="OFF";row["work_credit"]={};row["quality_counters"]={};row["actual_fec"]={}
        for proc,role in ((c,"client"),(s,"server")):
            log=proc.fixture_log.read_text(errors="replace")
            assert not any(k in log for k in ("H3227_RELAY_STOP","H3225_UPLINK_RELAY_STOP","H3220_UPLINK_WIRE_BUDGET_STOP","H3239_LOCAL_RELAY_STOP","H3240_TUN_RX_GSO_NEGOTIATED","H3240_TUN_RX_GSO_STOP","H3236_LOCAL_READY_STOP"))
            assert "V4_PUBLIC_SHARED_TUN_STOP" in log and "reader_joined=1" in log
            if GAME:
                assert f"V4_PUBLIC_GAME_FEC_APPLIED role={role} lanes={MODE[4]} mode="+("fixed profile=6" if MODE.endswith("-fec") else "off profile=0") in log,role
            elif MODE=="fixed":assert any(all(k in l for k in ("mode=fixed","profile=6","applied=1","pending=false")) for l in log.splitlines()),role
            elif MODE=="auto":assert "mode=auto" in log or "fec-auto" in log,role
            else:assert "mode=off" in log or "mode=normal" in log or "mode=fec-off" in log,role
            row["middle"][role]=app.tcp_last(log,role)
            assert "WBD_M0_TCP_PROBE_COST" not in log and "WBD_M0_TCP_PROBE " not in log,(role,"full-flow debug probe must be disabled")
            # No per-flow diagnostic snapshot required: actual app hash/EOF/Stop
            # and per-thread CPU / work-credit receipts remain strict.
            row["elastic_reserve"][role]=[l for l in log.splitlines() if "H3188_ELASTIC_RESERVE " in l]
            row["sparse_admission_witness"][role]=[l for l in log.splitlines() if "H3221_SPARSE_UDP_ADMISSION_" in l]
            if role=="client" and not GAME:
                assert any("H3221_SPARSE_UDP_ADMISSION_START carrier=normal role=client" in l for l in row["sparse_admission_witness"][role])
                assert any("STOP" in l and "map_consistent=true" in l and "invariant_errors=0" in l for l in row["sparse_admission_witness"][role])
            else:assert not row["sparse_admission_witness"][role],role
            row["uplink_priority_witness"][role]=[l for l in log.splitlines() if "H3218_UPLINK_SHARED_PRIORITY_" in l]
            if os.environ.get("WBD_H3218_UPLINK_PRIORITY")=="1" and role=="client":
                assert any("START" in l for l in row["uplink_priority_witness"][role]) and any("STOP" in l for l in row["uplink_priority_witness"][role]),role
            else:assert not row["uplink_priority_witness"][role],role
            # The protected Game FEC sender is constructed before the actual shared inbox bind.
            fec_start=log.find("WBD_GAME_FEC_PIPELINE_START")
            inbox_bound=log.find("M0_PLAN029_NATIVE_INBOX_BOUND")
            assert inbox_bound>=0
            if MODE=="game4-fec":
                assert 0<=fec_start<inbox_bound,(role,fec_start,inbox_bound)
            else:
                assert fec_start==-1,(role,fec_start)
            expected_reserve=32 if RESERVE=="default" and (MODE=="game4-fec" and role=="client") else 0
            if expected_reserve:
                assert any(f"extra={expected_reserve} " in l for l in row["elastic_reserve"][role]),(role,expected_reserve)
            else:assert not row["elastic_reserve"][role],role
            row["queue"][role]=[l for l in log.splitlines() if any(k in l for k in ("WORK_MAILBOX","WORK_CREDIT_STOP","WORK_SOURCE_STOP","TUN_INGRESS","TUN_READER","FEC_RECOVERY","FIXED_REPAIR_STOP","M0_TCP_PUBLISH","SHARED_TUN_LEASE_QUEUE_DIAG","TCP_INGRESS_SERVICE_STOP","RAW_RX_PACKET_STATS","GAME_M4_TX_REJECT_BREAKDOWN","CLIENT_RX_DRAIN","V4_PUBLIC_SHARED_TUN_STOP"))]
            # These native counters are per logical owner. Retain separate receipts,
            # not a fabricated global sum across possible generation handoffs.
            work=re.findall(r'WBD_M0_WORK_CREDIT_STOP capacity=(\d+) peak=(\d+) admitted=(\[[^\]]+\]) served=(\[[^\]]+\]) refused=(\[[^\]]+\]) udp_evicted=(\d+) pending=(\d+) work=(\[[^\]]+\])',log)
            classes=["Middle","Local","Elastic"]
            row["work_credit"][role]=[{"capacity":int(v[0]),"peak":int(v[1]),"admitted":dict(zip(classes,json.loads(v[2]))),"served":dict(zip(classes,json.loads(v[3]))),"refused":dict(zip(classes,json.loads(v[4]))),"udp_evicted":int(v[5]),"pending":int(v[6]),"work":json.loads(v[7])} for v in work]
            assert row["work_credit"][role],(role,"missing actual Game admission receipt")
            assert all(v["capacity"]==128+expected_reserve for v in row["work_credit"][role]),(role,row["work_credit"][role])
            row["quality_counters"][role]=[l for l in log.splitlines() if any(k in l for k in ("TCP_INGRESS_LIVE","TCP_INGRESS_SERVICE_STOP","RAW_RX_PACKET_STATS","CLIENT_RX_DRAIN","M0_TCP_PUBLISH","GAME_M4_TX_REJECT_BREAKDOWN","TUN_LEASE_QUEUE_DIAG","FIXED_REPAIR_STOP","FEC_RECOVERY","V4_PUBLIC_SHARED_TUN_STOP"))]
            row["actual_fec"][role]=[l for l in log.splitlines() if ("FEC" in l or "fec" in l) and any(k in l for k in ("applied=","profile=","PROFILE","QUALITY_RX_SIGNAL","FIXED_REPAIR_STOP","FEC_RECOVERY"))]
            row["a4"][role]=[l for l in log.splitlines() if any(k in l for k in ("H3154_","H3207_NATIVE_CLIENT_CPU","WBD_LINUX_SERVER_CPU phase=start "))]
            pins=re.findall(r'H3154_PIN main=(\d+) helper=(\d+) actual=(\d+)',log)
            expected_a4=not GAME and ((role=="client" and CLIENT_A4=="1") or (role=="server" and variant in ("A","default") and SERVER_CORES>1))
            if not expected_a4:assert not pins,(role,pins)
            if pins:
                allowed=set(mask()) if role=="server" else set(MASK)-set(mask())
                for main,helper,actual in (tuple(map(int,p)) for p in pins):assert helper==actual!=main and {main,helper}.issubset(allowed)
                assert re.search(r'H3154_STOP worker=\S+ jobs=\d+',log),role
            if role=="client" and CLIENT_A4 in ("1","pin") and not GAME:assert "H3207_NATIVE_CLIENT_CPU phase=start" in log
            row.setdefault("helper_jobs",{})[role]=sum(map(int,re.findall(r'H3154_STOP worker=\S+ jobs=(\d+)',log)))
            row.setdefault("helper_inputs",{})[role]=sum(map(int,re.findall(r'H3154_TCP output_frames=\d+ inputs=(\d+)',log)))
            row.setdefault("pin_count",{})[role]=len(pins)
        assert all(v["exact"] for v in results) and all(p.returncode==0 for p in procs[2:] if p.fixture_log.name!="h3218-ping-loaded.log")
        assert all(p.returncode in (0,1) for p in procs[2:] if p.fixture_log.name=="h3218-ping-loaded.log") and 35<=row["ping_loaded"]["sent"]<=41
        assert c.returncode==s.returncode==0 and row["udp_p99"] is not None
        row["qualification"]="OFFER_AND_SOCKET_QUALIFIED" if valid_udp_offer and valid_bulk_offer and account["receiver_socket_drops"]==0 else "GENERATOR_OR_RECEIVER_CAPACITY_CHECK_REQUIRED"
        row["cpu_ge95_evidence"]={k:v["saturated_intervals_ge95"] for k,v in row["window_cpu_intervals"].items() if v["saturated_intervals_ge95"]}
        row["queue_limit_pressure"]={k:(v["peak_qlen"]>=QUEUE_LIMIT or (not GE and v["drops"]>0)) for k,v in row["window_qdisc"].items()}
        if overlap.count(N)<.90*SECONDS:row["flow_overlap_status"]="NOT_ALL_STREAMS_SUSTAINED_IN_EACH_BIN"
        else:row["flow_overlap_status"]="ALL_STREAMS_SUSTAINED"
        row["ok"]=True
    except Exception:
        row['error']=traceback.format_exc()[-1300:]
    finally:
        for p in reversed(procs):
            if p.poll() is None:
                try:h.stop(p)
                except Exception:row["ok"]=False
        h.save(d/"result.json",row)
        print("TRIAL",json.dumps(row),flush=True)
    return row

def main():
    os.umask(0o077)  # owner-only ephemeral identity and TLS input
    assert len(MASK)>=SERVER_CORES+(1 if SERVER_CORES==3 else 2) and SERVER_CORES in (1,2,3,4) and N in (1,2,4,8,16) and GE in (0,5,20)
    assert app.UDP_SIZE in (128,192) and app.UDP_RATE==int(os.environ["H2947_UDP_MBPS"])*1_000_000
    m=json.loads((ROOT/"manifest.json").read_text())
    assert m["source_sha"]==os.environ["PRODUCT_SOURCE"] and m["build_glibc"]=="glibc 2.31"
    assert not set(h.N).intersection(h.run("ip","netns","list").split())
    try:
        mixed.prepare()
        with tempfile.TemporaryDirectory(prefix="h3154-") as tmp:
            d=Path(tmp)
            (d/"route-key.hex").write_text(hashlib.sha256(os.urandom(32)).hexdigest()+"\n")
            (d/"users.json").write_text(json.dumps({"bench":"DUAL-TCP-FIXTURE"}))
            h.run("openssl","req","-x509","-newkey","rsa:2048","-sha256","-days","1","-nodes",
                "-out",d/"cert.pem","-keyout",d/"key.pem","-subj","/CN=wbd-h2228.example.test",
                "-addext","subjectAltName=DNS:wbd-h2228.example.test")
            order=["default"]
            requested=os.environ.get("TRIAL_ORDER")
            if requested is not None:
                assert N in (1,2,4,8,16) and GE in (0,5,20) and requested in ("default","base","A")
                order=requested.split(",")
            rows=[measure(i,v,d) for i,v in enumerate(order)]
            h.save(h.O/"summary.json",dict(source=m["source_sha"],arch=m["architecture"],rows=rows))
            assert all(r["ok"] for r in rows)
    finally:
        for n in reversed(h.N):subprocess.run(["ip","netns","del",n],check=False)
if __name__=="__main__":
    if len(sys.argv)==1:main()
    elif sys.argv[1]=="ping":ping_gate(sys.argv[2])
    elif sys.argv[1]=="udp-bulk":udp_distinct(sys.argv[2],DIRECTION,*sys.argv[3:])
    elif sys.argv[1]=="udp":app.udp_peer(sys.argv[2],DIRECTION,*sys.argv[3:])
    else:
        app.PORT=int(sys.argv[3])
        app.peer(sys.argv[2],DIRECTION)
