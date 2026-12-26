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
assert N in (0,8) and SERVER_CORES==2
GAME_ADMISSION=os.environ['TRIAL_GAME_ADMISSION']
assert GAME_ADMISSION in ('0','unset') and 'WBD_H3276_GAME_TCP_ADMISSION' not in os.environ
MIDDLE_ADMISSION=os.environ['TRIAL_MIDDLE_ADMISSION']
assert MIDDLE_ADMISSION=='unset' and 'WBD_H3271_MIDDLE_ADMISSION' not in os.environ and 'WBD_H3271_MIDDLE_WITNESS_PORT' not in os.environ
ECHO=os.environ["TRIAL_ECHO_ARM"]
assert ECHO=="unset" and RESERVE=="default" and ALL_SHARED=="default" and CHECKSUM_RX==CHECKSUM_INNER=="default"
assert "WBD_H3247_ECHO_READY" not in os.environ
assert "WBD_M0_ACK_PROBE" not in os.environ and "WBD_M0_ACK_PROBE_PORT" not in os.environ
assert app.TCP_RATE==0 and "WBD_M0_NATIVE_PACE_MBPS" not in os.environ and "WBD_M0_BBR1_INITIAL_600M" not in os.environ
assert "WBD_H3227_UPLINK_WIRE_MBIT" not in os.environ and "WBD_H3225_UPLINK_WIRE_MBIT" not in os.environ and "WBD_H3220_UPLINK_WIRE_MBIT" not in os.environ
assert "WBD_H3221_SPARSE_UDP_ADMISSION" not in os.environ, "default sparse witness must use truly unset environment"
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



# Same ordinary transaction for each bulk direction; all processes share checked
# CLOCK_MONOTONIC offsets on this same Linux runner. 2s and 5s are observation
# cutoffs, never cancellation points. Actual deadline 8s, bounded 17 outstanding.
SHORT_PORT=16440
SHORT_COUNT=80
SHORT_DEADLINE_S=8.0
SHORT_REQ=128
SHORT_RESP=4096

