#!/usr/bin/env python3
"""One ARM client / ARM routed impairment VM / ARM server, matched sustained finite application across three hosts.
Reuse H2228 real two L2 networks and the existing H2442 preset HTTP control.
"""
import hashlib,http.client,http.server,json,os,pathlib,re,signal,subprocess,sys,time,statistics
import m0_h2228_three_runner_relay as h
import m0_h2442_server as fixture

ROOT=pathlib.Path.cwd()
OUT=ROOT/"h2228-out";OUT.mkdir(exist_ok=True)
N=h.NODE;ORIGIN=fixture.ORIGIN
# One same-three-VM AB, independent loss/profile.
ARM=os.environ["WBD_M0_WEAK_ARM"]
LOSS=float(os.environ["WBD_M0_WEAK_LOSS"])
NET=os.environ.get("WBD_M0_WEAK_NET","internet")
assert NET in ("internet","ge-fixed","ge-forward","iid-fixed","iid-jitter","iid-forward","iid-reverse","iid-ordered","ge-heavy","ge-severe","iid-heavy")
OPT240_ARMS=("OPT240","OPTREV240")
N240_ARMS=("N240","NREV240")
N240_JITTER={"ge-fixed":(0,0),"internet":(15,10),"ge-heavy":(40,30),"ge-severe":(80,60),"iid-heavy":(40,30)}
if ARM in N240_ARMS:assert NET in N240_JITTER and LOSS in (3.,5.,10.)
if ARM in OPT240_ARMS:assert (NET=="internet" and LOSS in (1.,3.)) or (NET=="ge-heavy" and LOSS in (3.,5.))
PAWS_ARMS=("PAWS120","PAWSREV120")
BBR_RETEST_ARMS=("ZBBR120","ZBBRREV120",*N240_ARMS,*OPT240_ARMS)
PAWS_FIX_ARMS=("PAWSFIX120","PAWSFIXREV120",*BBR_RETEST_ARMS)
ACK120_ARMS=("ACK120","ACKREV120","ACKDIAG120",*PAWS_ARMS,*PAWS_FIX_ARMS)
LINUX_SACK_ARMS=("LSACK","LSACKREV","LSACKDIAG",*ACK120_ARMS)
SACK_ARMS=("SACK","SACKDIAG","SACKZERO",*LINUX_SACK_ARMS)
SACK_LEGS=("R","S","F1","X","L","Q","P","Z","N","Y")
assert ARM in ("MERGE","MERGE2","MERGE3","B","C","D","ABC","E","F","G","H","I","J","ABK","M","TRACE","V3","BACKLOG120",*SACK_ARMS) and LOSS in ((3.,5.,10.) if ARM in N240_ARMS else (0.,1.,3.,5.))
ORDER={"MERGE":("PRE","MERGED","POST"),"MERGE2":("MERGED","POST","PRE"),"MERGE3":("POST","PRE","MERGED"),"ABC":("A","B","C"),"ABK":("A","B","K"),"M":("A","B"),"TRACE":("A","T","U"),"V3":("A","V","W"),"SACK":("A","R","S","F1","X"),"SACKDIAG":("A","R","S","F1","X"),"SACKZERO":("A","R","F1"),"LSACK":("A","R","L"),"LSACKREV":("A","L","R"),"LSACKDIAG":("A","R","L"),"ACK120":("A","L","Q"),"ACKREV120":("A","Q","L"),"ACKDIAG120":("A","L","Q"),"BACKLOG120":("A","A0"),"PAWS120":("A","P","Q"),"PAWSREV120":("A","Q","P"),"PAWSFIX120":("A","Q","Z"),"PAWSFIXREV120":("A","Z","Q"),"ZBBR120":("A","Z","N","Y"),"ZBBRREV120":("A","Y","N","Z"),"N240":("A","N"),"NREV240":("N","A"),"OPT240":("A","N"),"OPTREV240":("N","A")}.get(ARM,("A",ARM))
DURATION=240 if ARM in (*N240_ARMS,*OPT240_ARMS) else 120 if ARM in (*ACK120_ARMS,"BACKLOG120") else 180 if ARM in ("MERGE","MERGE2","MERGE3","ABC","E","F","G","H","I","J","ABK","M","TRACE","V3",*SACK_ARMS) else 60
CASES=tuple(range(len(ORDER)))
PROFILES={"PRE":"H2590 pre-WinXDP default","MERGED":"exact WinXDP merge default","POST":"H2592 post-merge continuity default","A":"frozen-linux-kernel-bbr-splice","A0":"same-splice-client-backlog-ack-defer-off",
    "B":"H2537-service-epoch-reference-bbr1-unseeded",
    "C":"H2545-service-epoch-bbr1-seed600M",
    "D":"H2546-service-epoch-bbr3-seed600M",
    "E":"H2524-fresh-arrival-drs-before-service-epoch",
    "F":"H2523-receive-rtt-before-fresh-arrival-drs",
    "G":"pre-producer-dry-feedback-relay-credit-on",
    "H":"pre-adjacent-relay-credit",
    "I":"pre-actual-M4-clock-native-admission",
    "J":"pre-native-admission-linux-parity",
    "K":"H2537-same-binary-server-rack-keep-window",
    "T":"current-BBR1-RACK-order-fixed-trace-off",
    "U":"current-BBR1-RACK-order-fixed-trace-on",
    "V":"BBRv3-before-prefix-clamp-RACK-fixed",
    "W":"BBRv3-after-prefix-clamp-RACK-fixed",
    "R":"current-BBR1-compress-on-recent",
    "S":"current-BBR1-compress-off-recent",
    "F1":"current-BBR1-compress-on-rotate",
    "X":"current-BBR1-compress-off-rotate","L":"linux-v7-SACK-flush-before-promotion","Q":"linux-SACK-no-reregister-tail-timer","P":"same-Q-reverse-jitter-zero","Z":"Q-linux-paws-disordered-ack-exception","N":"Z-bbr1-seed600M","Y":"Z-bbr3-unseeded"}
PRODUCT_SOURCE={"PRE":"1c207414ad859dc05c4d481e1570171f34861176","MERGED":"61347383504b1b4d1e6d868dabbce166f01980c0","POST":"f3cbdccc9b66d3df109d0374fa2be85946b873ea","B":"172fca30ceb2ed9b0840465d5d24ab7b009bc13d",
    "C":"a8a8358f65f90d40e7f7e61593e7333a21f1fb92",
    "D":"cdd60c2d554a469db1dcb19351e88ebe4d65239b",
    "E":"db760553eaf5b20e01d1c9c6452ab45281cc3812",
    "F":"a99be828cc4011eb6c9a9d6088503346ce83227d",
    "G":"e0c01aab726e4cb96ff60b5a8e7a2e1d285474c1",
    "H":"bd36c2e19244a3fd6646c44342740a8a73f2f8e6",
    "I":"9ede62e1aa3e2a1396c73d899f78e21db1db4920",
    "J":"65aae40cdbd99c0a9957518db1748ad533181bdc",
    "K":"172fca30ceb2ed9b0840465d5d24ab7b009bc13d",
    "T":os.environ["GITHUB_SHA"],"U":os.environ["GITHUB_SHA"],
    "V":"1c457813f843a3b05c13eb38eeea454d3bcca755","W":os.environ["GITHUB_SHA"],
    **{k:(os.environ["GITHUB_SHA"] if ARM in LINUX_SACK_ARMS else "04d9474eddb7921049df5bc03ed4ec7e2fdae0c6") for k in SACK_LEGS}}
