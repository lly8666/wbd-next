#!/usr/bin/env python3
"""Real Linux WBD client/server and TCP origin inside disposable ARM namespaces."""
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import math
import os
from pathlib import Path
import platform
import re
import secrets
import socket
import statistics
import struct
import subprocess
import sys
import tempfile
import threading
import time

SELF=Path(__file__).resolve()
SERVER="192.0.2.2"
CLIENT="198.51.100.2"
ORIGIN="203.0.113.9"
PORT=15931
SITE="fec-lab.example.test"
BODY=hashlib.shake_256(b"h3134-owned-tcp-origin").digest(65536)
REQUEST=b"H3134-TCP-BULK\n"
MODES={"A":(None,"Original"),"B":("1","First"),"C":("2","Window"),"D":("3","Hybrid")}
ORDER="ABCDDCBA"
SCENES={"ack-clean":0,"ack-iid5":1,"reverse-pair20":2}
SWEEP_MODES={"A":(None,"P2-Fixed6",6),"B":(None,"P2-Fixed5",5),
             "C":(None,"P2-Fixed4",4),"D":("2","Window-Fixed5",5)}
COMPACT_MODES={"A":(None,"Original",6),"B":("2","Window",6),"C":("4","Compact",6)}
DENSE_MODES={"A":(None,"P2-Fixed6",6),"B":(None,"Full-MTU-Fixed5",6),"C":(None,"Full-MTU-Fixed4",6)}
DENSE_CHOICES={"B":"5","C":"4"}
COMBO_MODES={"A":(None,"P2-Fixed6",6),"B":("4","Compact",6),
             "C":(None,"Full-MTU-Fixed4",6),"D":("4","Compact-and-Full-MTU-Fixed4",6)}
COMBO_CHOICES={"C":"4","D":"4"}
EQUAL_MODES={"A":(None,"Original",6),"B":("5","PairAware",6),
             "C":("6","PairHold",6),"D":("4","Compact",6)}
FILL_MODES={"A":(None,"Original",6),"B":("7","Fill",6),
            "C":("8","FillPair",6),"D":("9","FillPairLong",6)}
FAIR_MODES={"A":(None,"Original",6),"B":("7","Fill",6),
            "C":("10","FillFair",6),"D":("11","FillFair16",6)}
EQUAL_STREAMS=4
MIXED_PORT=PORT+1
MIXED_OBJECTS=6
SWEEP_SCENES={"reverse-iid5":3,"reverse-pair20":2}
DOWN_CAP_MBIT=100
OBJECTS=12
OBJECT_DEADLINE=4.0
OBJ_PREFIX=b"H3136-OBJECT "
OBJ_SIZES=(2048,12288)
STAT_FIELDS="all eligible dropped pure pure_dropped data data_dropped pairs first_missing both_missing gso clock_skew group last_ns open".split()
LEASE=re.compile(r"V4_PUBLIC_LEASE_APPLIED role=client .*?os_readback=(10\.66\.\d+\.\d+)/32")
SELECTED=("V4_ORIGINAL_GO_CLIENT_NATIVE_READY","V4_PUBLIC_MULTI_SESSION_READY",
          "WBD_FEC_MAX_PIPELINE_START","WBD_FEC_IDLE_REPAIR_SPREAD","WBD_FEC_MAX_PIPELINE_STOP",
          "WBD_H3066_FIXED_REPAIR_STOP","V4_PUBLIC_RX_CHAIN","V4_PUBLIC_TX_CHAIN",
          "V4_PUBLIC_FEC2_RX_CAP","WBD_DUAL_TCP_WIRE","V4_PUBLIC_SHARED_TUN_STOP","WBD_M0_L4_RING_OPEN",
          "V4_PUBLIC_MULTI_NATIVE_FEC_EFFECTIVE","V4_PUBLIC_FEC2_READBACK",
          "WBD_FEC_FIXED6_DENSE","WBD_FEC_FIXED6_DENSE_STOP",
          "WBD_FEC_PAIR_ORDER","WBD_FEC_RECOVERY_SAMPLE","WBD_M0_RAW_RX_PACKET_STATS")

def bulk_origin_connection(conn):
    with conn,conn.makefile("rb") as r:
        conn.settimeout(10)
        if r.readline(128)!=REQUEST:raise ValueError("unexpected lab request")
        conn.settimeout(20)
        sent=0
        try:
            while True:
                conn.sendall(BODY);sent+=len(BODY)
        except (BrokenPipeError,ConnectionResetError,TimeoutError):
            pass
        return sent

def origin_multi(count):
    with socket.socket() as server,ThreadPoolExecutor(max_workers=count) as pool:
        server.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)
        server.bind((ORIGIN,PORT));server.listen(count)
        print("ORIGIN_READY",flush=True)
        futures=[pool.submit(bulk_origin_connection,server.accept()[0]) for _ in range(count)]
        print(json.dumps({"source_bytes_accepted_each":[f.result() for f in futures]}),flush=True)

def origin():
    with socket.socket() as server:
        server.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)
        server.bind((ORIGIN,PORT));server.listen(1)
        print("ORIGIN_READY",flush=True)
        conn,_=server.accept()
        print(json.dumps({"source_bytes_accepted":bulk_origin_connection(conn)}),flush=True)

def consume_bulk_result(seconds,start=None):
    if start is None:start=time.monotonic()
    time.sleep(max(0,start-time.monotonic()))
    deadline=start+seconds
    seen=0;first=None;error=None;steady=0
    try:
        with socket.create_connection((ORIGIN,PORT),timeout=min(10,seconds)) as conn:
            conn.sendall(REQUEST)
            while (left:=deadline-time.monotonic())>0:
                conn.settimeout(left)
                off=seen%len(BODY)
                try:chunk=conn.recv(len(BODY)-off)
                except TimeoutError:break
                if not chunk:
                    error="premature EOF";break
                if first is None:first=time.monotonic()
                if chunk!=BODY[off:off+len(chunk)]:
                    raise ValueError("wrong bytes at application receiver")
                seen+=len(chunk)
                if time.monotonic()-start>=4:steady+=len(chunk)
    except OSError as e:
        error=e.__class__.__name__
    end=time.monotonic()
    return {"bytes":seen,"measurement_s":end-start,"monotonic_start_s":start,"monotonic_end_s":end,
        "mbps":seen*8/seconds/1e6,"steady_mbps":steady*8/max(1,seconds-4)/1e6,
        "steady_bytes":steady,"first_data_ms":None if first is None else (first-start)*1000,
        "complete_window":end>=deadline-.05,"error":error,"body_verified":seen>0}

