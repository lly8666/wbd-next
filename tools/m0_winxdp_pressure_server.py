"""ARM server: source-locked preset case control, no arbitrary command endpoint."""
import os,sys,json,pathlib,subprocess,time,signal,http.server,threading,hashlib,shutil
import m0_h2228_three_runner_relay as h
from m0_h2455_segments import linux_snapshot
ROOT=pathlib.Path.cwd();EXPORT=ROOT/"h2476-out/server";EXPORT.mkdir(parents=True,exist_ok=True)
PEER=os.environ["WBD_H2476_PEER"]
ROUTED_L4=os.environ.get("WBD_W3_ROUTED_L4")=="1"
WAN="wan0" if ROUTED_L4 else "eth0"
original_ns=h.ns
def local_ns(name,*args,**kw):
    if name==h.NODE:return h.root(*args,**kw)
    return original_ns(name,*args,**kw)
if not ROUTED_L4:h.ns=local_ns
TMP=pathlib.Path(os.environ["RUNNER_TEMP"])/("h2442-"+os.environ["GITHUB_RUN_ID"]);TMP.mkdir(exist_ok=True)
# W1: DrvFS-backed binaries and active logs distorted product timing.
# All live server work uses Linux-native files; publish only after Stop.
NATIVE=os.environ.get("WBD_XDP_STRESS_PHASE")=="dual-tcp-normal"
OUT=TMP/"out" if NATIVE else EXPORT
OUT.mkdir(exist_ok=True)
BUNDLE_ROOT=TMP if NATIVE else ROOT
BUNDLE=BUNDLE_ROOT/"linux-plan029-public-bundle";APP=ROOT/"tools/m0_h2442_tcp.py"
def export_receipts():
    if NATIVE:shutil.copytree(OUT,EXPORT,dirs_exist_ok=True)
def stage_bundles():
    if not NATIVE:return
    for name in ("linux-plan029-public-bundle","linux-dual-tcp-bundle","linux-dual-tcp-candidate"):
        src=ROOT/name
        if not src.is_dir():continue
        dst=BUNDLE_ROOT/name
        shutil.copytree(src,dst)
        subprocess.run(["sha256sum","-c","SHA256SUMS"],cwd=dst,check=True,stdout=subprocess.DEVNULL)
    # The actual executable, live logs and cwd must not reside on DrvFS.
    fs={k:subprocess.check_output(["stat","-f","-c","%T",str(v)],text=True).strip() for k,v in
        (("bundle_root",BUNDLE_ROOT),("output",OUT),("export",EXPORT))}
    if fs["bundle_root"] in ("9p","drvfs","fuseblk") or fs["output"]!=fs["bundle_root"] or fs["output"]==fs["export"]:
        raise RuntimeError("W1 native server filesystem not established: "+repr(fs))
    h.save(OUT/"storage.json",{"native":True,"filesystems":fs,"bundle_root":str(BUNDLE_ROOT),"output":str(OUT),"export":str(EXPORT),"fixture_sha":os.environ["GITHUB_SHA"]})
CASES=json.loads((ROOT/"tools/m0_h2442_matrix.json").read_text())
DIAG=os.environ.get("WBD_H2450_RX_DIAG")=="1"
if DIAG:
    CASES=[dict(CASES[0],isolate=iso,rcvbuf=buf) for iso,buf in [(False,0),(True,0),(True,16777216),(True,0),(False,0)]]
H2452=os.environ.get("WBD_H2452_RATE")
if H2452:
    target=int(H2452)
    assert target in (400,600)
    CASES=[dict(CASES[0],budget=target,rate=target,isolate=False,rcvbuf=b) for b in (0,67108864,67108864,0)]
DIRECT={-5:(0,0),-4:(200,0),-3:(200,67108864),-2:(200,67108864),-1:(200,0)} if H2452 else {-2:(0,0),-1:(200,0)}
SECONDS=60 if H2452 else 35
DIRECT_SECONDS=60 if H2452 else 25
H2453=os.environ.get("WBD_H2453_PACING")=="1"
DIRECT_RATES={}
if H2453:
    assert H2452
    rates=(250,400,600,250)
    CASES=[dict(CASES[0],budget=rate,rate=rate,isolate=False,rcvbuf=67108864) for rate in rates]
    DIRECT={-5:(0,0),**{i:(200,67108864) for i in (-4,-3,-2,-1)}}
    DIRECT_RATES=dict(zip((-4,-3,-2,-1),rates))
if os.environ.get("WBD_H2458_TARGETED")=="1":
    CASES=[dict(CASES[0],budget=rate,rate=rate,isolate=False,rcvbuf=67108864) for rate in (250,600,250)]
    DIRECT={-5:(0,0),-2:(200,67108864)}
    DIRECT_RATES={-2:600}