BASELINE_SOURCE="26b11e2da236e909b73f461964c52d5a86d42dca"
if ARM in N240_ARMS:PRODUCT_SOURCE["N"]="b6331f83d7a6949d15b280d6c40eeb242858f71a"
if ARM in OPT240_ARMS:PRODUCT_SOURCE["N"]="3e7df9a7c3382a82363242f96311ec4e187c423f"
SOURCES={k:(BASELINE_SOURCE if k in ("A","A0") else PRODUCT_SOURCE[k]) for k in ORDER}
def dual(i):return i>=0 and ORDER[i] not in ("A","A0")
def splice(i):return i>=0 and ORDER[i] in ("A","A0")
def loss_for(i):return LOSS
def cc_for(i):return "bbr"
def rust_cc(i):return ("bbr" if ORDER[i] in ("D","V","W","Y") else "bbr1") if dual(i) else None
def ack_for(k):return "2"
def profile(i,k):return PROFILES[k]
def compress(k):return None if k in ("A","A0") else ("0" if k in ("S","X") else "1")
def rotate(k):return k in ("F1","X")
def sack_sampling_enabled(k):return ARM in ("SACKDIAG","SACKZERO","LSACKDIAG","ACKDIAG120") and k in SACK_LEGS
def offer(i):return None
def target_bytes(i):return None
def profile_env(k,server):
    if ARM in ("MERGE","MERGE2","MERGE3"):
        # Actual defaults on all three source versions, no experiment override.
        return ["WBD_M0_TRACE_RETRANS=0"]
    if k in ("A","A0"):return []
    if ARM in SACK_ARMS:
        return ["WBD_M0_ACK2_LINUX="+("1" if ARM in OPT240_ARMS else "0"),"WBD_M0_MIDDLE_CC="+("bbr3" if k=="Y" else "bbr1"),"WBD_M0_BBR1_INITIAL_600M="+("1" if k=="N" else "0"),"WBD_M0_BBR3_INITIAL_600M=0","WBD_M0_TRACE_RETRANS=0","WBD_M0_NATIVE_EDT="+("train8" if ARM in OPT240_ARMS else "0"),"WBD_M0_LOCAL_READY_GROUP="+("1" if ARM in OPT240_ARMS and not server else "0"),
                "WBD_M0_SACK_COMPRESS="+("1" if server else compress(k)),
                "WBD_M0_SACK_ROTATE="+("1" if not server and rotate(k) else "0"),
                "WBD_M0_SACK_SAMPLE="+("1" if sack_sampling_enabled(k) else "0"),
                "WBD_M0_SACK_LINUX="+("1" if k in ("L","Q","P","Z","N","Y") and not server else "0"),
                "WBD_M0_SACK_NO_REREGISTER="+("1" if k in ("Q","P","Z","N","Y") and not server else "0"),
                "WBD_M0_PAWS_DISORDERED_ACK="+("1" if k in ("Z","N","Y") and server else "0")]+(["WBD_M0_NATIVE_FEEDBACK=service"] if server else [])
    cc="bbr3" if k in ("D","V","W") else "bbr1"
    seed=["WBD_M0_BBR3_INITIAL_600M=1"] if k in ("D","V","W") else (["WBD_M0_BBR1_INITIAL_600M=1"] if k=="C" else [])
    return ["WBD_M0_MIDDLE_CC="+cc]+(["WBD_M0_TRACE_RETRANS="+("1" if k=="U" else "0"),"WBD_M0_NATIVE_EDT=0","WBD_M0_LOCAL_READY_GROUP=0"] if ARM in ("TRACE","V3") else [])+(["WBD_M0_RACK_KEEP_WINDOW="+("1" if k=="K" and server else "0")] if ARM=="ABK" else [])+(["WBD_M0_LINUX_PARITY=1"] if k in ("I","J") else [])+seed+(["WBD_M0_NATIVE_FEEDBACK=service"] if server and k not in ("E","F","G","H","I","J") else [])
def app_args(i,role):
    return [sys.executable,str(ROOT/"tools"/("m0_dual_tcp_240_app.py" if DURATION==240 else "m0_dual_tcp_long_app.py" if DURATION in (120,180) else "m0_dual_tcp_weak_history_60_app.py")),role,
            str(PORT if i>=0 else 5202),TARGET if i>=0 else "10.248.82.2",str(DURATION)]
def set_cc(ns,i):
    cc=cc_for(i)
    h.ns(ns,"sysctl","-qw","net.ipv4.tcp_congestion_control="+cc)
    assert h.ns(ns,"sysctl","-n","net.ipv4.tcp_congestion_control").stdout.strip()==cc
TARGET="192.0.2.2"
PORT=5400
PEERS=ROOT/"h2228-peer"
PROCS={}
CURRENT=None
FOLDER=None
TICK=os.sysconf("SC_CLK_TCK")
def load(p):return json.loads(p.read_text())
def save(p,d):h.save(p,d)
def peer(role):return load(PEERS/(role+".json"))
def bundle(k):return ROOT/"bundles"/({"PRE":"A","MERGED":"B","POST":"C"}[k] if ARM in ("MERGE","MERGE2","MERGE3") else k if ARM=="ABC" else ({"A":"A","V":"B","W":"C"}[k] if ARM=="V3" else ("A" if k in ("A","A0") else "B")))
def manifests():
    rows={}
    for k,source in SOURCES.items():
        b=bundle(k);m=load(b/"manifest.json")
        assert m["source_sha"]==source and m["architecture"]=="aarch64" and m["rust"]=="1.85.1"
        for name in ("wbd-v4-client","wbd-v4-server","libwbd_engine.so"):
            assert hashlib.sha256((b/name).read_bytes()).hexdigest()==m["sha256"][name]
        rows[k]={"manifest":m,"manifest_sha256":hashlib.sha256((b/"manifest.json").read_bytes()).hexdigest()}
    assert len({v["manifest_sha256"] for v in rows.values()})==len(set(SOURCES.values()))
    if ARM=="ABK":assert rows["B"]==rows["K"]
    if ARM=="TRACE":assert rows["T"]==rows["U"]
    if ARM in SACK_ARMS:
        rust=[k for k in ORDER if k not in ("A","A0")]
        assert all(rows[k]==rows[rust[0]] for k in rust)
    if ARM in N240_ARMS:
        assert rows["A"]["manifest_sha256"]=="a15c4ecebe8afff2302c845f355efef1af71a7392cc904822feceb3cb6f4459f"
        assert rows["N"]["manifest_sha256"]=="ad76c46060432943352a6faa763e432517755abb1f158323f7b19ee4c71a5621"
    save(OUT/"builds.json",rows)
    return rows