def consumer(seconds):
    print(json.dumps(consume_bulk_result(seconds)))

def consumer_multi(seconds,count):
    with ThreadPoolExecutor(max_workers=count) as pool:
        start=time.monotonic()+.10
        flows=list(pool.map(lambda _:consume_bulk_result(seconds,start),range(count)))
    result={"streams":count,"per_flow":flows,
            "monotonic_start_s":start,"monotonic_end_s":max(x["monotonic_end_s"] for x in flows)}
    for key in ("bytes","mbps","steady_mbps","steady_bytes"):
        result[key]=sum(x[key] for x in flows)
    first=[x["first_data_ms"] for x in flows if x["first_data_ms"] is not None]
    result.update(first_data_ms=min(first) if first else None,body_verified=all(x["body_verified"] for x in flows),
                  complete_window=all(x["complete_window"] for x in flows),
                  zero_streams=sum(not x["body_verified"] for x in flows),
                  error=[x["error"] for x in flows])
    print(json.dumps(result,separators=(",",":")))

def object_bytes(index):
    size=OBJ_SIZES[index%len(OBJ_SIZES)]
    off=index*251%(len(BODY)-max(OBJ_SIZES))
    return BODY[off:off+size]

def origin_objects(port=PORT):
    def serve(conn):
        with conn,conn.makefile("rb") as r:
            try:
                conn.settimeout(OBJECT_DEADLINE)
                req=r.readline(64)
                if not req.startswith(OBJ_PREFIX):
                    return
                index=int(req[len(OBJ_PREFIX):])
                if not 0<=index<OBJECTS:
                    return
                conn.sendall(object_bytes(index))
            except (OSError, ValueError):
                pass
    with socket.socket() as server:
        server.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)
        server.bind((ORIGIN,port));server.listen(OBJECTS)
        print("ORIGIN_READY",flush=True)
        while True:
            conn,_=server.accept()
            threading.Thread(target=serve,args=(conn,),daemon=True).start()

def one_object(index, address):
    expected=object_bytes(index)
    start=time.monotonic()
    deadline=start+OBJECT_DEADLINE
    phase="connect"
    connected=first=None
    received=0
    error=None
    def adjust(conn):
        left=deadline-time.monotonic()
        if left<=0:
            raise TimeoutError("request deadline")
        conn.settimeout(left)
    try:
        with socket.create_connection(address,timeout=OBJECT_DEADLINE) as conn:
            connected=time.monotonic()
            phase="request"
            adjust(conn);conn.sendall(OBJ_PREFIX+str(index).encode()+b"\n")
            phase="response"
            while received<len(expected):
                adjust(conn);chunk=conn.recv(len(expected)-received)
                if not chunk:
                    error="premature EOF"
                    break
                if first is None:first=time.monotonic()
                if chunk!=expected[received:received+len(chunk)]:
                    raise ValueError("wrong bytes in a small object")
                received+=len(chunk)
    except OSError as e:
        error=f"{phase}/{type(e).__name__}"
    end=time.monotonic()
    return {"index":index,"size":len(expected),"bytes":received,"verified":received==len(expected) and error is None,
            "monotonic_start_s":start,"monotonic_end_s":end,
            "elapsed_ms":round((end-start)*1000,2),
            "connected_ms":None if connected is None else round((connected-start)*1000,2),
            "first_byte_ms":None if first is None else round((first-start)*1000,2),"error":error}

def objects(port=PORT,count=OBJECTS,wait_s=0):
    time.sleep(wait_s)
    rows=[]
    for i in range(count):
        rows.append(one_object(i,(ORIGIN,port)))
        time.sleep(.12)
    print(json.dumps(rows,separators=(",",":")))

def summarize_objects(rows):
    complete=[r["elapsed_ms"] for r in rows if r["verified"]]
    # A failed or timed-out trial must not disappear from the reported tail.
    ordered=sorted(complete+[OBJECT_DEADLINE*1000]*(len(rows)-len(complete)))
    q=lambda p:ordered[max(0,math.ceil(p*len(ordered))-1)]
    return {"count":len(rows),"complete":len(complete),"failed":len(rows)-len(complete),
            "p50_cut_ms":q(.5),"p95_cut_ms":q(.95),
            "late_or_failed_1200":sum(x>1200 for x in ordered)}