from m0_winxdp_ab_profile import cases,DIRECT,DIRECT_RATES,DIRECT_MSS,SECONDS,DIRECT_SECONDS,GUEST_PATH,clean,midpoint,drops,netem_active
from m0_winxdp_pressure_profile import CASES,SECONDS,PATH_MODE
H2452=H2453=DIAG=False
NODE=h.NODE;ORIGIN="h2442origin";procs={};logs={};current=None;folder=None
def spawn(key,ns,args,folder):
    f=(folder/(key+".log")).open("w");logs[key]=f
    prefix=[] if ns==NODE and not ROUTED_L4 else ["ip","netns","exec",ns]
    p=subprocess.Popen([*prefix,*map(str,args)],cwd=TMP if NATIVE else ROOT,stdout=f,stderr=subprocess.STDOUT,start_new_session=True);procs[key]=p;return p
def waitmark(key,marker,sec=35):
    p=procs[key];path=pathlib.Path(logs[key].name);t=time.monotonic()+sec
    while marker not in path.read_text(errors="replace"):
        if p.poll() is not None or time.monotonic()>t:raise RuntimeError(key+" not ready: "+path.read_text(errors="replace")[-500:])
        time.sleep(.2)
def stop(key):
    p=procs.pop(key,None)
    if p and p.poll() is None:
        subprocess.run(["sudo","-n","kill","-TERM","--",str(-p.pid)],capture_output=True)
        try:p.wait(15)
        except subprocess.TimeoutExpired:
            if key=="server" and NATIVE:
                # Failed Stop: capture the actual Go goroutine stack before
                # the existing forced cleanup. Never turn timeout into PASS.
                print("FIXTURE_STOP_TIMEOUT_15S_SIGQUIT",file=logs[key],flush=True)
                subprocess.run(["sudo","-n","kill","-QUIT","--",str(p.pid)],capture_output=True)
                try:p.wait(3)
                except subprocess.TimeoutExpired:pass
            if p.poll() is None:
                subprocess.run(["sudo","-n","kill","-KILL","--",str(-p.pid)],capture_output=True);p.wait(5)
    if key in logs:logs.pop(key).close()
    return p.returncode if p else None
def setup():
    stage_bundles()
    h.root("ip","netns","add",ORIGIN)
    h.root("ip","link","add","h2442exit","type","veth","peer","name","h2442app")
    h.root("ip","link","set","h2442app","netns",ORIGIN)
    if ROUTED_L4:h.root("ip","link","set","h2442exit","netns",NODE)
    h.ns(NODE,"ip","addr","add","192.0.2.1/24","dev","h2442exit");h.ns(NODE,"ip","link","set","h2442exit","up")
    for a in (("link","set","lo","up"),("addr","add","192.0.2.2/24","dev","h2442app"),("link","set","h2442app","up"),("route","add","default","via","192.0.2.1")):h.ns(ORIGIN,"ip",*a)
    if any(c.get("real_ip_direct") for c in CASES):
        h.ns(ORIGIN,"ip","addr","add","192.0.2.3/24","dev","h2442app")
    h.ns(NODE,"sysctl","-qw","net.ipv4.ip_forward=1")
    for ns in (NODE,ORIGIN):
        for k,v in (("net.ipv4.tcp_rmem","4096 87380 67108864"),("net.ipv4.tcp_wmem","4096 65536 67108864"),("net.core.rmem_max","67108864"),("net.core.wmem_max","67108864")):h.ns(ns,"sysctl","-qw",k+"="+v)
    h.ns(ORIGIN,"sysctl","-qw","net.ipv4.tcp_congestion_control=cubic")
    h.ns(ORIGIN,"tc","qdisc","replace","dev","h2442app","root","fq")
    if any(c.get("path_mode",PATH_MODE)=="bbr" for c in CASES):
        h.root("modprobe","tcp_bbr",allow_fail=True)
        if "bbr" not in h.root("sysctl","-n","net.ipv4.tcp_available_congestion_control").stdout.split():raise RuntimeError("WSL BBR unavailable; no fallback")
    subprocess.run(["openssl","req","-x509","-newkey","rsa:2048","-sha256","-days","1","-nodes","-keyout",str(TMP/"key.pem"),"-out",str(OUT/"cert.pem"),"-subj","/CN=wbd-h2228.example.test","-addext","subjectAltName=DNS:wbd-h2228.example.test"],check=True,capture_output=True)
    (TMP/"route-key.hex").write_text(hashlib.sha256(("H2442-TEST-ONLY/"+os.environ["GITHUB_RUN_ID"]+"/"+os.environ["GITHUB_SHA"]).encode()).hexdigest()+"\n")
    (TMP/"users.json").write_text(json.dumps({"bench":"H2442-ONLY"}));(TMP/"leases.json").write_text(json.dumps({"bench":"10.66.0.2/32"}))
    for p in (TMP/"key.pem",TMP/"route-key.hex",TMP/"users.json",TMP/"leases.json"):p.chmod(0o600)
