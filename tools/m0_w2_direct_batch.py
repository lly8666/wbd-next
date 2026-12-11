"""H2615 real Direct batch. Frozen product arms, no new product code.
Windows application sockets -> real Wintun or bare interface -> one WSL origin.
Per job sequential arms, independent workload jobs, explicit partial receipts.
"""
import concurrent.futures as cf
import hashlib, json, os, pathlib, re, shutil, signal, socket, socketserver, struct, subprocess, sys, threading, time
def owned_shared_tun_cpu(pid,start_ticks):
    proc=pathlib.Path("/proc")/str(pid)
    def stat(path):
        return (path/"stat").read_text().rsplit(")",1)[1].split()
    assert int(stat(proc)[19])==start_ticks,"routed server PID identity changed"
    # Linux comm truncates to 15 chars. Shared TUN is unique; the two M4
    # worker names are NOT distinct here and are never attributed from /proc.
    [task]=[x.parent for x in (proc/"task").glob("*/comm") if x.read_text().strip()=="wbd-v4-shared-t"]
    born=int(stat(task)[19])
    hz=os.sysconf("SC_CLK_TCK")
    def read():
        ticks=stat(task)
        assert int(ticks[19])==born,"routed Shared-TUN task identity changed"
        try:
            run,wait,_=map(int,(task/"schedstat").read_text().split())
        except FileNotFoundError:run=wait=None
        return {"monotonic_ns":time.monotonic_ns(),"tid":int(task.name),"start_ticks":born,
            "hz":hz,"user_ticks":int(ticks[11]),"system_ticks":int(ticks[12]),"sched_run_ns":run,"sched_wait_ns":wait}
    return read

def observe_routed_l4(seconds,proc_identity=None,cpu100_identity=None):
    # Scoped netem/owned-thread statistics, never a network capture. Stdin stops this WSL child.
    import select
    from m0_w3_wsl_l4_path import QDEVS, snapshot
    shared_cpu=owned_shared_tun_cpu(*proc_identity) if proc_identity else None
    cpu100=None
    if cpu100_identity:
        from m0_w3_cpu100_fixture import guest_cpu_sampler
        cpu100=guest_cpu_sampler(cpu100_identity)
    until=time.monotonic()+seconds
    while (tick:=time.monotonic())<until:
        sample=snapshot()
        row={"wall_unix":sample["wall_unix"],"qdiscs":{
            dev:{k:sample["qdiscs"][dev][k] for k in ("packets","drops","backlog","qlen")}
            for dev in QDEVS}}
        if shared_cpu:row["shared_tun_cpu"]=shared_cpu()
        if cpu100:row["cpu100_guest"]=cpu100()
        print(json.dumps(row),flush=True)
        if select.select([0],[],[],max(0,1-(time.monotonic()-tick)))[0]:
            break

def routed_tx_perf_preflight():
    # Never install tools, change sysctls/permissions, or search the checkout.
    kernel=pathlib.Path("/usr/lib/linux-tools")/os.uname().release/"perf"
    versions=sorted(pathlib.Path("/usr/lib").glob("linux-tools-*/perf"),reverse=True)
    def stock_elf(p):
        if not (p.is_file() and os.access(p,os.X_OK) and p.stat().st_uid==0
                and not p.stat().st_mode&0o022 and p.resolve().is_relative_to("/usr")):return False
        with p.open("rb") as f:return f.read(4)==b"\x7fELF"
    perf=next((p.resolve() for p in (kernel,*versions,pathlib.Path("/usr/bin/perf")) if stock_elf(p)),None)
    if perf is None:return {"status":"NOT_RUN_NO_EXISTING_WSL_PERF"}
    # Preflight the same event and attach permissions, on our own tiny child.
    with subprocess.Popen([sys.executable,"-c","import time\nt=time.monotonic()+0.70\nwhile time.monotonic()<t: pass"],
                     stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL) as child:
        try:
            probe=subprocess.run([str(perf),"stat","-x",";", "-e","cpu-clock","-t",str(child.pid),"--","/usr/bin/sleep","0.25"],
                capture_output=True,text=True,timeout=3,env={**os.environ,"LC_ALL":"C"})
        except subprocess.TimeoutExpired:
            return {"status":"NOT_RUN_WSL_PERF_PREFLIGHT_TIMEOUT"}
    line=next((x for x in probe.stderr.splitlines() if ";cpu-clock;" in x),"")
    actual=re.match(r"\s*(\d+(?:\.\d+)?)\s*;",line)
    if probe.returncode or not actual or float(actual[1])<=0:
        return {"status":"NOT_RUN_WSL_PERF_EVENT_OR_ATTACH_UNAVAILABLE","perf_rc":probe.returncode}
    return {"status":"READY","path":str(perf),"sha256":hashlib.sha256(perf.read_bytes()).hexdigest()}

def routed_tx_perf_owner(server_log,proc,proc_birth,now):
    def fields(task):return (task/"stat").read_text().rsplit(")",1)[1].split()
    if int(fields(proc)[19])!=proc_birth or (proc/"exe").resolve().name!="wbd-v4-server":return None
    prefix="V4_PUBLIC_M4_EXTERNAL_STAGE_DIAG role=server "
    lines=[l for l in server_log.splitlines(keepends=True) if l.endswith("\n") and l.startswith(prefix)][-2:]
    if len(lines)!=2:return None
    a,b=({k:int(v) for k,v in re.findall(r"(\w+)=(\d+)",l)} for l in lines)
    age=now-b["mono_ns"];cpu=b["tx_worker_cpu_ns"]
    if not (0<=age<=1_000_000_000 and cpu>=5_000_000_000 and a["generation"]==b["generation"]
            and a["client_port"]==b["client_port"] and b["source_queued"]-a["source_queued"]>=256):
        return None
    candidates=[]
    for comm in (proc/"task").glob("*/comm"):
        try:
            if comm.read_text().strip()!="wbd-original-m4":continue
            task=comm.parent
            run_ns=int((task/"schedstat").read_text().split()[0])
            if abs(run_ns-cpu)<=age+200_000_000:
                candidates.append((int(task.name),int(fields(task)[19])))
        except FileNotFoundError:continue
    if len(candidates)!=1:return None
    tid,birth=candidates[0]
    return {"tid":tid,"start_ticks":birth,"official_tx_cpu_ns":cpu,"official_sample_age_ns":age}

def routed_tx_perf_leaf(script,pid,tid):
    # H2748 archived perf-script columns; discard addresses, never record stacks or payload.
    from collections import Counter
    events=[]
    for line in script.splitlines():
        if not line.strip():continue
        m=re.fullmatch(r"\s*wbd-original-m4\s+(\d+)/(\d+)\s+(\d+\.\d+):\s+cpu-clock:\s+(?:0x)?[0-9a-fA-F]+\s+(.+?)\s+\(([^()]*)\)\s*",line)
        if not m or (int(m[1]),int(m[2]))!=(pid,tid):return {"status":"NOT_USABLE_SAMPLE_TID_OR_FORMAT"}
        sym=re.sub(r"\+0x[0-9a-fA-F]+$","",m[4]);dso=pathlib.Path(m[5]).name
        if sym in ("[unknown]","unknown") or re.fullmatch(r"(?:0x)?[0-9a-fA-F]+",sym):sym="[unknown]"
        events.append((float(m[3]),dso,sym))
    if not events:return {"status":"NOT_USABLE_NO_SAMPLES"}
    mid=(events[0][0]+events[-1][0])/2
    total=Counter((d,s) for _,d,s in events)
    first=Counter((d,s) for t,d,s in events if t<mid)
    known=sum(n for (_,s),n in total.items() if s!="[unknown]")
    return {"status":"RECORDED" if len(events)>=500 and known>=0.8*len(events) and 0<first.total()<len(events) else "NOT_USABLE_SYMBOL_COVERAGE",
        "samples":len(events),"symbolized":known,"first_half_samples":first.total(),
        "top_leaves":[{"dso":d,"symbol":s,"count":n,"pct":100*n/len(events),"first_half":first[d,s],"second_half":n-first[d,s]}
            for (d,s),n in total.most_common(16)]}

def routed_tx_perf_record(perf,perf_sha,pid,proc_birth,product_log):
    import tempfile
    tool=pathlib.Path(perf)
    if hashlib.sha256(tool.read_bytes()).hexdigest()!=perf_sha:return {"status":"NOT_RUN_WSL_PERF_BINARY_CHANGED"}
    proc=pathlib.Path("/proc")/str(pid)
    product=pathlib.Path(product_log).read_text(errors="replace")
    owner=routed_tx_perf_owner(product,proc,proc_birth,time.monotonic_ns())
    if not owner:return {"status":"NOT_RUN_TX_ROLE_OR_REAL_LOAD_UNPROVEN"}
    tid=owner["tid"];task=proc/"task"/str(tid)
    def same():
        return int((proc/"stat").read_text().rsplit(")",1)[1].split()[19])==proc_birth and \
            int((task/"stat").read_text().rsplit(")",1)[1].split()[19])==owner["start_ticks"]
    if not same():return {"status":"NOT_RUN_TX_TASK_CHANGED"}
    with tempfile.TemporaryDirectory(prefix="wbd-owned-tx-perf-") as temp:
        data=str(pathlib.Path(temp)/"tx.perf")
        start=time.monotonic_ns()
        try:
            rec=subprocess.run([perf,"record","-e","cpu-clock","-F","99","--no-inherit","-t",str(tid),
                "-o",data,"--","/usr/bin/sleep","8"],capture_output=True,text=True,timeout=9.5)
        except subprocess.TimeoutExpired:
            return {"status":"NOT_USABLE_TX_PERF_TIMEOUT",**owner}
        end=time.monotonic_ns()
        scope={"frequency_hz":99,"profile_start_ns":start,"profile_end_ns":end,**owner}
        if rec.returncode or end-start>10_000_000_000 or not same():
            return {"status":"NOT_USABLE_TX_PERF_EXIT_OR_IDENTITY","perf_rc":rec.returncode,**scope}
        out=subprocess.run([perf,"script","--ns","-F","comm,pid,tid,time,event,ip,sym,dso","-i",data],
            capture_output=True,text=True,timeout=4)
        if out.returncode:return {"status":"NOT_USABLE_PERF_SYMBOLIZE","perf_script_rc":out.returncode,**scope}
        return {**routed_tx_perf_leaf(out.stdout,pid,tid),**scope}

def routed_tx_perf_window(profile,sender):
    if profile["status"]!="RECORDED":return profile
    begin=round(sender["window_start_monotonic_s"]*1e9)
    end=begin+round(sender["elapsed_s"]*1e9)
    a,b=profile["profile_start_ns"],profile["profile_end_ns"]
    if not begin+2_000_000_000<=a<b<=end-2_000_000_000 or b-a>10_000_000_000:
        return {"status":"NOT_USABLE_OUTSIDE_ACTUAL_TX_WINDOW"}
    return {**profile,"active_sender_offsets_s":[(a-begin)/1e9,(b-begin)/1e9],
        "scope":"ONE_ACTUAL_LINUX_TX_ROLE_LEAF_SAMPLE_DIAGNOSTIC_ONLY"}

if __name__=="__main__" and sys.argv[1:2]==["probe-routed-tx-perf"]:
    print(json.dumps(routed_tx_perf_preflight()),flush=True)
    sys.exit(0)
if __name__=="__main__" and sys.argv[1:2]==["record-routed-tx-perf"]:
    perf,sha,pid,birth,log=sys.argv[2:]
    print(json.dumps(routed_tx_perf_record(perf,sha,int(pid),int(birth),log)),flush=True)
    sys.exit(0)

if __name__=="__main__" and sys.argv[1:2]==["observe-routed-l4"]:
    if sys.argv[3:4]==["cpu100"]:
        observe_routed_l4(int(sys.argv[2]),cpu100_identity=tuple(map(int,sys.argv[4:])))
    else:observe_routed_l4(int(sys.argv[2]),tuple(map(int,sys.argv[3:])) or None)
    sys.exit(0)

from m0_winxdp_pressure_tcp import exchange, active, summarize
SCENE=os.environ["WBD_DIRECT_BATCH"]
ROUTED_L4=os.environ.get("WBD_W3_ROUTED_L4")=="1"
ROUTED_L4_POSTREADY_ISOLATION=os.environ.get("WBD_W3_ROUTED_L4_POSTREADY_ISOLATION")=="1"
ROUTED_L4_GAP_DIAG=os.environ.get("WBD_W3_ROUTED_L4_GAP_DIAG")=="1"
ROUTED_NORMAL_TCP300=os.environ.get("WBD_W3_NORMAL_TCP300")=="1"
ROUTED_NORMAL_TCP300_GE0=os.environ.get("WBD_W3_NORMAL_TCP300_GE0")=="1"
STOCK80_TCP300=os.environ.get("WBD_W3_STOCK80_TCP300")=="1"
SPLICE26_BBR=os.environ.get("WBD_M0_SPLICE26_BBR")=="1"
STOCK80_MBPS=80
UP_PROBE300=os.environ.get("WBD_W3_UP_PROBE300")=="1"
INNER_STALL=os.environ.get("WBD_W3_INNER_STALL")=="1"
INNER_HEAD_UP=os.environ.get("WBD_W3_INNER_HEAD_UP")=="1"
LINUX_FULL_HEAD=os.environ.get("WBD_W3_LINUX_FULL_HEAD")=="1"
GE0_JITTER_CONTROL=os.environ.get("WBD_W3_GE0_JITTER_CONTROL")=="1"
GE0_LEAF_CALIBRATION=os.environ.get("WBD_W3_GE0_LEAF_CALIBRATION")=="1"
GE0_ROUTE_TAPS=os.environ.get("WBD_W3_GE0_ROUTE_TAPS")=="1"
GE0_ROUTE4=os.environ.get("WBD_W3_GE0_ROUTE4")=="1"
GE0_ROUTE4_FIXED=os.environ.get("WBD_W3_GE0_ROUTE4_FIXED")=="1"
GE0_ROUTE4_PRESSURE=os.environ.get("WBD_W3_GE0_ROUTE4_PRESSURE")=="1"
WITNESS80=os.environ.get("WBD_W3_GE20_RTO80")=="1"
WITNESS_AFLOAD=os.environ.get("WBD_W3_GE20_AFLOAD")=="1"
HELD_HEAD=os.environ.get("WBD_W3_HELD_HEAD96")=="1"
HELD_MULTI=os.environ.get("WBD_W3_HELD_HEAD180")=="1"
HELD300=os.environ.get("WBD_W3_HELD_HEAD300")=="1"
DOWN_APP_GAP=os.environ.get("WBD_W3_DOWN_APP_GAP")=="1"
DOWN_ACK_MODE=os.environ.get("WBD_W3_DOWN_ACK_MODE","")
DOWN_ACK_CAL=DOWN_ACK_MODE=="calibration"
DOWN_ACK_SUBMIT_CAL=os.environ.get("WBD_W3_DOWN_ACK_CAL_SUBMIT")=="1"
assert not DOWN_ACK_SUBMIT_CAL or DOWN_ACK_CAL
assert DOWN_ACK_MODE in ("","below","calibration")
assert not DOWN_ACK_MODE or (HELD300 and DOWN_APP_GAP==(DOWN_ACK_MODE=="below"))
assert not DOWN_APP_GAP or HELD300
assert not HELD_MULTI or HELD_HEAD
assert not HELD300 or (HELD_MULTI and HELD_HEAD)
WITNESS_POST=os.environ.get("WBD_W3_GE20_POSTAUTH")=="1"
WITNESS_TAIL=os.environ.get("WBD_W3_GE20_RTO52_TAIL")=="1" and not WITNESS_AFLOAD
WITNESS_RETIRE_TWO=os.environ.get("WBD_W3_GE20_RTO52_RETIRE_TWO")=="1"
WITNESS_LONG=WITNESS_POST or WITNESS_TAIL or WITNESS_AFLOAD or os.environ.get("WBD_W3_GE20_RTO180")=="1"
WITNESS_SLOT=int(os.environ["WBD_W3_WITNESS_SLOT"]) if WITNESS_LONG else 0
if WITNESS_LONG:
    assert 1<=WITNESS_SLOT<=5
    WITNESS_OFFSET=(38,28,54)[WITNESS_SLOT-1] if WITNESS_POST else 40 if WITNESS_RETIRE_TWO else (40,60,80,105,130)[WITNESS_SLOT-1]
    WITNESS_TOKEN=f'{os.environ["GITHUB_RUN_ID"]}:{WITNESS_SLOT}'
    os.environ["WBD_W3_WITNESS_OFFSET"]=str(WITNESS_OFFSET)
ROUTE4_PACER=False if DOWN_ACK_CAL else "held300" if HELD300 else "held180" if HELD_MULTI else "held96" if HELD_HEAD else "witness96" if WITNESS_POST else "witness70" if WITNESS_AFLOAD else "witness52" if WITNESS_TAIL else "witness180" if WITNESS_LONG else "witness80" if WITNESS80 else GE0_ROUTE4_PRESSURE
ROUTE4_CLIENT,ROUTE4_ORIGIN=("10.66.0.2",54393),("192.0.2.2",5402)
SHORT_GE0=GE0_LEAF_CALIBRATION or GE0_ROUTE_TAPS
UP100_TCP300=os.environ.get("WBD_W3_UP100_TCP300")=="1"
CPU100_PAIRED=os.environ.get("WBD_W3_CPU100_PAIRED")=="1"
DOWN_HEAD_TCP300=os.environ.get("WBD_W3_DOWN_HEAD_TCP300")=="1"
DOWN_HEAD_ON=os.environ.get("WBD_W3_DOWN_HEAD_ON")=="1" if DOWN_HEAD_TCP300 else False
DOWN_HEAD_PORT=int(os.environ["WBD_W3_DOWN_HEAD_PORT"]) if DOWN_HEAD_TCP300 else 0
if DOWN_HEAD_TCP300:
    from m0_down_head_fixture import app_locator,wall_anchor as down_wall_anchor,trace_report as down_head_report
    DOWN_CLIENT,DOWN_ORIGIN=app_locator(DOWN_HEAD_PORT)
UP100_MBPS=100
CALIBRATION_SECONDS=12 if DOWN_ACK_CAL else 300 if HELD300 else 180 if HELD_MULTI else 96 if HELD_HEAD or WITNESS_POST else 70 if WITNESS_AFLOAD else 52 if WITNESS_TAIL else 180 if WITNESS_LONG else 18 if WITNESS80 else 12 if GE0_ROUTE4_PRESSURE else 10
CALIBRATION_MBPS=2 if DOWN_ACK_CAL else 80 if WITNESS80 else 100 if GE0_ROUTE4_PRESSURE else 2
W1Q_FEEDBACK_AB=os.environ.get("WBD_W3_W1Q_FEEDBACK_AB")=="1"
W1Q_FEEDBACK_REVERSE=W1Q_FEEDBACK_AB and os.environ.get("WBD_W3_W1Q_FEEDBACK_REVERSE")=="1"
if INNER_STALL or INNER_HEAD_UP or LINUX_FULL_HEAD:
    from m0_inner_stall_fixture import CLIENT as STALL_CLIENT, ORIGIN as STALL_ORIGIN
OUTER_MTU_WIRE_CASE=os.environ.get("WBD_W3_OUTER_MTU_WIRE_CASE","")
OUTER_MTU_REPAIR="off" if OUTER_MTU_WIRE_CASE=="ge20-off" else "on"
ROUTED_IID=int(os.environ.get("WBD_W3_IID_REPAIR_LOSS") or "0")
ROUTED_IID_FEC6=os.environ.get("WBD_W3_IID_REPAIR_FEC6")=="1"
if ROUTED_IID:
    import m0_w3_iid_repair as iid
    assert ROUTED_IID in iid.PCT
    IID_OFFER=iid.FIXED6_OFFER if ROUTED_IID_FEC6 else iid.OFFER
ROUTED_L4_OFF_GE0=os.environ.get("WBD_W3_ROUTED_L4_OFF_GE0")=="1"
ROUTED_L4_OFF_GE0_UP=os.environ.get("WBD_W3_ROUTED_L4_OFF_GE0_UP")=="1"
ROUTED_L4_UDP_UP=os.environ.get("WBD_W3_ROUTED_L4_UDP_UP")=="1"
ROUTED_L4_UDP_DOWN=os.environ.get("WBD_W3_ROUTED_L4_UDP_DOWN")=="1"
ROUTED_L4_UDP_DOWN_CPU=os.environ.get("WBD_W3_ROUTED_L4_UDP_DOWN_CPU")=="1"
ROUTED_L4_UDP_DOWN_PERF=os.environ.get("WBD_W3_ROUTED_L4_UDP_DOWN_PERF")=="1"
ROUTED_L4_UDP=ROUTED_L4_UDP_UP or ROUTED_L4_UDP_DOWN
ROUTED_L4_MIXED_DOWN=os.environ.get("WBD_W3_ROUTED_L4_MIXED_DOWN")=="1"
ROUTED_L4_MIXED_UP=os.environ.get("WBD_W3_ROUTED_L4_MIXED_UP")=="1"
ROUTED_L4_MIXED=ROUTED_L4_MIXED_DOWN or ROUTED_L4_MIXED_UP
ROUTED_L4_MIXED_GE_FIRST=ROUTED_L4_MIXED_UP or os.environ.get("WBD_W3_ROUTED_L4_MIXED_GE_FIRST")=="1"
ROUTED_L4_MIXED_LOW_GE=os.environ.get("WBD_W3_ROUTED_L4_MIXED_LOW_GE")=="1"
UP_DEV="l4router0" if ROUTED_L4 else "ifbwlm0"
SATURATE=SCENE=="saturate"
SAT_CLEAN=os.environ.get("WBD_W3_SAT_CLEAN")=="1"
PLATFORM_AB=os.environ.get("WBD_W3_PLATFORM_AB")=="1"
ROTATION_STRESS=os.environ.get("WBD_W3_ROTATION_STRESS")=="1"
STRESS_TCP_MBPS=int(os.environ.get("WBD_W3_STRESS_TCP_MBPS","25"))
STRESS_ROTATE=ROTATION_STRESS and os.environ.get("WBD_W3_STRESS_ROTATE","1")=="1"
from m0_dual_tcp_lane_stress_udp import client as stress_udp_client,pair as stress_udp_pair
WEAK_MATRIX=os.environ.get("WBD_W3_WEAK_MATRIX")=="1"
WEAK_LOSS=int(os.environ.get("WBD_W3_WEAK_LOSS","0"))
INTERNET_DAMAGE=os.environ.get("WBD_W3_DAMAGE") in ("internet","platform-ge")
WEAK_JITTER=(50 if os.environ.get("WBD_W3_DAMAGE")=="internet" else 20) if WEAK_MATRIX else 0
if WEAK_MATRIX:assert SATURATE and WEAK_LOSS in ((1,3,5,10,20) if PLATFORM_AB else ((5,10,20) if INTERNET_DAMAGE else (1,3,5)))
REPAIR_PAIR=os.environ.get("WBD_W3_REPAIR_PAIR")=="1"
WIN_READY=os.environ.get("WBD_W3_WIN_READY")=="1"
WIN_P2=os.environ.get("WBD_W3_WIN_P2")=="1"
WIN_P2_TUNE=os.environ.get("WBD_W3_WIN_P2_TUNE")=="1"
WIN_P2_GRADE=os.environ.get("WBD_W3_WIN_P2_GRADE")=="1"
DOWNLINK_HEADROOM=os.environ.get("WBD_W3_DOWNLINK_HEADROOM")=="1"
DIRECTION_BOUNDARY=os.environ.get("WBD_W3_DIRECTION_BOUNDARY")=="1"
DIRECTION_PLACEMENT=os.environ.get("WBD_W3_DIRECTION_PLACEMENT")=="1"
UDP_UP=os.environ.get("WBD_W3_UDP_UP")=="1"
WIN_ARCH=os.environ.get("WBD_W3_ARCH_TRIAL","")
WIN_ARCH_CIPHER=os.environ.get("WBD_W3_ARCH_CIPHER")=="1"
WIN_ARCH_JOINT=os.environ.get("WBD_W3_ARCH_JOINT")=="1"
WIN_ARCH_JOINT_CREDIT=os.environ.get("WBD_W3_ARCH_JOINT_CREDIT")=="1"
WIN_ARCH_JOINT_CLEAN_UP=os.environ.get("WBD_W3_ARCH_JOINT_CLEAN_UP")=="1"
JOINT_CREDIT=(False,True,True,False)
JOINT_XSK=(True,) if WIN_ARCH_JOINT_CLEAN_UP else (True,)*len(JOINT_CREDIT) if WIN_ARCH_JOINT_CREDIT else (False,False,True,True,True,True,False,False)
WIN_ARCH_SAME=os.environ.get("WBD_W3_ARCH_SAME")=="1"
WIN_ARCH_BASE=os.environ.get("WBD_W3_ARCH_BASE","")
WIN_ARCH_TRACE=os.environ.get("WBD_W3_ARCH_TRACE")=="1"
WIN_ARCH_CAPACITY=os.environ.get("WBD_W3_ARCH_CAPACITY")=="1"
WIN_ARCH_UP_PROBE=os.environ.get("WBD_W3_ARCH_UP_PROBE")=="1"
from m0_udp_up_capacity import (send as udp_up_send, receive_from_origin as udp_down_receive,
    account as udp_up_account, SECONDS as UDP_SECONDS, SIZE as UDP_SIZE,
    PORT as UDP_LOAD_PORT, ROUTED_RATE as UDP_ROUTED_RATE, ROUTED_TAIL_S as UDP_ROUTED_TAIL)
DIRECTION_CASES=(("up",0),) if WIN_ARCH_JOINT_CLEAN_UP else (("down",0),)*len(JOINT_XSK) if WIN_ARCH_JOINT else ((os.environ["WBD_W3_SAT_DIRECTION"],400),) if UDP_UP else (("down",400),)*4 if DIRECTION_PLACEMENT else (("down",400),("up",400),("up",400),("down",400),("up",0),("down",0),("down",0),("up",0))
PLACEMENT_DELAYS=((200,200),(1,399),(1,399),(200,200))
def case_direction(i):return DIRECTION_CASES[i][0] if DIRECTION_BOUNDARY else (SAT_DIRECTION or ("up" if i==0 else "down"))
HEADROOM_SIZE=1200
HEADROOM_PPS=15625
PAIR_REPEAT=os.environ.get("WBD_W3_PAIR_REPEAT","0")=="1"
PAIR_REVERSE=os.environ.get("WBD_W3_PAIR_REVERSE","0")=="1"
COLD_STOP=os.environ.get("WBD_W3_COLD_STOP")=="1"
COLD_STOP_DELAY=float(os.environ.get("WBD_W3_COLD_STOP_DELAY","0"))
DUPLEX_PROFILE=os.environ.get("WBD_W3_DUPLEX_PROFILE")=="1"
PROFILE_SCREEN=os.environ.get("WBD_W3_PROFILE_SCREEN","")
SAT_DIRECTION=os.environ.get("WBD_W3_SAT_DIRECTION","")
SAT_NETEM_LIMIT=262144
MODE=os.environ.get("WBD_W3_MODE","")
FOLLOW=os.environ.get("WBD_W3_FOLLOWUP")=="1"
STATIC=os.environ.get("WBD_W3_STATIC")=="1"
TARGET=os.environ.get("WBD_W3_TARGET")=="1"
BOUNDARY=os.environ.get("WBD_W3_BOUNDARY")=="1"
DIAG=os.environ.get("WBD_W3_DIAG")=="1"
TURN_PAIR=os.environ.get("WBD_W3_TURN_PAIR")=="1"
TURN_REPEAT=os.environ.get("WBD_W3_TURN_REPEAT")=="1"
TCP50=os.environ.get("WBD_W3_TCP50")=="1"
BASELINE_INDEX=(0 if os.environ.get("WBD_W3_PAIR_REVERSE")=="1" else 1) if DUPLEX_PROFILE else (1 if os.environ.get("WBD_W3_PAIR_REVERSE")=="1" else (0 if REPAIR_PAIR or TURN_REPEAT else (1 if BOUNDARY else 0)))
PAIR=DUPLEX_PROFILE or (not WIN_READY and (REPAIR_PAIR or (not SATURATE and (TURN_PAIR or (TARGET and not DIAG and MODE in ("fixed","auto"))))))
GAME_TARGET=TARGET and MODE=="game4fixed"
MIX_TCP_RATE=1 if GAME_TARGET else 125
TUNNEL_TCP_RATE=50 if TCP50 else MIX_TCP_RATE
LONG={"down250":(250,"down",1),"up250":(250,"up",1),"down500":(500,"down",1),"up500":(500,"up",1),"duplex700":(350,"duplex",4)}
DIRECT="192.0.2.3"; TUNNEL="192.0.2.2"; LEASE="10.66.0.2"; DNS="10.66.0.1"
PORT=5402; UPORT=5403; SECONDS=CALIBRATION_SECONDS if SHORT_GE0 else 300 if ROUTED_NORMAL_TCP300 else int(os.environ.get("WBD_W3_STRESS_SECONDS","360")) if ROTATION_STRESS else (120 if PLATFORM_AB else (180 if WEAK_MATRIX else (120 if SATURATE else 180)))
def save(p,x):p.write_text(json.dumps(x,indent=2)+"\n",encoding="utf-8")
def seq_ranges(values):
    runs=[]
    for v in sorted(values):
        if runs and v==runs[-1][1]+1:runs[-1][1]=v
        else:runs.append([v,v])
    return runs

def tun_udp_receipt(path):
    """Decode only the test UDP sequence prefix from the actual TUN capture."""
    seen={"up":set(),"down":set()};counts={"up":0,"down":0};samples={"up":{},"down":{}}
    with path.open("rb") as f:
        header=f.read(24)
        endian="<" if header[:4] in (b"\xd4\xc3\xb2\xa1",b"\x4d\x3c\xb2\xa1") else ">"
        assert header[:4] in (b"\xd4\xc3\xb2\xa1",b"\x4d\x3c\xb2\xa1",b"\xa1\xb2\xc3\xd4",b"\xa1\xb2\x3c\x4d")
        scale=1e9 if header[:4] in (b"\x4d\x3c\xb2\xa1",b"\xa1\xb2\x3c\x4d") else 1e6
        link=struct.unpack_from(endian+"I",header,20)[0]&0xffff
        offset={12:0,101:0,228:0,1:14,113:16,276:20}[link]
        while record:=f.read(16):
            assert len(record)==16
            sec,frac,cap,_=struct.unpack(endian+"IIII",record)
            packet=f.read(cap);assert len(packet)==cap
            ip=packet[offset:]
            if len(ip)<28 or ip[0]>>4!=4 or ip[9]!=17:continue
            ihl=(ip[0]&15)*4
            if len(ip)<ihl+16:continue
            sp,dp=struct.unpack_from("!HH",ip,ihl)
            direction="up" if dp==UPORT else "down" if sp==UPORT else None
            if direction is None:continue
            seq=struct.unpack_from("!Q",ip,ihl+8)[0]
            counts[direction]+=1;seen[direction].add(seq)
            if WIN_ARCH_TRACE and WIN_ARCH_UP_PROBE and seq%128==0:samples[direction].setdefault(seq,sec+frac/scale)
    return {"linktype":link,"counts":counts,"unique":{k:len(v) for k,v in seen.items()},"seq_ranges":{k:seq_ranges(v) for k,v in seen.items()},"sample_wall":{k:list(v.items()) for k,v in samples.items()}}

