#!/usr/bin/env python3
"""Real Linux WBD client/server and TCP origin inside disposable ARM namespaces."""
import hashlib
import json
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
STAT_FIELDS="all eligible dropped pure pure_dropped data data_dropped pairs first_missing both_missing gso clock_skew group last_ns open".split()
LEASE=re.compile(r"V4_PUBLIC_LEASE_APPLIED role=client .*?os_readback=(10\.66\.\d+\.\d+)/32")
SELECTED=("V4_ORIGINAL_GO_CLIENT_NATIVE_READY","V4_PUBLIC_MULTI_SESSION_READY",
          "WBD_FEC_MAX_PIPELINE_START","WBD_FEC_IDLE_REPAIR_SPREAD","WBD_FEC_MAX_PIPELINE_STOP",
          "WBD_H3066_FIXED_REPAIR_STOP","V4_PUBLIC_RX_CHAIN","V4_PUBLIC_TX_CHAIN",
          "V4_PUBLIC_FEC2_RX_CAP","WBD_DUAL_TCP_WIRE","V4_PUBLIC_SHARED_TUN_STOP","WBD_M0_L4_RING_OPEN")

def origin():
    with socket.socket() as server:
        server.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)
        server.bind((ORIGIN,PORT));server.listen(1)
        print("ORIGIN_READY",flush=True)
        conn,_=server.accept()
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
            print(json.dumps({"source_bytes_accepted":sent}),flush=True)