def spawn(key,ns,log,*args):
    with log.open("w") as f:
        p=subprocess.Popen(["ip","netns","exec",ns,*map(str,args)],stdout=f,stderr=subprocess.STDOUT,start_new_session=True)
    PROCS[key]=p
    return p
def stop(key):
    p=PROCS.pop(key,None)
    if p is None:return None
    if p.poll() is None:
        p.send_signal(signal.SIGTERM)
        try:p.wait(20)
        except subprocess.TimeoutExpired:p.kill();p.wait(5)
    return p.returncode
def waitmark(p,log,mark,timeout=65):
    until=time.monotonic()+timeout
    while mark not in log.read_text(errors="replace"):
        if p.poll() is not None or time.monotonic()>until:
            raise RuntimeError("not ready "+mark+" "+log.read_text(errors="replace")[-1500:])
        time.sleep(.2)
def proc_stats(pid):
    a=pathlib.Path("/proc",str(pid),"stat").read_text().rsplit(")",1)[1].split()
    b=pathlib.Path("/proc",str(pid),"status").read_text().splitlines()
    return {"user_ticks":int(a[11]),"system_ticks":int(a[12]),"rss_kib":int(next(x for x in b if x.startswith("VmRSS:")).split()[1]),"hwm_kib":int(next(x for x in b if x.startswith("VmHWM:")).split()[1])}
def direct(role):
    required=("client","server") if role=="relay" else ("relay",)
    targets={r:peer(r)["tail_ip"] for r in required}
    ts=json.loads(h.cmd("tailscale","status","--json").stdout)
    rows={}
    for r,ip in targets.items():
        p=next((x for x in (ts.get("Peer") or {}).values() if ip in x.get("TailscaleIPs",[])),{})
        rows[r]={k:p.get(k) for k in ("CurAddr","Relay","PeerRelay","Active","RxBytes","TxBytes")}
        rows[r]["direct"]=bool(p.get("CurAddr") and not p.get("PeerRelay"))
    return rows
def qualify_direct(role):
    # Warm the already authorized fixture peer path before measurement,
    # not during the measured application window. A cold or unreachable
    # peer still fails the existing direct-path requirement.
    until=time.monotonic()+35
    attempts=[]
    while True:
        d=direct(role)
        attempts.append({"wall_ns":time.time_ns(),"paths":d})
        if d and all(x["direct"] for x in d.values()):return attempts
        if time.monotonic()>=until:return attempts
        p=h.cmd("tailscale","ping","--c=1",peer("relay")["tail_ip"],timeout=8,allow_fail=True)
        attempts[-1]["ping_rc"]=p.returncode
        attempts[-1]["ping_output"]=p.stdout[-1200:]
        time.sleep(.5)

def watch(role):
    with (OUT/(role+"-direct.jsonl")).open("w",buffering=1) as f:
        while True:
            try:d=direct(role)
            except Exception as e:d={"error":repr(e)}
            f.write(json.dumps({"wall_ns":time.time_ns(),"peers":d})+"\n")
            time.sleep(1)
def snapshot(role):
    t=pathlib.Path("/proc/stat").read_text().splitlines()[0].split()[1:9]
    tails=h.cmd("pidof","tailscaled",allow_fail=True).stdout.strip().split()
    p=PROCS.get(role)
    return {"wall_ns":time.time_ns(),"tick_hz":TICK,"host_ticks":list(map(int,t)),
            "product":proc_stats(p.pid) if p and p.poll() is None else None,
            "tailscaled":proc_stats(int(tails[0])) if tails else None,
            "paths":direct(role),
            "wan":json.loads(h.ns(N,"ip","-s","-j","link","show","dev","wan0").stdout),
            "ss":h.ns(N,"ss","-tinm").stdout,
            "tcp_cc":h.ns(N,"sysctl","-n","net.ipv4.tcp_congestion_control").stdout.strip(),
            "linux_segments":fixture.linux_snapshot(N),
            "kernel_release":os.uname().release,
            "kernel_version":os.uname().version,
            "kernel_package":h.cmd("dpkg-query","-W","-f=${Package} ${Version} ${source:Package} ${source:Version}\\n","linux-image-"+os.uname().release,allow_fail=True).stdout,
            "kernel_config_sha256":h.cmd("sha256sum","/boot/config-"+os.uname().release,allow_fail=True).stdout,
            "tcp_sysctl":[x for x in h.ns(N,"sysctl","-a",allow_fail=True).stdout.splitlines() if x.startswith(("net.ipv4.tcp_","net.core.rmem_","net.core.wmem_","net.core.default_qdisc"))],
            "bbr_module":h.cmd("modinfo","tcp_bbr",allow_fail=True).stdout,
            "qdisc":h.ns(N,"tc","-s","-j","qdisc","show").stdout,
            "offload":h.ns(N,"ethtool","-k","wan0").stdout}
def fq_reset():
    h.ns(N,"tc","qdisc","replace","dev","wan0","root","fq")
    return fq_state()
def fq_state():
    rows=json.loads(h.ns(N,"tc","-s","-j","qdisc","show","dev","wan0").stdout)
    return next(x for x in rows if x["kind"]=="fq" and x.get("root"))
def edt_receipt(log,k,role):
    rows=[x for x in log.splitlines() if "WBD_M0_TCP_EDT " in x]
    if ARM in ("MERGE","MERGE2","MERGE3") or (ARM in OPT240_ARMS and k=="N"):
        vals=[dict(re.findall(r"(\w+)=(\d+)",x)) for x in rows]
        if not vals:return {"valid":False,"enabled":True}
        timed=sum(int(x["timed_copied"]) for x in vals);planned=sum(int(x["planned_copied"]) for x in vals)
        maximum=max(int(x["max_delay_ns"]) for x in vals);group=max(int(x["max_group"]) for x in vals)
        valid=maximum<=1000000 and all(int(x["mode"])==8 for x in vals)
        if role=="server":valid=valid and planned>0 and timed>0 and group>=2
        return {"valid":valid,"enabled":True,"mode":8,"timed_copied":timed,"planned_copied":planned,"max_delay_ns":maximum,"max_group":group,"rows":rows}
    return {"valid":not rows,"enabled":False}
def ready_receipt(log):
    # Historical candidates predate ready-only grouping; keep the actual
    # existing TUN GSO lines in native_counters, do not require a new feature.
    rows=[x for x in log.splitlines() if "WBD_M0_LOCAL_READY_GROUP " in x]
    if ARM in ("MERGE","MERGE2","MERGE3") or ARM in OPT240_ARMS:
        vals=[dict(re.findall(r"(\w+)=(\d+)",x)) for x in rows]
        joins=sum(int(x["joins"]) for x in vals);segments=sum(int(x["segments"]) for x in vals)
        return {"valid":bool(vals) and segments>0,"enabled":True,"joins":joins,"segments":segments,"rows":rows}
    return {"valid":not rows,"enabled":False}
def kernel_defaults():
    return h.ns(N,"sh","-c","uname -r; for k in tcp_min_tso_segs tcp_tso_rtt_log tcp_tso_win_divisor tcp_comp_sack_delay_ns tcp_comp_sack_nr tcp_limit_output_bytes; do p=/proc/sys/net/ipv4/$k; if test -r $p; then echo $k=$(cat $p); fi; done; ip -d -j link show dev wan0").stdout