def recv(s,n):
    out=bytearray()
    while len(out)<n:
        b=s.recv(n-len(out))
        if not b:raise EOFError("short read")
        out.extend(b)
    return bytes(out)
def digest(data):return hashlib.sha256(data).hexdigest()
def receipt(row):print(json.dumps(row,separators=(",",":")),flush=True)
def namewire(name):return b"".join(bytes([len(x)])+x.encode("ascii") for x in name.split("."))+b"\0"
NAMES={"real-a.cn":[DIRECT],"foreign.cn":[TUNNEL],"alias.cn":[DIRECT],"multi.cn":[DIRECT,TUNNEL]}
if os.environ.get("WBD_W2_REAL_IP_SMOKE")=="1" or os.environ.get("WBD_CN_DNS_SMOKE")=="1":NAMES["global.example"]=[DIRECT,TUNNEL]
def dnswire(q):
    end=q.index(b"\0",12)+1
    # Decode labels without regex interpreting length bytes as characters.
    labels=[];i=12
    while q[i]:
        n=q[i];labels.append(q[i+1:i+1+n].decode("ascii"));i+=n+1
    name=".".join(labels);qt=struct.unpack("!H",q[end:end+2])[0]
    rr=[]
    if qt==1 and name in NAMES:
        owner=b"\xc0\x0c"
        if name=="alias.cn":
            owner=namewire("target.example")
            rr.append(b"\xc0\x0c"+struct.pack("!HHIH",5,1,60,len(owner))+owner)
        for ip in NAMES[name]:rr.append(owner+struct.pack("!HHIH",1,1,60,4)+socket.inet_aton(ip))
    return q[:2]+struct.pack("!HHHHH",0x8180,1,len(rr),0,0)+q[12:end+4]+b"".join(rr)
class TCP(socketserver.ThreadingTCPServer):
    allow_reuse_address=True
    daemon_threads=True
    request_queue_size=256
class UDP(socketserver.UDPServer):
    allow_reuse_address=True
class Peer(socketserver.BaseRequestHandler):
    def handle(self):
        s=self.request; s.settimeout(50)
        host=s.getsockname()[0];peer=self.client_address[0]; row={"host":host,"peer":peer}
        try:
            op=recv(s,1)
            if op==b"L":
                i=recv(s,1)[0]; s.sendall(b"R")
                rate,direction,n=LONG.get(SCENE,(TUNNEL_TCP_RATE if host==TUNNEL else MIX_TCP_RATE,"down",1))
                if SATURATE:
                    rate,direction,n=(STOCK80_MBPS if (STOCK80_TCP300 or UP_PROBE300) else UP100_MBPS if UP100_TCP300 else CALIBRATION_MBPS if SHORT_GE0 else STRESS_TCP_MBPS if ROTATION_STRESS else 0),os.environ["WBD_W3_SAT_DIRECTION"],1
                    s.setsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF,67108864)
                    s.setsockopt(socket.SOL_SOCKET,socket.SO_SNDBUF,16777216)
                if UP_PROBE300:
                    assert s.getsockname()==ROUTE4_ORIGIN,"UP probe did not use the designated Linux origin listener"
                row.update(kind="long",index=i,**exchange(s,SECONDS,rate/n,*active(direction,False),ROTATION_STRESS,app_pacing=GE0_ROUTE_TAPS,pressure=ROUTE4_PACER,
                    long_tcp=ROUTED_NORMAL_TCP300 and not SHORT_GE0,paced_up100=UP100_TCP300,paired_cpu100=CPU100_PAIRED,paced_down80=STOCK80_TCP300,paced_up80=UP_PROBE300))
            elif op==b"E":
                n=struct.unpack("!I",recv(s,4))[0]; data=recv(s,n)
                s.sendall(data); eof=s.recv(1)==b"";s.shutdown(socket.SHUT_WR)
                row.update(kind="echo",bytes=n,sha256=digest(data),eof=eof,token=data[:16].hex())
            elif op==b"R":
                row.update(kind="remote_reset");s.setsockopt(socket.SOL_SOCKET,socket.SO_LINGER,struct.pack("ii",1,0))
                # socketserver.shutdown_request normally sends FIN before close.
                # Close here with linger=0 so the peer sees an actual RST.
                s.close();row["abortive_close"]=True
            elif op==b"A":
                row.update(kind="local_abort");s.sendall(b"R")
                try:row["eof"]=s.recv(1)==b""
                except ConnectionResetError:row["reset"]=True
            elif op==b"H":
                row.update(kind="hold",count=0)
                try:
                    while True:
                        b=s.recv(1)
                        if not b:row["eof"]=True;break
                        s.sendall(b);row["count"]+=1
                except (ConnectionResetError,BrokenPipeError):row["reset"]=True
            else:raise ValueError("unknown op")
        except Exception as e:row["error"]=repr(e)
        receipt(row)
class EchoUDP(socketserver.BaseRequestHandler):
    def handle(self):
        data,s=self.request;s.sendto(data,self.client_address)
        # aggregate in owner of the listener; do not emit per packet
        with self.server.lock:
            self.server.count+=1;self.server.peers.add(self.client_address[0])
            if BOUNDARY and len(data)==1000:self.server.seen.add(struct.unpack_from("!Q",data)[0])
class HeadroomUDP(socketserver.BaseRequestHandler):
    # Fixture only. A real origin UDP socket sends independent numbered
    # datagrams on the existing association; no synthetic outer traffic.
    def handle(self):
        request,s=self.request
        assert request==b"H2751"
        s.setsockopt(socket.SOL_SOCKET,socket.SO_SNDBUF,16<<20)
        packet=bytearray(b"x"*HEADROOM_SIZE)
        sent=0;error=None
        start=time.monotonic();due=start
        try:
            while time.monotonic()<start+SECONDS and sent<HEADROOM_PPS*SECONDS:
                for _ in range(min(16,HEADROOM_PPS*SECONDS-sent)):
                    struct.pack_into("!Q",packet,0,sent)
                    assert s.sendto(packet,self.client_address)==HEADROOM_SIZE
                    sent+=1
                due=max(due+16/HEADROOM_PPS,time.monotonic())
                time.sleep(max(0,due-time.monotonic()))
        except OSError as e:error=repr(e)
        elapsed=time.monotonic()-start
        receipt({"kind":"udp-headroom","host":self.server.server_address[0],
                 "peer":self.client_address[0],"sent":sent,"elapsed_s":elapsed,
                 "actual_offer_mbps":sent*HEADROOM_SIZE*8/elapsed/1e6,
                 "offer_qualified":sent>=.95*HEADROOM_PPS*SECONDS,"error":error})
class DnsTCP(socketserver.BaseRequestHandler):
    def handle(self):
        self.request.settimeout(10);q=recv(self.request,struct.unpack("!H",recv(self.request,2))[0]);ans=dnswire(q)
        self.request.sendall(struct.pack("!H",len(ans))+ans)
        receipt({"kind":"dns","protocol":"tcp","resolver":self.server.server_address[0],"peer":self.client_address[0],"query":q.hex(),"answer":ans.hex()})
class DnsUDP(socketserver.BaseRequestHandler):
    def handle(self):
        q,s=self.request;ans=dnswire(q);s.sendto(ans,self.client_address)
        receipt({"kind":"dns","protocol":"udp","resolver":self.server.server_address[0],"peer":self.client_address[0],"query":q.hex(),"answer":ans.hex()})
def udp_socket_receipt(sock):
    # Linux origin test socket, not WBD product state. Sample once before close.
    inode=str(os.fstat(sock.fileno()).st_ino)
    for line in pathlib.Path("/proc/net/udp").read_text().splitlines()[1:]:
        fields=line.split()
        if fields[9]==inode:
            return {"rcvbuf":sock.getsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF),
                    "rx_queue_bytes":int(fields[4].split(":")[1],16),
                    "socket_drops":int(fields[-1]),"inode":inode}
    raise RuntimeError("origin UDP socket missing from /proc/net/udp")

def service(host,kind):
    servers=[]
    if kind=="dns":
        servers=[TCP((host,53),DnsTCP),UDP((host,53),DnsUDP)]
    else:
        servers=[TCP((host,PORT),Peer)]
        if DOWNLINK_HEADROOM:servers.append(UDP((host,UPORT),HeadroomUDP))
        if SCENE=="mixed":
            u=UDP((host,UPORT),EchoUDP);u.count=0;u.peers=set();u.lock=threading.Lock();u.seen=set();servers.append(u)
            if DIAG and GAME_TARGET:u.socket.setsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF,1024*1024)
    end=threading.Event()
    signal.signal(signal.SIGTERM,lambda *_:end.set())
    for s in servers:threading.Thread(target=s.serve_forever,daemon=True).start()
    print("BATCH_READY",flush=True);end.wait()
    for s in servers:
        s.shutdown()
        sock_receipt=udp_socket_receipt(s.socket) if DIAG and hasattr(s,"count") else {}
        s.server_close()
        if hasattr(s,"count"):receipt({"kind":"udp","host":host,"count":s.count,"peers":sorted(s.peers),**({"unique":len(s.seen),"seq_ranges":seq_ranges(s.seen)} if BOUNDARY else {}),**sock_receipt})
def guest():
    import http.server
    import m0_winxdp_pressure_server as b
    if UP_PROBE300:
        private=pathlib.Path(os.environ["WBD_W3_UP_PROBE_ROOT"])
        assert private.is_absolute() and private.is_dir()
    if HELD_HEAD:
        private=pathlib.Path(os.environ["WBD_W3_HELD_HEAD_ROOT"])
        assert private.is_dir()
        os.environ["WBD_M0_ROUTE4_HOST"]=os.environ["WBD_W3_HOST"]
        os.environ["WBD_M0_ROUTE4_FIXED"]="1"
        os.environ["WBD_M0_ROUTE4_BIN"]=str(private/"linux.bin")
        os.environ["WBD_M0_ROUTE4_RTO_SPARSE"]="1"
        if DOWN_ACK_MODE:
            os.environ["WBD_M0_ROUTE4_ACK_RX"]="calibration" if DOWN_ACK_CAL else "1"
    elif GE0_ROUTE4:
        os.environ["WBD_M0_ROUTE4_HOST"]=os.environ["WBD_W3_HOST"]
        os.environ["WBD_M0_ROUTE4_FIXED"]="1" if GE0_ROUTE4_FIXED else "0"
        if GE0_ROUTE4_PRESSURE:os.environ["WBD_M0_ROUTE4_BIN"]=str(b.OUT/"case-0/route4-endpoint.bin")
    if WITNESS80 or DOWN_ACK_CAL:
        # Engine sparse ACK observer uses this old opt-in independently of the test's actual loss selector.
        os.environ["WBD_M0_ROUTE4_WITNESS80"]="1"
    if WITNESS80:
        if WITNESS_LONG:
            os.environ["WBD_M0_ROUTE4_WINDOW"]=str(b.OUT/"case-0/route4-capture-plan.txt")
            os.environ["WBD_M0_ROUTE4_WINDOW_ID"]=WITNESS_TOKEN
        product_cpu=b.product_cpu
        def cpu_with_guest_clock():
            value=product_cpu()
            return {**value,"witness_guest_wall_ns":time.time_ns()}
        b.product_cpu=cpu_with_guest_clock
    if CPU100_PAIRED:
        from m0_w3_cpu100_fixture import proc_cpu
        product_cpu=b.product_cpu
        def cpu_and_origin():
            # Baseline /cpu clocks/identity remain intact; only our fixed app PID is added.
            value=product_cpu()
            origin=proc_cpu(b.procs["batch-peer-0"].pid)
            if DOWN_HEAD_TCP300:value["trace_guest_wall_anchor"]=down_wall_anchor()
            return {**value,"cpu100_origin":[origin["pid"],origin["start_ticks"]]}
        b.product_cpu=cpu_and_origin
    b.CASES=[dict(b.CASES[0]) for _ in range(len(DIRECTION_CASES) if DIRECTION_BOUNDARY else (4 if PAIR_REPEAT else 3))]
    if TARGET:
        if PAIR and PAIR_REPEAT:
            arm_order=["B","C"] if PAIR_REVERSE else ["C","B"]
            arm_order=arm_order+arm_order[::-1]
            for i,c in enumerate(b.CASES):
                c["server_variant"]="frozen" if arm_order[i]=="B" else "candidate"
        else:
            for i,c in enumerate(b.CASES):
                c["server_variant"]="frozen" if PAIR and i==BASELINE_INDEX else "candidate"
    if WIN_ARCH:
        for c in b.CASES:
            c["server_variant"]="candidate"
            if MODE=="fixed":c["fec_pipeline"]="2"
    if WIN_ARCH_JOINT:
        for i,(c,xsk) in enumerate(zip(b.CASES,JOINT_XSK)):
            c["joint_xsk"]=xsk
            if WIN_ARCH_JOINT_CREDIT:c["joint_xsk_credit"]=JOINT_CREDIT[i]
    if COLD_STOP:
        for c in b.CASES:c["server_variant"]="candidate"
    if WIN_P2:
        for c,arm in zip(b.CASES,["C","B","B","C"]*(2 if DIRECTION_BOUNDARY else 1)):
            c["server_variant"]="candidate"
            c["fec_pipeline"]="2" if WIN_P2_TUNE or arm=="C" else "0"
            if WIN_P2_GRADE:c["fixed_grade"]=5 if arm=="C" else 6
    if ROUTED_L4:
        import m0_w3_wsl_l4_path as l4_path
        for c in b.CASES:
            if SPLICE26_BBR:
                # Same route and app; immutable H2480 real kernel TCP splice.
                c.update(splice26_bbr=True,path_mode="bbr")
            else:
                c["joint_xsk"]=True
                if MODE=="fixed":c["fec_pipeline"]="2"
            if OUTER_MTU_WIRE_CASE or ROUTED_IID or ROUTED_NORMAL_TCP300:c["outer_repair"]=OUTER_MTU_REPAIR
            if INNER_STALL:c["inner_stall"]=True
    if (DIAG or SATURATE) and MODE in ("fixed","auto"):os.environ["WBD_FEC_EGRESS_DIAG"]="1"
    if DIRECTION_BOUNDARY or ROUTED_L4_UDP_DOWN_CPU:os.environ["WBD_PLAN028_EXTERNAL_STAGE_DIAG"]="1"
    if SATURATE and MODE.startswith("game"):
        os.environ["WBD_GAME_TX_SAMPLE"]="1"
        os.environ["WBD_GAME_RX_LOCK_SAMPLE"]="1"
    if TURN_PAIR:os.environ["WBD_GAME_TX_SAMPLE"]="1"
    original_start,original_close=b.start,b.close
    def route_snapshot(path):
        host=os.environ["WBD_W3_HOST"]
        commands={"route":["ip","-j","route","get",host],"link":["ip","-j","link","show","dev","eth0"],"addr":["ip","-j","addr","show","dev","eth0"],"neighbor":["ip","-j","neigh","show","to",host],"route_all":["ip","-j","route","show","table","all"]}
        rows={}
        for k,args in commands.items():
            p=subprocess.run(args,capture_output=True,text=True,timeout=5)
            rows[k]={"rc":p.returncode,"stdout":p.stdout,"stderr":p.stderr}
        save(path,rows)
    def start(i):
        # Reuse the exact product server, certificate, origin namespace,
        # native-FS staging, Stop and receipt implementation. Discard only
        # unconsumed historical fixture listeners before measurement.
        b.CASES[i]["real_ip_direct"]=False
        if PROFILE_SCREEN=="quantum8" and SAT_DIRECTION=="down" and i!=BASELINE_INDEX:
            b.CASES[i]["native_pace_quantum8"]=True
        if INNER_HEAD_UP:os.environ["WBD_M0_INNER_HEAD_UP"]="1"
        if DOWN_HEAD_TCP300:
            os.environ.pop("WBD_M0_DOWN_HEAD_PORT",None)
            if DOWN_HEAD_ON:os.environ["WBD_M0_DOWN_HEAD_PORT"]=str(DOWN_HEAD_PORT)
        if LINUX_FULL_HEAD:os.environ["WBD_M0_LINUX_FULL_HEAD"]="1"
        if UP_PROBE300:os.environ["WBD_M0_ROUTE4_LINUX_UP_RX"]=str(private/"linux-up")
        try:result=original_start(i)
        finally:
            if INNER_HEAD_UP:os.environ.pop("WBD_M0_INNER_HEAD_UP",None)
            if DOWN_HEAD_TCP300:os.environ.pop("WBD_M0_DOWN_HEAD_PORT",None)
            if LINUX_FULL_HEAD:os.environ.pop("WBD_M0_LINUX_FULL_HEAD",None)
            if UP_PROBE300:os.environ.pop("WBD_M0_ROUTE4_LINUX_UP_RX",None)
        if FOLLOW:
            # Passive kernel notification stream, no product hot-path probe.
            b.spawn("batch-route-events",b.NODE,["stdbuf","-oL","ip","-ts","monitor","link","route","neigh"],b.folder)
            route_snapshot(b.folder/"underlay-before.json")
        b.stop("probe");b.stop("source")
        if BOUNDARY or (WIN_ARCH_TRACE and WIN_ARCH_UP_PROBE):
            b.spawn("batch-tun-capture",b.NODE,["tcpdump","-n","-p","-i","wbds0","-s","96","-B","4096","-w",b.folder/"tun-udp.pcap","udp and port 5403 and host 192.0.2.2"],b.folder)
            b.waitmark("batch-tun-capture","listening on")
        # Routed app peers are launched in ORIGIN by the Windows harness after actual READY.
        hosts=[] if (ROUTED_IID or ROUTED_L4_UDP or ROUTED_L4_MIXED) else [TUNNEL] if SATURATE else [DIRECT]+([TUNNEL] if SCENE in ("mixed","dns") else [])
        for j,host in enumerate(hosts):
            key="batch-peer-"+str(j)
            if UDP_UP:
                b.spawn(key,b.ORIGIN,[sys.executable,b.ROOT/"tools/m0_udp_up_capacity.py","receiver" if case_direction(i)=="up" else "download-origin",host],b.folder)
                b.waitmark(key,"UDP_READY")
                continue
            b.spawn(key,b.ORIGIN,["env","WBD_DIRECT_BATCH="+SCENE,"WBD_W3_MODE="+MODE,"WBD_W3_TARGET="+("1" if TARGET else "0"),"WBD_W3_BOUNDARY="+("1" if BOUNDARY else "0"),"WBD_W3_DIAG="+("1" if DIAG else "0"),"WBD_W3_TCP50="+("1" if TCP50 else "0"),"WBD_W3_SAT_DIRECTION="+case_direction(i),"WBD_W3_NORMAL_TCP300="+("1" if ROUTED_NORMAL_TCP300 else "0"),"WBD_W3_STOCK80_TCP300="+("1" if STOCK80_TCP300 else "0"),"WBD_W3_UP_PROBE300="+("1" if UP_PROBE300 else "0"),sys.executable,b.ROOT/"tools/m0_w2_direct_batch.py","peer",host,"app"],b.folder)
            b.waitmark(key,"BATCH_READY")
        if ROTATION_STRESS:
            b.spawn("batch-stress-udp",b.ORIGIN,[sys.executable,b.ROOT/"tools/m0_dual_tcp_lane_stress_udp.py","origin",TUNNEL,UPORT],b.folder)
            b.waitmark("batch-stress-udp","UDP_READY")
        if not SATURATE and (SCENE=="dns" or os.environ.get("WBD_W3_MODE")):
            b.spawn("batch-dns",b.NODE,["env","WBD_DIRECT_BATCH="+SCENE,"WBD_CN_DNS_SMOKE="+os.environ.get("WBD_CN_DNS_SMOKE","0"),sys.executable,b.ROOT/"tools/m0_w2_direct_batch.py","peer",DNS,"dns"],b.folder)
            b.waitmark("batch-dns","BATCH_READY")
            if os.environ.get("WBD_CN_DNS_SMOKE")=="1":
                b.spawn("batch-cn-dns",b.ORIGIN,["env","WBD_DIRECT_BATCH="+SCENE,"WBD_CN_DNS_SMOKE=1",sys.executable,b.ROOT/"tools/m0_w2_direct_batch.py","peer",DIRECT,"dns"],b.folder)
                b.waitmark("batch-cn-dns","BATCH_READY")
        return result
    def close():
        folder=b.folder
        if FOLLOW:route_snapshot(folder/"underlay-after.json")
        boundary=None
        if BOUNDARY or (WIN_ARCH_TRACE and WIN_ARCH_UP_PROBE):
            cap=b.procs["batch-tun-capture"]
            if cap.poll() is None:cap.send_signal(signal.SIGINT)
            cap.wait(10);b.stop("batch-tun-capture")
            boundary=tun_udp_receipt(folder/"tun-udp.pcap")
            boundary["capture_exit"]=cap.returncode
            boundary["capture_log"]=(folder/"batch-tun-capture.log").read_text(errors="replace")
        for key in list(b.procs):
            if key.startswith("batch-"):b.stop(key)
        peers=[]
        for p in folder.glob("batch-*.log"):
            for l in p.read_text(errors="replace").splitlines():
                if l.startswith("{"):peers.append(json.loads(l))
        result=original_close()
        result["peers"]=peers
        if boundary is not None:result["tun_udp_boundary"]=boundary
        save(b.EXPORT/folder.name/"batch-peer-result.json",result)
        return result
    class BatchHandler(b.Handler):
        def do_POST(self):
            if self.path not in (("/drain","/witness80-arm") if WITNESS_LONG else ("/drain",)):
                return super().do_POST()
            if self.client_address[0]!=b.peer["tail_ip"] or self.headers.get("X-H2228-Token")!=b.relay["control_token"]:
                self.send_error(403);return
            if self.path=="/witness80-arm":
                try:
                    n=int(self.headers["Content-Length"])
                    assert 1<=n<=200
                    p=json.loads(self.rfile.read(n))
                    assert set(p)=={"token","lo_us","hi_us"} and p["token"]==WITNESS_TOKEN
                    a,bound=p["lo_us"],p["hi_us"];now=time.time_ns()//1000
                    assert type(a)==type(bound)==int and 10_000_000<=a-now<=145_000_000 and bound-a==16_000_000
                    plan=b.OUT/"case-0/route4-capture-plan.txt"
                    assert b.folder==plan.parent and not plan.exists()
                    tmp=plan.with_suffix(".tmp")
                    tmp.write_text(f"M0RTO1 {WITNESS_TOKEN} {a} {bound}\n",encoding="ascii");tmp.replace(plan)
                    raw=json.dumps({**p,"guest_arm_us":now}).encode()
                    self.send_response(200);self.send_header("Content-Length",str(len(raw)));self.end_headers();self.wfile.write(raw)
                except (AssertionError,KeyError,ValueError,OSError):self.send_error(400)
                return
            # Await the actual origin exchange receipt while both product
            # owners and the measured network impairment are still alive.
            # Missing or non-EOF receipts remain INCOMPLETE in evaluate().
            complete=True
            try:b.waitmark("batch-peer-0",'"kind":"long"' if DOWNLINK_HEADROOM else '"host":',70)
            except RuntimeError:complete=False
            raw=json.dumps({"receipt_present":complete}).encode()
            self.send_response(200);self.send_header("Content-Length",str(len(raw)));self.end_headers();self.wfile.write(raw)
    b.start=start;b.close=close
    b.peer={"tail_ip":"127.0.0.1"};b.relay={"control_token":os.environ["GITHUB_RUN_ID"]+"-local"}
    try:
        if ROUTED_L4:
            topology=l4_path.configure(os.environ["WBD_W3_HOST"])
            os.environ["WBD_W3_ROUTED_L4_NEXT_HOP"]=topology["server_gateway"]["lladdr"]
            save(b.OUT/"routed-l4-topology.json",topology)
        b.setup()
        with http.server.ThreadingHTTPServer(("127.0.0.1",18727),BatchHandler) as srv:
            b.export_receipts();print("H2442_SERVER_CONTROL_READY",flush=True);srv.serve_forever()
    finally:
        if b.folder is not None and (b.folder/"fixture-forward-owner").exists():
            b.h.ns(b.NODE,"iptables","-D","FORWARD","-i","wbds0","!","-d","192.0.2.2/32","-j","DROP",allow_fail=True)
        for k in list(b.procs):b.stop(k)
        b.h.root("ip","netns","del",b.ORIGIN,allow_fail=True);b.h.root("ip","link","del","h2442exit",allow_fail=True)
        if ROUTED_L4:l4_path.teardown()
        b.export_receipts();shutil.rmtree(b.TMP,ignore_errors=True)
def dial(host,local,source_port=0):
    s=socket.socket();s.settimeout(35);s.setsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF,67108864);s.setsockopt(socket.SOL_SOCKET,socket.SO_SNDBUF,16777216)
    s.bind((local,source_port));s.connect((host,PORT));return s
def long_flow(host,local,rate,direction,n,source_port=0,on_start=None,app_gap_event=None):
    sockets=[dial(host,local,source_port) for _ in range(n)]
    try:
        observed=None
        if source_port:
            assert (INNER_STALL or INNER_HEAD_UP or LINUX_FULL_HEAD or DOWN_HEAD_TCP300 or GE0_ROUTE4 or UP_PROBE300) and n==1
            observed=(sockets[0].getsockname(),sockets[0].getpeername())
            expected=(ROUTE4_CLIENT,ROUTE4_ORIGIN) if GE0_ROUTE4 or UP_PROBE300 else (DOWN_CLIENT,DOWN_ORIGIN) if DOWN_HEAD_TCP300 else (STALL_CLIENT,STALL_ORIGIN)
            assert observed==expected,observed
        def run(i):
            with sockets[i] as s:
                s.sendall(b"L"+bytes([i]));assert recv(s,1)==b"R"
                return exchange(s,SECONDS,rate/n,*active(direction,True),True,long_tcp=ROUTED_NORMAL_TCP300 and not SHORT_GE0,paced_up100=UP100_TCP300,paired_cpu100=CPU100_PAIRED,pressure=ROUTE4_PACER,on_window_start=on_start,paced_down80=STOCK80_TCP300,paced_up80=UP_PROBE300,app_gap_event=app_gap_event)
        with cf.ThreadPoolExecutor(n) as pool:rows=list(pool.map(run,range(n)))
        result=summarize(rows,SECONDS)
        if SHORT_GE0:result["rx_mbps"]=None
        if observed is not None:result["inner_stall_tuple"]=observed
        return result
    finally:
        for s in sockets:s.close()
def headroom_flow(host,local):
    # Bitmap counts real unique numbered payloads without millions of
    # Python set entries. No loss recovery or extra reverse application load.
    seen=bytearray(HEADROOM_PPS*SECONDS)
    received=steady=duplicate=bad=0;highest=-1
    first=None
    with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as s:
        s.setsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF,16<<20)
        s.bind((local,0));s.connect((host,UPORT));s.settimeout(.2)
        rcvbuf=s.getsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF)
        start=time.monotonic()
        s.send(b"H2751")
        while time.monotonic()<start+SECONDS+4:
            try:packet=s.recv(2048)
            except socket.timeout:continue
            now=time.monotonic()-start
            if len(packet)!=HEADROOM_SIZE or packet[8:]!=b"x"*(HEADROOM_SIZE-8):
                bad+=1;continue
            seq=struct.unpack_from("!Q",packet)[0]
            if seq>=len(seen):bad+=1;continue
            if seen[seq]:duplicate+=1;continue
            seen[seq]=1;received+=1;highest=max(highest,seq)
            if first is None:first=now
            if 15<=now<SECONDS:steady+=1
    return {"received":received,"highest_seq":highest,"duplicate":duplicate,
            "bad":bad,"first_s":first,"rcvbuf":rcvbuf,
            "steady_rx_mbps":steady*HEADROOM_SIZE*8/(SECONDS-15)/1e6}
def echo(host,local,n,i):
    token=hashlib.sha256(struct.pack("!II",n,i)+socket.inet_aton(host)).digest()[:16]
    data=(token+bytes(range(256))*64)[:n]
    t=time.perf_counter()
    with dial(host,local) as s:
        conn=time.perf_counter();s.sendall(b"E"+struct.pack("!I",n)+data);s.shutdown(socket.SHUT_WR)
        first=recv(s,1);at=time.perf_counter();reply=first+recv(s,n-1);eof=s.recv(1)==b""
    return {"host":host,"token":token.hex(),"bytes":n,"sha256":digest(reply),"exact":reply==data and eof,"connect_ms":(conn-t)*1000,"first_ms":(at-t)*1000,"reply_ms":(at-conn)*1000,"total_ms":(time.perf_counter()-t)*1000}
def pct(values,p):
    a=sorted(values);return a[max(0,min(len(a)-1,int(__import__("math").ceil(p*len(a)))-1))]
def short(local,workers):
    all_rows=[]
    for n in (64,1024,16384):
        gate=threading.Barrier(workers)
        def work(k):
            gate.wait()
            rows=[]
            for i in range(k,512,workers):
                try:rows.append(echo(DIRECT,local,n,i))
                except Exception as e:rows.append({"bytes":n,"exact":False,"error":repr(e)})
            return rows
        t=time.monotonic()
        with cf.ThreadPoolExecutor(workers) as p:rows=[r for batch in p.map(work,range(workers)) for r in batch]
        good=[r for r in rows if r["exact"]]
        all_rows.append({"size":n,"workers":workers,"attempts":len(rows),"complete":len(good),"elapsed":time.monotonic()-t,
            "latency_ms":{key:{str(q):pct([r[key] for r in good],q) for q in (.5,.95,.99)} for key in ("connect_ms","first_ms","reply_ms","total_ms")} if good else {},"rows":rows})
    return {"short":all_rows}