def short_payload(i,tag,n):
    ident=i.to_bytes(4,"big")
    block=hashlib.sha256(ident+tag).digest()
    return ident+(block*((n-4+31)//32))[:n-4]

def short_recv(s,n,deadline,row,key,stamp):
    out=bytearray()
    while len(out)<n:
        s.settimeout(max(.0001,deadline-time.monotonic()))
        b=s.recv(n-len(out))
        if not b: raise EOFError("early_eof")
        if not out:row[key+"_first"]=stamp()
        out.extend(b)
        row[key+"_bytes"]=len(out)
        if key=="request" and len(out)>=4:
            row["id"]=int.from_bytes(out[:4],"big")
    row[key+"_complete"]=stamp()
    return bytes(out)

def short_eof(s,deadline):
    s.settimeout(max(.0001,deadline-time.monotonic()))
    if s.recv(1):raise ValueError("trailing_bytes")

def short_peer(role,gate):
    gate=Path(gate)
    req,resp=SHORT_REQ,SHORT_RESP
    records=[];threads=[];lock=threading.Lock();active=0;peak=0
    def run(fn,*args):
        nonlocal active,peak
        with lock:
            active+=1;peak=max(peak,active)
            assert active<=(17 if role=='client' else SHORT_COUNT),(role,active)
        def worker():
            nonlocal active
            try:fn(*args)
            finally:
                with lock:active-=1
        t=threading.Thread(target=worker);t.start();threads.append(t)
    def waitgate():
        timeout=time.monotonic()+80
        while not gate.exists():
            if time.monotonic()>timeout:raise TimeoutError("short gate")
            time.sleep(.01)
        return int(gate.read_text())
    def stamp():return (time.monotonic_ns()-start_ns)/1e6
    if role=="origin":
        def serve(s,accepted):
            row={"id":None,"status":"incomplete","stage":"request","accept":accepted}
            with s:
                end=min(start+SECONDS+SHORT_DEADLINE_S+1,time.monotonic()+SHORT_DEADLINE_S+1)
                try:
                    b=short_recv(s,req,end,row,"request",stamp)
                    i=row["id"]
                    if not 0<=i<SHORT_COUNT or b!=short_payload(i,b"request",req):raise ValueError("request_mismatch")
                    row["request_exact"]=True
                    row["stage"]="request_fin";short_eof(s,end);row["request_fin"]=stamp()
                    row["stage"]="response_write";s.settimeout(max(.0001,end-time.monotonic()))
                    s.sendall(short_payload(i,b"response",resp));row["response_written"]=stamp()
                    row["stage"]="response_fin";s.shutdown(socket.SHUT_WR);row["response_fin"]=stamp()
                    row["status"]="sent"
                except Exception as e:row["status"]=type(e).__name__;row["detail"]=str(e)
            row["end"]=stamp();records.append(row)
        with socket.socket(socket.AF_INET,socket.SOCK_STREAM) as listener:
            listener.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)
            listener.bind((app.HOST,SHORT_PORT));listener.listen(128);listener.settimeout(.2)
            print("SHORT_READY",flush=True);start_ns=waitgate();start=start_ns/1e9
            while time.monotonic()<start+SECONDS+SHORT_DEADLINE_S+1:
                try:s,_=listener.accept()
                except socket.timeout:continue
                run(serve,s,stamp())
    else:
        def transact(i,planned):
            end=planned+SHORT_DEADLINE_S
            row={"id":i,"scheduled":(planned-start)*1e3,"begin":stamp(),"status":"incomplete","stage":"connect"}
            row["schedule_late_ms"]=max(0,row["begin"]-row["scheduled"])
            try:
                with socket.socket(socket.AF_INET,socket.SOCK_STREAM) as s:
                    s.setsockopt(socket.IPPROTO_TCP,socket.TCP_NODELAY,1)
                    s.settimeout(max(.0001,end-time.monotonic()))
                    s.connect((app.HOST,SHORT_PORT));row["connected"]=stamp();row["client_local_port"]=s.getsockname()[1]
                    row["stage"]="send";s.settimeout(max(.0001,end-time.monotonic()))
                    s.sendall(short_payload(i,b"request",req));row["request_written"]=stamp()
                    s.shutdown(socket.SHUT_WR);row["request_fin"]=stamp()
                    row["stage"]="response"
                    if short_recv(s,resp,end,row,"response",stamp)!=short_payload(i,b"response",resp):raise ValueError("response_mismatch")
                    row["response_exact"]=True;row["stage"]="response_fin"
                    short_eof(s,end);row["response_fin"]=stamp();row["status"]="ok"
            except Exception as e:row["status"]=type(e).__name__;row["detail"]=str(e)
            row["end"]=stamp();row["scheduled_to_end_ms"]=row["end"]-row["scheduled"];records.append(row)
        print("SHORT_READY",flush=True);start_ns=waitgate();start=start_ns/1e9
        for i in range(SHORT_COUNT):
            planned=start+.25+i*.5
            time.sleep(max(0,planned-time.monotonic()))
            run(transact,i,planned)
    for t in threads:t.join()
    print(json.dumps({"records":records,"req_bytes":req,"resp_bytes":resp,"native_gate_ns":start_ns,
                      "timens_offsets":Path("/proc/self/timens_offsets").read_text(),
                      "time_ns":os.readlink("/proc/self/ns/time"),"max_active":peak}),flush=True)

def short_result(origin,client,gate_ns):
    a,b=app.read(origin.fixture_log),app.read(client.fixture_log)
    assert a["native_gate_ns"]==b["native_gate_ns"]==gate_ns
    assert a["timens_offsets"]==b["timens_offsets"]==Path("/proc/self/timens_offsets").read_text()
    assert a["time_ns"]==b["time_ns"]==os.readlink("/proc/self/ns/time")
    rows=b["records"];assert sorted(r["id"] for r in rows)==list(range(SHORT_COUNT))
    assert all(r["status"]!="ValueError" for r in rows+a["records"]),(a,b)
    origins={r["id"]:r for r in a["records"] if r["id"] is not None}
    assert len(origins)==sum(r["id"] is not None for r in a["records"])
    assert all(0<=i<SHORT_COUNT for i in origins)
    good=[r for r in rows if r["status"]=="ok"]
    sent=[i for i,r in origins.items() if r["status"]=="sent" and r.get("request_exact")]
    assert all(r.get("response_exact") and r["id"] in sent for r in good),(a,b)
    def pct(vals):
        vals=sorted(vals)
        if not vals:return None
        return {"n":len(vals),**{str(q):vals[max(0,(len(vals)*q+99)//100-1)] for q in (50,95,99,100)}}
    errors={}
    for r in rows:
        if r["status"]!="ok":
            k=r["stage"]+":"+r["status"];errors[k]=errors.get(k,0)+1
    events={"client_connect":"connected","client_request_written":"request_written",
            "client_request_fin":"request_fin","client_response_first":"response_first",
            "client_response_complete":"response_complete","client_response_fin":"response_fin"}
    server_events={"origin_accept":"accept","origin_request_first":"request_first",
                   "origin_request_complete":"request_complete","origin_request_fin":"request_fin",
                   "origin_response_written":"response_written","origin_response_fin":"response_fin"}
    stages={}
    for name,key in {**events,**server_events}.items():
        vals=[]
        for r in rows:
            src=r if name.startswith("client_") else origins.get(r["id"],{})
            if key in src:vals.append(src[key]-r["scheduled"])
        stages[name]={"all":len(vals),"within2":sum(x<=2000 for x in vals),
                      "within5":sum(x<=5000 for x in vals),"within8":sum(x<=8000 for x in vals),
                      "latency_ms":pct(vals)}
    intervals={}
    for name,src1,k1,src2,k2 in [
        ("connect","client","begin","client","connected"),
        ("request_transfer","client","request_written","origin","request_complete"),
        ("origin_wait_request_fin","origin","request_complete","origin","request_fin"),
        ("origin_response_write","origin","request_fin","origin","response_written"),
        ("response_first_delivery","origin","response_written","client","response_first"),
        ("response_complete_delivery","origin","response_written","client","response_complete"),
        ("client_wait_response_fin","client","response_complete","client","response_fin")]:
        vals=[]
        for r in rows:
            m={"client":r,"origin":origins.get(r["id"],{})}
            if k1 in m[src1] and k2 in m[src2]:vals.append(m[src2][k2]-m[src1][k1])
        intervals[name]=pct(vals)
    return dict(attempts=len(rows),success=len(good),success2=sum(r["scheduled_to_end_ms"]<=2000 for r in good),
                success5=sum(r["scheduled_to_end_ms"]<=5000 for r in good),server_sent=len(sent),
                failures=errors,origin_unidentified=sum(r["id"] is None for r in a["records"]),
                origin_errors={k:sum(r["status"]==k for r in a["records"]) for k in set(r["status"] for r in a["records"])},
                success_scheduled_ms=pct([r["scheduled_to_end_ms"] for r in good]),stages=stages,intervals=intervals,
                schedule_late_ms=pct([r["schedule_late_ms"] for r in rows]),max_active=[b["max_active"],a["max_active"]],
                clock={"timens_offsets":a["timens_offsets"],"time_ns":a["time_ns"],"gate_ns":gate_ns},
                req_bytes=b["req_bytes"],resp_bytes=b["resp_bytes"])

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
    env=["env","-u","WBD_H3276_GAME_TCP_ADMISSION","-u","WBD_H3271_MIDDLE_ADMISSION","-u","WBD_H3271_MIDDLE_WITNESS_PORT","-u","WBD_H3247_ECHO_READY","-u","WBD_M0_ACK_PROBE","-u","WBD_M0_ACK_PROBE_PORT","-u","WBD_H3221_SPARSE_UDP_ADMISSION","-u","WBD_FEC_MAX_PIPELINE","-u","WBD_H3154","-u","WBD_H3182_CHECKSUM","-u","WBD_H3188_ELASTIC_RESERVE","-u","WBD_H3206_ELASTIC_ALL_SHARED","-u","WBD_H3206_CHECKSUM_RX","-u","WBD_H3206_CHECKSUM_INNER","LD_LIBRARY_PATH="+str(ROOT),"WBD_H3185_HP_CORE=0","WBD_H3196_KICK_PROFILE=0","WBD_H3207_A4_CLIENT="+CLIENT_A4]
    if CHECKSUM!="default":env.append("WBD_H3182_CHECKSUM="+CHECKSUM)
    if RESERVE!="default":env.append("WBD_H3188_ELASTIC_RESERVE="+RESERVE)
    server_env=env+["WBD_H3171_ACK_PARALLEL=0","WBD_H3174_SHARDS=0","WBD_H3171_BUDGET=0","WBD_H3179_MAILBOX_BATCH=0","WBD_H3179_ALL_MIDDLE=0","WBD_H3180_FLOW_FAIR=0","WBD_H3178_M4_TOKEN=0","WBD_H3182_DRIVER_PROFILE=0","WBD_H3183_FEC_HELPER=0","WBD_H3186_SETTLE_REUSE=0","WBD_H3187_CHILD_M4=0","WBD_H3190_WIDE_OFF=0","WBD_H3193_WIDE_FIXED6=0","WBD_H3197_M4_WORKER=0"]
    if MIDDLE_ADMISSION=="0":server_env+=["WBD_H3271_MIDDLE_ADMISSION=0"]
    if variant!="default":server_env.append("WBD_H3154="+variant)
    s=start(h.S,"server.log","taskset","-c",",".join(map(str,cores)),*server_env,
            ROOT/"wbd-v4-server","--raw-interface","wan0","--local-ip","10.248.82.2","--local-port","443",
            "--tun-name","wbds0","--tun-ipv4","10.66.0.1/24","--users-file",certs/"users.json",
            "--lease-pool","10.66.0.128/25","--tls-cert",certs/"cert.pem","--tls-key",certs/"key.pem",*common)
    wait(s,"V4_PUBLIC_GAME_MULTI_SERVER_READY role=server port=443" if GAME else "V4_PUBLIC_MULTI_SERVER_READY role=server port=443")
    c=start(h.C,"client.log","taskset","-c",",".join(str(i) for i in MASK if i not in cores),*(env+(["WBD_H3276_GAME_TCP_ADMISSION=0"] if GAME_ADMISSION=="0" else [])),
            ROOT/"wbd-v4-client","--raw-interface","wan0","--local-ip","10.248.81.2","--local-port",str(44100+idx*16),
            "--peer-ip","10.248.82.2","--peer-port","443","--tun-name","wbdc0","--username","bench",
            "--password","DUAL-TCP-FIXTURE","--auto-ip","--installation-id-file",certs/f"install-{idx}","--rotation-interval",ROTATION,*common,"--client-priority","normal","--packet-scheduler",SCHED)
    wait(c,"V4_ORIGINAL_GO_GAME_NATIVE_READY role=client" if GAME else "V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client")
    wait(s,"WBD_DUAL_RUST_TCP_OWNER_START")
    actual_env={};middle_actual_env={};game_env={}
    for role,proc in (("client",c),("server",s)):
        entries=Path(f"/proc/{proc.pid}/environ").read_bytes().split(b"\x00")
        actual_env[role]=[x.decode() for x in entries if x.startswith(b"WBD_H3247_ECHO_READY=")]
        expected=["WBD_H3247_ECHO_READY=0"] if role=="client" and ECHO=="0" else []
        assert actual_env[role]==expected,(role,actual_env[role],expected)
        assert not any(x.startswith((b"WBD_M0_ACK_PROBE=",b"WBD_M0_ACK_PROBE_PORT=")) for x in entries)
        middle_actual_env[role]=sorted(x.decode() for x in entries if x.startswith((b"WBD_H3271_MIDDLE_ADMISSION=",b"WBD_H3271_MIDDLE_WITNESS_PORT=")))
        assert middle_actual_env[role]==[]
        game_env[role]=[x.decode() for x in entries if x.startswith(b"WBD_H3276_GAME_TCP_ADMISSION=")]
        assert game_env[role]==(["WBD_H3276_GAME_TCP_ADMISSION=0"] if role=="client" and GAME_ADMISSION=="0" else []),game_env
        assert not any(x.startswith((b"WBD_H3188_ELASTIC_RESERVE=",b"WBD_H3206_ELASTIC_ALL_SHARED=")) for x in entries)
    (d/"echo-native-env.json").write_text(json.dumps(actual_env))
    (d/"middle-native-env.json").write_text(json.dumps(middle_actual_env))
    (d/"game-admission-env.json").write_text(json.dumps(game_env))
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
    short_origin=start(h.T,"short-origin.log",sys.executable,"-u",SELF,"short","origin",gate)
    wait(short_origin,"SHORT_READY")
    short_client=start(h.C,"short-client.log",sys.executable,"-u",SELF,"short","client",gate)
    wait(short_client,"SHORT_READY")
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
        row['short_tcp']=short_result(next(p for p in procs if p.fixture_log.name=='short-origin.log'),next(p for p in procs if p.fixture_log.name=='short-client.log'),gate_ns)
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
        raw_bins=rx.get("sample_oneway_by_local_s",[])
        assert len(raw_bins)==SECONDS and any(raw_bins),"actual UDP latency samples missing"
        def pcts(v):
            v=sorted(v)
            return {"n":len(v),**{f"p{p}":v[max(0,(p*len(v)+99)//100-1)] if v else None for p in (50,95,99)}}
        row["udp_latency_by_second"]=[pcts(v) for v in raw_bins]
        row["udp_latency_all"]=pcts([n for v in raw_bins for n in v])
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
        row["game_admission_env"]=json.loads((d/"game-admission-env.json").read_text());row["game_admission"]={};row["elastic_reserve"]={};row["a4"]={};row["queue"]={};row["uplink_priority_witness"]={};row["sparse_admission_witness"]={};row["echo_ready_witness"]={};row["echo_optin"]=ECHO;row["echo_native_env"]=json.loads((d/"echo-native-env.json").read_text());row["middle_admission"]=MIDDLE_ADMISSION;row["middle_native_env"]=json.loads((d/"middle-native-env.json").read_text());row["middle_admission_witness"]={};row["middle_short_witness"]={}
        for proc,role in ((c,"client"),(s,"server")):
            log=proc.fixture_log.read_text(errors="replace")
            game_lines=[l for l in log.splitlines() if "H3276_GAME_TCP_ADMISSION_" in l]
            row["game_admission"][role]=game_lines
            if role=="client" and GAME_ADMISSION=="unset" and MODE=="game4-fec":
                assert len(game_lines)==3 and any("START carrier=game role=client margin=8 represented=8 min_class=32" in l for l in game_lines),(role,game_lines)
                for klass in ("Middle","Local"):
                    stop=next(l for l in game_lines if "STOP class="+klass+" " in l)
                    assert "invariant_errors=0" in stop and "consistent=true" in stop,stop
            else:assert not game_lines,(role,game_lines)
            a3271=[l for l in log.splitlines() if "H3271_MIDDLE_ADMISSION_" in l]
            w3271=[l for l in log.splitlines() if "H3271_MIDDLE_WITNESS_" in l]
            assert "H3271_MIDDLE_ADMISSION_EXCLUDED" not in log,role
            row["middle_admission_witness"][role]=a3271;row["middle_short_witness"][role]=w3271
            assert not w3271,(role,w3271)
            if not GAME and role=="server" and MIDDLE_ADMISSION=="unset":
                assert len(a3271)==2 and any("H3271_MIDDLE_ADMISSION_START" in l for l in a3271)
                assert any("H3271_MIDDLE_ADMISSION_STOP" in l and "consistent=true" in l and "invariant_errors=0" in l for l in a3271)
            else:assert not a3271,(role,a3271)
            echo_lines=[l for l in log.splitlines() if "H3247_ECHO_READY_" in l]
            row["echo_ready_witness"][role]=echo_lines
            if not GAME and ECHO=="unset" and role=="client":
                assert any("H3247_ECHO_READY_START carrier=normal role="+role in l for l in echo_lines),role
                assert any("H3247_ECHO_READY_STOP" in l and "consistent=true" in l for l in echo_lines),role
                assert not any("EXCLUDED" in l for l in echo_lines),role
            else:assert not echo_lines,role
            assert "H3227_RELAY_STOP" not in log and "H3225_UPLINK_RELAY_STOP" not in log and "H3220_UPLINK_WIRE_BUDGET_STOP" not in log
            assert "V4_PUBLIC_SHARED_TUN_STOP" in log and "reader_joined=1" in log
            if GAME:
                assert f"V4_PUBLIC_GAME_FEC_APPLIED role={role} lanes={MODE[4]} mode="+("fixed profile=6" if MODE.endswith("-fec") else "off profile=0") in log,role
            elif MODE=="fixed":assert any(all(k in l for k in ("mode=fixed","profile=6","applied=1","pending=false")) for l in log.splitlines()),role
            elif MODE=="auto":assert "mode=auto" in log or "fec-auto" in log,role
            else:assert "mode=off" in log or "mode=normal" in log or "mode=fec-off" in log,role
            row["middle"][role]=app.tcp_last(log,role)
            assert not row["middle"][role] and "WBD_M0_TCP_INFO " not in log and "WBD_M0_TCP_PROBE_COST" not in log,role
            row["elastic_reserve"][role]=[l for l in log.splitlines() if "H3188_ELASTIC_RESERVE " in l]
            row["sparse_admission_witness"][role]=[l for l in log.splitlines() if "H3221_SPARSE_UDP_ADMISSION_" in l]
            if not GAME and role=="client":
                assert any("H3221_SPARSE_UDP_ADMISSION_START carrier=normal role=client" in l for l in row["sparse_admission_witness"][role])
                assert any("STOP" in l and "map_consistent=true" in l and "invariant_errors=0" in l for l in row["sparse_admission_witness"][role])
            else:assert not row["sparse_admission_witness"][role],role
            row["uplink_priority_witness"][role]=[l for l in log.splitlines() if "H3218_UPLINK_SHARED_PRIORITY_" in l]
            if os.environ.get("WBD_H3218_UPLINK_PRIORITY")=="1" and role=="client":
                assert any("START" in l for l in row["uplink_priority_witness"][role]) and any("STOP" in l for l in row["uplink_priority_witness"][role]),role
            else:assert not row["uplink_priority_witness"][role],role
            expected_reserve=32 if MODE=="game4-fec" and role=="client" else 0
            if expected_reserve:
                assert any(f"extra={expected_reserve} " in l for l in row["elastic_reserve"][role]),(role,expected_reserve)
            else:assert not row["elastic_reserve"][role],role
            row.setdefault("work_credit",{})[role]=[]
            work=re.findall(r'WBD_M0_WORK_CREDIT_STOP capacity=(\d+) peak=(\d+) admitted=(\[[^\]]+\]) served=(\[[^\]]+\]) refused=(\[[^\]]+\]) udp_evicted=(\d+) pending=(\d+) work=(\[[^\]]+\])',log)
            classes=["Middle","Local","Elastic"]
            for c0,peak,admit,served,refused,evicted,pending,workdone in work:
                row["work_credit"][role].append(dict(capacity=int(c0),peak=int(peak),admitted=dict(zip(classes,json.loads(admit))),served=dict(zip(classes,json.loads(served))),refused=dict(zip(classes,json.loads(refused))),udp_evicted=int(evicted),pending=int(pending),work=json.loads(workdone)))
            assert len(row["work_credit"][role])==1 and row["work_credit"][role][0]["capacity"]==128+expected_reserve,(role,row["work_credit"][role])
            if MODE=="game4-fec":assert 0<=log.find("WBD_GAME_FEC_PIPELINE_START")<log.find("M0_PLAN029_NATIVE_INBOX_BOUND")
            else:assert "WBD_GAME_FEC_PIPELINE_START" not in log
            row.setdefault("game_fec",{})[role]=[l for l in log.splitlines() if "V4_PUBLIC_GAME_FEC_COUNTERS" in l]
            assert len(row["game_fec"][role])==(1 if MODE=="game4-fec" else 0),role
            row["queue"][role]=[l for l in log.splitlines() if any(k in l for k in ("WORK_MAILBOX","WORK_SOURCE_STOP","WORK_CREDIT_STOP","SHARED_TUN_STOP","TCP_INGRESS","TUN_INGRESS","TUN_READER","FEC_RECOVERY","FIXED_REPAIR_STOP","M0_TCP_PUBLISH"))]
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
    assert len(MASK)>=SERVER_CORES+(1 if SERVER_CORES==3 else 2) and SERVER_CORES in (1,2,3,4) and N in (0,8) and GE in (0,5,20)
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
                assert N in (0,8) and GE in (0,5,20) and requested in ("default","base","A")
                order=requested.split(",")
            rows=[measure(i,v,d) for i,v in enumerate(order)]
            h.save(h.O/"summary.json",dict(source=m["source_sha"],arch=m["architecture"],rows=rows))
            assert all(r["ok"] for r in rows)
    finally:
        for n in reversed(h.N):subprocess.run(["ip","netns","del",n],check=False)
if __name__=="__main__":
    if len(sys.argv)==1:main()
    elif sys.argv[1]=="short":short_peer(sys.argv[2],sys.argv[3])
    elif sys.argv[1]=="ping":ping_gate(sys.argv[2])
    elif sys.argv[1]=="udp-bulk":udp_distinct(sys.argv[2],DIRECTION,*sys.argv[3:])
    elif sys.argv[1]=="udp":app.udp_peer(sys.argv[2],DIRECTION,*sys.argv[3:])
    else:
        app.PORT=int(sys.argv[3])
        app.peer(sys.argv[2],DIRECTION)