def common():
    return ["--server-name","wbd-h2228.example.test","--route-key-hex-file",fixture.TMP/"route-key.hex",
            "--mode","normal","--outer-repair","on","--outer-mtu","1160","--tun-fq-maxrate-mbps","0"]
def server_start(i):
    global CURRENT,FOLDER
    assert CURRENT is None and i in CASES
    CURRENT=fixture.current=i
    FOLDER=OUT/("case-"+str(i));FOLDER.mkdir()
    set_cc(N,i);set_cc(ORIGIN,i)
    save(FOLDER/"fq-initial.json",fq_reset())
    if i<0:
        source=spawn("origin",N,FOLDER/"origin.log",*app_args(i,"origin"))
        where=N;port=5202
    else:
        k=ORDER[i];b=bundle(k)
        flags=["--tcp-proxy-cc","bbr","--tcp-proxy-port","46180"] if splice(i) else ["--dual-rust-tcp"]
        p=spawn("server",N,FOLDER/"server.log","env","WBD_M0_ACK_PROBE=2","WBD_M0_RX_PACKET_STATS=1",*profile_env(k,True),"LD_LIBRARY_PATH="+str(b),b/"wbd-v4-server",
                "--raw-interface","wan0","--local-ip","10.248.82.2","--local-port","443",
                "--tun-name","wbds0","--tun-ipv4","10.66.0.1/24","--users-file",fixture.TMP/"users.json",
                "--lease-pool","10.66.0.128/25","--tls-cert",OUT/"cert.pem","--tls-key",fixture.TMP/"key.pem",
                *common(),*flags)
        waitmark(p,FOLDER/"server.log","V4_PUBLIC_MULTI_SERVER_READY role=server port=443")
        if splice(i):waitmark(p,FOLDER/"server.log","WBD_TCP_SPLICE_READY")
        source=spawn("origin",ORIGIN,FOLDER/"origin.log",*app_args(i,"origin"))
        where=ORIGIN;port=PORT
    until=time.monotonic()+15
    while f":{port} " not in h.ns(where,"ss","-ltn").stdout:
        if source.poll() is not None or time.monotonic()>until:raise RuntimeError("origin listener failed")
        time.sleep(.2)
    readiness=qualify_direct("server")
    save(FOLDER/"direct-before-ready.json",readiness)
    if not all(x["direct"] for x in readiness[-1]["paths"].values()):
        raise RuntimeError("server direct path not ready before measurement")
    return {"case":i,"ready":True,"direct_readiness":readiness[-1]}
def server_sample():
    d=snapshot("server")
    if CURRENT is not None and CURRENT>=0:
        d["origin_ss"]=h.ns(ORIGIN,"ss","-tinm").stdout
        d["origin_segments"]=fixture.linux_snapshot(ORIGIN)
    return d
def server_close():
    global CURRENT
    assert CURRENT is not None
    i=CURRENT;d=FOLDER
    sample=None;sample_error=None
    try:sample=server_sample();save(d/"after.json",sample)
    except Exception as e:sample_error=repr(e)
    p=PROCS.get("origin")
    if p and p.poll() is None:
        try:p.wait(20)
        except subprocess.TimeoutExpired:pass
    if dual(i):
        end=time.monotonic()+15
        while time.monotonic()<end and "WBD_M0_TCP_FLOW_FINAL " not in (d/"server.log").read_text(errors="replace"):
            time.sleep(.1)
    rc={key:stop(key) for key in list(PROCS)}
    result={"case":i,"rc":rc,"final_sample":sample,"final_sample_error":sample_error}
    try:result["origin_app"]=load(d/"origin.log")
    except Exception as e:result["origin_app_error"]=repr(e)
    if i>=0:
        log=(d/"server.log").read_text(errors="replace")
        result["joined_stop"]=rc.get("server")==0 and "V4_PUBLIC_SHARED_TUN_STOP" in log and "reader_joined=1" in log and "V4_PUBLIC_SERVER_MASQUERADE_STOP_DRAINED" in log and (("WBD_DUAL_RUST_TCP_OWNER_STOP" in log) if dual(i) else ("WBD_TCP_SPLICE_STOP error=<nil>" in log))
        if splice(i):
            result["splice_socket_close"]=[s for s in log.splitlines() if "WBD_M0_SPLICE_TCP_INFO " in s]
            result["splice_actual_cc"]=[s for s in log.splitlines() if "WBD_TCP_SPLICE_ACCEPT " in s]
        result["wire"]=[s for s in log.splitlines() if "WBD_DUAL_TCP_WIRE role=" in s]
        result["probe"]=probe_receipt(log,"server-middle",ORDER[i],i) if dual(i) else {"valid":any(" cc=bbr" in x for x in result["splice_actual_cc"]),"scope":"frozen splice actual accepted BBR; live kernel ss samples, no instrumented final TCP_INFO"}
        result["bulk_tcp_sample"]=bulk_tcp_sample(log,"server-middle")
        bulk=result["bulk_tcp_sample"]
        result["bulk_retired"]=bool(bulk and any("WBD_M0_TCP_FLOW_FINAL " in s and (" id="+str(bulk["flow_id"])+" ") in s and "leg=server-middle" in s for s in log.splitlines()))
        result["bulk_stop_sample"]=bool(bulk and any("WBD_M0_TCP_FLOW_STOP " in s and (" id="+str(bulk["flow_id"])+" ") in s and "leg=server-middle" in s for s in log.splitlines()))
        result["experiment"]=profile(i,ORDER[i])
        result["edt"]=edt_receipt(log,ORDER[i],"server")
        result["fq_initial"]=load(d/"fq-initial.json")
        result["kernel_defaults"]=kernel_defaults()
        result["fq_after_stop"]=fq_state()
        result["native_counters"]=[s for s in log.splitlines() if "V4_PUBLIC_RX_CHAIN role=" in s or "V4_PUBLIC_TX_CHAIN role=" in s or "V4_PUBLIC_SHARED_TUN_STOP" in s or "M0_PLAN029_NATIVE_INBOX_BOUND" in s or "WBD_M0_TCP_INGRESS" in s or "WBD_M0_TCP_PUBLISH" in s or "WBD_M0_RAW_RX_PACKET_STATS" in s or "WBD_M0_TCP_M4_CLOCK" in s]
    save(d/"result.json",result);CURRENT=fixture.current=None
    return result
def server():
    manifests()
    fixture.setup()
    h.bbr(ORIGIN)
    for ns,dev in ((ORIGIN,"h2442app"),(N,"h2442exit")):
        h.ns(ns,"ethtool","-K",dev,"gro","off","gso","off","tso","off")
    fixture.peer=peer("client");fixture.relay=peer("relay");fixture.current=None
    fixture.start=server_start;fixture.close=server_close;fixture.sample=server_sample
    try:
        with http.server.ThreadingHTTPServer((h.tailscale_ip(),18727),fixture.Handler) as s:
            save(OUT/"server-ready.json",{"source_sha":os.environ["GITHUB_SHA"],"run_id":os.environ["GITHUB_RUN_ID"],"real_wbd_server_ready":True})
            print("ARM_DUAL_SERVER_READY",flush=True)
            s.serve_forever()
    finally:
        for key in list(PROCS):stop(key)
        h.root("ip","netns","del",ORIGIN,allow_fail=True)