def consumer(seconds):
    start=time.monotonic();deadline=start+seconds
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
    print(json.dumps({"bytes":seen,"measurement_s":end-start,
        "mbps":seen*8/seconds/1e6,"steady_mbps":steady*8/max(1,seconds-4)/1e6,
        "steady_bytes":steady,"first_data_ms":None if first is None else (first-start)*1000,
        "complete_window":end>=deadline-.05,"error":error,"body_verified":seen>0}))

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
    order="ABCCBA" if confirm else ORDER
    scenes={k:v for k,v in SCENES.items() if not confirm or k!="ack-clean"}
    result={"source":sha,"replica":replica,"arch":platform.machine(),"cpu":cpu,"order":order,"confirm":confirm,
            "seconds_per_leg":seconds,"phase":"setup","cases":[],"errors":[]}
    runtime_env=dict(os.environ,LD_LIBRARY_PATH=str(binpath))
    runtime_env.pop("WBD_FEC_IDLE_REPAIR_SPREAD",None)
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

    def spawn(role,where,log,*args,variant=None,app=False):
        spec=dict(runtime_env)
        if variant is not None:spec["WBD_FEC_IDLE_REPAIR_SPREAD"]=variant
        with log.open("w") as f:
            p=subprocess.Popen(["ip","netns","exec",ns[where],"taskset","-c",str(cpu["app" if app else where]),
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
        for d in ("rs","rc"):run("tc","qdisc","add","dev",d,"root","netem","limit","10000","delay","200ms",at="r")
        ping=run("env","LC_ALL=C","ping","-4","-n","-i","0.25","-c","5","-W","2",SERVER,at="c")
        samples=[float(v) for v in re.findall(r"time[=<]([0-9.]+)\s*ms",ping.stdout)]
        result["rtt_probe_ms_each"]=samples
        print("H3134_MEASURED_RTT "+json.dumps({"samples":samples,"ping":ping.stdout}),flush=True)
        if len(samples)!=5 or not all(380<=v<=440 for v in samples):
            raise RuntimeError("400 ms path not verified: "+str(samples))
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
                policy,label=MODES[variant]
                seed=(0x31350000 if confirm else 0x31340000)+replica*1000+(
                    0 if confirm else si*10)+int(leg>=len(order)//2)
                attempt={"scenario":name,"leg":leg,"variant":variant,"policy":label,
                         "seed":seed,"stage":"start","client_port":port,"endpoint_cpus":cpu}
                result["cases"].append(attempt)
                pin_dir=pinbase/f"trial{index}"
                common=["--raw-interface","uplink","--outer-mtu","1300","--server-name",SITE,
                        "--route-key-hex-file",tmp/"route.hex","--mode","fec-fixed","--fec-profile","6"]
                try:
                    spawn("s","s",tmp/f"s{index}.log",binpath/"wbd-v4-server","--local-ip",SERVER,
                          "--local-port","443","--tun-name","wbdfecs0","--tun-ipv4","10.66.0.1/24",
                          "--lease-pool","10.66.0.128/25","--users-file",tmp/"users.json","--full-cone=false",
                          "--tls-cert",tmp/"tls.crt","--tls-key",tmp/"tls.key",*common,variant=policy)
                    wait("s",lambda x:"V4_PUBLIC_MULTI_SERVER_READY" in x)
                    spawn("c","c",tmp/f"c{index}.log",binpath/"wbd-v4-client","--local-ip",CLIENT,
                          "--local-port",port,"--peer-ip",SERVER,"--peer-port","443",
                          "--tun-name","wbdfeccl0","--auto-ip","--installation-id-file",tmp/"install",
                          "--tls-verify-server","--tls-ca-pem",tmp/"tls.crt","--username","lab",
                          "--password-file",tmp/"pw",*common)
                    log=wait("c",lambda x:"V4_ORIGINAL_GO_CLIENT_NATIVE_READY" in x and bool(LEASE.search(x)))
                    lease=LEASE.search(log)[1]
                    wait("s",lambda x:"V4_PUBLIC_MULTI_SESSION_READY" in x)
                    run("ip","route","replace",ORIGIN+"/32","dev","wbdfeccl0","src",lease,at="c")
                    route=run("ip","route","get",ORIGIN,at="c").stdout
                    if "dev wbdfeccl0" not in route:raise RuntimeError("the application did not select the authenticated TUN")
                    attempt["stage"]="both_ready";attempt["route_and_peer_verified"]=True
                    spawn("origin","s",tmp/f"o{index}.log",sys.executable,"-u",SELF,"origin",app=True)
                    wait("origin",lambda x:"ORIGIN_READY" in x,8)
                    install(pin_dir);ctrl(pin_dir,ack_mode,port,seed,1)
                    out=run("taskset","-c",str(cpu["app"]),sys.executable,SELF,"consumer",seconds,
                            at="c",timeout=seconds+7)
                    attempt["tcp"]=json.loads(out.stdout.rstrip().splitlines()[-1])
                    ctrl(pin_dir,ack_mode,port,seed,0)
                    attempt["down"]=counters(pin_dir,0);attempt["reverse"]=counters(pin_dir,1)
                    for row in ("down","reverse"):
                        if attempt[row]["gso"] or attempt[row]["clock_skew"]:
                            raise RuntimeError("invalid impairment observation: GSO segments or nonmonotone timestamps")
                    if attempt["down"]["eligible"]<40:
                        raise RuntimeError("too few real downlink samples")
                    if ack_mode==0 and attempt["reverse"]["dropped"] or ack_mode==1 and attempt["reverse"]["data_dropped"]:
                        raise RuntimeError("reverse classifier is out of scope")
                    attempt["stage"]="traffic_observed"
                except Exception as exc:
                    attempt["failure"]=str(exc)[:1800]
                finally:
                    clean_filter(pin_dir)
                    o_rc,o_text=stop("origin");c_rc,c_text=stop("c");s_rc,s_text=stop("s")
                    attempt["stopped"]=[c_rc,s_rc]
                    attempt["native"]={k:[line for line in log.splitlines() if any(x in line for x in SELECTED)][-24:]
                                       for k,log in (("client",c_text),("server",s_text))}
                    if attempt["stage"]=="traffic_observed":
                        if "WBD_FEC_MAX_PIPELINE_START depth=2" not in s_text:
                            attempt["failure"]="native FEC writer was not observed"
                        if policy is not None and f"policy={label} " not in s_text:
                            attempt["failure"]="requested native policy was not observed"
                        if policy is None and "WBD_FEC_IDLE_REPAIR_SPREAD active=" in s_text:
                            attempt["failure"]="baseline inadvertently enabled the test strategy"
                        if c_rc!=0 or s_rc!=0:
                            attempt["failure"]="client or server Stop did not finish normally"
                    status()
                    summary={"scene":name,"leg":leg,"mode":variant,"stage":attempt["stage"],
                             "tcp":attempt.get("tcp"),"down":attempt.get("down"),"reverse":attempt.get("reverse"),
                             "failure":attempt.get("failure"),"stop":attempt["stopped"]}
                    print("H3134_LIVE_LEG "+json.dumps(summary,separators=(",",":")),flush=True)
                if "failure" in attempt:
                    raise RuntimeError(f"{name} {variant} {leg}: {attempt['failure']}")

        batches={}
        for scene in scenes:
            cases=[c for c in result["cases"] if c["scenario"]==scene]
            metrics={}
            for v in dict.fromkeys(order):
                _,label=MODES[v]
                pairs=[c for c in cases if c["variant"]==v]
                assert len(pairs)==2
                metrics[label]={k:statistics.median(t["tcp"][k] for t in pairs)
                    for k in ("mbps","steady_mbps","bytes") if all(t["tcp"].get(k) is not None for t in pairs)}
                metrics[label]["first_data_ms_each"]=[t["tcp"]["first_data_ms"] for t in pairs]
                metrics[label]["body_verified_each"]=[t["tcp"]["body_verified"] for t in pairs]
                for direction in ("down","reverse"):
                    metrics[label][direction]={k:sum(c[direction][k] for c in pairs)
                        for k in ("all","eligible","dropped","pairs","first_missing","both_missing","pure_dropped","data_dropped")}
            batches[scene]=metrics
            print("H3134_LIVE_SUMMARY "+json.dumps({"scene":scene,"results":metrics},separators=(",",":")),flush=True)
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
    elif sys.argv[1]=="consumer":consumer(float(sys.argv[2]))
    else:runner(Path(sys.argv[1]),Path(sys.argv[2]),Path(sys.argv[3]),sys.argv[4],int(sys.argv[5]),float(sys.argv[6]))