def udp_flow(host,local):
    # Original 5 Mbps mixed fixture; Game4 target 20 Mbps tunnel UDP echo.
    pps=2500 if GAME_TARGET and host==TUNNEL else 625
    measure_first=GAME_TARGET and host==TUNNEL
    tx_times=[];first_ms=[]
    with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as s:
        s.bind((local,0));s.connect((host,UPORT));s.settimeout(.15)
        # Explicit receive buffer for this diagnostic workload; record the
        # actual socket value, not a claim that it eliminates carrier loss.
        if FOLLOW:s.setsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF,1024*1024)
        rcvbuf=s.getsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF)
        seen=set();bad=0;sent=0;end=threading.Event()
        errors=[];rx_bins={};tx_bins={};last_rx=None
        start=time.monotonic()
        def rx():
            nonlocal bad,last_rx
            while not end.is_set():
                try:b=s.recv(2048)
                except socket.timeout:continue
                except OSError as e:errors.append("rx:"+repr(e));break
                if len(b)!=1000 or b[8:]!=b"x"*992:bad+=1;continue
                idx=struct.unpack("!Q",b[:8])[0]
                if idx not in seen:
                    if measure_first and idx<len(tx_times):first_ms.append((time.perf_counter_ns()-tx_times[idx])/1e6)
                    last_rx=time.monotonic()-start
                    bucket=int(last_rx//10)
                    rx_bins[bucket]=rx_bins.get(bucket,0)+1
                seen.add(idx)
        t=threading.Thread(target=rx);t.start()
        try:
            while True:
                now=time.monotonic()
                if now-start>=SECONDS:break
                remaining=start+sent/pps-now
                if remaining>0:time.sleep(min(.002,remaining));continue
                if measure_first:tx_times.append(time.perf_counter_ns())
                try:s.send(struct.pack("!Q",sent)+b"x"*992)
                except OSError as e:errors.append("tx:"+repr(e));break
                sent+=1
                bucket=int((now-start)//10)
                tx_bins[bucket]=tx_bins.get(bucket,0)+1
            time.sleep(1)
        finally:end.set();t.join(2)
    return {"host":host,"sent":sent,"received":len(seen),"bad":bad,"outside":sum(i>=sent for i in seen),"errors":errors,"rcvbuf":rcvbuf,"last_rx_elapsed_s":last_rx,"tx_10s":tx_bins,"rx_10s":rx_bins,"offered_mbps":pps*8000/1e6,"rx_mbps":len(seen)*8000/SECONDS/1e6,**({"seq_ranges":seq_ranges(seen)} if BOUNDARY else {}),**({"first_echo_rtt_p99_ms":pct(first_ms,.99) if first_ms else None,"first_echo_samples":len(first_ms)} if measure_first else {})}
def dns_test(local):
    rows=[]; echoes=[]
    for proto in ("udp","tcp"):
        for i,(name,ips) in enumerate(NAMES.items()):
            q=struct.pack("!HHHHHH",100+i,0x100,1,0,0,0)+namewire(name)+struct.pack("!HH",1,1)
            with socket.socket(socket.AF_INET,socket.SOCK_DGRAM if proto=="udp" else socket.SOCK_STREAM) as s:
                s.settimeout(15);s.bind((local,0));s.connect((DNS,53))
                if proto=="udp":s.send(q);a=s.recv(2048)
                else:s.sendall(struct.pack("!H",len(q))+q);a=recv(s,struct.unpack("!H",recv(s,2))[0])
            expected=dnswire(q);ok=a==expected
            rows.append({"protocol":proto,"name":name,"ips":ips,"exact":ok,"query":q.hex(),"answer":a.hex(),"expected":expected.hex()})
            if ok:
                for j,ip in enumerate(ips):echoes.append(echo(ip,local,64,1000+100*(proto=="tcp")+10*i+j))
    return {"dns":rows,"echoes":echoes}
def life(local):
    out={"echoes":[echo(DIRECT,local,16384,9000)],"remote_reset":False,"local_abort":False}
    with dial(DIRECT,local) as s:
        s.sendall(b"R")
        try:s.recv(1)
        except ConnectionResetError:out["remote_reset"]=True
    with dial(DIRECT,local) as s:
        s.sendall(b"A");assert recv(s,1)==b"R"
        s.setsockopt(socket.SOL_SOCKET,socket.SO_LINGER,struct.pack("HH",1,0));out["local_abort"]=True
    s=dial(DIRECT,local);s.sendall(b"H")
    points=[];start=time.monotonic()
    for i in range(75):
        due=start+i;time.sleep(max(0,due-time.monotonic()));s.sendall(b"H");points.append(recv(s,1)==b"H")
    out["rotation_same_socket"]=all(points);out["rotation_exchanges"]=len(points)
    # Existing connected app remains open while Stop is issued.
    return out,s
def exact_long(row,peer):
    return row["end"]=="eof" and len(peer)==len(row["flows"]) and all(
        a["sent"]==b["received"] and a["received"]==b["sent"] and a["tx_sha256"]==b["rx_sha256"] and a["rx_sha256"]==b["tx_sha256"] and b["rx_end"]=="eof" and not b["errors"]
        for a,b in zip(row["flows"],sorted(peer,key=lambda x:x["index"])))
def routed_off_fec_receipts(windows,linux):
    # Frozen OFF installs no FEC monitor: its authoritative server receipt is
    # authenticated mode=off/profile=0 at live Rust READY, not Fixed's Stop readback.
    win=[l for l in windows.splitlines() if "WBD_WINDOWS_AUTHENTICATED_NETWORK_SELECTION mode=normal " in l
         and "source=original_TLS_Rust_snapshot" in l]
    server=[l for l in linux.splitlines() if "V4_PUBLIC_PER_CLIENT_NORMAL_FEC_READY mode=off profile=0 " in l
            and "authenticated_TLS=1 original_Rust_M4=1" in l]
    assert win and server,"authenticated native OFF/profile0 receipt missing"
    active=("WBD_WINDOWS_FEC2_INSTALLED ","WBD_FEC_MAX_PIPELINE_START ","WBD_FEC_MAX_PIPELINE_STOP ",
            "V4_PUBLIC_PER_CLIENT_NORMAL_FEC_READY mode=fixed ","V4_PUBLIC_PER_CLIENT_NORMAL_FEC_READY mode=auto ")
    assert not any(marker in windows or marker in linux for marker in active),"unexpected native FEC install"
    return {"windows":win,"linux":server}

def verify_l4_transfer(row,windows,linux,expected_direction):
    rate=STOCK80_MBPS if (STOCK80_TCP300 or UP_PROBE300) else CALIBRATION_MBPS if GE0_ROUTE_TAPS else IID_OFFER/1e6 if ROUTED_IID else UDP_ROUTED_RATE//1_000_000 if ROUTED_L4_UDP else UP100_MBPS if UP100_TCP300 else 0
    assert expected_direction in ("up","down") and row["direction"]==expected_direction and row["streams"]==1 and row["rate_mbps"]==rate
    assert row["l4_before_load"] and "WBD_M0_ARCH_WIN_OWNER mode=w1q single_bidirectional_worker=1" in windows
    assert all(m in windows for m in ("WBD_XDP_TX_READY","WBD_XDP_RX_READY","WBD_XDP_TX_STOP","WBD_XDP_RX_STOP"))
    marks=row["server"]["joint_xsk_receipt"]
    stops=[dict(re.findall(r"(\w+)=(\d+)",l)) for l in marks if "WBD_M0_ARCH_L4_STOP " in l]
    assert stops and all(int(r["published"])>0 and r["published"]==r["completed"] and r["pending"]=="0" for r in stops),stops
    assert "WBD_DUAL_RUST_TCP_OWNER_STOP" in linux and any("reader_joined=1" in l for l in linux.splitlines() if "V4_PUBLIC_SHARED_TUN_STOP" in l)
    wmode="WBD_WINDOWS_FEC2_INSTALLED mode=fec-fixed profile=6 revision=1 applied=1 " if MODE=="fixed" else "WBD_WINDOWS_AUTHENTICATED_NETWORK_SELECTION mode=normal "
    lmode="V4_PUBLIC_MIXED_NORMAL_FEC_EFFECTIVE mode="+("fixed profile=6 " if MODE=="fixed" else "off ")
    row["effective_fec"]=routed_off_fec_receipts(windows,linux) if ROUTED_L4_OFF_GE0 or (ROUTED_NORMAL_TCP300_GE0 and MODE=="normal") or (ROUTED_IID and not ROUTED_IID_FEC6) else {
        role:[l for l in data.splitlines() if marker in l] for role,data,marker in
        (("windows",windows,wmode),("linux",linux,lmode))}
    assert all(row["effective_fec"].values()),row["effective_fec"]
    if MODE=="fixed":
        row["p2"]={role:[l for l in data.splitlines() if "WBD_FEC_MAX_PIPELINE_" in l and "depth=2 " in l] for role,data in (("windows",windows),("linux",linux))}
        p2_roles=row["p2"].values()
        if ROUTED_L4_UDP_UP or ROUTED_IID_FEC6:
            # P2 is a sender pipeline; a Linux receive-only app need not start it.
            win=row["p2"]["windows"]
            assert any(re.search(r"STOP .*source_copied=[1-9]\d* repair_copied=[1-9]\d*",l) for l in win),win
            if not row["p2"]["linux"]:p2_roles=(win,)
            assert "V4_PUBLIC_PER_CLIENT_NORMAL_FEC_READY mode=fixed profile=6 " in linux
            rx=re.findall(r"^V4_PUBLIC_FEC2_EGRESS_DIAG role=server side=rx .*?fec_source=(\d+) fec_parity=(\d+)",linux,re.M)
            assert any(int(source)>0 and int(parity)>0 for source,parity in rx),"Linux real incoming FEC source/parity receipt missing"
            row["server_copy_scope"]="WHOLE_ARM_REVERSE_CONTROL_NOT_UPLINK_PAYLOAD"
            if ROUTED_IID_FEC6:
                [copied]=[(int(a),int(b)) for line in win for a,b in
                    re.findall(r"^WBD_FEC_MAX_PIPELINE_STOP depth=2 source_copied=([1-9]\d*) repair_copied=([1-9]\d*)\b",line)]
                row["iid_fec6_actual"]={"profile":6,"windows_pipeline_depth":2,
                    "windows_copied_source":copied[0],"windows_copied_fec_parity":copied[1],
                    "linux_rx_fec_source_observed":max(int(a) for a,_ in rx),
                    "linux_rx_fec_parity_observed":max(int(b) for _,b in rx)}
        elif ROUTED_L4_UDP_DOWN:
            # Native TCP M4 clock explicitly excludes inner UDP. Fixed's P2
            # Stop separately counts actual kind2 source / kind3 repair copies.
            server=row["p2"]["linux"]
            copies=[(int(x),int(y)) for line in server for x,y in
                re.findall(r"^WBD_FEC_MAX_PIPELINE_STOP depth=2 source_copied=([1-9]\d*) repair_copied=([1-9]\d*)\b",line)]
            assert len(copies)==1,"Linux routed UDP sender P2 copy receipt missing or ambiguous"
            source,repair=copies[0]
            published=sum(int(stop["published"]) for stop in stops)
            assert source+repair<=published,(source,repair,stops)
            if not row["p2"]["windows"]:p2_roles=(server,)
            row["l4_bulk_sender"]={"role":"linux-server","protocol":"udp","p2_source_copied":source,
                "p2_repair_copied":repair,"cq_completed":published,"full":sum(int(stop["full"]) for stop in stops)}
        assert all(any("START" in l for l in lines) and any("STOP" in l for l in lines) for lines in p2_roles),row["p2"]
    if expected_direction=="down" and not ROUTED_L4_UDP_DOWN:
        # The Linux origin sends the crossed app bytes; prove its actual M4 data copied into L4.
        copy=re.search(r"^WBD_M0_TCP_M4_CLOCK copied=([1-9]\d*)\b",linux,re.M)
        assert copy,"Linux bulk sender M4 COPY receipt missing"
        row["l4_bulk_sender"]={"role":"linux-server","m4_data_copied":int(copy[1])}
    elif ROUTED_L4_OFF_GE0_UP or ROUTED_IID or ROUTED_NORMAL_TCP300:
        row["server_copy_scope"]="WHOLE_ARM_REVERSE_CONTROL_NOT_UPLINK_PAYLOAD"

def routed_normal_tcp300_result(row,samples_path,windows,linux):
    [win]=row["business"]["long"]["flows"]
    [guest]=row["server"]["peers"]
    up=row["direction"]=="up"
    tx,rx=(win,guest) if up else (guest,win)
    assert tx["window_seconds"]==rx["window_seconds"]==300 and tx["tx_end"]=="deadline"
    assert min(tx["drain_budget_s"],rx["drain_budget_s"])==120 and tx["tx_shutdown_elapsed_s"]>=299.99
    assert rx["rx_end"]=="eof" and not tx["errors"] and not rx["errors"]
    assert tx["sent"]==rx["received"]>0 and tx["tx_sha256"]==rx["rx_sha256"]
    assert len(rx["rx_bytes_per_second"])==300
    f=p=None if SPLICE26_BBR else 0
    if MODE=="fixed" and not SPLICE26_BBR:
        sender_log=windows if up else linux
        [(f,p)]=[(int(a),int(b)) for a,b in re.findall(
            r"^WBD_FEC_MAX_PIPELINE_STOP depth=2 source_copied=([1-9]\d*) repair_copied=([1-9]\d*)\b",sender_log,re.M)]
        assert f>0 and p>0
    if ROUTED_NORMAL_TCP300_GE0:
        assert set(row["netem_delta"])=={"eth0","l4router0"}
        assert all(q["bytes"]>0 and q["packets"]>0 and q["drops"]==0 for q in row["netem_delta"].values())
        assert row["netem_observed_drop_pct"]=={"eth0":0.0,"l4router0":0.0}
        if GE0_JITTER_CONTROL:
            expected_jitter={"jitter20":.02,"constant":0}[row["ge0_delay_arm"]]
            for snapshot in ("netem_before","long_qdisc_stable_before_tcp","netem_after"):
                qdiscs=row[snapshot]["qdiscs"]
                assert set(qdiscs)=={"eth0","l4router0"}
                for q in qdiscs.values():
                    opt=q["options"];delay=opt["delay"]
                    assert delay["delay"]==.2 and delay.get("jitter",0)==expected_jitter
                    assert delay.get("correlation",0)==(.5 if expected_jitter else 0)
                    assert not any(k.startswith("loss") for k in opt)
    ticks=[json.loads(x)["wall_unix"] for x in samples_path.read_text().splitlines()]
    start=rx["window_start_unix"];end=start+300
    assert ticks and ticks[0]<=start+2 and ticks[-1]>=end-2,"GE readback did not bracket actual receiver window"
    bins=rx["rx_bytes_per_second"]
    refs=(30.1115,3.5274) if up else (57.0,)
    offer={}
    if UP100_TCP300:
        assert (up or CPU100_PAIRED) and row["rate_mbps"]==tx["paced_app_target_mbps"]==UP100_MBPS
        assert 0<tx["paced_app_accepted_window_bytes"]<=tx["sent"]
        offered=tx["paced_app_accepted_window_bytes"]*8/300/1e6
        offer={"app_target_mbps":UP100_MBPS,"app_accepted_window_mbps":offered,
            "app_accepted_window_bytes":tx["paced_app_accepted_window_bytes"],
            "app_accepted_after_window_bytes":tx["sent"]-tx["paced_app_accepted_window_bytes"],
            "app_target_shortfall_mbps":max(0,UP100_MBPS-offered),"app_send_timeouts":tx["send_timeouts"],
            "zero_receive_seconds":sum(n==0 for n in bins),
            "receive_gap_total_ge_200ms_s":sum(v["duration_s"] for v in rx["rx_gap_episodes_ge_200ms"]),
            "receive_gap_total_ge_1s_s":sum(v["duration_s"] for v in rx["rx_gap_episodes_ge_200ms"] if v["duration_s"]>=1)}
    if STOCK80_TCP300 or UP_PROBE300:
        assert up==UP_PROBE300 and row["rate_mbps"]==tx["paced_app_target_mbps"]==STOCK80_MBPS
        if UP_PROBE300:
            assert tx["up_probe_role"]=="windows_sender" and rx["up_probe_role"]=="linux_receiver"
        assert 0<tx["paced_app_accepted_window_bytes"]<=tx["sent"]
        assert set(row["netem_delta"])=={"eth0","l4router0"}
        assert all(x["drops"]>0 and x["packets"]>0 for x in row["netem_delta"].values())
        assert rx["rx_gaps_ge_10s"]<=rx["rx_gaps_ge_5s"]==len(rx["rx_gap_episodes_ge_200ms"])
        for stage in ("netem_before","long_qdisc_stable_before_tcp","netem_after"):
            assert set(row[stage]["qdiscs"])=={"eth0","l4router0"}
            for leaf in row[stage]["qdiscs"].values():
                opt=leaf["options"]
                assert opt["delay"]=={"delay":.2,"jitter":.02,"correlation":.5} and "loss-gemodel" in opt
        offer={"app_target_mbps":STOCK80_MBPS,"app_accepted_window_mbps":tx["paced_app_accepted_window_bytes"]*8/300/1e6,
            "app_send_timeouts":tx["send_timeouts"],"zero_receive_seconds":sum(n==0 for n in bins),
            "steady_long_gap_counts":rx["rx_steady_long_gap_counts"],
            "netem_drop_counts":{k:v["drops"] for k,v in row["netem_delta"].items()}}
        if UP_PROBE300 and os.environ.get("WBD_M0_UP_APP_PACER_DIAG")=="1":
            timing=tx["up_app_pacer_diag"]
            assert timing["schema"]=="APP_PACER_V1" and timing["attempts"]==timing["successful_calls"]+timing["timeout_calls"]
            assert timing["accepted_in_original_window_bytes"]==tx["paced_app_accepted_window_bytes"]
            assert timing["accepted_after_original_window_bytes"]+timing["accepted_in_original_window_bytes"]==tx["sent"]
            assert timing["timeout_calls"]==tx["send_timeouts"]
            offer["app_pacer_timing"]=timing
    return {"direction":row["direction"],"scope":("one app-paced TCP "+row["direction"].upper()+" flow over Normal; no UDP or rotation"
        if UP100_TCP300 or STOCK80_TCP300 or UP_PROBE300 else "one uncapped TCP application flow over Normal; no UDP or rotation"),**offer,
        "fec_mode":"fixed6-splice26" if SPLICE26_BBR else "fixed6-p2" if MODE=="fixed" else "off",
        "loss_shape":"GE0 / zero actual egress drops" if ROUTED_NORMAL_TCP300_GE0 else "GE20 configure, see observed egress counters",
        "window_seconds_each":300,"drain_budget_s":120,
        "received_bytes":rx["received"],"rx_sha256":rx["rx_sha256"],"eof":True,
        "window_goodput_mbps":8*sum(bins)/300/1e6,"steady_goodput_mbps":8*sum(bins[10:295])/285/1e6,
        "first_rx_elapsed_s":rx["first_rx_elapsed_s"],"last_rx_elapsed_s":rx["last_rx_elapsed_s"],
        "rx_eof_elapsed_s":rx["rx_eof_elapsed_s"],"max_full_window_rx_gap_s":rx["max_full_window_rx_gap_s"],
        "max_steady_window_rx_gap_s":rx["max_steady_window_rx_gap_s"],"rx_gaps_ge_200ms":rx["rx_gaps_ge_200ms"],
        "legacy_max_rx_gap_s":rx["max_rx_gap_s"],
        **({"receiver_gap_episodes_ge_5s":rx["rx_gap_episodes_ge_200ms"]} if STOCK80_TCP300 or UP_PROBE300
           else {"rx_gap_episodes_ge_200ms":rx["rx_gap_episodes_ge_200ms"]}),
        "gap_counts":{str(x):rx[f"rx_gaps_ge_{x}s"] for x in (1,5,10,30,57)},
        "historical_max_gap_reference_s_not_paired":refs,
        "sender_copied_fec_source":f,"sender_copied_fec_parity":p,
        "receiver":"linux" if up else "windows","qdisc_samples":len(ticks),
        "observed_drop_pct":row["netem_observed_drop_pct"]}

def routed_l4_down_perf(row,path):
    flow=row["business"]["long"]["flows"][0]
    start=flow["window_start_unix"];end=start+flow["window_seconds"]
    ticks=[json.loads(line)["wall_unix"] for line in path.read_text().splitlines()]
    assert ticks and ticks[0]<=start+2 and ticks[-1]>=end-2,"netem observation did not bracket the TCP window"
    gap=flow["max_rx_gap_s"]
    return {"performance":"HOLD_DIAGNOSTIC_ONLY","original_gap_reproduced":gap>=56,
            "max_rx_gap_s":gap,"steady_rx_mbps":row["business"]["long"]["rx_mbps"],
            "window_start_unix":start,"window_end_unix":end,"netem_samples":len(ticks),
            "max_netem_sample_spacing_s":max(b-a for a,b in zip(ticks,ticks[1:]))}

def routed_udp_down_active_cpu(row,server_log,ticks):
    sender=row["udp_sender"]
    start=round(sender["window_start_monotonic_s"]*1e9)
    end=start+round(sender["elapsed_s"]*1e9)
    # Observe the same Linux CLOCK_MONOTONIC used by the real sender and
    # frozen role-tagged Rust observer, excluding startup and the drain tail.
    def active(t):return start+2_000_000_000<=t<=end-2_000_000_000
    def envelope(series):
        ts=[s["monotonic_ns"] for s in series]
        assert len(ts)>1 and min(b-a for a,b in zip(ts,ts[1:]))>0
        assert ts[-1]-ts[0]>=50_000_000_000,"active UDP CPU receipt does not span 50 seconds"
        return (ts[-1]-ts[0])/1e9,(ts[0]-start)/1e9,(ts[-1]-start)/1e9
    shared=[s["shared_tun_cpu"] for s in ticks if active(s["shared_tun_cpu"]["monotonic_ns"])]
    queue=[dict(port=int(p),generation=int(g),monotonic_ns=int(t),rx_cpu_ns=int(rx),tx_cpu_ns=int(tx))
        for p,g,t,rx,tx in re.findall(
            r"^V4_PUBLIC_M4_EXTERNAL_STAGE_DIAG role=server client_port=(\d+) generation=(\d+) mono_ns=(\d+) .*?\brx_worker_cpu_ns=(\d+) tx_worker_cpu_ns=(\d+)\b",
            server_log,re.M) if active(int(t))]
    assert len({(x["tid"],x["start_ticks"],x["hz"]) for x in shared})==1,"Shared-TUN CPU identity not unique"
    assert len({(x["port"],x["generation"]) for x in queue})==1,"native owner CPU generation not unique"
    worker_secs,worker_first,worker_last=envelope(queue)
    shared_secs,shared_first,shared_last=envelope(shared)
    a,b=queue[0],queue[-1]
    rx,tx=[(b[field]-a[field])/1e9 for field in ("rx_cpu_ns","tx_cpu_ns")]
    c,d=shared[0],shared[-1]
    user,system=[(d[field]-c[field])/c["hz"] for field in ("user_ticks","system_ticks")]
    assert min(tx,user,system)>=0 and tx>0 and rx>=0 and user+system>0,"missing real CPU activity"
    wait=(d["sched_wait_ns"]-c["sched_wait_ns"])/1e9 if c["sched_wait_ns"] is not None and d["sched_wait_ns"] is not None else None
    assert wait is None or wait>=0
    return {"scope":"ACTUAL_LINUX_UDP_SENDER_MONOTONIC_INTERIOR_NOT_STARTUP_OR_TAIL",
        "tx_cpu_s":tx,"rx_cpu_s":rx,"tx_core_equivalent":tx/worker_secs,"rx_core_equivalent":rx/worker_secs,
        "native_owner_interval_s":[worker_first,worker_last],"native_owner_samples":len(queue),
        "shared_tun_user_s":user,"shared_tun_system_s":system,"shared_tun_core_equivalent":(user+system)/shared_secs,
        "shared_tun_interval_s":[shared_first,shared_last],"shared_tun_samples":len(shared),
        "shared_tun_observed_runnable_delay_s":wait if wait else None}

def routed_udp_origin_port(table):
    local=f"{int.from_bytes(socket.inet_aton(TUNNEL),'little'):08X}:{UDP_LOAD_PORT:04X}"
    remote=f"{int.from_bytes(socket.inet_aton(LEASE),'little'):08X}"
    rows=[s.split() for s in table.splitlines()[1:]]
    [actual]=[r[2] for r in rows if r[1]==local and r[3]=="01"]
    ip,port=actual.split(":");port=int(port,16)
    assert ip==remote and port>0,"Normal routed UDP peer is not the authenticated Win lease"
    return port

def start_routed_udp_apps(h,root,d,children,*,mixed=False):
    def spawn(command,path):
        with path.open("wb") as log:
            child=subprocess.Popen(command,stdin=subprocess.DEVNULL,stdout=log,stderr=subprocess.STDOUT)
        children.append(child)
        return child
    def waitmark(child,path,marker):
        until=time.monotonic()+15
        while marker not in path.read_text(errors="replace"):
            if child.poll() is not None or time.monotonic()>=until:
                raise RuntimeError("routed UDP "+marker+" missing in "+path.name)
            time.sleep(.1)
    label="routed-mixed" if mixed else "routed-udp"
    gate=(d/(label+"-load.go")).resolve();token=os.urandom(12).hex()
    wl,ln=d/("win-"+label+".log"),d/("linux-"+label+".log")
    if mixed:
        tool=root/"tools/m0_plan029_h1762_oneway_tunnel_tcp.py"
        profile="normal-routed-origin-ge-first" if ROUTED_L4_MIXED_GE_FIRST else "normal-routed-origin"
        side="up" if ROUTED_L4_MIXED_UP else "down"
        flags=[profile,token,"bulk-"+side,"mixed-"+side]
        linux_args=["server",TUNNEL,LEASE,*flags,h.wpath(gate)]
        windows_args=["client",LEASE,TUNNEL,*flags,str(gate)]
        bound="WBD_NORMAL_MIXED_ORIGIN_BOUND"
        ready="WBD_NORMAL_MIXED_UDP_LOCATOR_READY" if ROUTED_L4_MIXED_GE_FIRST else "WBD_NORMAL_MIXED_SOCKETS_READY"
    elif ROUTED_IID:
        tool=root/"tools/m0_w3_iid_repair.py"
        profile=["fixed6"] if ROUTED_IID_FEC6 else []
        linux_args=["receiver",TUNNEL,LEASE,token,h.wpath(gate),*profile]
        windows_args=["sender",LEASE,TUNNEL,token,str(gate),*profile]
        bound="UDP_ROUTED_RECEIVER_BOUND"
        ready="UDP_ROUTED_LOCATOR_READY"
    else:
        tool=root/"tools/m0_udp_up_capacity.py"
        if ROUTED_L4_UDP_DOWN:
            linux_args=["routed-down-sender",TUNNEL,LEASE,token,h.wpath(gate)]
            windows_args=["routed-down-receiver",LEASE,TUNNEL,token,str(gate)]
            bound="UDP_ROUTED_SENDER_BOUND"
        else:
            linux_args=["routed-receiver",TUNNEL,LEASE,token,h.wpath(gate)]
            windows_args=["routed-sender",LEASE,TUNNEL,token,str(gate)]
            bound="UDP_ROUTED_RECEIVER_BOUND"
        ready="UDP_ROUTED_LOCATOR_READY"
    linux=spawn(["wsl.exe","-d","Ubuntu","-u","root","--exec","ip","netns","exec","h2442origin","python3","-u",
                 h.wpath(tool),*linux_args],ln)
    waitmark(linux,ln,bound)
    windows=spawn([sys.executable,"-u",str(tool),*windows_args],wl)
    waitmark(windows,wl,ready)
    waitmark(linux,ln,ready)
    # No NAT alias: prove the connected kernel tuple and the Windows process's port.
    port=routed_udp_origin_port(h.wsl("ip","netns","exec","h2442origin","cat","/proc/net/udp"))
    owned=h.ps(f"@(Get-NetUDPEndpoint -OwningProcess {windows.pid} -LocalAddress {LEASE} -LocalPort {port} -ErrorAction Stop).Count")
    assert owned.strip()=="1","Normal routed UDP application PID does not own the observed port"
    return gate,token,port,windows,linux,wl,ln

def routed_udp_account(tx,rx,token,port,*,down=False):
    a,b=tx["locator"],rx["locator"]
    assert a["scope"]==b["scope"]=="PRE_SHAPE_SAME_SOCKET" and a["token"]==b["token"]==token
    client,origin=(LEASE,port),(TUNNEL,UDP_LOAD_PORT)
    src,dst=(origin,client) if down else (client,origin)
    assert tuple(a["local"])==tuple(tx["local"])==tuple(b["peer"])==tuple(rx["peer"])==src
    assert tuple(a["peer"])==tuple(tx["remote"])==tuple(b["local"])==dst
    assert tx["target_mbps"]==UDP_ROUTED_RATE/1e6 and tx["seconds"]==rx["rx_window_local_s"]==UDP_SECONDS
    assert rx["tail_budget_s"]==UDP_ROUTED_TAIL and rx["sample_oneway_p99_ms"] is None
    assert sum(tx["completed_bursts_packet_counts_by_local_s"])+tx["completed_bursts_tail_packets"]==tx["sent"]
    in_window=rx["rx_within_local_window"]
    assert sum(rx["rx_unique_by_seq_cohort"])==rx["received"]==in_window+rx["tail_received"]
    assert sum(rx["rx_unique_by_local_s"])==in_window and rx["rx_only_interarrival_samples"]==in_window-1
    assert rx["rx_only_interarrival_p99_ms"] is not None
    result=udp_up_account(tx,rx,require_offer=False)
    bounds=[min(tx["sent"],UDP_ROUTED_RATE*i//(8*UDP_SIZE)) for i in range(UDP_SECONDS+1)]
    missing=[hi-lo-got for lo,hi,got in zip(bounds,bounds[1:],rx["rx_unique_by_seq_cohort"])]
    assert len(missing)==UDP_SECONDS and min(missing)>=0 and sum(missing)==result["missing"]
    if down:
        assert rx["socket_drops"] is None,"Windows kernel socket drops are not sampled here"
        result.update(receiver_app_qualified=None,receiver_socket_drop_state="UNKNOWN_WINDOWS",
            within_receiver_window=in_window,tail_received=rx["tail_received"],tail_budget_s=rx["tail_budget_s"],
            last_rx_receiver_local_s=rx["last_rx_local_offset_s"],
            receiver_window_delivered_mbps=in_window*UDP_SIZE*8/UDP_SECONDS/1e6)
    return {**result,"missing_by_seq_cohort":missing,"target_offered_mbps":UDP_ROUTED_RATE/1e6,
        "offer_qualified":tx["offer_qualified"] and 59.5<=tx["elapsed_s"]<=61.5 and 380<=tx["offer_mbps"]<=405,
        "receiver_local_ipg_p99_ms":rx["rx_only_interarrival_p99_ms"],
        "scope":"INDEPENDENT_ROUTED_UDP_DOWN" if down else "INDEPENDENT_ROUTED_UDP_UP"}

def wait_routed_mixed_up(windows,linux,deadline):
    # Linux is the receiver here: it keeps the real 30s TCP + 12s UDP tail.
    # Both endpoints share one budget from load-gate release, not 8s after Win EOF.
    return all(child.wait(timeout=max(0,deadline-time.monotonic()))==0 for child in (windows,linux))

def read_normal_mixed(path):
    prefix="WBD_NORMAL_MIXED_APP "
    [receipt]=[json.loads(l.removeprefix(prefix)) for l in path.read_text(errors="replace").splitlines() if l.startswith(prefix)]
    return receipt

def normal_mixed_account(w,l,locator,*,up=False,loss=20):
    assert w["role"]=="client" and l["role"]=="server" and w["client_echo"]
    assert w["origin_case"]==l["origin_case"]==locator["token"]
    assert tuple(w["dial_peer"])==(TUNNEL,PORT) and w["dial_local"][0]==LEASE and l["accepted_peer"][0]=="192.0.2.1"
    assert w["tx_sha256"]==l["rx_sha256"] and l["tx_sha256"]==w["rx_sha256"]
    assert w["rx_eof"] and l["rx_eof"] and "marker_echo_rtt_ms" not in w
    send,recv=(w,l) if up else (l,w)
    tx,rx=send["bulk"],recv["bulk"]
    assert tx["window_seconds"]==rx["window_seconds"]==30 and tx["tx_end"]=="deadline" and rx["tx_end"]=="inactive"
    a,b=send["mixed_udp"],recv["mixed_udp"]
    txloc,rxloc=send["mixed_udp_socket"],recv["mixed_udp_socket"]
    assert txloc["locator"]==rxloc["locator"]=="PRE_SHAPE_SAME_SOCKET"
    assert a["local"]==txloc["local"]==rxloc["peer"]==b["peer"]==locator["client" if up else "origin"]
    assert a["remote"]==txloc["peer"]==rxloc["local"]==locator["origin" if up else "client"]
    expected=25_000_000*20//(8*UDP_SIZE)
    offset=a["window_start_monotonic_s"]-send["mixed_tcp_window_start_s"]
    assert a["size"]==b["size"]==UDP_SIZE and a["seconds"]==20 and a["target_mbps"]==25
    assert a["offer_qualified"] and not a["error"] and .95*expected<=a["sent"]<=expected
    assert 24.75<=a["offer_mbps"]<=25.25 and 19.5<=a["elapsed_s"]<=20.5 and 4.9<=offset<=6 and offset+a["elapsed_s"]<=30
    assert len(a["completed_bursts_packet_counts_by_local_s"])==20
    assert sum(a["completed_bursts_packet_counts_by_local_s"])+a["completed_bursts_tail_packets"]==a["sent"]
    rxb=b["tcp_window_bins"];tcp=rx["mixed_tcp_rx_window_bins"]
    assert len(rxb)==len(tcp)==30 and 0<sum(rxb)==b["tcp_window_received"] and sum(rxb[10:25])==b["tcp_steady_received"]
    together=sum(bool(tcp[i] and rxb[i]) for i in range(10,25))
    assert 0<b["received"]<=a["sent"] and b["max_seq"]<a["sent"] and not (b["bad"] or b["outside"] or b["duplicates"])
    assert b["tcp_window_received"]+b["tail_received"]==b["received"] and b["tail_budget_s"]==12
    assert b["rx_only_interarrival_samples"]==b["tcp_window_received"]-1 and b["rx_only_interarrival_p99_ms"] is not None
    drops=b["socket_drops"]
    assert (type(drops) is int and drops>=0) if up else drops is None
    assert b["sample_oneway_p99_ms"] is None and rx["steady_rx_bytes"]>0 and together>=10
    return {"scope":f"NORMAL_ROUTED_GE{loss}_{'UP' if up else 'DOWN'}_TCP30_UDP20","pre_shape_marker_rtt":"NOT_MEASURED",
        "tcp_steady_mbps":summarize([rx],30)["rx_mbps"],"tcp_legacy_steady_max_rx_gap_s":rx["max_rx_gap_s"],
        "tcp_full_30s_max_no_rx_s":rx["mixed_tcp_max_no_rx_s"],
        **({} if up else {"same_windows_rx_seconds_of_15":together}),
        "udp_target_mbps":25,"udp_actual_offer_mbps":a["offer_mbps"],"udp_offer_offset_s":offset,
        "udp_sent":a["sent"],"udp_received":b["received"],"udp_missing":a["sent"]-b["received"],
        "udp_in_tcp_window":b["tcp_window_received"],"udp_tail":b["tail_received"],"udp_tail_budget_s":12,
        ("linux_udp_socket_drops" if up else "windows_udp_socket_drops"):drops,
        "udp_receiver_local_ipg_p99_ms":b["rx_only_interarrival_p99_ms"],
        **({"same_linux_rx_seconds_of_15":together,"receiver_app_qualified":drops==0} if up else {})}

def outer_mtu_wire_report(win,case):
    # The frozen shared Linux Normal server does not emit a per-session
    # outer F/R/K receipt at Stop. Don't infer repair R from L4/FEC counters.
    def fields(marker):
        [line]=[x.split(marker,1)[1] for x in win.splitlines() if marker in x]
        return line,{k:int(v) for k,v in re.findall(r"(\w+)=(\d+)",line)}
    stop,w=fields("WBD_WINDOWS_NATIVE_OUTER_REPAIR ")
    _,we=fields("WBD_WINDOWS_OUTER_REPAIR_EFFECTIVE ")
    _,proof=fields("WBD_WINDOWS_NATIVE_M2_OPPORTUNITY_STOP ")
    _,cursor=fields("WBD_WINDOWS_NATIVE_OUTER_CURSOR ")
    enabled=case!="ge20-off"
    assert "joined=true" in stop and we["enabled"]==enabled
    f=w["source_wire_bytes"]
    r=w["repair_accepted_wire_bytes"]
    u=w["repair_uncertain_wire_bytes"]
    packets=w["repair_packets"]
    k=w["control_wire_bytes"]
    assert f>0 and 10*(r+u)<=f
    if not enabled:assert r==u==packets==0 and proof["candidate_first"]==0
    if case=="ge0-on":assert 2000*(r+u)<=f
    assert r<=1474*packets
    # Mean accepted frame > old cap proves at least one accepted frame
    # beyond that cap without packet or payload capture.
    proved=r>1460*packets
    return {
        "case":case,"windows_repair_enabled":enabled,
        "windows_l2_joined":{"F":f,"R_accepted":r,"R_uncertain":u,"K":k,
            "R_packets":packets,"R_charged_over_F":(r+u)/f,
            "R_charged_over_F_R_K":(r+u)/(f+r+u+k)},
        "windows_gap_ledger":{"candidates_first":proof["candidate_first"],
            "abandoned":proof["repair_abandoned"],"expired":proof["expired_first"],
            "scoped_ack_gap_examined":cursor["checked_once"],
            "scoped_gap_nominations":cursor["unique_candidates"]},
        "linux_outer":{"requested_repair":"on" if enabled else "off",
            "status":"NOT_MEASURED_FROZEN_SHARED_NORMAL_STOP"},
        "windows_old_cap_crossed":proved if case=="ge20-on" else None,
        "status":"MEASURED_SCOPE" if case!="ge20-on" or proved else
            "INCONCLUSIVE_NO_L2_BOUNDARY_WITNESS",
    }

def evaluate(row,peers,physical):
    arm=row["arm"];data=row.get("business",{})
    if ROUTED_L4_MIXED:
        assert not peers
        w,l=row["mixed_apps"]["windows"],row["mixed_apps"]["linux"]
        row["normal_routed_mix"]=normal_mixed_account(w,l,row["udp_locator"],up=ROUTED_L4_MIXED_UP,loss=row["loss_pct"])
        if ROUTED_L4_MIXED_UP:row["server_copy_scope"]="WHOLE_ARM_REVERSE_CONTROL_NOT_UPLINK_PAYLOAD"
        if ROUTED_L4_MIXED_GE_FIRST:
            gate=row["mixed_ge_release_windows_unix"]
            connect=w["tcp_connect_attempt_unix"];accepted=l["tcp_accepted_unix"]
            assert gate<=connect<w["bulk"]["window_start_unix"] and accepted<l["bulk"]["window_start_unix"]
            assert w["tcp_connect_budget_s"]==35
            row["normal_routed_mix"].update(diagnostic="GE_BEFORE_NEW_INNER_TCP",tcp_connect_budget_s=w["tcp_connect_budget_s"],
                windows_ge_to_connect_s=connect-gate,windows_ge_to_business_s=w["bulk"]["window_start_unix"]-gate)
        peers=[{"kind":"long","host":TUNNEL,"peer":l["accepted_peer"][0],"index":0,**l["bulk"]}]
    direct=[p for p in peers if p.get("host")==DIRECT and p.get("kind")!="udp"]
    tunnel=[p for p in peers if p.get("host")==TUNNEL and p.get("kind")!="udp"]
    def echoes(rows):
        return bool(rows) and all(x.get("exact") and any(p.get("kind")=="echo" and p.get("host")==x["host"] and p.get("token")==x["token"] and p.get("sha256")==x["sha256"] and p.get("eof") for p in peers) for x in rows)
    def verify_dns(data):
        dns=[p for p in peers if p.get("kind")=="dns"]
        cn_smoke=os.environ.get("WBD_W2_REAL_IP_SMOKE")=="1"
        def matches(x,p):
            direct_dns=x["name"].endswith(".cn")
            return p["protocol"]==x["protocol"] and p["query"][4:]==x["query"][4:] and p["answer"][4:]==x["answer"][4:] and (not cn_smoke or (p.get("resolver")== (DIRECT if direct_dns else DNS) and (p.get("peer")==physical)==direct_dns))
        return len(data["dns"])==2*len(NAMES) and all(x["exact"] and any(matches(x,p) for p in dns) for x in data["dns"]) and len(data["echoes"])==2*sum(len(ips) for ips in NAMES.values()) and echoes(data["echoes"])
    if SATURATE:
        if ROUTED_IID:
            assert not peers and row["udp_locator"]["client"][0]!=physical
            row["iid_udp"]=iid.verify_application(data["iid_udp"],row["udp_receiver"],row["udp_locator"])
            return (row["rotation_promoted"]==row["rotation_retired"]==0
                and all(q["bytes"]>0 and q["packets"]>0 and q["drops"]>0 for q in row["netem_delta"].values())
                and set(row["netem_delta"])==set(iid.DEVICES))
        if ROUTED_L4_UDP:
            key="udp_down" if ROUTED_L4_UDP_DOWN else "udp_up"
            tx,rx=data[key],row["udp_receiver"]
            assert row["udp_locator"]["client"][0]!=physical and not peers
            row["udp_sender"]=tx
            row[key]=routed_udp_account(tx,rx,row["udp_locator"]["token"],row["udp_locator"]["client"][1],down=ROUTED_L4_UDP_DOWN)
            return (row.get("rotation_promoted",0)==row.get("rotation_retired",0)==0
                and set(row.get("netem_delta",{}))=={"eth0",UP_DEV}
                and all(q["bytes"]>0 and q["packets"]>0 and q["drops"]>0 for q in row["netem_delta"].values()))
        if UDP_UP:
            up=row["direction"]=="up"
            a,b=(data["udp_up"],next(p for p in peers if p.get("kind")=="udp-up-receiver")) if up else (next(p for p in peers if p.get("kind")=="udp-up-sender"),data["udp_up"])
            row["udp_sender"]=a;row["udp_receiver"]=b
            row["udp_up"]=udp_up_account(a,b)
            route_peer=b["peer"][0] if up else a["remote"][0] if tuple(b["peer"])==tuple(a["local"]) and b["peer"][0]==TUNNEL else None
            return bool(route_peer) and route_peer!=physical and row.get("rotation_promoted",0)==row.get("rotation_retired",0)==0 and set(row.get("netem_delta",{}))=={"eth0","ifbwlm0"} and all(q["drops"]==0 for q in row["netem_delta"].values()) and row["netem_delta"]["ifbwlm0" if up else "eth0"]["packets"]>0
        if DOWNLINK_HEADROOM and row["arm"]=="C":
            u=data.get("headroom");offered=next((p for p in peers if p.get("kind")=="udp-headroom"),None)
            row["headroom_origin"]=offered
            if not (u is not None and offered and offered["offer_qualified"] and not offered["error"]
                    and not u["bad"] and u["highest_seq"]<offered["sent"] and u["received"]<=offered["sent"]):
                return False
            row["headroom_missing"]=offered["sent"]-u["received"]
        if ROTATION_STRESS:
            u=data.get("udp");origin_udp=next((p for p in peers if p.get("kind")=="udp"),None)
            if u and origin_udp:
                row["udp_pair"]=stress_udp_pair(u,origin_udp)
                if WIN_ARCH_UP_PROBE and data.get("long"):row["first_delivery_phases"]=probe_phases(data["long"],u,origin_udp,row["direction"])
            receipt=row.get("udp_pair",{})
            return bool(data.get("long") and exact_long(data["long"],[p for p in tunnel if p.get("kind")=="long"])
                and (data["long"]["sent"]>0 if row["direction"]!="down" else data["long"]["sent"]==0)
                and (data["long"]["received"]>0 if row["direction"]!="up" else data["long"]["received"]==0)
                and all(p.get("peer")!=physical for p in tunnel) and not direct
                and receipt.get("exact_sequence_accounting") and receipt.get("same_origin_socket")
                and u["sent"]>0 and u["received"]>0 and not u["bad"] and not u["outside"] and not u["errors"]
                and not origin_udp["bad"] and not origin_udp["errors"]
                and u.get("offer_qualified")
                and ((row.get("rotation_promoted",0)>0 and row.get("rotation_retired",0)>0) if STRESS_ROTATE else row.get("rotation_promoted",0)==row.get("rotation_retired",0)==0)
                and (row.get("unshaped_receipt") is True if WIN_ARCH_JOINT else
                     set(row.get("netem_delta",{}))=={"eth0","ifbwlm0"}
                     and all(q["packets"]>0 and (q["drops"]>0 if WEAK_MATRIX else q["drops"]==0)
                             for q in row["netem_delta"].values())))
        if row["direction"] in ("up","down"):
            flow=data["long"]["flows"][0]
            if not (flow["sent"]>0 and flow["received"]==0 if row["direction"]=="up" else flow["received"]>0 and flow["sent"]==0):return False
        return (exact_long(data["long"],[p for p in tunnel if p.get("kind")=="long"]) and bool(tunnel)
                and all(p.get("peer")!=physical for p in tunnel) and not direct
                and row.get("rotation_promoted",0)==row.get("rotation_retired",0)==0
                and (not ROUTED_L4_OFF_GE0_UP or all(q["bytes"]>0 for q in row["netem_delta"].values()))
                and (row.get("unshaped_receipt") is True if DIRECTION_BOUNDARY and row["added_rtt_ms"]==0 else
                     set(row.get("netem_delta",{}))=={"eth0",UP_DEV}
                     and all(q["packets"]>0 and (WEAK_MATRIX and q["drops"]>0 or not WEAK_MATRIX and (not SAT_CLEAN or q["drops"]==0)) for q in row["netem_delta"].values())))
    if SCENE in LONG:ok=exact_long(data["long"],[p for p in direct if p.get("kind")=="long"])
    elif SCENE.startswith("short"):ok=all(g["complete"]==512 and echoes(g["rows"]) for g in data["short"])
    elif SCENE=="mixed":
        ok=all(exact_long(data[k],[p for p in v if p.get("kind")=="long"]) for k,v in (("direct",direct),("tunnel",tunnel)))
        for k,host in (("direct_udp",DIRECT),("tunnel_udp",TUNNEL)):
            u=data[k];p=next((p for p in peers if p.get("kind")=="udp" and p["host"]==host),{})
            u["origin_count"]=p.get("count");u["origin_peers"]=p.get("peers")
            # Actual UDP loss is reported, never silently reclassified as exact.
            ok=ok and u["sent"]==u["received"]==p.get("count") and not u["bad"] and not u["outside"] and not u.get("errors") and (p.get("peers")==[physical] if host==DIRECT else bool(p.get("peers")) and physical not in p["peers"])
    elif SCENE=="dns":ok=verify_dns(data)
    else:
        ok=echoes(data["echoes"]) and data["remote_reset"] and data["local_abort"] and data["rotation_same_socket"] and data.get("stop_socket_closed") and row.get("rotation_promoted",0)>0 and row.get("rotation_retired",0)>0 and any(p.get("kind")=="local_abort" and p.get("reset") is True for p in direct) and any(p.get("kind")=="remote_reset" and p.get("abortive_close") is True for p in direct)
    if MODE:
        if row.get("dns_required",True):ok=ok and verify_dns(data["domain_check"])
        if row.get("rotation_required",True):
            ok=ok and row.get("rotation_promoted",0)>0 and row.get("rotation_retired",0)>0
        else:ok=ok and row.get("rotation_promoted",0)==0 and row.get("rotation_retired",0)==0
    # Proof comes from independent real peer socket identity, not the app's selected IP alone.
    return bool(ok and direct and all(p.get("peer")==physical for p in direct) and all(p.get("peer")!=physical for p in tunnel))
def windows_host_cpu():
    # Native host aggregate; includes guest scheduling cost, do not sum it
    # with the guest /proc/stat counters.
    import ctypes
    from ctypes import wintypes
    k=ctypes.WinDLL("kernel32",use_last_error=True)
    k.GetSystemTimes.argtypes=[ctypes.POINTER(wintypes.FILETIME)]*3
    k.GetSystemTimes.restype=wintypes.BOOL
    idle,kernel,user=(wintypes.FILETIME() for _ in range(3))
    if not k.GetSystemTimes(ctypes.byref(idle),ctypes.byref(kernel),ctypes.byref(user)):
        raise ctypes.WinError(ctypes.get_last_error())
    def ticks(t):return (t.dwHighDateTime<<32)|t.dwLowDateTime
    return {"monotonic_ns":time.monotonic_ns(),"logical_cpus":os.cpu_count(),
            "idle_100ns":ticks(idle),"kernel_including_idle_100ns":ticks(kernel),"user_100ns":ticks(user)}
def probe_phases(tcp,udp,origin,direction):
    # Origin first receipt, NOT echo RTT. Offset cancels within this arm.
    # The absolute cross-OS offset is unknown; retain both clock anchors'
    # observed wall drift and pre/post offsets rather than claim exact OWD.
    import statistics
    flow=tcp["flows"][0]; start=flow["window_start_unix"]
    end=start+flow["window_seconds"]
    drained=start+max(flow["tx_shutdown_elapsed_s"] or 0,flow["rx_eof_elapsed_s"] or 0)
    sent=dict(udp["probe_send_clock"]);got=dict(origin["probe_receive_clock"])
    reverse_sent=dict(origin["probe_echo_clock"]);reverse_got=dict(udp["probe_return_clock"])
    intervals={"idle_before":(udp["window_start_unix"]+1,start-1),
               "steady_upload":(start+10,end-5),
               "after_drain":(drained+2,udp["window_start_unix"]+udp["seconds"])}
    rows={}
    for name,(a,b) in intervals.items():
        ids={i for i,t in sent.items() if a<=t<b}
        received=ids & got.keys()
        offsets=sorted((got[i]-sent[i])*1000 for i in received)
        arrivals=sorted(got[i] for i in received)
        reverse_ids=ids & reverse_sent.keys()
        reverse_received=reverse_ids & reverse_got.keys()
        reverse_offsets=sorted((reverse_got[i]-reverse_sent[i])*1000 for i in reverse_received)
        rows[name]={"start_s":a-start,"end_s":b-start,"sent":len(ids),"first_delivered":len(received),
                    "reverse_sent":len(reverse_ids),"reverse_delivered":len(reverse_received),"reverse_missing":len(reverse_ids-reverse_received),
                    "reverse_median_raw_offset_ms":statistics.median(reverse_offsets) if reverse_offsets else None,
                    "reverse_raw_offset_p99_ms":reverse_offsets[int(.99*(len(reverse_offsets)-1))] if reverse_offsets else None,
                    "up_missing":len(ids-received),"median_raw_offset_ms":statistics.median(offsets) if offsets else None,
                    "raw_offset_p99_ms":offsets[int(.99*(len(offsets)-1))] if offsets else None,
                    "max_internal_receive_gap_ms":max((1000*(y-x) for x,y in zip(arrivals,arrivals[1:])),default=None)}
    base=rows["idle_before"]["median_raw_offset_ms"]
    reverse_base=rows["idle_before"]["reverse_median_raw_offset_ms"]
    for r in rows.values():
        r["relative_first_arrival_p99_ms"]=r["raw_offset_p99_ms"]-base if base is not None and r["raw_offset_p99_ms"] is not None else None
        r["reverse_relative_first_arrival_p99_ms"]=r["reverse_raw_offset_p99_ms"]-reverse_base if reverse_base is not None and r["reverse_raw_offset_p99_ms"] is not None else None
    return {"scope":"relative to same-arm idle median; no absolute cross-OS one-way latency claim","bulk_direction":direction,
            "sender_wall_drift_s":udp["probe_clock_drift_s"],"origin_wall_drift_s":origin["probe_clock_drift_s"],
            "phases":rows}
def routed_l4_ready_failure(h,d,peer,rc):
    log=(d/"client.log").read_text(errors="replace")
    markers=("WBD_WINDOWS_AUTHENTICATED_NETWORK_SELECTION","WBD_M0_ARCH_WIN_OWNER",
             "WBD_WINDOWS_NATIVE_STARTUP_READY","WBD_WINDOWS_INNER_OS_MTU_APPLIED_V1",
             "WBD_WINDOWS_OS_APPLIED","WBD_WINDOWS_CLIENT_READY")
    result={"process_exit_code":rc,"receipts":{marker:marker in log for marker in markers}}
    try:
        j=h.read(d/"owned-wal.json.n4-owned-wal")["data"]
        result["wal"]={"phase":j["phase"],"stages":[{"name":r["name"],"state":r["state"]} for r in j["records"]]}
    except FileNotFoundError:
        result["wal"]={"phase":"not_present"}
    except (OSError,ValueError,KeyError,TypeError) as e:
        result["wal"]={"read_error":type(e).__name__}
    try:
        result["live_win32"]=json.loads(h.ps(
            "$tun='WBDH2442'; function ReadyRoute($dst) { Find-NetRoute -RemoteIPAddress $dst -ErrorAction SilentlyContinue | Where-Object {$_.DestinationPrefix} | Select-Object -First 1 InterfaceIndex,InterfaceAlias,DestinationPrefix,NextHop }; "
            "@{underlay=@(ReadyRoute '"+peer+"'); business=@(ReadyRoute '"+TUNNEL+"'); "
            "mtu=@(Get-NetIPInterface -InterfaceAlias $tun -AddressFamily IPv4 -ErrorAction SilentlyContinue | Select-Object InterfaceIndex,NlMtuBytes); "
            "lease=@(Get-NetIPAddress -InterfaceAlias $tun -AddressFamily IPv4 -ErrorAction SilentlyContinue | Select-Object IPAddress,PrefixLength); "
            "dns=@(Get-DnsClientServerAddress -InterfaceAlias $tun -AddressFamily IPv4 -ErrorAction SilentlyContinue | Select-Object ServerAddresses)} | ConvertTo-Json -Depth 5 -Compress"
        ))
    except (RuntimeError,subprocess.TimeoutExpired,ValueError) as e:
        result["live_win32"]={"read_error":type(e).__name__}
    return result


def routed_l4_underlay_stable(d,peer,idx,gateway):
    # This lab case dials only after the same best route has settled. Require
    # both legacy predicates on each observation, not on two different rows.
    from ipaddress import IPv4Address
    peer=str(IPv4Address(peer))
    query=("$ErrorActionPreference='Stop'; Find-NetRoute -RemoteIPAddress '"+peer+
        "' | Where-Object {$_.DestinationPrefix} | Select-Object -First 1 "+
        "InterfaceIndex,InterfaceAlias,DestinationPrefix,NextHop,RouteMetric | ConvertTo-Json -Compress")
    started=time.monotonic()
    deadline=started+8.0
    samples=[];last=None;streak=0
    while time.monotonic()<deadline:
        remaining=deadline-time.monotonic()
        if remaining<=0:break
        row=None;error=None
        try:
            p=subprocess.run(["pwsh","-NoProfile","-NonInteractive","-Command",query],
                capture_output=True,text=True,check=True,timeout=remaining)
            row=json.loads(p.stdout)
        except (subprocess.CalledProcessError,subprocess.TimeoutExpired,ValueError) as e:
            error=type(e).__name__
        now=time.monotonic()
        valid=(now<=deadline and isinstance(row,dict) and row.get("InterfaceIndex")==idx
            and row.get("NextHop")==gateway)
        streak=(streak+1 if row==last else 1) if valid else 0
        samples.append({"elapsed_s":now-started,"route":row,"error":error,"valid":valid,"streak":streak})
        if streak==3:break
        last=row if valid else None
        time.sleep(max(0,min(0.2,deadline-time.monotonic())))
    save(d/"underlay-post-ready-stability.json",{"peer":peer,"expected_ifindex":idx,
        "expected_gateway":gateway,"deadline_s":8.0,"required_streak":3,"stable":streak==3,"samples":samples})
    if streak!=3:raise RuntimeError("WSL peer route did not settle: "+json.dumps(samples[-1:]))
    save(d/"underlay-after-apply.json",samples[-1]["route"])


def windows():
    if DIRECTION_PLACEMENT:assert DIRECTION_BOUNDARY and SATURATE and SAT_CLEAN and not WEAK_MATRIX and not ROTATION_STRESS
    if UDP_UP:assert PLATFORM_AB and DIRECTION_BOUNDARY and SATURATE and SAT_CLEAN and MODE in ("fixed","normal") and not WEAK_MATRIX and not ROTATION_STRESS
    import m0_winxdp_pressure_client as h
    if INNER_STALL:assert ROUTED_L4_GAP_DIAG and TARGET and not (WIN_READY or DIRECTION_BOUNDARY or PAIR)
    if INNER_HEAD_UP:assert ROUTED_NORMAL_TCP300_GE0 and ROUTED_NORMAL_TCP300 and MODE=="normal" and SAT_DIRECTION=="up" and not INNER_STALL
    if LINUX_FULL_HEAD:
        assert ROUTED_NORMAL_TCP300 and ROUTED_NORMAL_TCP300_GE0 and MODE=="normal" and SAT_DIRECTION=="up"
        assert not (INNER_HEAD_UP or INNER_STALL or W1Q_FEEDBACK_AB or PAIR or ROTATION_STRESS)
    if HELD_HEAD:
        assert GE0_ROUTE4 and GE0_ROUTE_TAPS and GE0_ROUTE4_PRESSURE and GE0_ROUTE4_FIXED
        assert MODE=="fixed" and ROUTED_L4 and ROUTED_NORMAL_TCP300
        if DOWN_ACK_CAL:
            assert not (WITNESS80 or WEAK_MATRIX) and ROUTED_NORMAL_TCP300_GE0 and WEAK_LOSS==0
        else:
            assert WITNESS80 and not ROUTED_NORMAL_TCP300_GE0
            assert WEAK_MATRIX and INTERNET_DAMAGE and WEAK_LOSS==WEAK_JITTER==20
        assert SAT_DIRECTION=="down" and STATIC and TARGET and not (PAIR or ROTATION_STRESS or WITNESS_LONG)
    if GE0_LEAF_CALIBRATION:assert GE0_JITTER_CONTROL
    if GE0_ROUTE4:assert GE0_ROUTE_TAPS
    if WITNESS_LONG:assert WITNESS80
    if WITNESS_RETIRE_TWO:assert WITNESS_TAIL
    if WITNESS_POST:assert WITNESS_SLOT in (1,2,3) and (WITNESS_OFFSET,WITNESS_TAIL,WITNESS_AFLOAD)==((38,28,54)[WITNESS_SLOT-1],False,False)
    if WITNESS_AFLOAD:assert WITNESS_SLOT==1 and WITNESS_OFFSET==40 and not WITNESS_RETIRE_TWO
    if WITNESS_TAIL:assert WITNESS_SLOT in ((1,2) if WITNESS_RETIRE_TWO else (1,)) and WITNESS_OFFSET==40
    if WITNESS80:assert GE0_ROUTE4_PRESSURE and WEAK_MATRIX and INTERNET_DAMAGE and WEAK_LOSS==20 and WEAK_JITTER==20
    if GE0_ROUTE4_PRESSURE:assert GE0_ROUTE4_FIXED
    if GE0_ROUTE4_FIXED:assert GE0_ROUTE4
    if GE0_ROUTE_TAPS:
        assert ROUTED_NORMAL_TCP300 and ROUTED_NORMAL_TCP300_GE0!=WITNESS80 and MODE==("fixed" if GE0_ROUTE4_FIXED else "normal") and SAT_DIRECTION=="down"
        assert not (GE0_LEAF_CALIBRATION or GE0_JITTER_CONTROL or UP100_TCP300 or PAIR)
        assert WEAK_MATRIX==WITNESS80
    if UP100_TCP300:
        assert ROUTED_NORMAL_TCP300 and (SAT_DIRECTION=="up" or CPU100_PAIRED) and MODE in ("normal","fixed")
        assert ROUTED_NORMAL_TCP300_GE0==(MODE=="normal")
        assert not (GE0_JITTER_CONTROL or GE0_LEAF_CALIBRATION or W1Q_FEEDBACK_AB or LINUX_FULL_HEAD or INNER_HEAD_UP or INNER_STALL or PAIR or ROTATION_STRESS)
    if CPU100_PAIRED:
        assert UP100_TCP300 and MODE=="fixed" and not ROUTED_NORMAL_TCP300_GE0 and SAT_DIRECTION in ("up","down")
    if DOWN_HEAD_TCP300:
        assert CPU100_PAIRED and SAT_DIRECTION=="down" and PORT==DOWN_ORIGIN[1]
    if GE0_JITTER_CONTROL:
        assert ROUTED_NORMAL_TCP300 and ROUTED_NORMAL_TCP300_GE0 and MODE=="normal" and SAT_DIRECTION=="up"
        assert not (W1Q_FEEDBACK_AB or LINUX_FULL_HEAD or INNER_HEAD_UP or INNER_STALL or PLATFORM_AB or PAIR or ROTATION_STRESS)
    if W1Q_FEEDBACK_AB:
        assert ROUTED_NORMAL_TCP300 and ROUTED_NORMAL_TCP300_GE0 and MODE=="normal" and SAT_DIRECTION=="up"
        assert not (INNER_STALL or INNER_HEAD_UP or PAIR or WIN_READY or WIN_ARCH or ROTATION_STRESS)
    if ROUTED_IID:
        assert ROUTED_L4 and ROUTED_L4_POSTREADY_ISOLATION and SATURATE and SAT_CLEAN and TARGET
        assert MODE==("fixed" if ROUTED_IID_FEC6 else "normal") and SAT_DIRECTION=="up" and WEAK_LOSS==0
        assert not (WEAK_MATRIX or WIN_READY or ROTATION_STRESS or PAIR or INNER_STALL or ROUTED_L4_GAP_DIAG
            or OUTER_MTU_WIRE_CASE or ROUTED_L4_UDP or ROUTED_L4_MIXED or ROUTED_L4_OFF_GE0)
    if SPLICE26_BBR:
        assert STOCK80_TCP300 and ROUTED_L4 and MODE=="fixed" and not (WIN_ARCH or WIN_P2 or HELD_HEAD or PAIR or ROTATION_STRESS)
    if STOCK80_TCP300:
        assert ROUTED_NORMAL_TCP300 and not (UP100_TCP300 or SHORT_GE0 or ROUTED_NORMAL_TCP300_GE0)
        assert MODE=="fixed" and SAT_DIRECTION=="down" and INTERNET_DAMAGE and WEAK_JITTER==WEAK_LOSS==20
    if UP_PROBE300:
        assert ROUTED_NORMAL_TCP300 and not (ROUTED_NORMAL_TCP300_GE0 or STOCK80_TCP300 or UP100_TCP300 or SHORT_GE0 or HELD_HEAD or WITNESS80)
        assert MODE=="fixed" and SAT_DIRECTION=="up" and INTERNET_DAMAGE and WEAK_JITTER==WEAK_LOSS==20
        assert not (ROTATION_STRESS or PAIR or INNER_STALL or INNER_HEAD_UP or LINUX_FULL_HEAD or ROUTED_L4_UDP or ROUTED_IID or ROUTED_L4_MIXED)
    if ROUTED_NORMAL_TCP300:
        assert ROUTED_L4 and ROUTED_L4_POSTREADY_ISOLATION and SATURATE and SAT_CLEAN and TARGET
        assert SAT_DIRECTION in ("up","down") and SECONDS==(CALIBRATION_SECONDS if SHORT_GE0 else 300)
        if ROUTED_NORMAL_TCP300_GE0:
            assert MODE in ("normal","fixed") and not WEAK_MATRIX and WEAK_LOSS==0
        else:
            assert MODE=="fixed" and WEAK_MATRIX and INTERNET_DAMAGE and WEAK_LOSS==20
        assert not (PAIR or ROTATION_STRESS or ROUTED_IID or INNER_STALL or ROUTED_L4_GAP_DIAG or WIN_READY or ROUTED_L4_UDP or ROUTED_L4_MIXED or OUTER_MTU_WIRE_CASE)
    if OUTER_MTU_WIRE_CASE:
        assert OUTER_MTU_WIRE_CASE in ("ge20-on","ge0-on","ge20-off")
        assert ROUTED_L4 and ROUTED_L4_POSTREADY_ISOLATION and SAT_DIRECTION=="up" and SATURATE and not WIN_READY
        assert (ROUTED_L4_OFF_GE0,MODE,WEAK_LOSS)==((True,"normal",0) if OUTER_MTU_WIRE_CASE=="ge0-on" else (False,"fixed",20))
    if ROUTED_L4_GAP_DIAG:
        assert ROUTED_L4 and ROUTED_L4_POSTREADY_ISOLATION and SATURATE and not (ROTATION_STRESS or UDP_UP)
        assert WEAK_MATRIX and WEAK_LOSS==20 and MODE=="fixed" and SAT_DIRECTION=="down" and SECONDS==180
    if ROUTED_L4_MIXED_GE_FIRST:assert ROUTED_L4_MIXED
    if ROUTED_L4_MIXED_LOW_GE:assert ROUTED_L4_MIXED_DOWN and ROUTED_L4_MIXED_GE_FIRST and not ROUTED_L4_MIXED_UP
    if ROUTED_L4_MIXED:
        assert ROUTED_L4_MIXED_UP!=ROUTED_L4_MIXED_DOWN
        assert ROUTED_L4 and ROUTED_L4_POSTREADY_ISOLATION and SATURATE and SAT_CLEAN
        assert MODE=="fixed" and SAT_DIRECTION==("up" if ROUTED_L4_MIXED_UP else "down") and WEAK_MATRIX
        assert WEAK_LOSS in ((5,10) if ROUTED_L4_MIXED_LOW_GE else (20,))
        assert not (ROTATION_STRESS or UDP_UP or ROUTED_L4_UDP or ROUTED_L4_OFF_GE0 or ROUTED_L4_GAP_DIAG or WIN_ARCH_JOINT)
    if ROUTED_L4_UDP_DOWN_PERF:assert ROUTED_L4_UDP_DOWN_CPU and ROUTED_L4_UDP_DOWN
    if ROUTED_L4_UDP_DOWN_CPU:assert ROUTED_L4_UDP_DOWN
    if ROUTED_L4_UDP:
        assert ROUTED_L4_UDP_UP!=ROUTED_L4_UDP_DOWN
        assert ROUTED_L4 and ROUTED_L4_POSTREADY_ISOLATION and SATURATE and SAT_CLEAN
        assert MODE=="fixed" and SAT_DIRECTION==("down" if ROUTED_L4_UDP_DOWN else "up") and WEAK_MATRIX and WEAK_LOSS==20
        assert not (ROTATION_STRESS or UDP_UP or ROUTED_L4_OFF_GE0 or ROUTED_L4_GAP_DIAG or WIN_ARCH_JOINT)
    if ROUTED_L4_OFF_GE0_UP:
        assert ROUTED_L4_OFF_GE0 and not (ROUTED_L4_UDP or ROUTED_L4_MIXED or ROUTED_L4_MIXED_GE_FIRST)
    if ROUTED_L4_OFF_GE0:
        assert ROUTED_L4 and ROUTED_L4_POSTREADY_ISOLATION and SATURATE and SAT_CLEAN
        assert MODE=="normal" and SAT_DIRECTION==("up" if ROUTED_L4_OFF_GE0_UP else "down") and WEAK_LOSS==0
        assert not (WEAK_MATRIX or ROTATION_STRESS or UDP_UP or ROUTED_L4_GAP_DIAG)
    if ROUTED_L4:
        h.PEER=os.environ["WBD_W3_ROUTED_PEER"]
        assert not os.environ.get("WBD_PLAN024_NATIVE_VERIFIED_GUEST_MAC"),"routed fixture cannot use the on-link MAC override"
    root=h.ROOT;out=h.OUT;peer=h.PEER;physical=h.HOST
    private=(pathlib.Path(os.environ["RUNNER_TEMP"])/("m0-up-probe-private" if UP_PROBE300 else "m0-held-head-private")) if (HELD_HEAD or UP_PROBE300) else None
    if private is not None:private.mkdir(exist_ok=False)
    app_gap_event=None
    if DOWN_APP_GAP:
        from m0_down_app_gap import LocalEvent
        app_gap_event=LocalEvent()
    if ROUTED_L4_UDP_DOWN_PERF:
        try:
            perf_preflight=json.loads(h.wsl("python3",h.wpath(root/"tools/m0_w2_direct_batch.py"),
                "probe-routed-tx-perf",timeout=10))
        except (RuntimeError,subprocess.TimeoutExpired,ValueError):
            perf_preflight={"status":"NOT_RUN_WSL_PERF_PREFLIGHT"}
        save(out/"routed-tx-perf-preflight.json",perf_preflight)
        if perf_preflight["status"]!="READY":
            print("WBD_ROUTED_L4_NORMAL_UDP_DOWN_TX_PERF "+json.dumps(perf_preflight),flush=True)
            return 2
    def path_cmd(action,*args):
        payload=h.wsl("python3",h.wpath(root/"tools/m0_w3_wsl_l4_path.py"),action,*args)
        return json.loads(payload) if payload.strip() else None
    def iid_router(action,*args):
        return json.loads(h.wsl("python3",h.wpath(root/"tools/m0_w3_iid_repair.py"),action,*args))
    if WIN_ARCH_JOINT:assert DIRECTION_BOUNDARY and WIN_ARCH=="w1q" and not WIN_ARCH_BASE and WIN_ARCH_SAME and SATURATE and ROTATION_STRESS and not WEAK_MATRIX
    if WIN_ARCH_JOINT_CREDIT:assert WIN_ARCH_JOINT and MODE=="fixed" and PAIR_REPEAT
    if WIN_ARCH_JOINT_CLEAN_UP:assert WIN_ARCH_JOINT and MODE=="fixed" and not (ROUTED_L4 or WIN_ARCH_JOINT_CREDIT or STRESS_ROTATE) and STRESS_TCP_MBPS==0
    if WIN_ARCH_CIPHER:assert WIN_ARCH==WIN_ARCH_BASE=="w1q" and WIN_ARCH_SAME and MODE=="fixed" and PAIR_REPEAT and SATURATE
    if WIN_ARCH_SAME:
        assert WIN_ARCH in ("w1","w1d","w1q","w3") and WIN_READY and (PAIR_REPEAT or WIN_ARCH_JOINT_CLEAN_UP) and SATURATE
        base,candidate=(h.read(root/"carrier-ab"/arm/"identity.json") for arm in ("B","C"))
        assert all(base[k]==candidate[k] for k in ("source_sha","exe","dll","features","lab","carrier")),(base,candidate)
    order=["P","A","B"] if SCENE in ("down250","up500","duplex700","short1","short32") else ["B","A","P"]
    if SCENE in ("mixed","dns","lifecycle"):order=["B"]
    rotations=[True]*len(order)
    if PLATFORM_AB:
        order=["C"];rotations=[STRESS_ROTATE]
    elif WIN_READY:
        order=["B","C"] if PAIR_REVERSE else ["C","B"]
        if PAIR_REPEAT:
            order=order+order[::-1]
        if DIRECTION_BOUNDARY:order=["C"] if WIN_ARCH_JOINT_CLEAN_UP else ["C"]*len(JOINT_CREDIT) if WIN_ARCH_JOINT_CREDIT else ["C","B","B","C"]*(len(DIRECTION_CASES)//4)
        rotations=[STRESS_ROTATE if COLD_STOP else False]*len(order)
    elif SATURATE:
        order=["B","B"] if PAIR or not SAT_DIRECTION else ["B"];rotations=[False]*len(order)
    elif TURN_REPEAT and not TCP50:
        order=["B","B","B"];rotations=[False,False,True]
    elif TURN_PAIR:
        order=["B","B"];rotations=[False,False]
    elif DIAG or (BOUNDARY and GAME_TARGET):
        order=["B"];rotations=[False]
    elif TARGET:
        order=["B","B"];rotations=[False,GAME_TARGET]
    elif STATIC:
        order=["B"];rotations=[False]
    elif FOLLOW and MODE.startswith("game"):
        order=["B","B"]
        rotations=[True,False] if MODE in ("game2off","game4fixed") else [False,True]
    if GE0_JITTER_CONTROL:order=["B","B"];rotations=[False,False]
    if W1Q_FEEDBACK_AB:order=["C","B"] if W1Q_FEEDBACK_REVERSE else ["B","C"];rotations=[False,False]
    log=(out/"server-control.log").open("w")
    guest=subprocess.Popen(["wsl.exe","-d","Ubuntu","-u","root","--cd",h.wpath(root),"--exec","env",
        "GITHUB_SHA="+os.environ["GITHUB_SHA"],"GITHUB_RUN_ID="+os.environ["GITHUB_RUN_ID"],"RUNNER_TEMP=/tmp","PATH="+h.GUEST_PATH,
        "WBD_H2476_PEER="+peer,"WBD_W3_ROUTED_L4="+("1" if ROUTED_L4 else "0"),
        "WBD_W3_INNER_STALL="+("1" if INNER_STALL else "0"),
        "WBD_W3_INNER_HEAD_UP="+("1" if INNER_HEAD_UP else "0"),
        "WBD_W3_LINUX_FULL_HEAD="+("1" if LINUX_FULL_HEAD else "0"),
        "WBD_W3_NORMAL_TCP300="+("1" if ROUTED_NORMAL_TCP300 else "0"),
        "WBD_W3_NORMAL_TCP300_GE0="+("1" if ROUTED_NORMAL_TCP300_GE0 else "0"),
        "WBD_W3_GE0_LEAF_CALIBRATION="+("1" if GE0_LEAF_CALIBRATION else "0"),
        "WBD_W3_GE0_ROUTE_TAPS="+("1" if GE0_ROUTE_TAPS else "0"),
        "WBD_W3_GE0_ROUTE4="+("1" if GE0_ROUTE4 else "0"),
        "WBD_W3_GE0_ROUTE4_FIXED="+("1" if GE0_ROUTE4_FIXED else "0"),
        "WBD_W3_GE0_ROUTE4_PRESSURE="+("1" if GE0_ROUTE4_PRESSURE else "0"),
        "WBD_W3_GE20_RTO80="+("1" if WITNESS80 else "0"),
        "WBD_W3_GE20_RTO180="+("1" if WITNESS_LONG else "0"),"WBD_W3_WITNESS_SLOT="+str(WITNESS_SLOT),
        "WBD_W3_GE20_RTO52_TAIL="+("1" if WITNESS_TAIL else "0"),
        "WBD_W3_GE20_RTO52_RETIRE_TWO="+("1" if WITNESS_RETIRE_TWO else "0"),
        "WBD_W3_GE20_AFLOAD="+("1" if WITNESS_AFLOAD else "0"),
        "WBD_W3_GE20_POSTAUTH="+("1" if WITNESS_POST else "0"),
        "WBD_W3_HELD_HEAD96="+("1" if HELD_HEAD else "0"),
        "WBD_W3_HELD_HEAD180="+("1" if HELD_MULTI else "0"),
        "WBD_W3_HELD_HEAD300="+("1" if HELD300 else "0"),
        *(["WBD_W3_DOWN_APP_GAP="+("1" if DOWN_APP_GAP else "0"),"WBD_W3_DOWN_ACK_MODE="+DOWN_ACK_MODE] if DOWN_ACK_MODE else []),
        "WBD_W3_HELD_HEAD_ROOT="+(h.wpath(private) if HELD_HEAD else ""),
        "WBD_W3_UP_PROBE_ROOT="+(h.wpath(private) if UP_PROBE300 else ""),
        "WBD_W3_UP_PROBE300="+("1" if UP_PROBE300 else "0"),
        "WBD_W3_UP100_TCP300="+("1" if UP100_TCP300 else "0"),
        "WBD_W3_STOCK80_TCP300="+("1" if STOCK80_TCP300 else "0"),
        "WBD_M0_SPLICE26_BBR="+("1" if SPLICE26_BBR else "0"),
        "WBD_W3_CPU100_PAIRED="+("1" if CPU100_PAIRED else "0"),
        "WBD_W3_DOWN_HEAD_TCP300="+("1" if DOWN_HEAD_TCP300 else "0"),
        "WBD_W3_DOWN_HEAD_ON="+("1" if DOWN_HEAD_ON else "0"),
        "WBD_W3_DOWN_HEAD_PORT="+str(DOWN_HEAD_PORT),
        "WBD_W3_OUTER_MTU_WIRE_CASE="+OUTER_MTU_WIRE_CASE,
        "WBD_W3_IID_REPAIR_LOSS="+str(ROUTED_IID),"WBD_W3_IID_REPAIR_FEC6="+str(int(ROUTED_IID_FEC6)),
        "WBD_W3_ROUTED_L4_UDP_UP="+("1" if ROUTED_L4_UDP_UP else "0"),
        "WBD_W3_ROUTED_L4_UDP_DOWN="+("1" if ROUTED_L4_UDP_DOWN else "0"),
        "WBD_W3_ROUTED_L4_UDP_DOWN_CPU="+("1" if ROUTED_L4_UDP_DOWN_CPU else "0"),
        "WBD_W3_ROUTED_L4_MIXED_UP="+("1" if ROUTED_L4_MIXED_UP else "0"),
        "WBD_W3_ROUTED_L4_MIXED_DOWN="+("1" if ROUTED_L4_MIXED_DOWN else "0"),"WBD_W3_ARCH_JOINT="+("1" if WIN_ARCH_JOINT else "0"),"WBD_W3_ARCH_JOINT_CREDIT="+("1" if WIN_ARCH_JOINT_CREDIT else "0"),"WBD_W3_ARCH_JOINT_CLEAN_UP="+("1" if WIN_ARCH_JOINT_CLEAN_UP else "0"),"WBD_W3_ARCH_HOST_MAC="+os.environ.get("WBD_W3_ARCH_HOST_MAC",""),"WBD_XDP_STRESS_PHASE=dual-tcp-normal","H2478_REPLICA=DIP","WBD_XDP_PRESSURE_PATH=bbr","WBD_DIRECT_BATCH="+SCENE,"WBD_W3_PLATFORM_AB="+("1" if PLATFORM_AB else "0"),"WBD_W3_ROTATION_STRESS="+("1" if ROTATION_STRESS else "0"),"WBD_W3_STRESS_ROTATE="+("1" if STRESS_ROTATE else "0"),"WBD_W3_STRESS_SECONDS="+str(SECONDS),"WBD_W3_STRESS_TCP_MBPS="+str(STRESS_TCP_MBPS),"WBD_W3_WEAK_MATRIX="+("1" if WEAK_MATRIX else "0"),"WBD_W3_WEAK_LOSS="+str(WEAK_LOSS),"WBD_W3_DAMAGE="+("platform-ge" if WITNESS80 or STOCK80_TCP300 or UP_PROBE300 else "internet" if INTERNET_DAMAGE else "iid"),
        "WBD_CN_DNS_SMOKE="+os.environ.get("WBD_W2_REAL_IP_SMOKE","0"),"WBD_W3_MODE="+MODE,"WBD_W3_FOLLOWUP="+("1" if FOLLOW else "0"),"WBD_W3_TARGET="+("1" if TARGET else "0"),"WBD_W3_BOUNDARY="+("1" if BOUNDARY else "0"),"WBD_W3_DIAG="+("1" if DIAG else "0"),"WBD_W3_TURN_PAIR="+("1" if TURN_PAIR else "0"),"WBD_W3_REPAIR_PAIR="+("1" if REPAIR_PAIR else "0"),"WBD_W3_PAIR_REVERSE="+os.environ.get("WBD_W3_PAIR_REVERSE","0"),"WBD_W3_COLD_STOP="+("1" if COLD_STOP else "0"),"WBD_W3_PAIR_REPEAT="+("1" if PAIR_REPEAT else "0"),"WBD_W3_WIN_READY="+("1" if WIN_READY else "0"),"WBD_W3_WIN_P2="+("1" if WIN_P2 else "0"),"WBD_W3_WIN_P2_TUNE="+("1" if WIN_P2_TUNE else "0"),"WBD_W3_WIN_P2_GRADE="+("1" if WIN_P2_GRADE else "0"),"WBD_W3_DOWNLINK_HEADROOM="+("1" if DOWNLINK_HEADROOM else "0"),"WBD_W3_DIRECTION_BOUNDARY="+("1" if DIRECTION_BOUNDARY else "0"),"WBD_W3_DIRECTION_PLACEMENT="+("1" if DIRECTION_PLACEMENT else "0"),"WBD_W3_UDP_UP="+("1" if UDP_UP else "0"),"WBD_W3_ARCH_TRIAL="+WIN_ARCH,"WBD_W3_ARCH_TRACE="+("1" if WIN_ARCH_TRACE else "0"),"WBD_W3_ARCH_UP_PROBE="+("1" if WIN_ARCH_UP_PROBE else "0"),"WBD_W3_STRESS_UDP_PPS="+os.environ.get("WBD_W3_STRESS_UDP_PPS","625"),"WBD_W3_STRESS_UDP_SIZE="+os.environ.get("WBD_W3_STRESS_UDP_SIZE","1000"),"WBD_W3_DUPLEX_PROFILE="+("1" if DUPLEX_PROFILE else "0"),"WBD_W3_PROFILE_SCREEN="+PROFILE_SCREEN,"WBD_W3_SAT_DIRECTION="+SAT_DIRECTION,"WBD_W3_TURN_REPEAT="+("1" if TURN_REPEAT else "0"),"WBD_W3_TCP50="+("1" if TCP50 else "0"),"WBD_W3_HOST="+physical,"python3",h.wpath(root/"tools/m0_w2_direct_batch.py"),"guest"],stdout=log,stderr=subprocess.STDOUT)
    rows=[]
    try:
        until=time.monotonic()+75
        while "H2442_SERVER_CONTROL_READY" not in (out/"server-control.log").read_text(errors="replace"):
            if guest.poll() is not None or time.monotonic()>until:raise RuntimeError("guest setup failed")
            time.sleep(.2)
        for i,arm in enumerate(order):
            d=out/("case-"+str(i));d.mkdir();row={"arm":arm,"scene":SCENE,"mode":MODE,"status":"INCOMPLETE","rotation_required":rotations[i],"dns_required":not(FOLLOW and MODE in ("fixed","game2off","auto","game4off","game4fixed"))}
            if (W1Q_FEEDBACK_AB or GE0_JITTER_CONTROL) and i==1:
                assert rows[0]["status"]=="MEASURED_EXACT" and rows[0]["stop"] and rows[0]["server"]["stop"]
                assert rows[0]["route_cleanup"] and all(r.get("absent") for r in rows[0]["route_cleanup"])
                assert rows[0]["arm"]==order[0] and arm==order[1]
                assert not path_cmd("snapshot")["qdiscs"],"first arm owned netem still present before the second"
                row["previous_arm_owned_stop_before_next"]=rows[0]["arm"]
                if W1Q_FEEDBACK_AB and not W1Q_FEEDBACK_REVERSE:row["baseline_owned_stop_before_candidate"]=True
            if ROUTED_L4:row.update(windows_arch="npcap-dual-worker" if SPLICE26_BBR else "w1q",server_carrier="raw" if SPLICE26_BBR else "l4-copy",scope="same Windows runner to routed WSL2 server; post-READY; nominal +400ms")
            if PLATFORM_AB:row["platform_arm"]="A";row["client_platform"]="Windows WinXDP"
            route4_keys=[];route4_ambiguities=[]
            p=None;f=None;sampler=None;cpu100_sampler=None;netem_observer=None;leaf_observer=None;leaf_ready=False;witness_clock=None;udp_children=[];udp_app=None;event=threading.Event();owned=[];isolated=[];held=None;started=False;shape_attempted=False
            if SATURATE:row.update(dns_required=False,direction=case_direction(i),seconds=SECONDS,streams=1,rate_mbps=STRESS_TCP_MBPS if ROTATION_STRESS else 0,added_rtt_ms=400,loss_pct=WEAK_LOSS,jitter_ms=WEAK_JITTER,damage_profile=(f"GE-paretonormal-{WEAK_JITTER}ms-correlated" if INTERNET_DAMAGE else ("platform-GE" if PLATFORM_AB and WEAK_MATRIX else ("IID-normal-20ms" if WEAK_MATRIX else "zero-loss"))))
            if GE0_JITTER_CONTROL:row.update(jitter_ms=(20,0)[i],ge0_delay_arm=("jitter20","constant")[i])
            if STOCK80_TCP300 or UP_PROBE300:row["rate_mbps"]=STOCK80_MBPS
            if SHORT_GE0:row["rate_mbps"]=CALIBRATION_MBPS
            if GE0_ROUTE_TAPS and not WITNESS80:row.update(jitter_ms=20 if GE0_ROUTE4_PRESSURE else 0,damage_profile="GE0_400MS_JITTER20" if GE0_ROUTE4_PRESSURE else "GE0_CONSTANT_400MS")
            if UP100_TCP300:row.update(rate_mbps=UP100_MBPS,jitter_ms=20,
                damage_profile="GE20-paretonormal-20ms-correlated" if WEAK_MATRIX else "GE0-paretonormal-20ms-correlated")
            if DIRECTION_BOUNDARY:row["added_rtt_ms"]=DIRECTION_CASES[i][1]
            if WIN_ARCH_JOINT:row["server_carrier"]="l4" if JOINT_XSK[i] else "raw"
            if WIN_ARCH_JOINT_CREDIT:row["server_xsk_credit"]=JOINT_CREDIT[i]
            if UDP_UP or ROUTED_L4_UDP:row.update(seconds=UDP_SECONDS,rate_mbps=400,protocol="udp-"+row["direction"],payload_size=UDP_SIZE)
            if ROUTED_IID:row.update(seconds=iid.SECONDS,rate_mbps=IID_OFFER/1e6,protocol="udp-up",
                payload_mix=dict(zip(iid.SIZES,(1,99))),added_rtt_ms=2*iid.DELAY_MS,loss_pct=ROUTED_IID,jitter_ms=0,
                damage_profile="IID_RANDOM_NO_CORRELATION",scope="same Win runner, native W1Q uplink to routed WSL Linux L4 COPY")
            if ROUTED_L4_MIXED:row.update(seconds=30,protocol="tcp+udp-"+row["direction"],udp_seconds=20,udp_target_mbps=25)
            delays=dict(zip(("eth0","ifbwlm0"),PLACEMENT_DELAYS[i] if DIRECTION_PLACEMENT else (200,200)))
            if DIRECTION_PLACEMENT:row["shape_delays_ms"]=delays
            unshaped=DIRECTION_BOUNDARY and row["added_rtt_ms"]==0
            try:
                h.control("server","/start",{"case":i});started=True
                idx=h.pin_underlay(d,owned)
                if not ROUTED_L4:
                    h.ps(f"New-NetRoute -DestinationPrefix '{DIRECT}/32' -InterfaceIndex {idx} -NextHop '{peer}' -RouteMetric 500 -PolicyStore ActiveStore | Out-Null")
                    owned.append((DIRECT+"/32",idx,peer))
                if arm!="P":
                    base=root/"carrier-ab"/arm;identity=h.read(base/"identity.json");row["identity"]=identity
                    if WIN_READY:
                        assert identity["source_sha"]==(os.environ.get("EXPECTED_CANDIDATE_WIN_SHA",os.environ["GITHUB_SHA"]) if arm=="C" else os.environ["EXPECTED_PRODUCT_SHA"])
                        row["windows_variant"]="candidate" if arm=="C" else "baseline"
                    if GE0_JITTER_CONTROL:
                        assert arm=="B" and identity["source_sha"]==os.environ["EXPECTED_PRODUCT_SHA"] and identity["lab"] is False
                        if i==1:assert identity==rows[0]["identity"]
                    if W1Q_FEEDBACK_AB:
                        assert arm in ("B","C")
                        want=os.environ["EXPECTED_W1Q_FEEDBACK_CANDIDATE_SHA"] if arm=="C" else os.environ["EXPECTED_PRODUCT_SHA"]
                        assert identity["source_sha"]==want and identity["lab"] is False
                        row["windows_variant"]="candidate" if arm=="C" else "baseline"
                    for file,key in (("wbd-client-embedded.exe","exe"),("wbd_engine.dll","dll")):
                        assert hashlib.sha256((base/file).read_bytes()).hexdigest()==identity[key]
                        shutil.copyfile(base/file,h.BIN/file)
                    route=d/"route-key.hex";route.write_text(hashlib.sha256(("H2442-TEST-ONLY/"+os.environ["GITHUB_RUN_ID"]+"/"+os.environ["GITHUB_SHA"]).encode()).hexdigest()+"\n")
                    cn=d/"cn.txt";cn.write_text(DIRECT+"/32\n");domains=d/"cn-domains.txt";domains.write_text("cn\n")
                    env=os.environ.copy();env["WBD_PLAN029_NATIVE_V3_TRIAL"]="1";env["WBD_PLAN029_CN_RULES_FILE"]=str(domains)
                    if UP_PROBE300:
                        env["WBD_M0_ROUTE4_WIN_UP_RETRY_BIN"]=str(private/"win.retry.bin")
                    if HELD_HEAD:
                        for key in ("WBD_M0_ROUTE4_HOST","WBD_M0_ROUTE4_BIN","WBD_M0_ROUTE4_WINDOW",
                                    "WBD_M0_ROUTE4_WINDOW_ID","WBD_M0_ROUTE4_WITNESS80"):
                            env.pop(key,None)
                        if not DOWN_ACK_CAL:
                            env["WBD_M0_ROUTE4_POST_HEAD_ONLY"]="1"
                            env.pop("WBD_M0_ROUTE4_POST_HEAD_MULTI",None)
                            if HELD_MULTI:env["WBD_M0_ROUTE4_POST_HEAD_MULTI"]="1"
                            env["WBD_M0_ROUTE4_POST_BIN"]=str(private/"win.bin")
                        else:
                            for key in ("WBD_M0_ROUTE4_POST_HEAD_ONLY","WBD_M0_ROUTE4_POST_HEAD_MULTI","WBD_M0_ROUTE4_POST_BIN","WBD_M0_DOWN_APP_GAP_EVENT"):
                                env.pop(key,None)
                        if app_gap_event is not None:env["WBD_M0_DOWN_APP_GAP_EVENT"]=app_gap_event.name
                        if DOWN_ACK_MODE:
                            env["WBD_M0_ROUTE4_WIN_ACK_MODE"]="ordinary-submit" if DOWN_ACK_SUBMIT_CAL else "ordinary" if DOWN_ACK_CAL else "below"
                            env["WBD_M0_ROUTE4_WIN_ACK_BIN"]=str(private/"win.acktx.bin")
                    elif GE0_ROUTE4:
                        env["WBD_M0_ROUTE4_HOST"]=physical
                        env["WBD_M0_ROUTE4_FIXED"]="1" if GE0_ROUTE4_FIXED else "0"
                        if GE0_ROUTE4_PRESSURE:env["WBD_M0_ROUTE4_BIN"]=str(d/"route4-endpoint.bin")
                        if WITNESS_POST:env["WBD_M0_ROUTE4_POST_BIN"]=str(d/"route4-post.bin")
                        if WITNESS80:env["WBD_M0_ROUTE4_WITNESS80"]="1"
                        if WITNESS_LONG:
                            env["WBD_M0_ROUTE4_WINDOW"]=str(d/"route4-capture-plan.txt")
                            env["WBD_M0_ROUTE4_WINDOW_ID"]=WITNESS_TOKEN
                    if INNER_STALL:
                        assert identity["source_sha"]==os.environ["EXPECTED_PRODUCT_SHA"]
                        env["WBD_M0_INNER_STALL_TRACE"]="1"
                    if INNER_HEAD_UP:
                        assert identity["source_sha"]==os.environ["EXPECTED_PRODUCT_SHA"]
                        env["WBD_M0_INNER_HEAD_UP"]="1"
                    if DOWN_HEAD_TCP300:
                        assert identity["source_sha"]==os.environ["EXPECTED_PRODUCT_SHA"]
                        env.pop("WBD_M0_DOWN_HEAD_PORT",None)
                        if DOWN_HEAD_ON:env["WBD_M0_DOWN_HEAD_PORT"]=str(DOWN_HEAD_PORT)
                    if os.environ.get("WBD_W2_REAL_IP_SMOKE")=="1":
                        env.pop("WBD_PLAN029_NATIVE_V3_TRIAL",None);env.pop("WBD_PLAN029_CN_RULES_FILE",None)
                    if SPLICE26_BBR:
                        for key in ("WBD_M0_ARCH_WIN","WBD_FEC_MAX_PIPELINE","WBD_PLAN029_NATIVE_V3_TRIAL","WBD_PLAN029_CN_RULES_FILE"):
                            env.pop(key,None)
                    elif ROUTED_L4:
                        env["WBD_M0_ARCH_WIN"]="w1q"
                        if MODE=="fixed":env["WBD_FEC_MAX_PIPELINE"]="2"
                    if WIN_ARCH:
                        row["arch_trial"]=WIN_ARCH if arm=="C" else (WIN_ARCH_BASE or "baseline")
                        row["arch_same_binary"]=WIN_ARCH_SAME
                        row["arch_trace"]=WIN_ARCH_TRACE
                        if arm=="C":env["WBD_M0_ARCH_WIN"]=WIN_ARCH
                        elif WIN_ARCH_BASE:env["WBD_M0_ARCH_WIN"]=WIN_ARCH_BASE
                        else:env.pop("WBD_M0_ARCH_WIN",None)
                        if WIN_ARCH_TRACE:env["WBD_M0_ARCH_UDP_TRACE"]="1"
                        if MODE=="fixed":env["WBD_FEC_MAX_PIPELINE"]="2";row["pipeline_depth"]=2
                    if WIN_P2:
                        row["pipeline_depth"]=2 if WIN_P2_TUNE or arm=="C" else 0
                        env["WBD_FEC_MAX_PIPELINE"]=str(row["pipeline_depth"])
                    env.pop("WBD_M0_ACK_PROBE",None);env.pop("WBD_M0_TRACE_RETRANS",None)
                    if WEAK_MATRIX or ROUTED_NORMAL_TCP300_GE0:
                        env.pop("WBD_M0_NATIVE_PACE_MBPS",None);env.pop("WBD_M0_NATIVE_PACE80",None)
                    if os.environ.get("WBD_W3_PACE_CEILING"):
                        env.pop("WBD_M0_NATIVE_PACE_MBPS",None);env.pop("WBD_M0_NATIVE_PACE80",None)
                        if arm=="C":env["WBD_M0_NATIVE_PACE_MBPS"]=os.environ["WBD_W3_PACE_CEILING"]
                        row["requested_native_pace_mbps"]=int(env.get("WBD_M0_NATIVE_PACE_MBPS","0"))
                    if SATURATE and not SPLICE26_BBR:
                        env["WBD_M0_ACK_PROBE"]="2"
                        if SAT_CLEAN:env["WBD_M0_ACK_PROBE_PORT"]=str(PORT)
                    if PROFILE_SCREEN:
                        row["profile_screen"]=PROFILE_SCREEN
                        env.pop("WBD_M0_NATIVE_PACE_QUANTUM8",None)
                        if arm=="C" and PROFILE_SCREEN=="quantum8" and row["direction"]=="up":env["WBD_M0_NATIVE_PACE_QUANTUM8"]="1"
                        if arm=="C" and PROFILE_SCREEN=="ack4":env["WBD_M0_ACK_PROBE"]="4"
                        row["requested_client_quantum8"]=env.get("WBD_M0_NATIVE_PACE_QUANTUM8")=="1"
                        row["requested_client_ack_probe"]=env.get("WBD_M0_ACK_PROBE")
                        row["requested_server_quantum8"]=arm=="C" and PROFILE_SCREEN=="quantum8" and row["direction"]=="down"
                    args=[str(h.BIN/"wbd-client-embedded.exe"),"--native-v4-product","--control-stdin","--server-ip",peer,"--server-port","443","--source-port",str(41031+(32 if FOLLOW else 2)*i),"--server-name","wbd-h2228.example.test","--route-key-hex-file",str(route),"--tls-ca-pem",str(h.SERVER/"cert.pem"),"--username","bench","--password","H2442-ONLY","--tunnel-id","102030405060708090a0b0c0d0e0f001","--installation-id","445566778899aabbccddeeff00112233","--lease4",LEASE+"/32","--adapter","WBDH2442","--state-path",str(d/"owned-wal.json"),"--mtu","1460","--lanes","1","--fec-mode","off","--fec-parity","0","--fec.mode","off","--fec.profile","light","--route-mode","bypass-lan-cn","--china-ip-file",str(cn),"--dns4",DNS,"--outer-repair",OUTER_MTU_REPAIR]
                    if WIN_ARCH_CIPHER:
                        row["record_cipher"]="aes-128-gcm" if arm=="C" else "chacha20-poly1305"
                        args+=["--record-cipher",row["record_cipher"]]
                    if os.environ.get("WBD_W2_REAL_IP_SMOKE")=="1":
                        if SCENE=="dns" or MODE:
                            # Request domain split ALONE, intentionally conflicting IP mode.
                            args[args.index("--route-mode")+1]="all"
                            args+=["--cn-domain-direct=true","--cn-rules-file",str(domains.resolve()),"--dns.direct",DIRECT]
                        else:args+=["--split-enable=true"]
                    if SPLICE26_BBR:args[args.index("--route-mode")+1]="all"
                    if MODE:
                        lanes=2 if MODE.startswith("game2") else 4 if MODE.startswith("game4") else 1
                        fec="auto" if MODE=="auto" else "fixed" if MODE.endswith("fixed") else "off"
                        args[args.index("--lanes")+1]=str(lanes)
                        args[args.index("--fec.mode")+1]=fec
                        args[args.index("--fec.profile")+1]="maximum" if fec=="fixed" else "strong"
                        if WIN_P2_GRADE:
                            row["fixed_grade"]=5 if arm=="C" else 6
                            args[args.index("--fec.profile")+1]="strong" if arm=="C" else "maximum"
                        if MODE=="fixed":
                            args[args.index("--fec-mode")+1]="fixed"
                            args[args.index("--fec-parity")+1]="4"
                    if SCENE=="lifecycle" or MODE:
                        args+=["--rotate-min","30s" if rotations[i] else "0s","--rotate-max","30s" if rotations[i] else "0s"]
                    oldphysical=h.route_for(TUNNEL)
                    if SATURATE and SAT_CLEAN and not ROUTED_L4_POSTREADY_ISOLATION:
                        # Install the same four fixture-owned physical routes BEFORE
                        # Wintun READY; avoid admitting hosted-runner connections
                        # during the cold interval. Only the test destination is
                        # subsequently pinned to the actual product TUN interface.
                        for prefix in ("0.0.0.0/2","64.0.0.0/2","128.0.0.0/2","192.0.0.0/2"):
                            h.add_fixture_route(prefix,int(oldphysical["InterfaceIndex"]),oldphysical["NextHop"],isolated)
                    if ROUTED_IID:
                        shape_attempted=True
                        row["iid_capacity_ready"]=iid_router("cap",physical)
                        row["iid_times"]={"launch":time.monotonic()}
                    f=(d/"client.log").open("w");p=subprocess.Popen(args,stdin=subprocess.PIPE,stdout=f,stderr=subprocess.STDOUT,text=True,cwd=h.BIN,env=env)
                    sampler=threading.Thread(target=h.sample_windows_original_process,args=(p,d/"windows-cpu.jsonl",event),daemon=True);sampler.start()
                    limit=time.monotonic()+55
                    while "WBD_WINDOWS_CLIENT_READY" not in (d/"client.log").read_text(errors="replace"):
                        rc=p.poll()
                        if rc is not None or time.monotonic()>limit:
                            if ROUTED_L4:
                                row["routed_ready_failure"]=routed_l4_ready_failure(h,d,peer,rc)
                                print("WBD_ROUTED_L4_READY_FAILURE "+json.dumps(row["routed_ready_failure"]),flush=True)
                            raise RuntimeError("product READY absent")
                        time.sleep(.2)
                    if ROUTED_IID:row["iid_times"]["ready"]=time.monotonic()
                    if LINUX_FULL_HEAD or GE0_JITTER_CONTROL or UP100_TCP300 or GE0_ROUTE_TAPS:
                        routed_l4_underlay_stable(d,peer,idx,os.environ["WBD_W3_ROUTED_GATEWAY"])
                    else:
                        h.check_underlay(d,idx)
                        if ROUTED_L4:
                            underlay=h.route_for(peer)
                            assert underlay["NextHop"]==os.environ["WBD_W3_ROUTED_GATEWAY"],underlay
                    if SATURATE and SAT_CLEAN:
                        import ipaddress
                        routes=json.loads(h.ps("ConvertTo-Json -InputObject @(Get-NetRoute -AddressFamily IPv4 -InterfaceAlias WBDH2442 -PolicyStore ActiveStore | Select-Object InterfaceIndex,DestinationPrefix,NextHop,RouteMetric) -Compress"))
                        matching=[r for r in routes if ipaddress.ip_address(TUNNEL) in ipaddress.ip_network(r["DestinationPrefix"])]
                        tun=max(matching,key=lambda r:(ipaddress.ip_network(r["DestinationPrefix"]).prefixlen,-int(r["RouteMetric"])))
                        if tun["DestinationPrefix"]!=TUNNEL+"/32":h.add_fixture_route(TUNNEL+"/32",int(tun["InterfaceIndex"]),tun["NextHop"],isolated)
                        if ROUTED_L4_POSTREADY_ISOLATION:
                            for prefix in ("0.0.0.0/2","64.0.0.0/2","128.0.0.0/2","192.0.0.0/2"):
                                h.add_fixture_route(prefix,int(oldphysical["InterfaceIndex"]),oldphysical["NextHop"],isolated)
                        checks={host:h.route_for(host) for host in (TUNNEL,"8.8.8.8")}
                        save(d/"isolated-route-check.json",checks)
                        assert checks[TUNNEL]["InterfaceAlias"]=="WBDH2442" and checks["8.8.8.8"]["InterfaceIndex"]==oldphysical["InterfaceIndex"]
                        local=LEASE
                    else:
                        h.isolate_background(d,oldphysical,isolated)
                        tun=h.route_for(TUNNEL)
                        h.add_fixture_route(DIRECT+"/32",int(tun["InterfaceIndex"]),tun["NextHop"],isolated)
                        local=LEASE;assert h.route_for(DIRECT)["InterfaceAlias"]=="WBDH2442"
                else:
                    local=physical;assert h.route_for(DIRECT)["InterfaceIndex"]==idx
                row["route"]=h.route_for(TUNNEL if SATURATE else DIRECT);row["app_source"]=local
                row["interface"]=h.ps("Get-NetIPInterface -AddressFamily IPv4 -InterfaceIndex "+str(row["route"]["InterfaceIndex"])+" | Select-Object InterfaceAlias,NlMtu,InterfaceMetric | ConvertTo-Json -Compress")
                if SATURATE:assert h.route_for(TUNNEL)["InterfaceAlias"]=="WBDH2442"
                if SPLICE26_BBR:
                    win_log=(d/"client.log").read_text(errors="replace")
                    [tx]=re.findall(r"WBD_WINDOWS_RUST_NATIVE_WORKER_TID role=TX tid=([1-9]\d*)",win_log)
                    [rx]=re.findall(r"WBD_WINDOWS_RUST_NATIVE_WORKER_TID role=RX tid=([1-9]\d*)",win_log)
                    assert tx!=rx and "WBD_WINDOWS_FEC2_INSTALLED mode=fec-fixed profile=6 revision=1 applied=1" in win_log
                    server_log=f"/tmp/h2442-{os.environ['GITHUB_RUN_ID']}/out/case-{i}/server.log"
                    h.wsl("grep","-F","WBD_TCP_SPLICE_READY tun=wbds0 port=46180 cc=bbr",server_log)
                    h.wsl("grep","-E",r"V4_PUBLIC_MIXED_NORMAL_READY role=server port=443 .* client_port=41031 active_normal=1 active_game_groups=0 detached_flows=1 protected_TLS=1 Rust_M4=1",server_log)
                    h.wsl("grep","-E",r"WBD_LINUX_RAW_RX_RCVBUF .*scope=OWNED_(PACKET_RX_SOCKET_L3|RAW_RX_SOCKET)",server_log)
                    row["legacy_io_before_load"]={"npcap_dual_worker":True,"linux_raw":True,"windows_fixed6":True,"bbr_listener":True}
                    print("WBD_SPLICE26_REAL_NPCAP_RAW_FIXED6_AND_BBR_LISTENER",flush=True)
                elif ROUTED_L4 or WIN_ARCH_JOINT_CLEAN_UP:
                    marker="WBD_M0_ARCH_L4 active=1 tx_only=1 actual_zerocopy=0 slots=256"
                    server_log=f"/tmp/h2442-{os.environ['GITHUB_RUN_ID']}/out/case-{i}/server.log"
                    row["l4_before_load"]=h.wsl("grep","-F",marker,server_log).strip()
                if ROUTED_L4:
                    if ROUTED_IID_FEC6:
                        assert int(json.loads(row["interface"])["NlMtu"])>=iid.SIZES[1]+28,"Fixed6 TUN cannot carry the matched IPv4 UDP template"
                    if ROUTED_IID or ROUTED_L4_UDP or ROUTED_L4_MIXED:
                        assert row["app_source"]==LEASE and row["l4_before_load"]
                        udp_app=start_routed_udp_apps(h,root,d,udp_children,mixed=ROUTED_L4_MIXED)
                        row["udp_locator"]={"token":udp_app[1],"client":[LEASE,udp_app[2]],"origin":[TUNNEL,UDP_LOAD_PORT]}
                    shape_attempted=True
                    shape_action="shape-ge0-long" if ROUTED_NORMAL_TCP300_GE0 else "shape-ge0" if ROUTED_L4_OFF_GE0 else f"shape-ge{WEAK_LOSS}" if ROUTED_L4_MIXED_LOW_GE else "shape"
                    if (GE0_ROUTE_TAPS and not GE0_ROUTE4_PRESSURE) or (GE0_JITTER_CONTROL and row["ge0_delay_arm"]=="constant"):shape_action="shape-ge0"
                    row["netem_before"]=iid_router("damage",str(ROUTED_IID)) if ROUTED_IID else path_cmd(shape_action,physical)
                    if ROUTED_NORMAL_TCP300:
                        time.sleep(.5)
                        stable=path_cmd("snapshot")
                        assert set(stable["qdiscs"])==set(row["netem_before"]["qdiscs"])=={"eth0","l4router0"}
                        for dev,q in stable["qdiscs"].items():
                            before=row["netem_before"]["qdiscs"][dev]
                            assert q["handle"]==before["handle"] and q["options"]==before["options"]
                        row["long_qdisc_stable_before_tcp"]=stable
                    if SHORT_GE0 and not (WITNESS_POST or HELD_HEAD):
                        module="m0_route4_afpacket_tap.py" if WITNESS_AFLOAD else "m0_route4_native_tap.py" if GE0_ROUTE4_PRESSURE else "m0_w3_route_taps.py" if GE0_ROUTE_TAPS else "m0_w3_leaf_calibration.py"
                        argument=physical if GE0_ROUTE_TAPS else row["ge0_delay_arm"]
                        leaf_report=d/("route-taps.jsonl" if GE0_ROUTE_TAPS else "leaf-calibration.jsonl")
                        import contextlib
                        err_ctx=(d/"route-taps.stderr").open("wb") if WITNESS_AFLOAD else contextlib.nullcontext(subprocess.DEVNULL)
                        with leaf_report.open("wb") as recept, err_ctx as leaf_stderr:
                            leaf_observer=subprocess.Popen(["wsl.exe","-d","Ubuntu","-u","root","--exec","python3",
                                h.wpath(root/"tools"/module),argument]+([h.wpath(d/"route4-router.bin")]+([] if WITNESS_AFLOAD else ["witness52-retire"] if WITNESS_RETIRE_TWO else ["witness52-tail"] if WITNESS_TAIL else ["witness180"] if WITNESS_LONG else ["witness80"] if WITNESS80 else []) if GE0_ROUTE4_PRESSURE else ["route4-fixed" if GE0_ROUTE4_FIXED else "route4"] if GE0_ROUTE4 else []),
                                stdin=subprocess.PIPE,stdout=recept,stderr=leaf_stderr)
                        end=time.monotonic()+12
                        while time.monotonic()<end:
                            lines=leaf_report.read_text().splitlines()
                            if lines and leaf_report.read_text().endswith("\n"):
                                leaf_ready=json.loads(lines[0]).get("status")=="READY"
                                break
                            if leaf_observer.poll() is not None:break
                            time.sleep(.1)
                        if not leaf_ready:raise RuntimeError("stock WSL netem metrology not ready")
                    if WITNESS_POST or WITNESS_TAIL or WITNESS_AFLOAD:
                        from m0_route4_fixture import WslClock
                        witness_clock=WslClock(h.wpath(root/"tools/m0_route4_fixture.py"))
                    if (ROUTED_NORMAL_TCP300 and not SHORT_GE0) or ROUTED_L4_GAP_DIAG or ROUTED_L4_UDP or ROUTED_L4_MIXED:
                        row["routed_counter_clock"]={"windows_wall_unix":time.time(),"windows_monotonic_s":time.monotonic()}
                        args=["wsl.exe","-d","Ubuntu","-u","root","--exec","python3",
                            h.wpath(root/"tools/m0_w2_direct_batch.py"),"observe-routed-l4",str(row["seconds"]+80)]
                        if ROUTED_L4_UDP_DOWN_CPU:
                            owner=row["server_cpu_before"]=h.control("server","/cpu")
                            args.extend([str(owner["pid"]),str(owner["start_ticks"])])
                        if CPU100_PAIRED:
                            from m0_w3_cpu100_fixture import guest_clock_sample,windows_cpu_samples
                            if DOWN_HEAD_TCP300:windows_wall=down_wall_anchor()
                            owner,clock=guest_clock_sample(h.control)
                            if DOWN_HEAD_TCP300:row["down_anchors"]=[[windows_wall,owner["trace_guest_wall_anchor"],clock]]
                            row["cpu100_clock_offsets"]=[clock]
                            row["server_cpu_before"]=owner
                            args.extend(["cpu100",str(owner["pid"]),str(owner["start_ticks"]),
                                         *map(str,owner["cpu100_origin"])])
                            cpu100_sampler=threading.Thread(target=windows_cpu_samples,
                                args=(p,d/"cpu100-host-1hz.jsonl",event,windows_host_cpu),daemon=True)
                            cpu100_sampler.start()
                        with (d/"routed-netem-1hz.jsonl").open("wb") as counter_log:
                            netem_observer=subprocess.Popen(args,stdin=subprocess.PIPE,stdout=counter_log)
                elif SATURATE:
                    shape_attempted=True
                    row["shape"]={"delay_ms":0,"loss_pct":0} if unshaped else h.guest_shape(d/"netem",200)
                    if SAT_CLEAN and not unshaped:
                        # Test network delay storage, NOT any product queue. At
                        # 200ms this holds 1.31M packets/s per direction before
                        # queue overflow; verify actual kernel configuration.
                        for dev,handle in (("eth0","20:"),("ifbwlm0","10:")):
                            delay=["200ms",str(WEAK_JITTER)+"ms","distribution","normal"] if WEAK_MATRIX else [str(delays[dev])+"ms"]
                            loss_terms=[str(WEAK_LOSS)+"%"]
                            if INTERNET_DAMAGE and WEAK_MATRIX:
                                # Same H2664 ARM stationary GE loss and delay law.
                                # r=25%, mean bad-state run four packets.
                                prob=25*(WEAK_LOSS-0.1)/(90-WEAK_LOSS)
                                delay=["200ms",str(WEAK_JITTER)+"ms","50%","distribution","paretonormal"]
                                loss_terms=["gemodel",f"{prob:.8f}%","25%","90%","0.1%"]
                                row["shape_requested"]={"delay":delay,"loss":loss_terms,"limit":SAT_NETEM_LIMIT}
                            elif PLATFORM_AB and WEAK_MATRIX:
                                delay=["200ms","20ms","50%","distribution","paretonormal"]
                                prob=25*(WEAK_LOSS-0.1)/(90-WEAK_LOSS)
                                loss_terms=["gemodel",f"{prob:.8f}%","25%","90%","0.1%"]
                            h.wsl("tc","qdisc","change","dev",dev,"root","handle",handle,"netem","delay",*delay,"loss",*loss_terms,"limit",str(SAT_NETEM_LIMIT))
                        if WEAK_MATRIX:
                            row["shape_readback"]={dev:h.wsl("tc","-s","qdisc","show","dev",dev) for dev in ("eth0","ifbwlm0")}
                            assert all("200ms" in v and f"{WEAK_JITTER}ms" in v and ("gemodel" in v if (PLATFORM_AB or INTERNET_DAMAGE) else f"loss {WEAK_LOSS}%" in v) and "limit "+str(SAT_NETEM_LIMIT) in v for v in row["shape_readback"].values()),row["shape_readback"]
                    row["netem_before"]=h.snapshot()
                    if unshaped:
                        before=row["netem_before"]
                        assert "ifbwlm0" not in before["links"] and not any(q["kind"]=="netem" for q in before["qdiscs"].values()),before
                    elif SAT_CLEAN:
                        actual=[q for q in row["netem_before"]["qdiscs"].values() if q.get("kind")=="netem" and q.get("dev") in ("eth0","ifbwlm0")]
                        assert len(actual)==2 and all(q["options"]["limit"]==SAT_NETEM_LIMIT and abs(q["options"]["delay"]["delay"]-delays[q["dev"]]/1000)<.000001 and abs(q["options"]["delay"].get("jitter",0)-WEAK_JITTER/1000)<.000001 for q in actual),actual
                if SATURATE and not ROUTED_L4_UDP_DOWN_CPU and "server_cpu_before" not in row:
                    row["server_cpu_before"]=h.control("server","/cpu")
                if WIN_ARCH_CAPACITY:
                    row["guest_capacity_before"]=h.wsl("sh","-c","cat /proc/stat; echo CPU_PSI; if test -r /proc/pressure/cpu; then cat /proc/pressure/cpu; fi; echo CPU_QUOTA; if test -r /sys/fs/cgroup/cpu.max; then cat /sys/fs/cgroup/cpu.max /sys/fs/cgroup/cpu.stat; fi")
                    row["host_capacity_before"]=windows_host_cpu()
                row["start"]=time.monotonic();appcpu=time.process_time()
                if ROUTED_L4_MIXED:
                    gate,_,_,windows,linux,wl,ln=udp_app
                    if ROUTED_L4_MIXED_GE_FIRST:row["mixed_ge_release_windows_unix"]=time.time()
                    # Private legacy app handshake; applied loss comes from the verified qdiscs above.
                    with gate.open("x",encoding="ascii") as go:go.write("GE20_APPLIED\n")
                    if ROUTED_L4_MIXED_UP:
                        row["mixed_app_completion_budget_s"]=65
                        exited=wait_routed_mixed_up(windows,linux,row["start"]+row["mixed_app_completion_budget_s"])
                    else:
                        exited=windows.wait(timeout=100)==0 and linux.wait(timeout=8)==0
                    if not exited:raise RuntimeError("routed Normal mixed application exit failed")
                    wins,origin=read_normal_mixed(wl),read_normal_mixed(ln)
                    row["mixed_apps"]={"windows":wins,"linux":origin}
                    row["business"]={"long":summarize([wins["bulk"]],30)}
                    row["peer_drain"]={"receipt_present":True,"source":"both_actual_mixed_process_exits"}
                elif ROUTED_IID:
                    gate,_,_,windows,linux,wl,ln=udp_app
                    with gate.open("x",encoding="ascii") as go:go.write("IID_APPLIED\n")
                    if windows.wait(timeout=iid.SECONDS+10)!=0:raise RuntimeError("IID UDP sender exit failed")
                    row["business"]={"iid_udp":json.loads(wl.read_text().splitlines()[-1])}
                    assert row["business"]["iid_udp"]["target_bps"]==IID_OFFER
                    # Leave the actual feedback path open for the final flight.
                    # The origin retains its independent 12s app receive tail.
                    time.sleep(2)
                elif ROUTED_L4_UDP:
                    gate,_,_,windows,linux,wl,ln=udp_app
                    with gate.open("x",encoding="ascii") as go:go.write("GE20_APPLIED\n")
                    if ROUTED_L4_UDP_DOWN:
                        # Both real apps share a bounded window including the
                        # full Windows receive tail (60s send + 12s tail).
                        deadline=row["start"]+90
                        if ROUTED_L4_UDP_DOWN_PERF:
                            owner=row["server_cpu_before"]
                            time.sleep(max(0,row["start"]+15-time.monotonic()))
                            if linux.poll() is None:
                                try:
                                    row["udp_tx_perf"]=json.loads(h.wsl("python3",h.wpath(root/"tools/m0_w2_direct_batch.py"),
                                        "record-routed-tx-perf",perf_preflight["path"],perf_preflight["sha256"],
                                        str(owner["pid"]),str(owner["start_ticks"]),server_log,timeout=16))
                                except (RuntimeError,subprocess.TimeoutExpired,ValueError):
                                    row["udp_tx_perf"]={"status":"NOT_USABLE_OWNED_TX_PROFILE_HELPER"}
                            else:row["udp_tx_perf"]={"status":"NOT_RUN_SENDER_ENDED"}
                        exited=all(child.wait(timeout=max(0,deadline-time.monotonic()))==0 for child in (linux,windows))
                        key,tx_log,rx_log="udp_down",ln,wl
                    else:
                        exited=windows.wait(timeout=74)==0 and linux.wait(timeout=19)==0
                        key,tx_log,rx_log="udp_up",wl,ln
                    if not exited:raise RuntimeError("routed Normal UDP application exit failed")
                    row["business"]={key:json.loads(tx_log.read_text().splitlines()[-1])}
                    if ROUTED_L4_UDP_DOWN_PERF:
                        row["udp_tx_perf"]=routed_tx_perf_window(row["udp_tx_perf"],row["business"][key])
                    row["udp_receiver"]=json.loads(rx_log.read_text().splitlines()[-1])
                    row["peer_drain"]={"receipt_present":True,"source":"both_actual_UDP_process_exits"}
                elif UDP_UP:
                    row["business"]={"udp_up":udp_up_send(TUNNEL,local) if row["direction"]=="up" else udp_down_receive(TUNNEL,local)}
                    row["peer_drain"]=h.control("server","/drain")
                    assert row["peer_drain"]["receipt_present"],row["peer_drain"]
                elif ROTATION_STRESS:
                    row["business"]={}
                    with cf.ThreadPoolExecutor(2) as pool:
                        if WIN_ARCH_UP_PROBE:
                            assert row["direction"] in ("up","down") and not STRESS_ROTATE
                            # Same ordinary UDP flow throughout: idle, actual
                            # upload, and post-load if the TCP drain finishes.
                            udp=pool.submit(stress_udp_client,TUNNEL,local,UPORT,SECONDS+40)
                            time.sleep(10)
                            tasks={"long":pool.submit(long_flow,TUNNEL,local,STRESS_TCP_MBPS,row["direction"],1),"udp":udp}
                        else:
                            tasks={"long":pool.submit(long_flow,TUNNEL,local,STRESS_TCP_MBPS,row["direction"],1),
                                   "udp":pool.submit(stress_udp_client,TUNNEL,local,UPORT,SECONDS)}
                        for future in cf.as_completed(tasks.values()):
                            key=next(k for k,v in tasks.items() if v is future)
                            try:row["business"][key]=future.result()
                            except Exception as e:row.setdefault("task_error",{})[key]=repr(e)
                            save(d/"partial-business.json",row["business"])
                elif SATURATE:
                    if DOWNLINK_HEADROOM and arm=="C":
                        row["business"]={}
                        with cf.ThreadPoolExecutor(2) as pool:
                            tcp=pool.submit(long_flow,TUNNEL,local,0,"down",1)
                            udp=pool.submit(headroom_flow,TUNNEL,local)
                            row["business"]["long"]=tcp.result()
                            row["business"]["headroom"]=udp.result()
                    elif DOWN_HEAD_TCP300:
                        assert (local,PORT)==(DOWN_CLIENT[0],DOWN_ORIGIN[1]),(local,PORT)
                        row["business"]={"long":long_flow(TUNNEL,local,UP100_MBPS,"down",1,DOWN_CLIENT[1])}
                    elif INNER_STALL or INNER_HEAD_UP or LINUX_FULL_HEAD:
                        assert (local,PORT)==(STALL_CLIENT[0],STALL_ORIGIN[1]),(local,PORT)
                        row["business"]={"long":long_flow(TUNNEL,local,0,row["direction"],1,STALL_CLIENT[1])}
                    elif HELD_HEAD:
                        assert (local,PORT)==(ROUTE4_CLIENT[0],ROUTE4_ORIGIN[1])
                        if DOWN_APP_GAP:
                            assert "WBD_DOWN_APP_WAIT_EVENT_OPEN opened=1" in (d/"client.log").read_text(errors="replace"),"W1Q cold event open not proved; no application flow started"
                        if DOWN_ACK_CAL:
                            print(f"WBD_DOWN_ACK_ORDINARY_WINDOW_STARTED seconds={CALIBRATION_SECONDS} target_app_mbps={CALIBRATION_MBPS}",flush=True)
                        row["business"]={"long":long_flow(TUNNEL,local,CALIBRATION_MBPS,"down",1,ROUTE4_CLIENT[1],app_gap_event=app_gap_event)}
                    elif GE0_ROUTE4:
                        if WITNESS80:
                            def clock_edge():
                                if WITNESS_POST or WITNESS_TAIL or WITNESS_AFLOAD:return witness_clock.sample()
                                t0=time.monotonic_ns();w0=time.time_ns()
                                g=h.control("server","/cpu")["witness_guest_wall_ns"]
                                w1=time.time_ns();t1=time.monotonic_ns()
                                assert 0<=w1-w0 and abs((w1-w0)-(t1-t0))<=10_000_000
                                return [g-w1,g-w0]
                        assert (local,PORT)==(ROUTE4_CLIENT[0],ROUTE4_ORIGIN[1])
                        worker=[]
                        if WITNESS_LONG:
                            row["witness_app_window_s"]=[WITNESS_OFFSET,WITNESS_OFFSET+12]
                            def start_plan(app_start):
                                m=time.monotonic_ns();w=time.time_ns()
                                app_us=(w-(m-round(app_start*1e9)))//1000
                                def plan():
                                    stage="initial clock"
                                    try:
                                        offset=clock_edge()
                                        assert 0<=offset[1]-offset[0]<=250_000_000
                                        delta=sum(offset)//2000
                                        t=app_us+(WITNESS_OFFSET-2)*1_000_000
                                        win_plan=[t,t+16_000_000]
                                        guest_plan=[v+delta for v in win_plan]
                                        b={"token":WITNESS_TOKEN,"lo_us":guest_plan[0],"hi_us":guest_plan[1]}
                                        stage="guest plan delivery"
                                        got=h.control("server","/witness80-arm",b)
                                        assert all(got[k]==v for k,v in b.items())
                                        stage="Windows/tap plan delivery"
                                        p=d/"route4-capture-plan.txt"
                                        tmp=p.with_suffix(".tmp")
                                        tmp.write_text(f"M0RTO1 {WITNESS_TOKEN} {win_plan[0]} {win_plan[1]}\n",encoding="ascii");tmp.replace(p)
                                        if not WITNESS_POST:
                                            leaf_observer.stdin.write(f"M0RTO1 {WITNESS_TOKEN} {guest_plan[0]} {guest_plan[1]}\n".encode("ascii"))
                                            leaf_observer.stdin.flush()
                                        row["witness_plan"]={"token":WITNESS_TOKEN,"win_us":win_plan,"guest_us":guest_plan,
                                                             "app_anchor_us":app_us,"guest_arm_us":got["guest_arm_us"],"plan_offset_ns":offset}
                                        def wait_app(delta_s):
                                            n=app_start+delta_s-time.monotonic()
                                            if n>0:time.sleep(n)
                                        stage="window pre-clock"
                                        wait_app(WITNESS_OFFSET-3.5)
                                        before=clock_edge()
                                        stage="window post-clock"
                                        wait_app(WITNESS_OFFSET+(12.25 if WITNESS_TAIL else 15.0))
                                        row["witness_clock_offsets"]=[before,clock_edge()]
                                    except Exception as e:row["witness_plan_error"]=stage+": "+repr(e)
                                t=threading.Thread(target=plan,name="owned-route4-planner",daemon=True)
                                worker.append(t);t.start()
                        elif WITNESS80:row["witness_clock_offsets"]=[clock_edge()]
                        row["business"]={"long":long_flow(TUNNEL,local,CALIBRATION_MBPS,"down",1,ROUTE4_CLIENT[1],start_plan if WITNESS_LONG else None)}
                        if WITNESS_LONG:
                            assert len(worker)==1
                            worker[0].join(3)
                            if worker[0].is_alive():row["witness_plan_error"]="planner had no final clock receipt"
                        elif WITNESS80:row["witness_clock_offsets"].append(clock_edge())
                    elif UP_PROBE300:row["business"]={"long":long_flow(TUNNEL,local,STOCK80_MBPS,"up",1,ROUTE4_CLIENT[1])}
                    else:row["business"]={"long":long_flow(TUNNEL,local,STOCK80_MBPS if STOCK80_TCP300 else UP100_MBPS if UP100_TCP300 else CALIBRATION_MBPS if SHORT_GE0 else 0,row["direction"],1)}
                elif SCENE in LONG:
                    row["business"]={"long":long_flow(DIRECT,local,*LONG[SCENE])}
                elif SCENE.startswith("short"):row["business"]=short(local,int(SCENE[5:]))
                elif SCENE=="mixed":
                    with cf.ThreadPoolExecutor(5 if MODE else 4) as pool:
                        tasks={"direct":pool.submit(long_flow,DIRECT,local,MIX_TCP_RATE,"down",1),"tunnel":pool.submit(long_flow,TUNNEL,local,TUNNEL_TCP_RATE,"down",1),"direct_udp":pool.submit(udp_flow,DIRECT,local),"tunnel_udp":pool.submit(udp_flow,TUNNEL,local)}
                        if MODE and row["dns_required"]:tasks["domain_check"]=pool.submit(dns_test,local)
                        # Preserve each independent actual result even when
                        # one sibling fails. Never replace missing bytes/hash.
                        row["business"]={};task_errors={}
                        for future in cf.as_completed(tasks.values()):
                            key=next(k for k,v in tasks.items() if v is future)
                            try:row["business"][key]=future.result()
                            except Exception as e:task_errors[key]=repr(e)
                            save(d/"partial-business.json",{"business":row["business"],"task_errors":task_errors})
                        if task_errors:row["task_error"]=task_errors
                elif SCENE=="dns":row["business"]=dns_test(local)
                else:row["business"],held=life(local)
                row["end"]=time.monotonic();row["app_cpu_s"]=time.process_time()-appcpu
                if WIN_ARCH_CAPACITY:
                    row["host_capacity_after"]=windows_host_cpu()
                    row["guest_capacity_after"]=h.wsl("sh","-c","cat /proc/stat; echo CPU_PSI; if test -r /proc/pressure/cpu; then cat /proc/pressure/cpu; fi; echo CPU_QUOTA; if test -r /sys/fs/cgroup/cpu.max; then cat /sys/fs/cgroup/cpu.max /sys/fs/cgroup/cpu.stat; fi")
                if SATURATE:
                    a=row["server_cpu_before"]
                    if CPU100_PAIRED:
                        if DOWN_HEAD_TCP300:windows_wall=down_wall_anchor()
                        z,clock=guest_clock_sample(h.control)
                        if DOWN_HEAD_TCP300:row["down_anchors"].append([windows_wall,z["trace_guest_wall_anchor"],clock])
                        row["cpu100_clock_offsets"].append(clock)
                        assert a["cpu100_origin"]==z["cpu100_origin"]
                    else:z=h.control("server","/cpu")
                    row["server_cpu_after"]=z
                    assert (a["pid"],a["start_ticks"],a["hz"],a["exe"])==(z["pid"],z["start_ticks"],z["hz"],z["exe"]), (a,z)
                    row["server_product_cpu_s"]=(z["cpu_ticks"]-a["cpu_ticks"])/a["hz"]
                    row["server_cpu_sample_seconds"]=(z["monotonic_ns"]-a["monotonic_ns"])/1e9
            except Exception as e:row["error"]=repr(e)
            finally:
                if shape_attempted and not ROUTED_IID:
                    try:
                        if "netem_before" in row:
                            before=row["netem_before"];after=path_cmd("snapshot") if ROUTED_L4 else h.snapshot();row["netem_after"]=after
                            if DIRECTION_BOUNDARY:
                                row["eth0_link_delta"]={side:{k:int(after["links"]["eth0"][side][k])-int(before["links"]["eth0"][side][k]) for k in ("bytes","packets","drops","errors") if k in before["links"]["eth0"][side] and k in after["links"]["eth0"][side]} for side in ("rx","tx")}
                            if unshaped:
                                row["unshaped_receipt"]="ifbwlm0" not in after["links"] and not any(q["kind"]=="netem" for q in after["qdiscs"].values())
                            else:
                                delta={}
                                for dev in ("eth0",UP_DEV):
                                    key=next(k for k,v in after["qdiscs"].items() if v.get("dev")==dev and v.get("kind")=="netem")
                                    if ROUTED_L4:
                                        a,b=before["qdiscs"][key],after["qdiscs"][key]
                                        assert a["handle"]==b["handle"] and a["options"]==b["options"],(dev,a,b)
                                    delta[dev]={k:int(after["qdiscs"][key][k])-int(before["qdiscs"][key][k]) for k in ("bytes","packets","drops")}
                                row["netem_delta"]=delta
                                if WEAK_MATRIX or ROUTED_NORMAL_TCP300_GE0:
                                    row["netem_observed_drop_pct"]={dev:100*q["drops"]/(q["packets"]+q["drops"]) for dev,q in delta.items() if q["packets"]+q["drops"]>0}
                    except Exception as e:row["netem_snapshot_error"]=repr(e)
                # The local app's receive EOF does not prove the opposite
                # FIN reached origin. Preserve the original measurement
                # window above, then await the real peer receipt BEFORE
                # clearing impairment or stopping either product owner.
                if SATURATE and started and "business" in row and not (ROUTED_IID or UDP_UP or ROUTED_L4_UDP or ROUTED_L4_MIXED) and (not ROTATION_STRESS or "long" in row["business"]):
                    t=time.monotonic()
                    try:
                        row["peer_drain"]=h.control("server","/drain")
                        if not row["peer_drain"]["receipt_present"]:row["peer_drain_error"]="origin exchange receipt missing"
                    except Exception as e:row["peer_drain_error"]=repr(e)
                    row["peer_drain_seconds"]=time.monotonic()-t
                if WITNESS80 and (leaf_ready or WITNESS_POST or HELD_HEAD) and "business" in row:
                    try:
                        deadline=time.monotonic()+3.5
                        stable=[]
                        while True:
                            row["witness_tail"]=path_cmd("snapshot")
                            qs=row["witness_tail"]["qdiscs"]
                            empty=set(qs)=={"eth0","l4router0"} and all(q.get("backlog")==q.get("qlen")==0 for q in qs.values())
                            if empty and not WITNESS_TAIL:break
                            if WITNESS_TAIL:
                                current={"wall_unix":row["witness_tail"]["wall_unix"],
                                         "counts":{k:[v["packets"],v["drops"]] for k,v in qs.items()}}
                                if empty and stable and current["counts"]==stable[-1]["counts"] and current["wall_unix"]-stable[-1]["wall_unix"]>=.20:
                                    row["witness_quiet_tail"]={"reads":[stable[-1],current],"quiet":True}
                                    break
                                stable=[current] if empty else []
                            if time.monotonic()>=deadline:break
                            time.sleep(.25 if WITNESS_TAIL else .15)
                    except Exception as exc:row["witness_tail_error"]=repr(exc)
                if leaf_observer is not None:
                    try:
                        if WITNESS_AFLOAD:
                            flows=row.get("business",{}).get("long",{}).get("flows",[])
                            finished=(leaf_ready and len(flows)==1 and flows[0].get("rx_end")=="eof"
                                      and row.get("peer_drain",{}).get("receipt_present") and "witness_plan" in row)
                            if finished:row["witness_eof_release_win_ns"]=time.time_ns()
                            cmd=(f"M0RTO1_RELEASE {row['witness_plan']['token']}\n".encode("ascii") if finished else b"abort\n")
                        elif WITNESS_TAIL:
                            finished=leaf_ready and "business" in row and row.get("peer_drain",{}).get("receipt_present") and row.get("witness_quiet_tail",{}).get("quiet")
                            cmd=b"stop\n" if finished else b"abort\n"
                        else:cmd=None if WITNESS_LONG else b"stop\n" if leaf_ready and "business" in row else b"abort\n"
                        leaf_observer.communicate(cmd,timeout=32)
                        rows_leaf=[json.loads(t) for t in leaf_report.read_text().splitlines()]
                        row["leaf_monitor"]=rows_leaf[-1] if rows_leaf else {"status":"NOT_RUN_NO_RECEIPT","cleanup":False}
                        if GE0_ROUTE_TAPS and leaf_observer.returncode!=0:row["leaf_observer_rc"]=leaf_observer.returncode
                        if GE0_ROUTE4:route4_keys=row["leaf_monitor"].pop("keys",[])
                        if GE0_ROUTE4_FIXED:route4_ambiguities=row["leaf_monitor"].pop("ambiguous_keys",[])
                    except (OSError,ValueError,subprocess.TimeoutExpired):
                        # The Linux observer has its own 28s wait and finally removes its instance/probes.
                        row["leaf_monitor"]={"status":"NOT_RUN_OBSERVER_FAILED","cleanup":False}
                    print(("WBD_GE0_ROUTE_TAPS " if GE0_ROUTE_TAPS else "WBD_GE0_LEAF_MONITOR ")+json.dumps({"arm":row.get("ge0_delay_arm","constant-down"),**row["leaf_monitor"]}),flush=True)
                if witness_clock is not None:witness_clock.close()
                for child in (() if ROUTED_IID else udp_children):
                    if child.poll() is None:child.terminate()
                    try:child.wait(timeout=3)
                    except subprocess.TimeoutExpired:child.kill()
                if udp_app:udp_app[0].unlink(missing_ok=True)
                if netem_observer is not None:
                    try:
                        netem_observer.communicate(b"\n",timeout=4)
                        if netem_observer.returncode:row["netem_observer_error"]="observer exit "+str(netem_observer.returncode)
                    except subprocess.TimeoutExpired:
                        netem_observer.kill();netem_observer.communicate()
                        row["netem_observer_error"]="observer did not stop on stdin"
                if shape_attempted and not ROUTED_IID and not COLD_STOP and not unshaped:
                    try:
                        if ROUTED_L4:path_cmd("clear")
                        else:h.guest_shape(d/"netem",0)
                    except Exception as e:row["shape_clear_error"]=repr(e)
                # In the lifecycle arm leave the owned app route in place until
                # the held connection experiences actual product Stop.
                # The app routes remain until actual product Stop; the
                # per-route post-Stop readback below owns fixture cleanup.
                if p:
                    try:
                        if COLD_STOP:
                            # Fixture only: align Stop with a new cold port
                            # after exact app drain, while impairment remains.
                            logpath=d/"client.log"
                            start_at=len(logpath.read_bytes())
                            until=time.monotonic()+100
                            pattern=r"WBD_XDP_RX_PORT_CHANGE port=\d+ add=1[^\r\n]*"
                            while time.monotonic()<until and p.poll() is None:
                                tail=logpath.read_bytes()[start_at:].decode(errors="replace")
                                match=re.search(pattern,tail)
                                if match:break
                                time.sleep(.02)
                            else:match=None
                            if match:
                                time.sleep(COLD_STOP_DELAY)
                                tail=logpath.read_bytes()[start_at:].decode(errors="replace")
                                row["cold_stop_trigger"]={"marker":match.group(0),"delay_s":COLD_STOP_DELAY,"tail_before_stop":tail[match.start():]}
                                if "WBD_WINDOWS_GAME_COLD_TLS_LANE" in tail[match.end():] or "WBD_WINDOWS_GAME_SINGLE_LANE_READY" in tail[match.end():]:
                                    row["cold_stop_error"]="candidate TLS already completed before Stop"
                            else:row["cold_stop_error"]="no new cold candidate port before Stop"
                        stop_at=time.monotonic()
                        if ROUTED_IID:row["iid_times"]["stop_signal"]=stop_at
                        p.stdin.write("stop\n");p.stdin.flush();p.wait(25)
                        row["stop_elapsed_s"]=time.monotonic()-stop_at
                        if ROUTED_IID:row["iid_times"]["joined"]=time.monotonic()
                    except Exception as e:
                        row["stop_error"]=repr(e);p.terminate();p.wait(8)
                    event.set();sampler.join(5)
                    if cpu100_sampler is not None:cpu100_sampler.join(5)
                    f.close()
                    s=(d/"client.log").read_text(errors="replace")
                    game_mode=MODE.startswith("game")
                    row["stop"]=p.returncode==0 and ("WBD_WINDOWS_GAME_NATIVE_DISCONNECTED" if game_mode else "WBD_WINDOWS_NATIVE_DISCONNECTED_V1") in s
                    if WIN_ARCH:
                        row["architecture_receipts"]=[x for x in s.splitlines() if "WBD_M0_ARCH_WIN_" in x or "WBD_WINDOWS_RUST_NATIVE_WORKER_TID " in x]
                        roles={k:int(v) for k,v in re.findall(r"role=(TX|RX) tid=(\d+)",s)}
                        expected_arch=WIN_ARCH if arm=="C" else WIN_ARCH_BASE
                        single=expected_arch in ("w1","w1d","w1q")
                        owner_markers=[x for x in row["architecture_receipts"] if "WBD_M0_ARCH_WIN_OWNER " in x or "WBD_M0_ARCH_WIN_RETURN " in x]
                        actual=any("mode="+expected_arch+" " in x for x in owner_markers) if expected_arch else not owner_markers
                        if expected_arch=="w3":actual=not owner_markers
                        if not actual or set(roles)!={"TX","RX"} or (roles["TX"]==roles["RX"])!=single:row["architecture_error"]="wrong actual owner receipt"
                        if expected_arch=="w1d" and not any("WBD_M0_ARCH_WIN_DIRECT_STOP" in x and int(re.search(r"peak=(\d+)",x)[1])>0 for x in row["architecture_receipts"]):row["architecture_error"]="no actual direct transfer"
                        if expected_arch=="w1q":row["extra_rx_exercised"]=any("WBD_M0_ARCH_WIN_RX_EXTRA" in x for x in row["architecture_receipts"])
                        if expected_arch=="w3":
                            actual=any("WBD_M0_ARCH_WIN_RX_BATCH mode=w3 actual_group=" in x and int(re.search(r"actual_group=(\d+)",x)[1])>1 for x in row["architecture_receipts"])
                            if not actual:row["architecture_error"]="no actual batch opening"
                        if WIN_ARCH_TRACE:
                            row["udp_stage_samples"]=[x for x in s.splitlines() if x.startswith("WBD_M0_ARCH_UDP_STAGE ")]
                            row["udp_tx_stage_samples"]=[x for x in s.splitlines() if x.startswith("WBD_M0_ARCH_UDP_TX_STAGE ")]
                            if not row["udp_stage_samples"] and not row["udp_tx_stage_samples"]:row["architecture_error"]="missing sampled UDP stage"
                            if WIN_ARCH_UP_PROBE and row["direction"]=="up" and not row["udp_tx_stage_samples"]:row["architecture_error"]="missing source-stage witness"
                    if WIN_ARCH_CIPHER:
                        expected_cipher=2 if arm=="C" else 1
                        row["cipher_receipt"]=[x for x in s.splitlines() if "WBD_WINDOWS_AUTHENTICATED_NETWORK_SELECTION " in x]
                        if not row["cipher_receipt"] or not all(f"cipher={expected_cipher} " in x and "source=original_TLS_Rust_snapshot" in x for x in row["cipher_receipt"]):row["cipher_error"]="actual authenticated Windows cipher mismatch"
                    if WIN_P2 or WIN_ARCH and MODE=="fixed":
                        row["pipeline_start"]=[l for l in s.splitlines() if "WBD_FEC_MAX_PIPELINE_START " in l]
                        row["pipeline_stop"]=[l for l in s.splitlines() if "WBD_FEC_MAX_PIPELINE_STOP " in l]
                    if WIN_P2_GRADE:
                        row["fixed_grade_readback"]=[int(x) for x in re.findall(r"WBD_WINDOWS_FEC2_INSTALLED mode=fec-fixed profile=(\d+) revision=1 applied=1",s)]
                    row["health_dead"]="M0_GAME_NATIVE_HEALTH_DEAD" in s
                    if STATIC and row["health_dead"]:row["health_error"]="authenticated peer-dead"
                    if os.environ.get("WBD_W2_REAL_IP_SMOKE")=="1":
                        domain_expected="domain_bytes=3" if SCENE=="dns" or MODE else "domain_bytes=0"
                        row["retired_policy"]=("cn_domain_fakeip=false" in s and domain_expected in s and "route_mode=2" in s and not (d/"owned-wal.json.n4-fakeip-journal").exists())
                        if not row["retired_policy"]:row["policy_error"]="unexpected retired configuration"
                    row["old_nat"]="WBD_PLAN029_NATIVE_DIRECT_TCP_ENABLED_COLD" in s
                    marker="windows-game" if game_mode else "windows-auto" if MODE=="auto" else "windows-fixed" if MODE=="fixed" else "windows-normal"
                    dns_only=("WBD_PLAN029B_GAME_NATIVE_DNS_TCP_ENABLED" in s and "direct_business_nat=0" in s) if game_mode else "WBD_PLAN029B_PUBLIC_DNS_TCP_ONLY_ENABLED_COLD" in s
                    row["new_rust"]=dns_only and (SATURATE or "WBD_WIN_RUST_DIRECT_STOP " in s) and any("WBD_DUAL_RUST_TCP_OWNER_START " in l and ("carrier="+marker) in l for l in s.splitlines())
                    row["direct_stop"]=[x for x in s.splitlines() if "WBD_WIN_RUST_DIRECT_STOP " in x]
                    if arm=="B" or (WIN_READY and arm=="C"):
                        counts=[{k:int(v) for k,v in re.findall(r"(\w+)=(\d+)",l)} for l in row["direct_stop"]]
                        row["direct_counts"]=counts
                        row["new_rust"]=row["new_rust"] and (SATURATE or sum(x.get("connected",0) for x in counts)>0) and all(x.get("failed")==0 and x.get("opened")==x.get("retired",0)+x.get("live",0) for x in counts)
                    row["rotation_promoted"]=s.count("WBD_WINDOWS_GAME_SINGLE_LANE_READY" if game_mode else "WBD_WINDOWS_NORMAL_MBB_GENERATION_READY")
                    row["rotation_retired"]=s.count("WBD_WINDOWS_GAME_SINGLE_LANE_OLD_STOP" if game_mode else "WBD_WINDOWS_NORMAL_MBB_OLD_EXACT_STOP")
                    if ROTATION_STRESS:
                        row["rotation_log"]=[line for line in s.splitlines() if any(m in line for m in ("SINGLE_LANE_","NORMAL_MBB_","HEALTH_DEAD","OWNER_START","OWNER_STOP"))]
                    (d/"route-key.hex").unlink(missing_ok=True)
                    if held:
                        held.settimeout(5)
                        try:row["business"]["stop_socket_closed"]=held.recv(1)==b""
                        except ConnectionResetError:row["business"]["stop_socket_closed"]=True
                        except OSError:row["business"]["stop_socket_closed"]=False
                        finally:held.close()
                    if row.get("start") and row.get("end") and (d/"windows-cpu.jsonl").exists():
                        samples=[json.loads(x) for x in (d/"windows-cpu.jsonl").read_text().splitlines() if x.strip()]
                        samples=[x for x in samples if row["start"]<=x["monotonic_s"]<=row["end"]]
                        if len(samples)>1:
                            row["product_cpu_s"]=samples[-1]["cpu_total_s"]-samples[0]["cpu_total_s"]
                            row["product_cpu_sample_seconds"]=samples[-1]["monotonic_s"]-samples[0]["monotonic_s"]
                            row["peak_rss"]=max(x["working_set_bytes"] for x in samples)
                if ROUTED_IID and shape_attempted:
                    try:
                        if "business" in row:
                            assert udp_app[4].wait(timeout=iid.TAIL+4)==0,"IID UDP origin didn't finish receive tail"
                            row["udp_receiver"]=json.loads(udp_app[6].read_text().splitlines()[-1])
                            row["peer_drain"]={"receipt_present":True,"source":"both_actual_IID_UDP_process_exits"}
                        if "netem_before" in row:
                            before,after=row["netem_before"],iid_router("snapshot")
                            row["netem_after"]=after
                            row["netem_delta"]={dev:{k:after["qdiscs"][dev][k]-before["qdiscs"][dev][k]
                                for k in ("packets","drops","bytes")} for dev in iid.DEVICES}
                    except Exception as e:row["iid_tail_error"]=repr(e)
                    finally:
                        for child in udp_children:
                            if child.poll() is None:child.terminate();child.wait(5)
                        try:path_cmd("clear")
                        except Exception as e:row["shape_clear_error"]=repr(e)
                if shape_attempted and COLD_STOP:
                    try:h.guest_shape(d/"netem",0)
                    except Exception as e:row["shape_clear_error"]=repr(e)
                # Remove each exact fixture-owned route independently. Stop
                # may already have removed Wintun routes; prove absence, and
                # never skip the physical cleanup because a prior route is absent.
                cleanup=[]
                for prefix,idx,hop in reversed(isolated+owned):
                    try:
                        # Query the real full IPv4 table and filter exact
                        # owned identity. A missing interface is NOT a cmdlet
                        # no-match error. Explicit exit preserves stderr.
                        filter_=f"$_.DestinationPrefix -eq '{prefix}' -and $_.InterfaceIndex -eq {idx} -and $_.NextHop -eq '{hop}'"
                        query="Get-NetRoute -AddressFamily IPv4 -PolicyStore ActiveStore -ErrorAction Stop | Where-Object {"+filter_+"}"
                        code="$r=@("+query+"); foreach($x in $r){$x | Remove-NetRoute -Confirm:$false -ErrorAction Stop}; $left=@("+query+"); if($left.Count){throw 'owned fixture route still present'}; Write-Output 'ABSENT'; exit 0"
                        answer=h.ps(code)
                        if answer.strip()!="ABSENT":raise RuntimeError("route absence receipt missing: "+answer)
                        cleanup.append({"prefix":prefix,"ifindex":idx,"absent":True})
                    except Exception as e:cleanup.append({"prefix":prefix,"ifindex":idx,"error":repr(e)})
                row["route_cleanup"]=cleanup
                if any("error" in x for x in cleanup):row["route_cleanup_error"]="one or more exact fixture routes not verified absent"
                if started:
                    try:row["server"]=h.control("server","/stop")
                    except Exception as e:row["server_error"]=repr(e)
                if "business" in row and "server" in row:
                    try:
                        row["server_source_sha"]=(row["server"].get("server_identity") or {}).get("source_sha")
                        baseline_arm=not COLD_STOP and PAIR and (arm=="B" if PAIR_REPEAT else i==BASELINE_INDEX)
                        expected=(os.environ["EXPECTED_BASELINE_LINUX_SHA"] if baseline_arm else os.environ["EXPECTED_LINUX_SHA"]) if TARGET else os.environ.get("EXPECTED_LINUX_SHA")
                        if WIN_ARCH_JOINT:
                            expected=os.environ["EXPECTED_LINUX_SHA"]
                            markers=row["server"]["joint_xsk_receipt"]
                            if JOINT_XSK[i]:
                                assert any("actual_zerocopy=0" in x for x in markers),markers
                                stops=[dict(re.findall(r"(\w+)=(\d+)",x)) for x in markers if "WBD_M0_ARCH_L4_STOP " in x]
                                assert stops and sum(int(x["published"]) for x in stops)>0 and all(x["published"]==x["completed"] and x["pending"]=="0" for x in stops),markers
                            else:assert not markers,markers
                            if WIN_ARCH_JOINT_CREDIT:
                                credit=row["server"]["joint_xsk_credit_receipt"]
                                assert bool(credit)==JOINT_CREDIT[i],credit
                                if JOINT_CREDIT[i]:
                                    assert any("active=1 real_xsk_credit=1" in x for x in credit),credit
                                    assert any("WBD_M0_ARCH_L7_STOP " in x for x in credit),credit
                        if (STATIC or TARGET) and row["server_source_sha"]!=expected:raise RuntimeError("actual server source mismatch")
                        if TARGET:row["server_variant"]="baseline" if baseline_arm else "candidate"
                        if WIN_ARCH_CIPHER:
                            expected_cipher=2 if arm=="C" else 1
                            receipts=row["server"].get("cipher_receipt",[])
                            assert receipts and all(f"cipher={expected_cipher} " in x and "authenticated_TLS=1" in x and "original_Rust_M4=1" in x for x in receipts),receipts
                        if WIN_P2 or WIN_ARCH and MODE=="fixed":
                            depth=row["pipeline_depth"]
                            for side in (row,row["server"]):
                                starts=side.get("pipeline_start",[]);stops=side.get("pipeline_stop",[])
                                sender=not UDP_UP or (side is row)==(row["direction"]=="up")
                                if depth==2:
                                    if sender or starts or stops:
                                        assert any("depth=2 " in l for l in starts),starts
                                        assert any("depth=2 " in l for l in stops),stops
                                    if sender:
                                        assert any("depth=2 " in l and int(re.search(r"source_copied=(\d+)",l)[1])>0 and int(re.search(r"repair_copied=(\d+)",l)[1])>0 and int(re.search(r"mixed_turns=(\d+)",l)[1])>0 for l in stops),stops
                                else:assert not starts and not stops,(starts,stops)
                        if WIN_P2_GRADE:
                            grade=row["fixed_grade"]
                            assert row["pipeline_depth"]==2 and row["identity"]["source_sha"]==row["server_source_sha"]
                            assert set(row["fixed_grade_readback"])=={grade},row["fixed_grade_readback"]
                            assert set(row["server"]["fixed_grade_readback"])=={grade},row["server"]["fixed_grade_readback"]
                        if (ROUTED_L4 or WIN_ARCH_JOINT_CLEAN_UP) and not SPLICE26_BBR:
                            verify_l4_transfer(row,s,(h.SERVER/("case-"+str(i))/"server.log").read_text(errors="replace"),
                                "up" if WIN_ARCH_JOINT_CLEAN_UP else SAT_DIRECTION)
                        good=evaluate(row,row["server"]["peers"],physical)
                        if SPLICE26_BBR:
                            raw=(h.SERVER/("case-"+str(i))/"server.log").read_text(errors="replace")
                            legacy=row.get("legacy_io_before_load")
                            assert legacy and row["server"]["rc"]["server"]==0 and row["server"]["path_ok"] and row["server"]["stop"]
                            assert raw.count("V4_PUBLIC_MIXED_NORMAL_FEC_EFFECTIVE mode=fixed profile=6 requested=1 applied=1")==1
                            assert "WBD_FEC_MAX_PIPELINE_START " not in raw+s and "WBD_M0_ARCH_L4 " not in raw and "WBD_XDP_RX_START " not in s
                            # The immutable H2480 ACCEPT message is the actual accepted socket's TCP_CONGESTION readback.
                            assert re.findall(r"^WBD_TCP_SPLICE_ACCEPT target=192\.0\.2\.2:5402 cc=(\S+)",raw,re.M)==["bbr"]
                            [down]=[int(n) for n in re.findall(r"^WBD_TCP_SPLICE_DONE up=\d+ down=(\d+)\b",raw,re.M)]
                            assert down>=row["business"]["long"]["received"]>0 and "WBD_TCP_SPLICE_STOP error=<nil>" in raw
                            assert "WBD_TCP_SPLICE_PACING " not in raw,"no separate kernel rate cap in paced-app comparison"
                            row["legacy_bbr_splice"]={"accepted_socket_cc":"bbr","kernel_splice_down_bytes":down,"both_fixed6":True,"clean_stop":True}
                        else:legacy=None
                        path=(arm=="P" or (row.get("stop") and row["server"].get("stop") and (legacy if SPLICE26_BBR else row.get("old_nat") if arm=="A" else row.get("new_rust"))))
                        if good and path and not any(k.endswith("error") for k in row):
                            if ROUTED_IID:
                                raw=(h.SERVER/("case-"+str(i))/"server.log").read_text(errors="replace")
                                row["iid_outer_repair"]=iid.repair_report(row,s,iid.endpoint_health(s,raw))
                                print("WBD_IID_OUTER_REPAIR "+json.dumps(row["iid_outer_repair"]),flush=True)
                            if OUTER_MTU_WIRE_CASE:
                                row["outer_mtu_wire"]=outer_mtu_wire_report(s,OUTER_MTU_WIRE_CASE)
                                print("WBD_OUTER_MTU_WIRE "+json.dumps(row["outer_mtu_wire"]),flush=True)
                            if GE0_ROUTE_TAPS and not HELD_HEAD:
                                if not WITNESS_POST:
                                    assert row["leaf_monitor"]["status"]==("ROUTE_TWO_TAP_WITNESS" if WITNESS80 else "ROUTE_TWO_TAP_POSITIVE" if GE0_ROUTE4_FIXED else "ROUTE_TWO_TAP_EXACT") and row["leaf_monitor"]["sockets_closed"] and "leaf_observer_rc" not in row,row.get("leaf_monitor")
                                assert row["server"]["server_identity"]["source_sha"]==os.environ["EXPECTED_LINUX_SHA"]
                                if GE0_ROUTE4:
                                    from m0_route4_fixture import report as four_point_report,fixed_report,pressure_report
                                    raw=(h.SERVER/("case-"+str(i))/"server.log").read_text(errors="replace")
                                    if GE0_ROUTE4_FIXED:
                                        p2=re.findall(r"^WBD_FEC_MAX_PIPELINE_STOP depth=2 source_copied=(\d+) repair_copied=(\d+)",raw,re.M)
                                        assert len(p2)==1 and all(int(v)>0 for v in p2[0]),p2
                                        if GE0_ROUTE4_PRESSURE:
                                            rxstop=[dict(re.findall(r"(\w+)=(\S+)",l)) for l in s.splitlines() if "WBD_XDP_RX_STOP " in l]
                                            assert rxstop and all(x["dropped"]==x["truncated"]=="0" and x["stats_hr"]=="0x00000000" for x in rxstop),rxstop
                                            l4=[dict(re.findall(r"(\w+)=(\d+)",l)) for l in raw.splitlines() if "WBD_M0_ARCH_L4_STOP " in l]
                                            assert l4 and all(x["full"]==x["pending"]=="0" and x["published"]==x["completed"] for x in l4),l4
                                            if WITNESS80:
                                                row["witness_runtime_io"]={"windows":rxstop,"linux":l4}
                                            else:
                                                row["route4"]=pressure_report(s,raw,row["leaf_monitor"],d/"route4-router.bin",d/"route4-endpoint.bin",
                                                                              h.SERVER/("case-"+str(i))/"route4-endpoint.bin")
                                                row["route4"]["win_driver_rx_stop"]=rxstop
                                        else:row["route4"]=fixed_report(s,raw,row["leaf_monitor"],route4_keys,route4_ambiguities)
                                        if WITNESS80:row["witness_source_parity_p2_stop"]=list(map(int,p2[0]))
                                        else:row["route4"]["source_parity_p2_stop"]=list(map(int,p2[0]))
                                    else:row["route4"]=four_point_report(s,raw,row["leaf_monitor"],route4_keys)
                                    if not WITNESS80:
                                        print("WBD_ROUTE4_CALIBRATION "+json.dumps(row["route4"]),flush=True)
                                        assert row["route4"]["status"]==("ROUTE4_FIXED_POSITIVE" if GE0_ROUTE4_FIXED else "ROUTE4_EXACT"),row["route4"]
                            if GE0_LEAF_CALIBRATION:
                                assert row["leaf_monitor"]["status"]=="METROLOGY_EXACT" and row["leaf_monitor"]["cleanup"]
                                assert row["server"]["server_identity"]["source_sha"]==os.environ["EXPECTED_LINUX_SHA"]
                                if i==1:assert row["server"]["server_identity"]["sha256"]==rows[0]["server"]["server_identity"]["sha256"]
                            if ROUTED_NORMAL_TCP300 and not SHORT_GE0:
                                raw=(h.SERVER/("case-"+str(i))/"server.log").read_text(errors="replace")
                                row["normal_tcp300"]=routed_normal_tcp300_result(row,d/"routed-netem-1hz.jsonl",s,raw)
                                print("WBD_NORMAL_TCP300 "+json.dumps(row["normal_tcp300"]),flush=True)
                                if UP_PROBE300:
                                    from m0_up_probe_cold import read_stopped
                                    assert row["identity"]["source_sha"]==os.environ["EXPECTED_PRODUCT_SHA"]
                                    assert row["server"]["server_identity"]["source_sha"]==os.environ["EXPECTED_LINUX_SHA"]
                                    row["up_probe300"]=read_stopped(private,s)
                                if CPU100_PAIRED:
                                    from m0_w3_cpu100_fixture import arm_receipt
                                    row["cpu100"]=arm_receipt(row,d)
                                    print("WBD_CPU100_ARM_RESULT "+json.dumps(row["cpu100"]),flush=True)
                                if DOWN_HEAD_TCP300:
                                    [receiver]=row["business"]["long"]["flows"]
                                    received=down_head_report(s,raw,receiver,DOWN_HEAD_PORT,DOWN_HEAD_ON,row.get('down_anchors',[]))
                                    row["down_head100"]={**received,"enabled":DOWN_HEAD_ON}
                                    print("WBD_DOWN_HEAD100_ARM "+json.dumps(row["down_head100"]),flush=True)
                                if GE0_JITTER_CONTROL:
                                    assert row["server"]["server_identity"]["source_sha"]==os.environ["EXPECTED_LINUX_SHA"]
                                    if i==1:assert row["server"]["server_identity"]["sha256"]==rows[0]["server"]["server_identity"]["sha256"]
                                    print("WBD_M0_GE0_DELAY_ARM "+json.dumps({"arm":row["ge0_delay_arm"],
                                        "received_bytes":row["normal_tcp300"]["received_bytes"],"jitter_ms":row["jitter_ms"]}),flush=True)
                                if W1Q_FEEDBACK_AB:
                                    from m0_w1q_feedback_ab import receipt as feedback_receipt
                                    row["w1q_feedback_ab"]=feedback_receipt(row,s)
                                    print("WBD_W1Q_FEEDBACK_AB_CASE "+json.dumps(row["w1q_feedback_ab"]),flush=True)
                                if LINUX_FULL_HEAD:
                                    from m0_linux_full_head_fixture import report as linux_full_report
                                    [receiver]=row["server"]["peers"]
                                    row["linux_full_head"]=linux_full_report(raw,receiver)
                                    print("WBD_LINUX_FULL_RESULT "+json.dumps(row["linux_full_head"]),flush=True)
                                if INNER_HEAD_UP:
                                    from m0_inner_head_up_fixture import trace_report
                                    [receiver]=row["server"]["peers"]
                                    row["inner_head_up"]=trace_report(s,raw,receiver)
                                    print("WBD_UP_HEAD_RESULT "+json.dumps(row["inner_head_up"]),flush=True)
                            if ROUTED_L4_GAP_DIAG:
                                row["routed_down_perf"]=routed_l4_down_perf(row,d/"routed-netem-1hz.jsonl")
                            if INNER_STALL:
                                linelog=(h.SERVER/("case-"+str(i))/"server.log").read_text(errors="replace")
                                winrows=[x for x in s.splitlines() if x.startswith("WBD_INNER_STALL ")]
                                rows_linux=[x for x in linelog.splitlines() if x.startswith("WBD_INNER_STALL ")]
                                windows_bound=any("stage=bound role=Receive src=10.66.0.2:54393 dst=192.0.2.2:5402 " in x for x in winrows)
                                linux_bound=any("stage=bound role=Send src=192.0.2.2:5402 dst=10.66.0.2:54393 " in x for x in rows_linux)
                                monitor=re.findall(r"WBD_M0_TCP_MONITOR_STOP captured=\d+ skipped=(\d+)",s)
                                reproduced=row["routed_down_perf"]["original_gap_reproduced"]
                                complete=windows_bound and linux_bound and bool(monitor) and all(v=="0" for v in monitor)
                                row["inner_stall_diag"]={"bounds":{"win":windows_bound,"linux":linux_bound},
                                    "windows_monitor_skipped":monitor,"windows_trace":len(winrows),"linux_trace":len(rows_linux),
                                    "status":"TRACE_INCOMPLETE" if not complete else "CORRELATE" if reproduced else "NO_ORIGINAL_GAP_REPRODUCTION"}
                                print("WBD_INNER_STALL_DIAG "+json.dumps(row["inner_stall_diag"]),flush=True)
                            if row.get("routed_down_perf",{}).get("original_gap_reproduced"):
                                row["status"]="MEASURED_EXACT_PERF_HOLD"
                            elif ROUTED_L4_MIXED:
                                ticks=[json.loads(line)["wall_unix"] for line in (d/"routed-netem-1hz.jsonl").read_text().splitlines()]
                                tcp=row["mixed_apps"]["linux"]["bulk"] if ROUTED_L4_MIXED_UP else row["business"]["long"]["flows"][0]
                                start=tcp["window_start_unix"]
                                assert ticks and ticks[0]<=start+2 and ticks[-1]>=start+30-2,"netem samples did not bracket the mixed TCP window"
                                row["routed_netem_samples"]=len(ticks)
                                row["status"]="MEASURED_EXACT_MIXED"
                            elif ROUTED_L4_UDP:
                                samples=[json.loads(line) for line in (d/"routed-netem-1hz.jsonl").read_text().splitlines()]
                                ticks=[s["wall_unix"] for s in samples]
                                start=row["udp_sender"]["window_start_unix"]
                                span=UDP_SECONDS+(UDP_ROUTED_TAIL if ROUTED_L4_UDP_DOWN else 0)
                                assert ticks and ticks[0]<=start+2 and ticks[-1]>=start+span-2,"netem samples did not bracket the UDP measurement"
                                row["routed_netem_samples"]=len(ticks)
                                udp_key="udp_down" if ROUTED_L4_UDP_DOWN else "udp_up"
                                if ROUTED_L4_UDP_DOWN_CPU:
                                    raw=(h.SERVER/("case-"+str(i))/"server.log").read_text(errors="replace")
                                    row["udp_down_cpu_diag"]=routed_udp_down_active_cpu(row,raw,samples)
                                row["status"]="MEASURED_UDP_ACCOUNTED" if row[udp_key]["offer_qualified"] else "MEASURED_UDP_BELOW_TARGET_OFFER"
                            else:row["status"]="MEASURED_IID_REPAIR" if ROUTED_IID else "MEASURED_UDP_ACCOUNTED" if UDP_UP else "MEASURED_EXACT"
                        udp_stats=row.get("udp_down" if ROUTED_L4_UDP_DOWN else "udp_up")
                        if (UDP_UP or ROUTED_L4_UDP) and udp_stats:
                            delivered=udp_stats["received"]*UDP_SIZE
                            row[row["direction"]+"_mbps"]=udp_stats["delivered_mbps"]
                            if delivered and row.get("product_cpu_s") is not None and row.get("server_product_cpu_s") is not None:
                                row["product_cpu_s_per_gib"]=row["product_cpu_s"]/(delivered/2**30)
                                row["combined_cpu_s_per_gib"]=(row["product_cpu_s"]+row["server_product_cpu_s"])/(delivered/2**30)
                        if SCENE in LONG or SATURATE and "long" in row["business"]:
                            l=row["business"]["long"];pr=[x for x in row["server"]["peers"] if x.get("kind")=="long" and x["host"]==(TUNNEL if SATURATE else DIRECT)]
                            if SHORT_GE0:
                                [a]=l["flows"];[b]=pr
                                tx,rx=(b,a) if GE0_ROUTE_TAPS else (a,b)
                                assert tx["window_seconds"]==rx["window_seconds"]==CALIBRATION_SECONDS
                                assert tx["tx_shutdown_elapsed_s"]>=CALIBRATION_SECONDS-.02
                                row["calibration_app_bytes"]=rx["received"]
                                if GE0_ROUTE_TAPS:
                                    assert 0<tx["sent"]==rx["received"] and tx["tx_sha256"]==rx["rx_sha256"] and tx["rx_end"]==rx["rx_end"]=="eof"
                                    row["calibration_app_mbps"]=rx["received"]*8/CALIBRATION_SECONDS/1e6
                                    if HELD_HEAD:
                                        server_log=h.SERVER/("case-"+str(i))/"server.log"
                                        if DOWN_ACK_MODE and not server_log.is_file():
                                            raise ValueError("ACK_LINUX_SERVER_STOP_LOG_MISSING")
                                        raw=server_log.read_text(errors="replace")
                                        if not DOWN_ACK_CAL:
                                            from m0_route4_postauth_fixture import held_report
                                            row["held96"]=held_report(s,raw,private,row,tx,rx,multi=HELD_MULTI,held300=HELD300,app_gap=DOWN_APP_GAP)
                                        if DOWN_ACK_MODE:
                                            from m0_down_ack_chain import report as ack_report
                                            row["down_ack_chain"]=ack_report(private,DOWN_ACK_MODE,s,raw,ordinary_submit=DOWN_ACK_SUBMIT_CAL)
                                            if DOWN_ACK_CAL:
                                                assert row["netem_observed_drop_pct"]=={"eth0":0.0,"l4router0":0.0}
                                                assert all(q["packets"]>0 and q["drops"]==0 for q in row["netem_delta"].values())
                                                for name in ("netem_before","long_qdisc_stable_before_tcp","netem_after"):
                                                    observed=row[name]["qdiscs"]
                                                    assert set(observed)=={"eth0","l4router0"}
                                                    assert all(q["options"]["delay"]=={"delay":.2,"jitter":.02,"correlation":.5}
                                                        and not any(k.startswith("loss") for k in q["options"]) for q in observed.values())
                                                assert row["l4_before_load"] and row["peer_drain"]["receipt_present"]
                                                assert row["stop"] and row["server"]["stop"] and row["route_cleanup"] and all(x.get("absent") for x in row["route_cleanup"])
                                                row["down_ack_chain"].update(actual_egress_drop_pct=row["netem_observed_drop_pct"],
                                                    duration_s=CALIBRATION_SECONDS,application_received_bytes=rx["received"],
                                                    application_receive_sha256=rx["rx_sha256"],peer_eof_hash_and_stop_exact=True,
                                                    configured_app_target_mbps=CALIBRATION_MBPS,actual_app_rx_mbps=row["calibration_app_mbps"])
                                            else:row["down_ack_chain"]["application_gap"]=row["held96"]
                                            print("WBD_DOWN_ACK_CHAIN_SAFE_SUMMARY "+json.dumps(row["down_ack_chain"]),flush=True)
                                            save(d/"down_ack_chain-safe.json",row["down_ack_chain"])
                                            if DOWN_ACK_CAL:assert row["down_ack_chain"]["classification"]=="EXACT_CAL_ORDINARY_ACK_ADVANCED_UNA","ACK_GATE_NO_EXACT_ADVANCE"
                                        else:
                                            tag="DOWN_APP_GAP" if DOWN_APP_GAP else "HELD300" if HELD300 else "HELD180" if HELD_MULTI else "HELD96"
                                            print(f"WBD_{tag}_SAFE_SUMMARY "+json.dumps(row["held96"]),flush=True)
                                            save(d/(tag.lower()+"-safe.json"),row["held96"])
                                    elif WITNESS80:
                                        from m0_route4_fixture import witness80_report
                                        assert not row.get("witness_plan_error"),row.get("witness_plan_error")
                                        assert "witness_runtime_io" in row
                                        if not WITNESS_POST:
                                            assert row.get("leaf_monitor",{}).get("status")=="ROUTE_TWO_TAP_WITNESS",row.get("leaf_monitor")
                                        raw=(h.SERVER/("case-"+str(i))/"server.log").read_text(errors="replace")
                                        assert tx["pressure_window_s"]==rx["pressure_window_s"]==row.get("witness_app_window_s",[4,16])
                                        row["witness_app_mbps"]={k:v*8/12e6 for k,v in (("offered",tx["pressure_tx_bytes"]),("delivered",rx["pressure_rx_bytes"]))}
                                        if WITNESS_POST:
                                            from m0_route4_postauth_fixture import post_report
                                            row["route4_postauth"]=post_report(s,raw,d/"route4-endpoint.bin",
                                                d/"route4-post.bin",h.SERVER/("case-"+str(i))/"route4-endpoint.bin",row,tx,rx)
                                            print("WBD_ROUTE4_POSTAUTH "+json.dumps({"application":row["witness_app_mbps"],
                                                "qdisc":row["netem_observed_drop_pct"],**row["route4_postauth"]}),flush=True)
                                        else:
                                            row["route4_witness80"]=witness80_report(s,raw,row["leaf_monitor"],d/"route4-router.bin",
                                                d/"route4-endpoint.bin",h.SERVER/("case-"+str(i))/"route4-endpoint.bin",row,tx,rx)
                                            print("WBD_ROUTE4_WITNESS80 "+json.dumps({"application":row["witness_app_mbps"],"qdisc":row["netem_observed_drop_pct"],**row["route4_witness80"]}),flush=True)
                                        if WITNESS_AFLOAD:
                                            assert row["route4_witness80"]["business_after_seal"]["status"]=="PROVED","10 positive app seconds after seal not proved"
                                    elif GE0_ROUTE4_PRESSURE:
                                        assert tx['pressure_window_s']==rx['pressure_window_s']==[2,10]
                                        row['pressure_app_mbps']={k:v*8/8e6 for k,v in (('offered',tx['pressure_tx_bytes']),('delivered',rx['pressure_rx_bytes']))}
                                        print('WBD_ROUTE4_PRESSURE_APP '+json.dumps(row['pressure_app_mbps']),flush=True)
                                        assert all(97<=v<=103 for v in row['pressure_app_mbps'].values()),row['pressure_app_mbps']
                                    else:assert 1.8<=row["calibration_app_mbps"]<=2.2
                                    assert set(row["netem_delta"])=={"eth0","l4router0"}
                                    if not WITNESS80:assert all(x["drops"]==0 and x["packets"]>0 for x in row["netem_delta"].values())
                            else:
                                row["down_mbps"]=l["rx_mbps"];row["up_mbps"]=sum(x["steady_rx_bytes"] for x in pr)*8/(SECONDS-15)/1e6
                                if ROUTED_L4_MIXED_UP:row["up_mbps"]=row["normal_routed_mix"]["tcp_steady_mbps"]
                                row["aggregate_mbps"]=row["down_mbps"]+row["up_mbps"]
                            if DOWNLINK_HEADROOM:
                                u=row["business"].get("headroom",{})
                                row["total_first_payload_mbps"]=row["aggregate_mbps"]+u.get("steady_rx_mbps",0)
                                delivered=l["bytes"]+u.get("received",0)*HEADROOM_SIZE
                                if delivered and row.get("product_cpu_s") is not None and row.get("server_product_cpu_s") is not None:
                                    row["combined_cpu_s_per_total_delivered_gib"]=(row["product_cpu_s"]+row["server_product_cpu_s"])/(delivered/2**30)
                            if WIN_ARCH:
                                delivered=l["bytes"] # summarize already counts both sent and received; peer hashes crossed above
                                row["arch_total_delivered_bytes"]=delivered
                                if delivered and row.get("product_cpu_s") is not None:row["arch_client_cpu_s_per_gib"]=row["product_cpu_s"]/(delivered/2**30)
                                if ROTATION_STRESS and row.get("udp_pair",{}).get("exact_sequence_accounting"):
                                    from m0_dual_tcp_lane_stress_udp import SIZE as STRESS_UDP_SIZE
                                    origin_udp=next(p for p in row["server"]["peers"] if p.get("kind")=="udp")
                                    udp_bytes=(origin_udp["count"]+row["business"]["udp"]["received"])*STRESS_UDP_SIZE
                                    row["arch_udp_first_delivery_bytes"]=udp_bytes
                                    row["arch_tcp_udp_first_delivery_bytes"]=delivered+udp_bytes
                                    if delivered+udp_bytes and row.get("product_cpu_s") is not None and row.get("server_product_cpu_s") is not None:
                                        row["arch_combined_cpu_s_per_tcp_udp_gib"]=(row["product_cpu_s"]+row["server_product_cpu_s"])/((delivered+udp_bytes)/2**30)
                            if row.get("product_cpu_s") is not None and l["bytes"]:row["product_cpu_s_per_gib"]=row["product_cpu_s"]/(l["bytes"]/2**30)
                            if SATURATE and l["bytes"] and row.get("server_product_cpu_s") is not None:
                                row["server_cpu_s_per_gib"]=row["server_product_cpu_s"]/(l["bytes"]/2**30)
                                if row.get("product_cpu_s") is not None:row["combined_cpu_s_per_gib"]=(row["server_product_cpu_s"]+row["product_cpu_s"])/(l["bytes"]/2**30)
                            if SATURATE and row.get("netem_delta"):
                                delta=row["netem_delta"]
                                row["outer_bytes"]=sum(delta[d]["bytes"] for d in ("eth0",UP_DEV))
                                row["outer_packets"]=sum(delta[d]["packets"] for d in ("eth0",UP_DEV))
                                row["outer_sample_seconds"]=row["netem_after"]["wall_unix"]-row["netem_before"]["wall_unix"]
                                if row["outer_sample_seconds"]>0:
                                    row["outer_down_mbps"]=delta["eth0"]["bytes"]*8/row["outer_sample_seconds"]/1e6
                                    row["outer_up_mbps"]=delta[UP_DEV]["bytes"]*8/row["outer_sample_seconds"]/1e6
                                if row.get("product_cpu_s") is not None and row["outer_bytes"]:
                                    row["product_cpu_s_per_outer_gib"]=row["product_cpu_s"]/(row["outer_bytes"]/2**30)
                                if row.get("server_product_cpu_s") is not None and row["outer_bytes"]:
                                    row["server_cpu_s_per_outer_gib"]=row["server_product_cpu_s"]/(row["outer_bytes"]/2**30)
                                    if row.get("product_cpu_s") is not None:row["combined_cpu_s_per_outer_gib"]=(row["server_product_cpu_s"]+row["product_cpu_s"])/(row["outer_bytes"]/2**30)
                    except Exception as e:
                        row["validation_error"]=repr(e)
                        if HELD_HEAD:row["status"]="HELD96_INCOMPLETE_COVERAGE_OR_FIXTURE"
                        elif WITNESS80:row["status"]="WITNESS80_INCONCLUSIVE_COVERAGE_OR_FIXTURE"
                        elif GE0_ROUTE4_PRESSURE:row["status"]="PRESSURE_NOT_QUALIFIED"
                if ROUTED_L4_UDP_DOWN_PERF:
                    perf_result=row.get("udp_tx_perf") or {"status":"NOT_RUN_BEFORE_BUSINESS"}
                    if perf_result["status"]=="RECORDED" and row["status"]!="MEASURED_UDP_ACCOUNTED":
                        perf_result={"status":"NOT_USABLE_ORIGINAL_BUSINESS_GUARD"}
                    row["udp_tx_perf"]=perf_result
                    save(d/"routed-tx-perf-result.json",perf_result)
                if UP_PROBE300:
                    measured=row["status"]=="MEASURED_EXACT" and "normal_tcp300" in row and not any(k.endswith("error") for k in row)
                    probe=row.get("up_probe300",{"status":"NOT_RUN","classification":"NO_COMPLETE_BUSINESS"})
                    safe={"business_verified":measured,"status":row["status"],
                          "probes_complete":not (probe["classification"].startswith("COVERAGE_INCOMPLETE") or probe["status"]=="NOT_RUN"),
                          "checks_failed":[k for k in row if k.endswith("error")],
                          "dual_owned_stop":bool(row.get("stop") and (row.get("server") or {}).get("stop")),
                          "owned_routes_absent":bool(row.get("route_cleanup")) and all(x.get("absent") for x in row["route_cleanup"]),
                          "windows_w1q_linux_l4_copy":measured,
                          "linux_l4_copy_scope":row.get("server_copy_scope"),
                          "measurement":row.get("normal_tcp300"),"probe":probe}
                    save(d/"up-probe300-safe.json",safe)
                    print("WBD_UP_PROBE300_SAFE_SUMMARY "+json.dumps(safe),flush=True)
                if STOCK80_TCP300:
                    accepted=row["status"]=="MEASURED_EXACT" and "normal_tcp300" in row and not any(k.endswith("error") for k in row)
                    safe={"verified":accepted,"status":row["status"],
                          "checks_failed":[k for k in row if k.endswith("error")],
                          ("windows_npcap_linux_raw" if SPLICE26_BBR else "windows_w1q_linux_l4_copy"):accepted,"dual_owned_stop":bool(row.get("stop") and (row.get("server") or {}).get("stop")),
                          "owned_routes_absent":bool(row["route_cleanup"]) and all(x.get("absent") for x in row["route_cleanup"]),
                          "measurement":row.get("normal_tcp300")}
                    if SPLICE26_BBR:safe["legacy_bbr_splice"]=row.get("legacy_bbr_splice")
                    save(d/("splice26-safe.json" if SPLICE26_BBR else "stock80-safe.json"),safe)
                    print(("WBD_SPLICE26_TCP300 " if SPLICE26_BBR else "WBD_STOCK80_TCP300 ")+json.dumps(safe),flush=True)
                save(d/"result.json",row);rows.append(row)
                save(out/"direct-batch-summary.json",{"scene":SCENE,"order":order,"rows":rows})
                print("H2615_DIRECT_CASE "+json.dumps({k:row.get(k) for k in ("arm","mode","rotation_required","status","aggregate_mbps","product_cpu_s_per_gib","product_cpu_s_per_outer_gib","outer_down_mbps","outer_up_mbps","error","task_error","validation_error","server_error","route_cleanup_error")}),flush=True)
                if ROUTED_L4_MIXED:
                    tag="UP" if ROUTED_L4_MIXED_UP else "DOWN"
                    summary={"status":row["status"],"mix":row.get("normal_routed_mix"),
                        "qdisc":row.get("netem_observed_drop_pct"),"samples":row.get("routed_netem_samples")}
                    if ROUTED_L4_MIXED_UP:summary["copy_scope"]=row.get("server_copy_scope")
                    if ROUTED_L4_MIXED_LOW_GE:summary["requested_ge_loss_pct"]=row["loss_pct"]
                    print("WBD_ROUTED_L4_NORMAL_MIXED_"+tag+" "+json.dumps(summary),flush=True)
                if ROUTED_L4_UDP_UP:
                    print("WBD_ROUTED_L4_NORMAL_UDP_UP "+json.dumps({"status":row["status"],"rates":row.get("udp_up"),
                        "qdisc":row.get("netem_observed_drop_pct"),"samples":row.get("routed_netem_samples"),
                        "copy_scope":row.get("server_copy_scope")}),flush=True)
                if ROUTED_L4_UDP_DOWN:
                    print("WBD_ROUTED_L4_NORMAL_UDP_DOWN "+json.dumps({"status":row["status"],"rates":row.get("udp_down"),
                        "qdisc":row.get("netem_observed_drop_pct"),"samples":row.get("routed_netem_samples"),
                        "copy":row.get("l4_bulk_sender")}),flush=True)
                if ROUTED_L4_UDP_DOWN_CPU:
                    print("WBD_ROUTED_L4_NORMAL_UDP_DOWN_CPU_DIAG "+json.dumps(row.get("udp_down_cpu_diag") or
                        {"status":"NOT_MEASURED","validation_error":row.get("validation_error")}),flush=True)
                if ROUTED_L4_UDP_DOWN_PERF:
                    print("WBD_ROUTED_L4_NORMAL_UDP_DOWN_TX_PERF "+json.dumps(row["udp_tx_perf"]),flush=True)
                if ROUTED_L4_OFF_GE0:
                    print("WBD_ROUTED_L4_NORMAL_OFF_GE0 "+json.dumps({k:row.get(k) for k in
                        (("status","direction","added_rtt_ms","loss_pct","netem_delta","effective_fec","l4_bulk_sender")
                         +(("server_copy_scope",) if ROUTED_L4_OFF_GE0_UP else ()))}),flush=True)
                if ROUTED_L4_GAP_DIAG:
                    print("WBD_ROUTED_L4_DOWN_DIAG "+json.dumps(row.get("routed_down_perf") or
                        {"performance":"HOLD","netem_observer_error":row.get("netem_observer_error"),
                         "validation_error":row.get("validation_error")}),flush=True)
                if WIN_ARCH_JOINT_CREDIT:
                    print("H2813_L4_CREDIT "+json.dumps({"case":i,"credit":row["server_xsk_credit"],
                        "status":row["status"],"mbps":row.get("aggregate_mbps"),"windows_cpu_s_gib":row.get("product_cpu_s_per_gib"),
                        "combined_cpu_s_gib":row.get("arch_combined_cpu_s_per_tcp_udp_gib"),
                        "udp_roundtrip_missing":(row.get("udp_pair") or {}).get("roundtrip_missing"),
                        "xsk":row.get("server",{}).get("joint_xsk_receipt"),
                        "xsk_credit":row.get("server",{}).get("joint_xsk_credit_receipt")}),flush=True)
                if GE0_LEAF_CALIBRATION and row["status"]!="MEASURED_EXACT":break
                if FOLLOW and row.get("route_cleanup_error"):break
        h.control("server","/finish")
    finally:
        try:
            try:guest.wait(25)
            except subprocess.TimeoutExpired:guest.terminate();guest.wait(8)
        finally:
            log.close()
            if app_gap_event is not None:app_gap_event.close()
            if private is not None:shutil.rmtree(private)
    accepted_status="MEASURED_IID_REPAIR" if ROUTED_IID else "MEASURED_EXACT_MIXED" if ROUTED_L4_MIXED else "MEASURED_UDP_ACCOUNTED" if (UDP_UP or ROUTED_L4_UDP) else "MEASURED_EXACT"
    return 0 if len(rows)==len(order) and all(x["status"]==accepted_status and
        (not GE0_ROUTE4_PRESSURE or not x.get("validation_error")) and
        (not STOCK80_TCP300 or ("normal_tcp300" in x and not any(k.endswith("error") for k in x))) and
        (not HELD_HEAD or DOWN_ACK_CAL or x.get("held96",{}).get("status")=="DIAGNOSTIC_ONLY") and
        (not DOWN_ACK_MODE or (not any(k.endswith("error") for k in x) and
          x.get("down_ack_chain",{}).get("status")=="DIAGNOSTIC_ONLY")) and
        (not UP_PROBE300 or ("normal_tcp300" in x and not any(k.endswith("error") for k in x) and
            x.get("up_probe300",{}).get("status")=="DIAGNOSTIC_ONLY" and not x["up_probe300"]["classification"].startswith("COVERAGE_INCOMPLETE"))) and
        (not ROUTED_L4_UDP_DOWN_PERF or x.get("udp_tx_perf",{}).get("status")=="RECORDED") for x in rows) else 2
if __name__=="__main__":
    if sys.argv[1]=="peer":service(sys.argv[2],sys.argv[3])
    elif sys.argv[1]=="guest":guest()
    else:sys.exit(windows())