def control(path,body=None):
    c=http.client.HTTPConnection(peer("server")["tail_ip"],18727,timeout=95)
    try:
        c.request("POST",path,json.dumps(body or {}),{"X-H2228-Token":peer("relay")["control_token"],"Content-Type":"application/json"})
        r=c.getresponse();raw=r.read()
        if r.status!=200:raise RuntimeError((r.status,raw[:500]))
        return json.loads(raw)
    finally:c.close()
def network_for(i):
    if ARM in PAWS_ARMS and i>=0:
        k=ORDER[i]
        if k=="P":return "ge-forward"
        if k=="Q":return "internet"
    return NET
def relay(action,loss=0,delay=0,network=None):return h.remote(peer("relay"),action,loss,delay,network or NET)
def shape(loss,delay,network=None):return relay("impair",loss,delay,network)
def kernel_sack_delta(a,b):
    # Existing nstat -az receipts are netns-wide, not per-Middle-socket.
    # Preserve raw receipts and only compare available named counters.
    def read(x):
        r=x["linux_segments"]["nstat"]
        assert r["rc"]==0
        return {v[0]:int(v[1]) for l in r["stdout"].splitlines() if len(v:=l.split())>=2 and v[1].isdigit()}
    x,y=read(a),read(b)
    wanted=("TcpExtTCPAckCompressed","TcpExtTCPOFOQueue","TcpExtTCPOFOMerge","TcpExtTCPOFODrop","TcpExtTCPDSACKOfoSent","TcpExtTCPDSACKOldSent","TcpExtDelayedACKs","TcpExtDelayedACKLocked","TcpExtTCPRcvCoalesce","TcpInSegs","TcpOutSegs","TcpRetransSegs")
    return {k:y[k]-x[k] for k in wanted if k in x and k in y}
def delta(a,b,gib):
    result={}
    for k in ("product","tailscaled"):
        if a.get(k) and b.get(k):
            result[k]={"user_cpu_s":(b[k]["user_ticks"]-a[k]["user_ticks"])/TICK,
                       "system_cpu_s":(b[k]["system_ticks"]-a[k]["system_ticks"])/TICK,
                       "rss_kib":b[k]["rss_kib"],"hwm_kib":b[k]["hwm_kib"]}
            if gib:result[k]["cpu_s_per_gib"]=(result[k]["user_cpu_s"]+result[k]["system_cpu_s"])/gib
    ticks=sum(b["host_ticks"][i]-a["host_ticks"][i] for i in (0,1,2,5,6))
    result["host_cpu_s"]=ticks/TICK
    if gib:result["host_cpu_s_per_gib"]=ticks/TICK/gib
    return result
def bulk_tcp_sample(log,leg):
    # Use the latest retained sample of the flow with the largest observed
    # sent byte count. These are live snapshots, not final packet receipts.
    latest={}
    for line in log.splitlines():
        if "WBD_M0_TCP_INFO " not in line or "leg="+leg+" " not in line:continue
        ident=re.search(r"\bid=(\d+)",line)
        if not ident:continue
        fields={}
        for key in ("bytes_sent","bytes_retrans","dsack_dups","reord_seen","timeouts"):
            match=re.search(r"\b"+key+r": (\d+)\b",line)
            if match:fields[key]=int(match.group(1))
        if "bytes_sent" not in fields or "bytes_retrans" not in fields:continue
        latest[ident.group(1)]={"flow_id":int(ident.group(1)),**fields,"sample_line":line}
    if not latest:return None
    sample=max(latest.values(),key=lambda x:x["bytes_sent"])
    sample["retrans_byte_ratio"]=sample["bytes_retrans"]/sample["bytes_sent"] if sample["bytes_sent"] else None
    return sample