def sample():
    d={"host_stat":pathlib.Path("/proc/stat").read_text(),"psi":pathlib.Path("/proc/pressure/cpu").read_text(),"wan":json.loads(h.ns(NODE,"ip","-s","-j","link","show","dev",WAN).stdout),"ss":h.ns(NODE,"ss","-tinm").stdout,"wan_qdisc":h.ns(NODE,"tc","-s","qdisc","show","dev",WAN).stdout,"tun_qdisc":h.ns(NODE,"tc","-s","qdisc","show","dev","wbds0",allow_fail=True).stdout}
    if os.environ.get("WBD_H2455_SEGMENTS"):
        d["node_segments"]=linux_snapshot(NODE)
        d["host_segments"]=linux_snapshot()
        d["origin_segments"]=linux_snapshot(ORIGIN)
    return d
def start(i):
    global current,folder
    assert current is None and (i in DIRECT or 0<=i<len(CASES))
    current=i;folder=OUT/("case-"+str(i));folder.mkdir(exist_ok=False)
    if i<0:
        spawn("source",NODE,["env","H2479_BARE_MSS="+str(DIRECT_MSS[i]),sys.executable,ROOT/"tools/m0_h2479_tcp.py","source",PEER,5202,DIRECT_RATES.get(i,0),"bbr",DIRECT_SECONDS],folder);waitmark("source","SOURCE_READY")
    else:
        c=CASES[i];cap=c["rate"]*125000
        path=CASES[i].get("path_mode",PATH_MODE)
        proxy=["--tcp-proxy-cc","bbr","--tcp-proxy-port","46180"] if path=="bbr" else []
        dual=os.environ.get("WBD_XDP_STRESS_PHASE")=="dual-tcp-normal"
        bundle=BUNDLE_ROOT/("linux-dual-tcp-candidate" if c.get("server_variant")=="candidate" else "linux-dual-tcp-bundle") if path=="rust" else BUNDLE
        pacing=(["WBD_M0_ACK_PROBE=2"] if path=="rust" else []) if dual or os.environ.get("WBD_XDP_SINGLE_WIDE")=="bbr-path" else ["WBD_M0_SPLICE_PACING_AB="+str(cap)]
        if "joint_xsk" in c:
            pacing.append("WBD_M0_NATIVE_EDT=0")
            if c["joint_xsk"]:
                hop="WBD_W3_ROUTED_L4_NEXT_HOP" if ROUTED_L4 else "WBD_W3_ARCH_HOST_MAC"
                pacing.extend(["WBD_M0_ARCH_XSK_NEXT_HOP="+os.environ[hop],"WBD_M0_ARCH_XSK_PEER="+os.environ["WBD_W3_HOST"]])
                if c.get("joint_xsk_credit"):pacing.append("WBD_M0_ARCH_L7=1")
        if "fec_pipeline" in c:pacing.append("WBD_FEC_MAX_PIPELINE="+c["fec_pipeline"])
        if c.get("trace"):pacing.append("WBD_M0_TRACE_RETRANS=1")
        if c.get("inner_stall"):pacing.append("WBD_M0_INNER_STALL_TRACE=1")
        if c.get("native_pace_quantum8"):pacing.append("WBD_M0_NATIVE_PACE_QUANTUM8=1")
        spawn("server",NODE,["env","LD_LIBRARY_PATH="+str(bundle),"WBD_SHARED_TUN_ROUTE_DIAG=1",*pacing,bundle/"wbd-v4-server","--raw-interface",WAN,"--local-ip",PEER,"--local-port","443","--tun-name","wbds0","--tun-ipv4","10.66.0.1/24","--server-name","wbd-h2228.example.test","--route-key-hex-file",TMP/"route-key.hex","--users-file",TMP/"users.json","--lease-pool","10.66.0.128/25","--manual-client-leases-file",TMP/"leases.json","--tls-cert",OUT/"cert.pem","--tls-key",TMP/"key.pem","--mode","shared","--peer-persona","legacy" if os.environ.get("WBD_H2455_SEGMENTS")=="linux" else "windows11","--outer-repair",c.get("outer_repair","on"),"--outer-mtu",str(c["mtu"]),"--tun-fq-maxrate-mbps","0",*proxy],folder)
        # H2480 --mode shared also follows the real mixed Normal admission.
        waitmark("server","V4_PUBLIC_MIXED_MULTI_SERVER_READY")
        if path=="bbr":waitmark("server","WBD_TCP_SPLICE_READY")
        else:
            # Isolate only the owned test TUN's forwarding, not host traffic.
            h.ns(NODE,"iptables","-I","FORWARD","1","-i","wbds0","!","-d","192.0.2.2/32","-j","DROP")
            (folder/"fixture-forward-owner").write_text("1")
        h.ns(NODE,"tc","qdisc","replace","dev","wbds0","root","fq","flow_limit","256")
        h.save(folder/"origin-route.json",{"route":h.ns(NODE,"ip","route","get","192.0.2.2").stdout})
        spawn("probe",ORIGIN if c.get("real_ip_direct") else NODE,[sys.executable,APP,"probe","192.0.2.2" if c.get("real_ip_direct") else "10.66.0.1",45901],folder);waitmark("probe","PROBE_READY")
        spawn("source",ORIGIN,[sys.executable,ROOT/"tools/m0_winxdp_pressure_tcp.py","192.0.2.2",5400,SECONDS,c["rate"],c["direction"],c["streams"]],folder);waitmark("source","SOURCE_READY")
        if c.get("real_ip_direct"):
            spawn("direct-echo",ORIGIN,[sys.executable,ROOT/"tools/m0_w2_direct_echo.py","192.0.2.3","5401"],folder)
            waitmark("direct-echo","DIRECT_ECHO_READY")
    h.save(folder/"before.json",sample());return {"case":i,"ready":True}