def runner(binary, obj, evidence, sha, replica, seconds):
    if os.environ.get("GITHUB_ACTIONS")!="true" or platform.machine()!="aarch64":
        raise RuntimeError("isolated GitHub ARM fixture only")
    evidence.mkdir(parents=True,exist_ok=True)
    binpath=binary.resolve(); obj=obj.resolve()
    bpftool=os.environ.get("H3134_BPFTOOL","bpftool")
    tag=secrets.token_hex(3)
    ns={k:f"fe-{k}-{tag}" for k in ("s","c","r")}
    cpubank=sorted(os.sched_getaffinity(0))
    cpu={"s":cpubank[0],"c":cpubank[min(1,len(cpubank)-1)],"app":cpubank[min(2,len(cpubank)-1)]}
    confirm=os.environ.get("H3135_CONFIRM")=="1"
    sweep=os.environ.get("H3136_PROFILE_SWEEP")=="1"
    compact=os.environ.get("H3137_COMPACT")=="1"
    grade=os.environ.get("H3144_PROFILE")
    graded=grade is not None
    if graded and grade not in ("3","4","6"):raise ValueError("expected Fixed3, Fixed4 or Fixed6")
    grade6=grade=="6"
    capacity_trial=os.environ.get("H3146_CAPACITY")=="1"
    product_trial=os.environ.get("H3147_DEFAULT_FEC")=="1"
    if product_trial and (capacity_trial or grade not in ("3","4","6")):
        raise ValueError("product-default trial requires one grade")
    if capacity_trial and grade not in ("3","4"):raise ValueError("capacity trial requires Fixed3/4")
    requested_rtt=int(os.environ.get("H3146_RTT","400")) if capacity_trial or product_trial else 400
    if requested_rtt not in (400,500):raise ValueError("expected 400 or 500ms")
    symmetric=graded or os.environ.get("H3143_SYMMETRIC")=="1"
    fair=symmetric or os.environ.get("H3142_FAIR")=="1"
    fill=fair or os.environ.get("H3141_FILL")=="1"
    equal=fill or os.environ.get("H3140_EQUAL")=="1"
    if equal:
        if len(cpubank)<4:raise RuntimeError("full-load fixture requires four independent CPU roles")
        cpu.update(app_server=cpubank[2],app_client=cpubank[3])
    combo=os.environ.get("H3139_COMBO")=="1"
    dense=combo or os.environ.get("H3138_DENSE")=="1"
    objects_on=sweep or compact or dense
    capped=sweep or dense
    measure_cpu=equal or compact or dense
    order="ABCCBA" if confirm and not sweep else ORDER
    # Rotate the forward half across hosts; reverse the second half to balance its time position.
    if objects_on or equal:
        base="ABC" if grade6 else "ABCD" if graded else "ABC" if symmetric else ORDER[:4] if equal or combo or not (compact or dense) else "ABC"
        offset=(replica-1)%len(base)
        shifted=base[offset:]+base[:offset]
        order=shifted+shifted[::-1]
    if product_trial:order="AA"
    scenes=SWEEP_SCENES if objects_on or equal else {k:v for k,v in SCENES.items() if not confirm or k!="ack-clean"}
    modes=({"A":(None,"ProductDefault",int(grade))} if product_trial else {"A":(None,"Original-640",int(grade)),"B":(None,"Original-896",int(grade)),
            "C":("12","FillFairGraded-640",int(grade)),"D":("12","FillFairGraded-896",int(grade))}
           if capacity_trial else {"A":(None,"Original",int(grade)),"B":("10","FillFair",int(grade)),
            "C":("12","FillFairGraded",int(grade)),"D":("13","FillFairPair",int(grade))}
           if graded else FAIR_MODES if fair else FILL_MODES if fill else EQUAL_MODES if equal else COMBO_MODES if combo else DENSE_MODES if dense else COMPACT_MODES if compact else SWEEP_MODES if sweep else {v:(policy,label,6) for v,(policy,label) in MODES.items()})
    dense_options=COMBO_CHOICES if combo else DENSE_CHOICES
    result={"source":sha,"replica":replica,"arch":platform.machine(),"cpu":cpu,"order":order,"confirm":confirm,
            "compact_timing":compact,"profile_sweep":sweep,"dense_profile_sweep":dense,"combined_holdout":combo,
            "down_post_loss_cap_mbit":DOWN_CAP_MBIT if capped else None,
            "equal_redundancy":equal,"work_conserving_trial":fill,"queued_repair_fairness_trial":fair,"symmetric_policy":symmetric,"grade_pressure_comparison":int(grade) if graded else None,"capacity_comparison":capacity_trial,"product_default_trial":product_trial,"requested_rtt_ms":requested_rtt,
            "parallel_bulk_streams":EQUAL_STREAMS if equal else 1,
            "seconds_per_leg":seconds,"phase":"setup","cases":[],"errors":[]}
    runtime_env=dict(os.environ,LD_LIBRARY_PATH=str(binpath))
    runtime_env.pop("WBD_FEC_IDLE_REPAIR_SPREAD",None)
    runtime_env.pop("WBD_FEC_FIXED6_DENSE_PROFILE",None)
    runtime_env.pop("WBD_FEC_RX_ACTIVE_BLOCKS",None)
    if equal:
        runtime_env.update(WBD_FEC_RECOVERY_OBSERVE="1",WBD_M0_RX_PACKET_STATS="1")
    root_links=[];created=[];active={};pinbase=None;mounted=False
    scratch=tempfile.TemporaryDirectory(prefix="wbd-h3134-")
    tmp=Path(scratch.name)

    def run(*args, at=None, check=True, timeout=15):
        prefix=["ip","netns","exec",ns[at]] if at else []
        cp=subprocess.run(prefix+list(map(str,args)),check=False,timeout=timeout,
                          capture_output=True,text=True,env=runtime_env)
        if check and cp.returncode:
            raise RuntimeError(f"{args[0]} in {at or 'fixture'} rc={cp.returncode}: {cp.stderr[-700:]}")
        return cp

    def status():
        (evidence/"receipt.json").write_text(json.dumps(result,indent=2)+"\n")

    def spawn(role,where,log,*args,variant=None,dense_variant=None,rx_limit=None,app=False):
        spec=dict(runtime_env)
        if variant is not None:spec["WBD_FEC_IDLE_REPAIR_SPREAD"]=variant
        elif role in ("s","c") and not product_trial:
            # Preserve the explicit historical reference even after the
            # product default changes.
            spec["WBD_FEC_IDLE_REPAIR_SPREAD"]="0"
        if dense_variant is not None:spec["WBD_FEC_FIXED6_DENSE_PROFILE"]=dense_variant
        if rx_limit is not None:spec["WBD_FEC_RX_ACTIVE_BLOCKS"]=str(rx_limit)
        elif role in ("s","c") and not product_trial:spec["WBD_FEC_RX_ACTIVE_BLOCKS"]="640"
        core=cpu.get("app_server" if where=="s" else "app_client",cpu["app"]) if app else cpu[where]
        with log.open("w") as f:
            p=subprocess.Popen(["ip","netns","exec",ns[where],"taskset","-c",str(core),
                                *map(str,args)],env=spec,stdout=f,stderr=subprocess.STDOUT,start_new_session=True)
        active[role]=(p,log)
        return p

    def wait(role,predicate,timeout=45):
        p,log=active[role];end=time.monotonic()+timeout
        while time.monotonic()<end:
            text=log.read_text(errors="replace")
            if predicate(text):return text
            if p.poll() is not None:raise RuntimeError(f"{role} exited {p.returncode}: {text[-1400:]}")
            time.sleep(.08)
        raise RuntimeError(f"{role} did not reach expected ready: {log.read_text(errors='replace')[-1400:]}")

    def stop(role):
        item=active.pop(role,None)
        if item is None:return None,""
        p,log=item
        if p.poll() is None:p.terminate()
        try:rc=p.wait(timeout=10)
        except subprocess.TimeoutExpired:p.kill();p.wait();rc="forced"
        return rc,log.read_text(errors="replace")

    def link(w,a,b,ip_w,ip_r):
        x,y=f"a{w}{tag}",f"b{w}{tag}"
        run("ip","link","add",x,"type","veth","peer","name",y)
        root_links.extend((x,y))
        run("ip","link","set",x,"netns",ns[w]);root_links.remove(x)
        run("ip","link","set",y,"netns",ns["r"]);root_links.remove(y)
        for key,name,alias,addr in [(w,x,a,ip_w),("r",y,b,ip_r)]:
            run("ip","link","set",name,"name",alias,at=key)
            # Filters see physical logical segments, not TSO/GSO/GRO aggregates.
            run("ethtool","-K",alias,"gso","off","tso","off","gro","off",at=key)
            run("ip","addr","add",addr+"/30","dev",alias,at=key)
            run("ip","link","set",alias,"up",at=key)

    def pin():
        nonlocal pinbase,mounted
        p=tmp/"bpffs";p.mkdir()
        cp=run("mount","-t","bpf","bpf",p,check=False)
        if cp.returncode==0:pinbase=p;mounted=True;return
        system=Path("/sys/fs/bpf")
        if run("stat","-f","-c","%T",system).stdout.strip() not in ("bpf_fs","bpf"):
            raise RuntimeError("no BPF filesystem for isolated test")
        pinbase=system/f"wbd-h3134-{tag}"
        pinbase.mkdir()

    def ctrl(pin_dir, mode, port, seed, enabled):
        raw=struct.pack("=IIIIQ",enabled,mode,port,0,seed)
        run(bpftool,"map","update","pinned",pin_dir/"maps"/"loss_config",
            "key","hex","00","00","00","00","value","hex",*(f"{v:02x}" for v in raw))

    def install(pin_dir):
        pin_dir.mkdir()
        (pin_dir/"progs").mkdir();(pin_dir/"maps").mkdir()
        run(bpftool,"prog","loadall",obj,pin_dir/"progs","type","classifier","pinmaps",pin_dir/"maps")
        for dev,prog in (("rs","down_pair"),("rc","up_ack")):
            run("tc","qdisc","add","dev",dev,"clsact",at="r")
            run("tc","filter","add","dev",dev,"ingress","protocol","ip","pref","30",
                "bpf","da","pinned",pin_dir/"progs"/prog,at="r")

    def clean_filter(pin_dir):
        for dev in ("rs","rc"):run("tc","qdisc","del","dev",dev,"clsact",at="r",check=False)
        if pin_dir is not None and pin_dir.is_dir():
            for name in ("progs","maps"):
                d=pin_dir/name
                if d.is_dir():
                    for f in d.iterdir():f.unlink()
                    d.rmdir()
            pin_dir.rmdir()

    def counters(pin_dir,idx):
        data=json.loads(run(bpftool,"-j","map","lookup","pinned",pin_dir/"maps"/"loss_meter",
                        "key","hex",f"{idx:02x}","00","00","00").stdout)
        if isinstance(data,list):data=data[0]
        val=data.get("formatted",{}).get("value",data.get("value"))
        if isinstance(val,dict):return {k:int(val[k]) for k in STAT_FIELDS}
        if isinstance(val,list):
            raw=bytes(int(v,16) if isinstance(v,str) else v for v in val)
            return dict(zip(STAT_FIELDS,struct.unpack("=II"+"Q"*len(STAT_FIELDS),raw)[2:]))
        raise ValueError("no measured BPF counters")

    def qdisc():
        row=next(x for x in json.loads(run("tc","-s","-j","qdisc","show","dev","rc",at="r").stdout)
                 if x["kind"]=="netem")
        return {k:row[k] for k in ("bytes","packets","drops","overlimits","backlog","qlen") if k in row}

    def process_cpu():
        out={}
        ticks=os.sysconf("SC_CLK_TCK")
        for role in ("s","c"):
            pid=active[role][0].pid
            tail=Path(f"/proc/{pid}/stat").read_text().rsplit(")",1)[1].split()
            out[role]=(int(tail[11])+int(tail[12]))/ticks
        return out

    def cpudiff(before, after):
        return {k:round(after[k]-before[k],3) for k in before}

    def qdiff(before, after):
        return {k:after[k]-before[k] for k in ("bytes","packets","drops","overlimits")
                if k in before and k in after} | {"end_queue":after.get("qlen"),"end_backlog_bytes":after.get("backlog")}

    try:
        for k,name in ns.items():
            run("ip","netns","add",name);created.append(k)
            run("ip","link","set","lo","up",at=k)
        link("s","uplink","rs",SERVER,"192.0.2.1")
        link("c","uplink","rc",CLIENT,"198.51.100.1")
        run("ip","addr","add",ORIGIN+"/32","dev","lo",at="s")
        run("ip","route","add",CLIENT+"/32","via","192.0.2.1","dev","uplink",at="s")
        run("ip","route","add",SERVER+"/32","via","198.51.100.1","dev","uplink",at="c")
        run("sysctl","-qw","net.ipv4.ip_forward=1",at="r")
        for k in ns:
            if run("ip","-4","route","show","default",at=k).stdout.strip():
                raise RuntimeError("isolated fixture must have no exterior default route")
        # Populate the two path neighbours before delay applies to ARP.
        # This excludes cold address discovery, not any TCP traffic.
        run("ping","-4","-n","-c","1","-W","2",SERVER,at="c")
        run("ping","-4","-n","-c","1","-W","2",CLIENT,at="s")
        for d in ("rs","rc"):
            rate=["rate",f"{DOWN_CAP_MBIT}mbit"] if capped and d=="rc" else []
            run("tc","qdisc","add","dev",d,"root","netem","limit","100000" if equal else "30000" if compact else "10000","delay",f"{requested_rtt//2}ms",*rate,at="r")
        if equal:
            config=[run("tc","qdisc","show","dev",dev,at="r").stdout.strip() for dev in ("rs","rc")]
            if any(re.search(r"\brate\b",x,re.I) for x in config):
                raise RuntimeError("equal full-download fixture must have no artificial bandwidth cap")
            result["uncapped_qdisc"]=config
            print("H3140_UNCAPPED "+json.dumps(config),flush=True)
        if capped:
            config=run("tc","qdisc","show","dev","rc",at="r").stdout
            if not re.search(rf"\brate\s+{DOWN_CAP_MBIT}(?:\.0+)?Mbit\b",config,re.I):
                raise RuntimeError("downlink rate limiter readback did not match "+config)
            result["down_qdisc"]=config.strip()
            print("H3136_CAP "+json.dumps({"down_post_loss_cap_mbit":DOWN_CAP_MBIT,"qdisc":config.strip()}),flush=True)
        ping=run("env","LC_ALL=C","ping","-4","-n","-i","0.25","-c","5","-W","2",SERVER,at="c")
        samples=[float(v) for v in re.findall(r"time[=<]([0-9.]+)\s*ms",ping.stdout)]
        result["rtt_probe_ms_each"]=samples
        print("H3134_MEASURED_RTT "+json.dumps({"samples":samples,"ping":ping.stdout}),flush=True)
        if len(samples)!=5 or not all(requested_rtt-20<=v<=requested_rtt+40 for v in samples):
            raise RuntimeError(f"{requested_rtt} ms path not verified: "+str(samples))
        result["measured_base_rtt_ms"]=statistics.median(samples)
        pin()
        pw=secrets.token_hex(18)
        (tmp/"users.json").write_text(json.dumps({"lab":pw}));(tmp/"users.json").chmod(0o600)
        (tmp/"pw").write_text(pw+"\n");(tmp/"pw").chmod(0o600)
        run("openssl","req","-x509","-newkey","rsa:2048","-sha256","-days","1","-nodes",
            "-keyout",tmp/"tls.key","-out",tmp/"tls.crt","-subj","/CN="+SITE,
            "-addext","subjectAltName=DNS:"+SITE)
        run(binpath/"wbd-v4-server","--init-route-key-file",tmp/"route.hex",at="s")
        for k,addr in (("s",SERVER),("c",CLIENT)):
            # Same owned-namespace rule as the existing product fixture.
            run("iptables","-A","OUTPUT","-o","uplink","-s",addr,"-p","tcp","--sport",
                "443" if k=="s" else "43000:43047","--tcp-flags","RST","RST","-j","DROP",at=k)
        result["phase"]="both_endpoints"
        for si,(name,ack_mode) in enumerate(scenes.items()):
            for leg,variant in enumerate(order):
                index=si*len(order)+leg
                port=43000+index
                policy,label,fec=modes[variant]
                rx_limit=(896 if variant in ("B","D") else 640) if capacity_trial else None
                seed=(0x31470000 if product_trial else 0x31460000 if capacity_trial else 0x31450000 if grade6 else 0x31440000 if graded else 0x31430000 if symmetric else 0x31420000 if fair else 0x31410000 if fill else 0x31400000 if equal else 0x31390000 if combo else 0x31380000 if dense else 0x31370000 if compact else 0x31360000 if sweep else (0x31350000 if confirm else 0x31340000))+replica*1000+(
                    0 if confirm or objects_on or equal else si*10)+int(leg>=len(order)//2)
                attempt={"scenario":name,"leg":leg,"variant":variant,"policy":label,"profile":fec,
                         "seed":seed,"stage":"start","client_port":port,"endpoint_cpus":cpu,"rx_limit_requested":rx_limit}
                result["cases"].append(attempt)
                pin_dir=pinbase/f"trial{index}"
                common=["--raw-interface","uplink","--outer-mtu","1300","--server-name",SITE,
                        "--route-key-hex-file",tmp/"route.hex","--mode","fec-fixed","--fec-profile",str(fec)]
                try:
                    spawn("s","s",tmp/f"s{index}.log",binpath/"wbd-v4-server","--local-ip",SERVER,
                          "--local-port","443","--tun-name","wbdfecs0","--tun-ipv4","10.66.0.1/24",
                          "--lease-pool","10.66.0.128/25","--users-file",tmp/"users.json","--full-cone=false",
                          "--tls-cert",tmp/"tls.crt","--tls-key",tmp/"tls.key",*common,variant=policy,
                          dense_variant=dense_options.get(variant) if dense else None,rx_limit=rx_limit)
                    wait("s",lambda x:"V4_PUBLIC_MULTI_SERVER_READY" in x)
                    spawn("c","c",tmp/f"c{index}.log",binpath/"wbd-v4-client","--local-ip",CLIENT,
                          "--local-port",port,"--peer-ip",SERVER,"--peer-port","443",
                          "--tun-name","wbdfeccl0","--auto-ip","--installation-id-file",tmp/"install",
                          "--tls-verify-server","--tls-ca-pem",tmp/"tls.crt","--username","lab",
                          "--password-file",tmp/"pw",*common,variant=policy if symmetric else None,rx_limit=rx_limit)
                    log=wait("c",lambda x:"V4_ORIGINAL_GO_CLIENT_NATIVE_READY" in x and bool(LEASE.search(x)))
                    lease=LEASE.search(log)[1]
                    wait("s",lambda x:"V4_PUBLIC_MULTI_SESSION_READY" in x)
                    run("ip","route","replace",ORIGIN+"/32","dev","wbdfeccl0","src",lease,at="c")
                    route=run("ip","route","get",ORIGIN,at="c").stdout
                    if "dev wbdfeccl0" not in route:raise RuntimeError("the application did not select the authenticated TUN")
                    attempt["stage"]="both_ready";attempt["route_and_peer_verified"]=True
                    workload=["origin-multi",EQUAL_STREAMS] if equal else ["origin"]
                    spawn("origin","s",tmp/f"o{index}.log",sys.executable,"-u",SELF,*workload,app=True)
                    wait("origin",lambda x:"ORIGIN_READY" in x,8)
                    if dense:
                        spawn("mixed-origin","s",tmp/f"mix-origin{index}.log",sys.executable,"-u",SELF,
                              "origin-objects",MIXED_PORT,app=True)
                        wait("mixed-origin",lambda x:"ORIGIN_READY" in x,8)
                    install(pin_dir);ctrl(pin_dir,ack_mode,port,seed,1)
                    before=qdisc() if objects_on or equal else None
                    cpu_before=process_cpu() if measure_cpu else None
                    if dense:
                        # Even six deadline-limited requests fit within the 32 s download.
                        spawn("mixed-client","c",tmp/f"mix-client{index}.log",sys.executable,"-u",SELF,
                              "objects",MIXED_PORT,MIXED_OBJECTS,6,app=True)
                    workload=["consumer-multi",seconds,EQUAL_STREAMS] if equal else ["consumer",seconds]
                    out=run("taskset","-c",str(cpu.get("app_client",cpu["app"])),sys.executable,SELF,*workload,
                            at="c",timeout=seconds+7)
                    attempt["tcp"]=json.loads(out.stdout.rstrip().splitlines()[-1])
                    if measure_cpu:
                        attempt["bulk_cpu_seconds"]=cpudiff(cpu_before,process_cpu())
                    if dense:
                        raw=wait("mixed-client",lambda x:x.lstrip().startswith("[") and x.rstrip().endswith("]"),3)
                        mixed=json.loads(raw)
                        if len(mixed)!=MIXED_OBJECTS or not all(
                            attempt["tcp"]["monotonic_start_s"]+4<=row["monotonic_start_s"]<=row["monotonic_end_s"]
                            <=attempt["tcp"]["monotonic_end_s"] for row in mixed
                        ):
                            raise RuntimeError("small-object phase was not concurrent with steady bulk")
                        attempt["mixed_objects"]=mixed
                        attempt["mixed_stats"]=summarize_objects(mixed)
                        stop("mixed-client");stop("mixed-origin")
                    ctrl(pin_dir,ack_mode,port,seed,0)
                    attempt["down"]=counters(pin_dir,0);attempt["reverse"]=counters(pin_dir,1)
                    for row in ("down","reverse"):
                        if attempt[row]["gso"] or attempt[row]["clock_skew"]:
                            raise RuntimeError("invalid impairment observation: GSO segments or nonmonotone timestamps")
                    if attempt["down"]["eligible"]<40:
                        raise RuntimeError("too few real downlink samples")
                    if ack_mode==0 and attempt["reverse"]["dropped"] or ack_mode==1 and attempt["reverse"]["data_dropped"]:
                        raise RuntimeError("reverse classifier is out of scope")
                    if equal:
                        attempt["bulk_qdisc"]=qdiff(before,qdisc())
                        if attempt["tcp"]["streams"]!=EQUAL_STREAMS:
                            raise RuntimeError("not all four application flows were measured")
                        # A stalled flow is an outcome; a wrong byte raises
                        # independently and invalidates the experiment.
                    if objects_on:
                        attempt["bulk_qdisc"]=qdiff(before,qdisc())
                        stop("origin")
                        # Delimit the object phase from the bulk queue and give it its own RNG/counters.
                        end=time.monotonic()+2
                        while qdisc().get("qlen",0)>4 and time.monotonic()<end:
                            time.sleep(.10)
                        attempt["object_phase_start_queue"]=qdisc().get("qlen")
                        clean_filter(pin_dir)
                        spawn("origin","s",tmp/f"obj{index}.log",sys.executable,"-u",SELF,"origin-objects",app=True)
                        wait("origin",lambda x:"ORIGIN_READY" in x,8)
                        install(pin_dir);ctrl(pin_dir,ack_mode,port,seed^0x313601000000,1)
                        before=qdisc()
                        cpu_before=process_cpu() if measure_cpu else None
                        out=run("taskset","-c",str(cpu["app"]),sys.executable,SELF,"objects",
                                at="c",timeout=OBJECTS*(OBJECT_DEADLINE+.12)+7)
                        attempt["objects"]=json.loads(out.stdout.rstrip().splitlines()[-1])
                        if measure_cpu:
                            attempt["objects_cpu_seconds"]=cpudiff(cpu_before,process_cpu())
                        if len(attempt["objects"])!=OBJECTS:
                            raise RuntimeError("missing small-object observations")
                        ctrl(pin_dir,ack_mode,port,seed,0)
                        attempt["object_stats"]=summarize_objects(attempt["objects"])
                        attempt["objects_qdisc"]=qdiff(before,qdisc())
                        attempt["objects_down"]=counters(pin_dir,0)
                        attempt["objects_reverse"]=counters(pin_dir,1)
                        for row in ("objects_down","objects_reverse"):
                            if attempt[row]["gso"] or attempt[row]["clock_skew"]:
                                raise RuntimeError("invalid object impairment observation")
                    attempt["stage"]="traffic_observed"
                except Exception as exc:
                    attempt["failure"]=str(exc)[:1800]
                finally:
                    clean_filter(pin_dir)
                    stop("mixed-client");stop("mixed-origin")
                    o_rc,o_text=stop("origin");c_rc,c_text=stop("c");s_rc,s_text=stop("s")
                    attempt["stopped"]=[c_rc,s_rc]
                    attempt["native"]={k:[line for line in log.splitlines() if any(x in line for x in SELECTED)][-24:]
                                       for k,log in (("client",c_text),("server",s_text))}
                    if attempt["stage"]=="traffic_observed":
                        if "WBD_FEC_MAX_PIPELINE_START depth=2" not in s_text:
                            attempt["failure"]="native FEC writer was not observed"
                        native_label={"1":"First","2":"Window","3":"Hybrid","4":"Compact","5":"PairAware","6":"PairHold","7":"Fill","8":"FillPair","9":"FillPairLong","10":"FillFair","11":"FillFair16","12":"FillFairGraded","13":"FillFairPair"}.get(policy,label)
                        if policy is not None and f"policy={native_label} " not in s_text:
                            attempt["failure"]="requested native policy was not observed"
                        if policy is None and "WBD_FEC_IDLE_REPAIR_SPREAD active=" in s_text:
                            attempt["failure"]="baseline inadvertently enabled the test strategy"
                        if symmetric:
                            marker="WBD_FEC_IDLE_REPAIR_SPREAD active="
                            def correct(log):
                                if product_trial:
                                    return "WBD_FEC_PRODUCT_PRESSURE mode=normal policy=FillFairGraded" in log and marker not in log
                                return f"policy={native_label} " in log if policy is not None else marker not in log and ("WBD_FEC_PRODUCT_PRESSURE mode=normal" not in log or "WBD_FEC_PRODUCT_PRESSURE mode=normal policy=Original" in log)
                            attempt["applied_policy_verified"]={"server":correct(s_text),"client":correct(c_text)}
                            if not all(attempt["applied_policy_verified"].values()):
                                attempt["failure"]="both endpoints must use the exact same policy"
                            if "WBD_FEC_MAX_PIPELINE_START depth=2" not in c_text:
                                attempt["failure"]="client P2 native writer was not observed"
                        if objects_on or equal:
                            got_server=bool(re.search(rf"V4_PUBLIC_MULTI_NATIVE_FEC_EFFECTIVE role=server [^\n]*profile={fec} [^\n]*pending=false",s_text))
                            got_client=bool(re.search(rf"V4_PUBLIC_FEC2_READBACK role=client [^\n]*profile={fec} [^\n]*pending=false",c_text))
                            attempt["applied_profile_verified"]={"server":got_server,"client":got_client}
                            if not got_server or not got_client:
                                attempt["failure"]=f"expected applied profile {fec} missing: server={got_server} client={got_client}"
                        if dense:
                            wanted=dense_options.get(variant)
                            count=re.search(r"WBD_FEC_FIXED6_DENSE_STOP full_mtu_blocks=([1-9][0-9]*)",s_text)
                            attempt["trimmed_full_blocks"]=int(count[1]) if count else 0
                            cp=re.search(r"WBD_FEC_MAX_PIPELINE_STOP [^\n]*source_copied=(\d+) repair_copied=(\d+)",s_text)
                            if cp:attempt["server_m4_copies"]={"source":int(cp[1]),"repair":int(cp[2])}
                            if wanted is not None and (
                                f"WBD_FEC_FIXED6_DENSE active=1 full_profile={wanted} " not in s_text or not count
                            ):
                                attempt["failure"]="dense profile did not apply to a genuine full block"
                            if wanted is None and "WBD_FEC_FIXED6_DENSE active=1" in s_text:
                                attempt["failure"]="dense profile contaminated the control"
                        if equal:
                            def fields_after(text,marker):
                                line=next((x for x in text.splitlines() if marker in x),"")
                                nums={k:int(v) for k,v in re.findall(r"(\w+)=(\d+)",line)}
                                hist=re.search(r"decode_age_bins=(\[[^\]]+\])",line)
                                if hist:nums["decode_age_bins"]=json.loads(hist[1])
                                return nums
                            attempt["rx_recovery"]=fields_after(c_text,"WBD_FEC_RECOVERY_SAMPLE role=client ")
                            attempt["rx_capacity"]=fields_after(c_text,"V4_PUBLIC_FEC2_RX_CAP role=client ")
                            attempt["rx_kernel"]=fields_after(c_text,"WBD_M0_RAW_RX_PACKET_STATS ")
                            attempt["tx_pair_order"]=fields_after(s_text,"WBD_FEC_PAIR_ORDER ")
                            attempt["tx_copies"]=fields_after(s_text,"WBD_FEC_MAX_PIPELINE_STOP ")
                            attempt["tx_repair"]=fields_after(s_text,"WBD_H3066_FIXED_REPAIR_STOP ")
                            if symmetric:
                                attempt["client_tx_repair"]=fields_after(c_text,"WBD_H3066_FIXED_REPAIR_STOP ")
                                attempt["client_tx_copies"]=fields_after(c_text,"WBD_FEC_MAX_PIPELINE_STOP ")
                                attempt["server_rx_recovery"]=fields_after(s_text,"WBD_FEC_RECOVERY_SAMPLE role=server ")
                                attempt["server_rx_capacity"]=fields_after(s_text,"V4_PUBLIC_FEC2_RX_CAP role=server ")
                                if capacity_trial or product_trial:
                                    cap={"client":attempt["rx_capacity"],"server":attempt["server_rx_capacity"]}
                                    rec={"client":attempt["rx_recovery"],"server":attempt["server_rx_recovery"]}
                                    attempt["rx_limit_applied"]={k:v.get("active_limit") for k,v in cap.items()}
                                    if any(v!=(896 if product_trial else rx_limit) for v in attempt["rx_limit_applied"].values()):
                                        attempt["failure"]="both endpoints must report the requested live group limit"
                                    for role in ("client", "server"):
                                        kinds=("pressure_complete","pressure_incomplete","pressure_unknown")
                                        if any(k not in rec[role] for k in kinds) or sum(rec[role].get(k,0) for k in kinds)!=cap[role].get("pressure_evicted"):
                                            attempt["failure"]="pressure retirement classification missing or inconsistent"
                                if (not attempt["client_tx_repair"].get("planned") or
                                    not attempt["client_tx_copies"].get("source_copied") or
                                    "full_blocks" not in attempt["server_rx_recovery"]):
                                    attempt["failure"]="missing genuine reverse endpoint repair and receive observation"
                                if "WBD_FEC_FIXED6_DENSE active=1" in c_text:
                                    attempt["failure"]="client dense alteration contaminated the equal-grade comparison"
                            if not attempt["rx_recovery"].get("full_blocks") or not attempt["tx_copies"].get("source_copied") or not attempt["tx_repair"].get("planned"):
                                attempt["failure"]="missing mature, actual equal-FEC owner observation"
                            if "WBD_FEC_FIXED6_DENSE active=1" in s_text:
                                attempt["failure"]="unexpected density reduction in identical grade test"
                        if c_rc!=0 or s_rc!=0:
                            attempt["failure"]="client or server Stop did not finish normally"
                    status()
                    summary={"scene":name,"leg":leg,"mode":variant,"stage":attempt["stage"],
                             "tcp":attempt.get("tcp"),"down":attempt.get("down"),"reverse":attempt.get("reverse"),
                             "failure":attempt.get("failure"),"stop":attempt["stopped"]}
                    if objects_on:
                        summary.update(seed=seed,profile=fec,label=label,applied=attempt.get("applied_profile_verified"),
                                       objects=attempt.get("object_stats"),
                                       object_rows=attempt.get("objects"),bulk_qdisc=attempt.get("bulk_qdisc"),
                                       object_qdisc=attempt.get("objects_qdisc"),
                                       object_phase_start_queue=attempt.get("object_phase_start_queue"),
                                       objects_down=attempt.get("objects_down"),objects_reverse=attempt.get("objects_reverse"))
                    if measure_cpu:
                        summary.update(bulk_cpu_seconds=attempt.get("bulk_cpu_seconds"),
                                       objects_cpu_seconds=attempt.get("objects_cpu_seconds"))
                    if dense:
                        summary.update(mixed=attempt.get("mixed_stats"),mixed_rows=attempt.get("mixed_objects"),
                                       trimmed_full_blocks=attempt.get("trimmed_full_blocks"),
                                       server_m4_copies=attempt.get("server_m4_copies"))
                    if equal:
                        for key in ("rx_recovery","rx_capacity","rx_kernel","tx_pair_order","tx_copies","tx_repair","bulk_qdisc"):
                            summary[key]=attempt.get(key)
                        summary.update(seed=seed,profile=fec,label=label,applied=attempt.get("applied_profile_verified"))
                        if symmetric:
                            for key in ("applied_policy_verified","client_tx_repair","client_tx_copies","server_rx_recovery","server_rx_capacity"):
                                summary[key]=attempt.get(key)
                        if capacity_trial or product_trial:
                            summary["rtt_ms"]=requested_rtt
                            summary["rx_limit_requested"]=896 if product_trial else rx_limit
                            summary["rx_limit_applied"]=attempt.get("rx_limit_applied")
                    prefix="H3147_LIVE_LEG " if product_trial else "H3146_LIVE_LEG " if capacity_trial else "H3145_LIVE_LEG " if grade6 else "H3144_LIVE_LEG " if graded else "H3143_LIVE_LEG " if symmetric else "H3142_LIVE_LEG " if fair else "H3141_LIVE_LEG " if fill else "H3140_LIVE_LEG " if equal else "H3139_LIVE_LEG " if combo else "H3138_LIVE_LEG " if dense else "H3137_LIVE_LEG " if compact else "H3136_LIVE_LEG " if sweep else "H3134_LIVE_LEG "
                    print(prefix+json.dumps(summary,separators=(",",":")),flush=True)
                if "failure" in attempt:
                    raise RuntimeError(f"{name} {variant} {leg}: {attempt['failure']}")

        batches={}
        for scene in scenes:
            cases=[c for c in result["cases"] if c["scenario"]==scene]
            metrics={}
            for v in dict.fromkeys(order):
                _,label,_=modes[v]
                pairs=[c for c in cases if c["variant"]==v]
                assert len(pairs)==2
                metrics[label]={k:statistics.median(t["tcp"][k] for t in pairs)
                    for k in ("mbps","steady_mbps","bytes") if all(t["tcp"].get(k) is not None for t in pairs)}
                metrics[label]["first_data_ms_each"]=[t["tcp"]["first_data_ms"] for t in pairs]
                metrics[label]["body_verified_each"]=[t["tcp"]["body_verified"] for t in pairs]
                for direction in ("down","reverse"):
                    metrics[label][direction]={k:sum(c[direction][k] for c in pairs)
                        for k in ("all","eligible","dropped","pairs","first_missing","both_missing","pure_dropped","data_dropped")}
                if objects_on:
                    metrics[label]["objects"]=summarize_objects([r for c in pairs for r in c["objects"]])
                if dense:
                    metrics[label]["mixed"]=summarize_objects([r for c in pairs for r in c["mixed_objects"]])
            batches[scene]=metrics
            prefix="H3147_LIVE_SUMMARY " if product_trial else "H3146_LIVE_SUMMARY " if capacity_trial else "H3145_LIVE_SUMMARY " if grade6 else "H3144_LIVE_SUMMARY " if graded else "H3143_LIVE_SUMMARY " if symmetric else "H3142_LIVE_SUMMARY " if fair else "H3141_LIVE_SUMMARY " if fill else "H3140_LIVE_SUMMARY " if equal else "H3139_LIVE_SUMMARY " if combo else "H3138_LIVE_SUMMARY " if dense else "H3137_LIVE_SUMMARY " if compact else "H3136_LIVE_SUMMARY " if sweep else "H3134_LIVE_SUMMARY "
            print(prefix+json.dumps({"scene":scene,"results":metrics},separators=(",",":")),flush=True)
        result["summary"]=batches;result["phase"]="done"
    except BaseException as exc:
        result["errors"].append(str(exc));raise
    finally:
        for role in list(active):stop(role)
        for link_name in root_links:run("ip","link","del",link_name,check=False)
        for k in reversed(created):run("ip","netns","del",ns[k],check=False)
        if pinbase is not None:
            for trial in pinbase.glob("trial*"):clean_filter(trial)
            if mounted:run("umount",pinbase);pinbase.rmdir()
            else:pinbase.rmdir()
        scratch.cleanup()
        result["cleaned"]=all(run("ip","netns","exec",name,"true",check=False).returncode!=0 for name in ns.values())
        status()
        if not result["cleaned"]:raise RuntimeError("isolated namespace cleanup incomplete")

if __name__=="__main__":
    if sys.argv[1]=="origin":origin()
    elif sys.argv[1]=="origin-multi":origin_multi(int(sys.argv[2]))
    elif sys.argv[1]=="consumer":consumer(float(sys.argv[2]))
    elif sys.argv[1]=="consumer-multi":consumer_multi(float(sys.argv[2]),int(sys.argv[3]))
    elif sys.argv[1]=="origin-objects":origin_objects(*map(int,sys.argv[2:]))
    elif sys.argv[1]=="objects":objects(*map(int,sys.argv[2:]))
    else:runner(Path(sys.argv[1]),Path(sys.argv[2]),Path(sys.argv[3]),sys.argv[4],int(sys.argv[5]),float(sys.argv[6]))