def probe_receipt(log,leg,k,i):
    rows=[x for x in log.splitlines() if "WBD_M0_TCP_INFO " in x and "leg="+leg+" " in x]
    marker="WBD_M0_BBR " if k in ("D","V","W","Y") else "WBD_M0_BBR1 "
    bbr=[x for x in log.splitlines() if marker in x and "leg="+leg+" " in x]
    mode=2 if leg=="server-middle" and k not in ("E","F","G","H","I","J") else 0
    if ARM in ("MERGE","MERGE2","MERGE3"):
        client=leg=="client-middle"
        ack2=[x for x in log.splitlines() if "WBD_M0_ACK2 " in x and "leg="+leg+" " in x]
        paws=[x for x in log.splitlines() if "WBD_M0_PAWS " in x and "leg="+leg+" " in x]
        rates=[x for x in log.splitlines() if "WBD_M0_RATE_SAMPLE " in x and "leg="+leg+" " in x]
        valid=bool(rows and bbr and ack2 and paws and rates) and all(
            'congestion: "bbr1"' in x and " ack_ratio=2 " in x and " sack_compress=true " in x
            and " sack_linux="+str(client).lower()+" " in x
            and " sack_no_reregister="+str(client).lower()+" " in x
            and " native_feedback_mode="+str(mode)+" " in x
            and " relay_pending_limit=131072 " in x for x in rows)
        valid=valid and all(" initial_pacing_rate=75000000" in x for x in bbr) and all(" enabled=true " in x for x in ack2)
        valid=valid and all(" exception_enabled="+str(not client).lower()+" " in x for x in paws)
        return {"valid":valid,"cc":"bbr1","native_feedback_mode":mode,"ack_ratio":2,"initial_pacing_rate":75000000,
                "tcp_info_rows":len(rows),"bbr_rows":len(bbr),"rate_rows":len(rates),"actual_defaults":True}
    valid=bool(rows) and all(('congestion: "'+rust_cc(i)+'"') in x and ((" native_feedback_mode=" not in x) if k in ("E","F","G","H","I","J") else (" native_feedback_mode="+str(mode)+" ") in x) and " ack3=false " in x and (" sack_compress="+("false" if ARM in SACK_ARMS and leg=="client-middle" and compress(k)=="0" else "true")+" ") in x and ((" native_pace_ceiling_bytes_s=" not in x and " linux_parity=true " in x and " bounded_pacing=true " in x and " send_max=67108864 recv_max=67108864 " in x) if k in ("I","J") else " native_pace_ceiling_bytes_s=0 " in x) for x in rows)
    if ARM=="ABK":valid=valid and all((" rack_keep_reo_window="+("true" if k=="K" and leg=="server-middle" else "false")+" ") in x for x in rows)
    if k=="G":valid=valid and all(" relay_pending_limit=131072 " in x for x in rows)
    if k=="H":valid=valid and all(" relay_pending_limit=" not in x for x in rows)
    seed=75000000 if k in ("C","D","V","W","N") else None
    valid=valid and bool(bbr) and all((" initial_pacing_rate=75000000" in x) if seed else ((" initial_pacing_rate=0" in x) if k in ("T","U",*SACK_LEGS) else (" initial_pacing_rate=" not in x)) for x in bbr)
    if k in ("T","U","V","W",*SACK_LEGS):valid=valid and all(" ack_ratio=2 " in x for x in rows)
    if ARM in SACK_ARMS:
        valid=valid and all((" sack_rotate="+str(leg=="client-middle" and rotate(k)).lower()+" ") in x and (" sack_sample="+str(sack_sampling_enabled(k)).lower()+" ") in x for x in rows)
        valid=valid and not any("WBD_M0_RETRANS_TRACE" in x for x in log.splitlines())
    if ARM in LINUX_SACK_ARMS:
        valid=valid and all((" sack_linux="+str(k in ("L","Q","P","Z","N","Y") and leg=="client-middle").lower()+" ") in x for x in rows)
        merge=[x for x in log.splitlines() if "WBD_M0_SACK_MERGE " in x and "leg="+leg+" " in x]
        valid=valid and bool(merge) and all((" linux="+str(k in ("L","Q","P","Z","N","Y") and leg=="client-middle").lower()+" ") in x for x in merge)
    if ARM in ACK120_ARMS:
        valid=valid and all((" sack_no_reregister="+str(k in ("Q","P","Z","N","Y") and leg=="client-middle").lower()+" ") in x for x in rows)
    if ARM in (*PAWS_ARMS,*PAWS_FIX_ARMS):
        paws=[x for x in log.splitlines() if "WBD_M0_PAWS " in x and "leg="+leg+" " in x]
        valid=valid and bool(paws) and all(" pure_new_sack_record=" in x and " pure_seen=" in x for x in paws)
        valid=valid and all(" relay_pending_limit=131072 " in x for x in rows)
        if ARM in PAWS_FIX_ARMS:
            valid=valid and all((" exception_enabled="+str(k in ("Z","N","Y") and leg=="server-middle").lower()+" ") in x and " admitted_delivery_bytes=" in x and " eligible=" in x for x in paws)
    if ARM in OPT240_ARMS:
        ack2=[x for x in log.splitlines() if "WBD_M0_ACK2 " in x and "leg="+leg+" " in x]
        valid=valid and bool(ack2) and all(" enabled=true " in x and " pure_ack=" in x for x in ack2)
    if ARM in BBR_RETEST_ARMS:
        rates=[x for x in log.splitlines() if "WBD_M0_RATE_SAMPLE " in x and "leg="+leg+" " in x]
        valid=valid and bool(rates) and all(" short_interval=" in x and " valid_nonapp=" in x and " ack_dominant=" in x for x in rates)
    return {"valid":valid,"cc":rust_cc(i),"native_feedback_mode":mode,"ack_ratio":2,"initial_pacing_rate":seed,"tcp_info_rows":len(rows),"bbr_rows":len(bbr),**({"sack_compress":leg=="server-middle" or compress(k)=="1","sack_rotate":leg=="client-middle" and rotate(k),"sack_sample":sack_sampling_enabled(k),"sack_linux":k in ("L","Q","P","Z","N","Y") and leg=="client-middle"} if ARM in SACK_ARMS else {}),**({"rack_keep_reo_window":k=="K" and leg=="server-middle"} if ARM=="ABK" else {})}