def close():
    global current
    assert current is not None
    h.save(folder/"after.json",sample())
    p=procs.get("source")
    if p:
        try:p.wait(20)
        except subprocess.TimeoutExpired:pass
    if (folder/"fixture-forward-owner").exists():
        h.ns(NODE,"iptables","-D","FORWARD","-i","wbds0","!","-d","192.0.2.2/32","-j","DROP")
        (folder/"fixture-forward-owner").unlink()
    rc={k:stop(k) for k in list(procs)}
    result={"case":current,"rc":rc}
    try:result["source"]=json.loads((folder/"source.log").read_text().splitlines()[-1])
    except Exception:result["source"]=None
    if current>=0:
        if CASES[current].get("real_ip_direct"):
            try:result["direct_echo"]=json.loads((folder/"direct-echo.log").read_text().splitlines()[-1])
            except Exception:result["direct_echo"]=None
        s=(folder/"server.log").read_text(errors="replace")
        path=CASES[current].get("path_mode",PATH_MODE)
        app_port=5402 if CASES[current].get("splice26_bbr") else 5400
        accepts=s.count(f"WBD_TCP_SPLICE_ACCEPT target=192.0.2.2:{app_port} cc=bbr")
        proxy_stop="WBD_TCP_SPLICE_STOP error=<nil>" in s
        if CASES[current].get("server_variant") or NATIVE:
            import re
            bundle=BUNDLE_ROOT/("linux-dual-tcp-candidate" if CASES[current].get("server_variant")=="candidate" else "linux-dual-tcp-bundle") if path=="rust" else BUNDLE
            result["server_identity"]=json.loads((bundle/"manifest.json").read_text())
            if NATIVE:result["server_storage"]=json.loads((OUT/"storage.json").read_text())
            def receipt(marker):
                lines=[x for x in s.splitlines() if marker in x]
                return {k:int(v) for k,v in re.findall(r"(\w+)=(\d+)",lines[-1])} if lines else {}
            result["tcp_ingress"]=receipt("WBD_M0_TCP_INGRESS offered=")
            result["tcp_ingress_service"]=receipt("WBD_M0_TCP_INGRESS_SERVICE_STOP ")
            result["cipher_receipt"]=[l for l in s.splitlines() if "V4_PUBLIC_PER_CLIENT_NORMAL_FEC_READY " in l]
        if "joint_xsk" in CASES[current]:
            result["joint_xsk_receipt"]=[l for l in s.splitlines() if "WBD_M0_ARCH_L4" in l]
        if "joint_xsk_credit" in CASES[current]:
            result["joint_xsk_credit_receipt"]=[l for l in s.splitlines() if "WBD_M0_ARCH_L7" in l]
        if "fec_pipeline" in CASES[current]:
            result["pipeline_start"]=[l for l in s.splitlines() if "WBD_FEC_MAX_PIPELINE_START " in l]
            result["pipeline_stop"]=[l for l in s.splitlines() if "WBD_FEC_MAX_PIPELINE_STOP " in l]
        if "fixed_grade" in CASES[current]:
            result["fixed_grade_readback"]=[int(x) for x in re.findall(r"V4_PUBLIC_MIXED_NORMAL_FEC_EFFECTIVE mode=fixed profile=(\d+) requested=1 applied=1",s)]
        result.update(path_mode=path,splice_bbr_accepts=accepts,splice_stop=proxy_stop,
            path_ok=(("WBD_DUAL_RUST_TCP_OWNER_START" in s and "WBD_DUAL_TCP_WIRE role=server" in s and "WBD_TCP_SPLICE_READY" not in s) if path=="rust" else accepts>=CASES[current]["streams"] and proxy_stop if path=="bbr" else "V4_PUBLIC_SERVER_MASQUERADE_APPLIED" in s and "WBD_TCP_SPLICE_READY" not in s),
            pacing_ok=(path in ("nat","rust") or ("WBD_TCP_SPLICE_PACING " not in s if os.environ.get("WBD_XDP_STRESS_PHASE")=="dual-tcp-normal" or os.environ.get("WBD_XDP_SINGLE_WIDE")=="bbr-path" else "bytes_per_s="+str(CASES[current]["rate"]*125000) in s)),
            stop=("V4_PUBLIC_MIXED_NORMAL_STOP_DRAINED reason=server-close remaining_flows=0" in s
                  if CASES[current].get("splice26_bbr") else "V4_PUBLIC_NATIVE_STOP_DRAINED" in s or "V4_PUBLIC_SHARED_TUN_STOP" in s),
            panic="panicked at" in s,inbox1024="slots=1024 " in s)
    h.save(folder/"result.json",result)
    if NATIVE:shutil.copytree(folder,EXPORT/folder.name,dirs_exist_ok=True)
    current=None;return result