def client_case(i):
    k=ORDER[i] if i>=0 else "bare"
    d=OUT/("case-"+str(i));d.mkdir()
    started=False;pre=post=before=after=None
    row={"case":i,"leg":k,"source_sha":SOURCES.get(k),"loss_pct":loss_for(i),"ack_ratio":int(ack_for(k)) if dual(i) else None,"kernel_cc":cc_for(i),"rust_middle_cc":rust_cc(i) if i>=0 else None,"server_ingress_first":dual(i) and k not in ("I","J"),"client_local_gso":dual(i) and k not in ("I","J"),"inbox_slots":1024 if dual(i) and k not in ("I","J") else None,"server_middle_pace_quantum_mss":32 if dual(i) and k not in ("I","J") else None,"offered_bps":offer(i),"target_bytes":target_bytes(i),"experiment":profile(i,k) if i>=0 else "bare","sack_compress":compress(k) if i>=0 else None,"sack_rotate":rotate(k),"sack_sample":sack_sampling_enabled(k),"added_rtt_ms":400,"status":"INCOMPLETE"}
    try:
        shape(0,0)
        row["network_profile"]=network_for(i)
        set_cc(N,i)
        if ARM in (*ACK120_ARMS,"BACKLOG120"):
            want="0" if k=="A0" else "1"
            key="net.ipv4.tcp_backlog_ack_defer"
            h.ns(N,"sysctl","-qw",key+"="+want)
            row["kernel_backlog_ack_defer"]=h.ns(N,"sysctl","-n",key).stdout.strip()
            assert row["kernel_backlog_ack_defer"]==want
        row["fq_initial"]=fq_reset()
        started=True
        control("/start",{"case":i})
        if i>=0:
            b=bundle(k);flags=["--dual-rust-tcp"] if dual(i) else []
            p=spawn("client",N,d/"client.log","env","WBD_M0_ACK_PROBE="+ack_for(k),"WBD_M0_RX_PACKET_STATS=1",*profile_env(k,False),"LD_LIBRARY_PATH="+str(b),b/"wbd-v4-client",
                    "--raw-interface","wan0","--local-ip","10.248.81.2","--local-port",str(44100+2*i),
                    "--peer-ip","10.248.82.2","--peer-port","443","--tun-name","wbdc0",
                    "--username","bench","--password","H2442-ONLY","--auto-ip","--installation-id-file",fixture.TMP/("install-"+str(i)),
                    *common(),*flags)
            waitmark(p,d/"client.log","V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client")
            h.ns(N,"ip","route","replace",TARGET+"/32","dev","wbdc0")
            route=h.ns(N,"ip","route","get",TARGET).stdout
            assert "dev wbdc0" in route
            (d/"route.txt").write_text(route)
            receipt=shape(loss_for(i),200,network_for(i))
            save(d/"shape.json",receipt)
            if ARM in (*N240_ARMS,*OPT240_ARMS):
                fwd,rev=N240_JITTER[NET]
                assert receipt["loss_target_pct"]==LOSS and receipt["one_way_added_delay_ms"]==200 and bool(receipt["gilbert"])==(NET!="iid-heavy") and receipt["jitter_ms_by_egress"]=={"client":fwd,"server":rev},receipt
            elif ARM in (*PAWS_ARMS,*PAWS_FIX_ARMS):
                assert receipt["gilbert"] and receipt["jitter_ms_by_egress"]=={"client":15,"server":0 if network_for(i)=="ge-forward" else 10},receipt
            time.sleep(.6)
        else:save(d/"shape.json",shape(0,200));time.sleep(.6)
        readiness=qualify_direct("client");save(d/"direct-before-app.json",readiness)
        if not all(x["direct"] for x in readiness[-1]["paths"].values()):raise RuntimeError("client direct path not ready before measurement")
        # Measure actual network RTT separately; no probe during timed data.
        ping=h.ns(N,"ping","-n","-i","0.15","-c","20","-W","2","10.248.82.2",allow_fail=True)
        (d/"observed-rtt.txt").write_text(ping.stdout+ping.stderr)
        row["rtt_probe"]={"rc":ping.returncode,"output":ping.stdout[-1600:]}
        relay_before=relay("snapshot");save(d/"relay-before.json",relay_before)
        before=control("/sample");save(d/"server-before.json",before)
        pre=snapshot("client");save(d/"client-before.json",pre)
        if not all(all(y["direct"] for y in x["paths"].values()) for x in (pre,before)):
            row["status"]="PATH_NOT_QUALIFIED"
            raise RuntimeError("cold endpoint path at actual pre-app snapshot")
        row["start_wall_ns"]=time.time_ns()
        cmd=["ip","netns","exec",N,*app_args(i,"client")]
        save(d/"app-argv.json",cmd)
        with (d/"app-client.json").open("w") as f,(d/"app-client.err").open("w") as err:
            p=subprocess.Popen(cmd,stdout=f,stderr=err)
            t=time.monotonic()
            try:
                for at in (5,15,30,45,60,90,120,150,180,210,240):
                    try:
                        p.wait(timeout=max(0.01,t+at-time.monotonic()))
                        break
                    except subprocess.TimeoutExpired:pass
                    sample={"wall_ns":time.time_ns()}
                    for name,read in (("client",lambda:snapshot("client")),("server",lambda:control("/sample")),("relay",lambda:relay("snapshot"))):
                        try:sample[name]=read()
                        except Exception as e:sample[name+"_error"]=repr(e)
                    save(d/("live-"+str(at)+".json"),sample)
                p.wait(timeout=max(1,(360 if DURATION==240 else 270)-(time.monotonic()-t)))
            finally:
                if p.poll() is None:p.kill();p.wait()
        row["end_wall_ns"]=time.time_ns()
        row["app_rc"]=p.returncode
        if p.returncode:raise RuntimeError("finite app rc="+str(p.returncode))
        r=load(d/"app-client.json")
        assert r["received_bytes"]>0 and r["eof"]
        gib=r["received_bytes"]/2**30
        row["application_result"]=r
        save(d/"application-result.json",r)
        post=snapshot("client");save(d/"client-after.json",post)
        after=control("/sample");save(d/"server-after.json",after)
        relay_after=relay("snapshot");save(d/"relay-after.json",relay_after)
        if ARM in (*LINUX_SACK_ARMS,"BACKLOG120"):
            row["kernel_sack_delta"]={"scope":"namespace-wide; includes local sockets","client":kernel_sack_delta(pre,post),"server":kernel_sack_delta(before,after)}
        observed={}
        for role in ("client","server"):
            old=next(q for q in relay_before[role]["qdisc"] if q["kind"]=="netem")
            new=next(q for q in relay_after[role]["qdisc"] if q["kind"]=="netem")
            emitted=new["packets"]-old["packets"];dropped=new["drops"]-old["drops"]
            assert old["handle"]==new["handle"] and old["options"]==new["options"] and emitted>0 and dropped>=0
            observed[role]={"emitted":emitted,"drops":dropped,"loss_ratio":dropped/(emitted+dropped)}
        row["relay_observed_loss"]=observed
        if loss_for(i):assert all(q["drops"]>0 for q in observed.values()),observed
        # Zero configured loss is not a claim of zero actual qdisc drops.
        # Preserve the counter to distinguish unintended queue overflow.
        row["endpoint_path_samples"]=[x["paths"] for x in (pre,post,before,after)]
        row["endpoint_direct_snapshots"]=all(all(y["direct"] for y in x.values()) for x in row["endpoint_path_samples"])
        row.update(status="MEASURED",mbps=r["mbps"],bytes=r["received_bytes"],seconds=r["seconds"],
                   client=delta(pre,post,gib),server=delta(before,after,gib))
    except Exception as e:row["error"]=repr(e)
    finally:
        try:shape(0,0)
        except Exception as e:row["shape_clear_error"]=repr(e)
        rc=stop("client")
        if i>=0 and (d/"client.log").exists():
            log=(d/"client.log").read_text(errors="replace")
            row["client_stop"]=rc==0 and "V4_PUBLIC_SHARED_TUN_STOP" in log and "reader_joined=1" in log and log.count("V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client")==1 and (not dual(i) or "WBD_DUAL_RUST_TCP_OWNER_STOP" in log)
            row["wire"]=[s for s in log.splitlines() if "WBD_DUAL_TCP_WIRE role=" in s]
            row["edt"]=edt_receipt(log,k,"client")
            row["ready_group"]=ready_receipt(log) if dual(i) else {"valid":True,"scope":"kernel splice"}
            row["kernel_defaults"]=kernel_defaults()
            row["fq_after_stop"]=fq_state()
            row["probe"]=probe_receipt(log,"client-middle",k,i) if dual(i) else {"valid":True}
            row["native_counters"]=[s for s in log.splitlines() if "M0_PLAN029_NATIVE_INBOX_BOUND" in s or "WBD_M0_TCP_INGRESS" in s or "WBD_M0_TCP_PUBLISH" in s or "WBD_M0_RAW_RX_PACKET_STATS" in s or "WBD_M0_TCP_M4_CLOCK" in s or "WBD_M0_LOCAL_TUN_GSO" in s or "V4_PUBLIC_SHARED_TUN_STOP" in s]
        if started:
            try:row["server_receipt"]=control("/stop")
            except Exception as e:row["server_stop_error"]=repr(e)
        if row.get("application_result"):
            origin=row.get("server_receipt",{}).get("origin_app",{})
            app=row.get("application_result",{})
            row["hash_match"]=origin.get("sha256")==app.get("sha256") and origin.get("sent_bytes")==app.get("received_bytes") and app.get("received_bytes",0)>0 and origin.get("seconds",0)>=DURATION and row.get("server_receipt",{}).get("rc",{}).get("origin")==0
            if row["status"]=="MEASURED" and not row["hash_match"]:row["status"]="INCOMPLETE_APP_HASH"
        if row["status"]=="MEASURED" and i>=0 and (not row.get("client_stop") or not row.get("server_receipt",{}).get("joined_stop")):row["status"]="INCOMPLETE_STOP"
        if row["status"]=="MEASURED" and i>=0 and not (row.get("probe",{}).get("valid") and row.get("server_receipt",{}).get("probe",{}).get("valid")):row["status"]="INCOMPLETE_PROBE"
        if row["status"]=="MEASURED" and (not row.get("endpoint_direct_snapshots") or row.get("server_receipt",{}).get("final_sample_error")):row["status"]="INCOMPLETE_PATH_OR_SAMPLE"
        if row["status"]=="MEASURED" and dual(i) and k not in ("I","J") and not row.get("server_receipt",{}).get("bulk_retired"):row["status"]="INCOMPLETE_RECOVERY_SAMPLE"
        if row["status"]=="MEASURED":
            sr=row["server_receipt"]
            if not (row["edt"]["valid"] and sr["edt"]["valid"] and row["ready_group"]["valid"]):row["status"]="INCOMPLETE_EDT_OR_GSO_RECEIPT"
            elif not all(x.get("qlen")==0 and x.get("backlog")==0 for x in (row["fq_after_stop"],sr["fq_after_stop"])):row["status"]="INCOMPLETE_FQ_DRAIN"
            elif not all(x["fq_initial"]["options"]==x["fq_after_stop"]["options"] for x in (row,sr)):row["status"]="INCOMPLETE_FQ_CHANGE"
        if row["status"]=="MEASURED" and i<0 and not row.get("server_receipt",{}).get("origin_app",{}).get("kernel_final_valid"):row["status"]="INCOMPLETE_KERNEL_FINAL"
        if row["status"]=="MEASURED" and k in ("I","J"):
            if row.get("server_receipt",{}).get("bulk_tcp_sample"):
                row["status"]="MEASURED_LIVE_ONLY"
                row["recovery_receipt_scope"]="historical periodic TCP_INFO only; source lacks natural retirement instrumentation"
            else:row["status"]="INCOMPLETE_RECOVERY_SAMPLE"
        save(d/"result.json",row)
        print("ARM_LONGFLOW_RESULT "+json.dumps({k:v for k,v in row.items() if k not in ("server_receipt","wire")}),flush=True)
    return row