def product_cpu():
    pid=procs["server"].pid
    exe=os.readlink("/proc/"+str(pid)+"/exe")
    assert pathlib.Path(exe).name=="wbd-v4-server",exe
    fields=pathlib.Path("/proc/"+str(pid)+"/stat").read_text().rsplit(")",1)[1].split()
    return {"pid":pid,"exe":exe,"start_ticks":int(fields[19]),"cpu_ticks":int(fields[11])+int(fields[12]),"hz":os.sysconf("SC_CLK_TCK"),"monotonic_ns":time.monotonic_ns()}
class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self,*args):pass
    def do_POST(self):
        if self.client_address[0]!=peer["tail_ip"] or self.headers.get("X-H2228-Token")!=relay["control_token"]:self.send_error(403);return
        try:
            if self.path=="/start":
                body=json.loads(self.rfile.read(int(self.headers["Content-Length"])))
                result=start(int(body["case"]))
            elif self.path=="/cpu":result=product_cpu()
            elif self.path=="/sample":
                result=sample()
            elif self.path=="/stop":result=close()
            elif self.path=="/finish":
                assert current is None;result={"finished":True};threading.Thread(target=self.server.shutdown,daemon=True).start()
            else:raise ValueError("path")
            raw=json.dumps(result).encode();self.send_response(200);self.send_header("Content-Length",str(len(raw)));self.end_headers();self.wfile.write(raw)
        except Exception as e:
            self.send_error(500,repr(e)[:350])
if __name__=="__main__":
    peer={"tail_ip":"127.0.0.1"};relay={"control_token":os.environ["GITHUB_RUN_ID"]+"-local"}
    try:
        setup()
        with http.server.ThreadingHTTPServer(("127.0.0.1",18727),Handler) as s:
            h.save(OUT/"server-ready.json",{"source_sha":os.environ["GITHUB_SHA"],"run_id":os.environ["GITHUB_RUN_ID"],"real_wbd_server_ready":True,"scope":"control_bound_before_native_case"})
            # Windows needs the public certificate and ready receipt before dialing.
            # No live process log is copied while a measured case runs.
            export_receipts()
            print("H2442_SERVER_CONTROL_READY",flush=True);s.serve_forever()
    finally:
        if folder is not None and (folder/"fixture-forward-owner").exists():
            h.ns(NODE,"iptables","-D","FORWARD","-i","wbds0","!","-d","192.0.2.2/32","-j","DROP",allow_fail=True)
        for k in list(procs):stop(k)
        h.root("ip","netns","del",ORIGIN,allow_fail=True)
        h.root("ip","link","del","h2442exit",allow_fail=True)
        try:export_receipts()
        finally:shutil.rmtree(TMP,ignore_errors=True)