def client():
    manifests()
    peers={role:peer(role) for role in ("client","relay","server")}
    for role in ("relay","server"):h.validate_pair(peers["client"],peers[role],role)
    distinct=len({m["tail_ip"] for m in peers.values()})==3
    assert distinct
    fixture.TMP.mkdir(exist_ok=True)
    (fixture.TMP/"route-key.hex").write_text(hashlib.sha256(("H2442-TEST-ONLY/"+os.environ["GITHUB_RUN_ID"]+"/"+os.environ["GITHUB_SHA"]+os.environ.get("WBD_M0_WEAK_SUFFIX","")).encode()).hexdigest()+"\n")
    (fixture.TMP/"route-key.hex").chmod(0o600)
    rows=[]
    complete=False
    try:
        for i in CASES:
            rows.append(client_case(i));save(OUT/"rows.json",rows)
        complete=len(rows)==len(CASES) and all(x["status"]=="MEASURED" or (ARM in ("I","J") and x["status"]=="MEASURED_LIVE_ONLY") for x in rows)
        summary={"source_sha":os.environ["GITHUB_SHA"],"product_sources":SOURCES,"run_id":os.environ["GITHUB_RUN_ID"],"scenario_suffix":os.environ.get("WBD_M0_WEAK_SUFFIX",""),
            "real_three_runner_l3_relay":True,"all_three_distinct_native_machines":distinct,"architecture":"aarch64","added_rtt_ms":400,
            "planned_source_seconds":DURATION,"application_offer":"saturated","outer_mtu":1160,"product_tun_fq_maxrate_mbps":0,
            "initial_rust_bbr_pacing_bytes_s":({k:75000000 if k in ("C","N") else None for k in ORDER if k not in ("A","A0")} if ARM in ("ABC",*BBR_RETEST_ARMS) else ({"V":75000000,"W":75000000} if ARM=="V3" else (75000000 if ARM in ("C","D") else None))),"kernel_cc":"bbr","server_native_feedback_mode":0 if ARM in ("E","F","G","H","I","J") else 2,"client_native_feedback_mode":0,
            "loss_target_pct_per_direction":LOSS,"loss_model":"Gilbert-Elliott" if NET in ("internet","ge-fixed","ge-forward","ge-heavy","ge-severe") else "IID","jitter_model":{"ge-heavy":"paretonormal 50% corr; 40/30ms; time-sorted netem","ge-severe":"paretonormal 50% corr; 80/60ms; time-sorted netem","iid-heavy":"paretonormal 50% corr; 40/30ms; time-sorted netem","internet":"paretonormal 50% corr; 15/10ms; time-sorted netem","ge-forward":"paretonormal 50% corr; 15/0ms; time-sorted netem","iid-jitter":"paretonormal 50% corr; 15/10ms; time-sorted netem","iid-forward":"paretonormal 50% corr; 15/0ms; time-sorted netem","iid-reverse":"paretonormal 50% corr; 0/10ms; time-sorted netem","iid-ordered":"paretonormal 50% corr; 15/10ms; 10gbit netem rate deadline clamp"}.get(NET,"fixed delay"),"network_profile":("per-arm" if ARM in PAWS_ARMS else NET),"network_profile_by_arm":{k:network_for(i) for i,k in enumerate(ORDER)},
            "edt_product_enabled_by_arm":{k:ARM in OPT240_ARMS and k=="N" for k in ORDER},"endpoint_wan_qdisc":"fq all arms","server_middle_ack_ratio":2,"client_middle_ack_ratio_by_arm":{k:int(ack_for(k)) for k in ORDER if k not in ("A","A0")},"client_ready_group_by_arm":{k:ARM in OPT240_ARMS and k=="N" for k in ORDER},"linux_ack2_by_arm":{k:ARM in OPT240_ARMS and k=="N" for k in ORDER},"order":list(ORDER),**({"server_rack_keep_reo_window_by_arm":{"B":False,"K":True},"client_rack_keep_reo_window_by_arm":{"B":False,"K":False}} if ARM=="ABK" else {}),"profiles":{k:PROFILES[k] for k in SOURCES},
            "status":("MEASURED_SACK_FACTOR" if ARM in (*SACK_ARMS,"BACKLOG120") else ("MEASURED_WEAK_HISTORY_ABC" if ARM=="ABC" else ("MEASURED_WEAK_HISTORY_ABK" if ARM=="ABK" else ("MEASURED_WEAK_HISTORY_TRACE" if ARM=="TRACE" else ("MEASURED_WEAK_HISTORY_V3" if ARM=="V3" else ("MEASURED_WEAK_HISTORY_AB_LIVE_ONLY" if ARM in ("I","J") else "MEASURED_WEAK_HISTORY_AB")))))) if complete else "INCOMPLETE","rows":rows}
        if ARM in ("MERGE","MERGE2","MERGE3"):
            summary.update(status="MEASURED_MERGE_COMPARISON" if complete else "INCOMPLETE",
                           initial_rust_bbr_pacing_bytes_s={k:75000000 for k in ORDER},
                           edt_product_enabled_by_arm={k:True for k in ORDER},
                           client_ready_group_by_arm={k:True for k in ORDER},
                           linux_ack2_by_arm={k:True for k in ORDER},
                           scope="premerge build vs exact merge vs H2592; all actual defaults")
        save(OUT/"summary.json",summary)
    finally:
        control("/finish")
        (fixture.TMP/"route-key.hex").unlink(missing_ok=True)
        for p in fixture.TMP.glob("install-*"):p.unlink(missing_ok=True)
    if not complete:raise SystemExit(2)
if __name__=="__main__":
    assert os.uname().machine=="aarch64"
    if sys.argv[1]=="server":server()
    elif sys.argv[1]=="client":client()
    elif sys.argv[1]=="watch":watch(sys.argv[2])
