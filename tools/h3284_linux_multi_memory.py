#!/usr/bin/env python3
"""H3284: actual two leases on one server; A idle/retire cannot reclaim B's busy process."""
import hashlib,json,os,pathlib,re,secrets,socket,subprocess as sp,sys,tempfile,threading,time,traceback,statistics as st
import h3284_linux_memory as h
P=pathlib.Path
HOST=h.HOST
APP=h.SELF
A_SECONDS=30
B_SECONDS=270
A_IDLE=75
B_IDLE=120
RETIRE=125
def account(out,origin,client,seconds):
    rows=[]
    for k in (origin,client):
        rows.append(json.loads(next(l[len("APP_RESULT "):] for l in h.read(out/(k+".log")).splitlines() if l.startswith("APP_RESULT "))))
    x,y=rows;flows=[]
    for i,(a,b) in enumerate(zip(x["flows"],y["flows"])):
        tx,rx=(b,a) if i<4 else (a,b)
        flows.append(dict(flow=i,direction="up" if i<4 else "down",exact=tx["bytes"]==rx["bytes"] and tx["sha256"]==rx["sha256"] and tx["end"]==rx["end"]=="eof" and not tx["errors"] and not rx["errors"],bytes=rx["bytes"],sha=rx["sha256"],rx_bins=rx["bins"],tx_errors=tx["errors"],rx_errors=rx["errors"]))
    udp={"up":dict(offered=y["udp"]["offered"],received=x["udp"]["received"],rx_bins=x["udp"]["rx_by_s"],latency=x["udp"]["latency"],offer_qualified=y["udp"]["offered"]>=.95*h.PPS*seconds),
         "down":dict(offered=x["udp"]["offered"],received=y["udp"]["received"],rx_bins=y["udp"]["rx_by_s"],latency=y["udp"]["latency"],offer_qualified=x["udp"]["offered"]>=.95*h.PPS*seconds)}
    return dict(seconds=seconds,flows=flows,udp=udp,tcp_mbps={d:sum(sum(f["rx_bins"][:seconds]) for f in flows if f["direction"]==d)*8/seconds/1e6 for d in ("up","down")})
def runner(root,out,product,binary):
    out.mkdir(parents=True,exist_ok=True)
    r=dict(product_source=product,binary_source=binary,mode="fixed",condition="weak",variant="candidate",stage_markers=[],stop={},errors=[])
    procs={};created=[];links=[];log_threads=[];secret=tempfile.TemporaryDirectory(prefix="h3284-multi-");tmp=P(secret.name)
    tag=secrets.token_hex(3);names={k:"h3284-"+k+"-"+tag for k in "absro"};phase="setup";halt=threading.Event();sampler=None;lease={}
    env={k:v for k,v in os.environ.items() if not k.startswith(("WBD_","MALLOC_")) and k not in ("GODEBUG","GOGC","GOMEMLIMIT","LD_PRELOAD")};env["LD_LIBRARY_PATH"]=str(root)
    native_env=dict(env,GODEBUG="gctrace=1")
    under=dict(a="10.25.2.2",b="10.25.3.2",s="10.25.1.2")
    def call(at,*args,check=True,timeout=18):
        return sp.run((["ip","netns","exec",names[at]] if at else [])+list(map(str,args)),capture_output=True,text=True,check=check,timeout=timeout,env=env)
    def start(key,at,*args,native=False):
        cmd=["ip","netns","exec",names[at]]+list(map(str,args))
        if native:
            p=sp.Popen(cmd,stdout=sp.PIPE,stderr=sp.STDOUT,env=native_env)
            def read_log():
                with (out/(key+".log")).open("wb",buffering=0) as raw,(out/(key+"-events.jsonl")).open("w",buffering=1) as timed:
                    for b in iter(p.stdout.readline,b""):
                        raw.write(b);timed.write(json.dumps(dict(monotonic_ns=h.now(),epoch_ns=time.time_ns(),phase=phase,line=b.decode(errors="replace").rstrip()))+"\n")
            t=threading.Thread(target=read_log,daemon=True);t.start();log_threads.append(t)
        else:
            with (out/(key+".log")).open("w") as f:p=sp.Popen(cmd,stdout=f,stderr=sp.STDOUT,env=env)
        procs[key]=p;return p
    def log(key):return h.read(out/(key+".log"))
    def wait(key,mark,timeout=30):
        end=time.monotonic()+timeout
        while time.monotonic()<end:
            if mark in log(key):return
            if procs[key].poll() is not None:raise RuntimeError(key+" early exit "+log(key)[-1200:])
            time.sleep(.1)
        raise RuntimeError(key+" timeout "+mark)
    def stop(key):
        p=procs.get(key)
        if p is None:return None
        if p.poll() is None:p.terminate()
        try:return p.wait(20)
        except sp.TimeoutExpired:p.kill();p.wait();return "FORCED"
    def pair(left,right,a,b,lip,rip):
        x,y="x"+a+tag,"y"+b+tag
        call(None,"ip","link","add",x,"type","veth","peer","name",y);links.extend([x,y])
        for l,n,dev,ip in ((x,left,a,lip),(y,right,b,rip)):
            call(None,"ip","link","set",l,"netns",names[n]);links.remove(l)
            call(n,"ip","link","set",l,"name",dev);call(n,"ip","addr","add",ip,"dev",dev);call(n,"ip","link","set",dev,"up")
            call(n,"ethtool","-K",dev,"gro","off","gso","off","tso","off")
    def sample():
        with (out/"samples.jsonl").open("w",buffering=1) as f:
            deadline=time.monotonic()
            while not halt.is_set():
                try:
                    p={role:h.sample_proc(procs[role].pid) for role in ("server","a","b") if role in procs and procs[role].poll() is None}
                    f.write(json.dumps(dict(monotonic_ns=h.now(),epoch_ns=time.time_ns(),phase=phase,process=p,host_cpu=h.read("/proc/stat").split("intr")[0]))+"\n")
                except Exception as e:f.write(json.dumps(dict(monotonic_ns=h.now(),phase=phase,error=repr(e)))+"\n")
                deadline+=1;halt.wait(max(0,deadline-time.monotonic()))
    def mark(label):
        nonlocal phase
        phase=label;r["stage_markers"].append(dict(phase=label,monotonic_ns=h.now(),epoch_ns=time.time_ns()))
        snap={role:dict(proc=h.sample_proc(procs[role].pid),mapping=h.map_summary(procs[role].pid)) for role in ("server","a","b") if role in procs and procs[role].poll() is None}
        h.save(out/(label+"-snapshot.json"),snap);h.save(out/"receipt.json",r)
    def routes(n):return call("s","ip","-4","-o","-N","route","show","exact",lease[n]+"/32").stdout.strip()
    common=["--server-name","h3284.example.test","--route-key-hex-file",tmp/"route.hex","--outer-mtu",1460,"--mode","fec-fixed","--fec-profile","6"]
    def connect(n):
        p=start(n,n,root/"wbd-v4-client","--raw-interface","wan0","--local-ip",under[n],"--local-port",44100 if n=="a" else 44200,"--peer-ip",under["s"],"--peer-port",443,"--tun-name","wbdc"+n,"--username",n,"--password-file",tmp/(n+".pw"),"--auto-ip","--installation-id-file",tmp/(n+".install"),"--tls-ca-pem",tmp/"cert.pem","--tls-verify-server","--rotation-interval","0s",*common,native=True)
        wait(n,"V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client")
        lease[n]=next(x["local"] for x in json.loads(call(n,"ip","-j","-4","addr","show","dev","wbdc"+n).stdout)[0]["addr_info"] if x["family"]=="inet")
        wait("server","H3281_LEASE_ROUTE_MTU_PUBLISHED lease="+lease[n]);call(n,"ip","route","replace",HOST+"/32","dev","wbdc"+n)
        return p
    try:
        for n in names:
            call(None,"ip","netns","add",names[n]);created.append(n);call(n,"ip","link","set","lo","up")
        pair("a","r","wan0","ra0","10.25.2.2/30","10.25.2.1/30")
        pair("b","r","wan0","rb0","10.25.3.2/30","10.25.3.1/30")
        pair("s","r","wan0","rs0","10.25.1.2/30","10.25.1.1/30")
        pair("s","o","lan","origin","10.90.0.1/24",HOST+"/24")
        call("r","sysctl","-qw","net.ipv4.ip_forward=1");call("r","iptables","-P","FORWARD","ACCEPT")
        call("a","ip","route","add","10.25.1.0/30","via","10.25.2.1")
        call("b","ip","route","add","10.25.1.0/30","via","10.25.3.1")
        call("s","ip","route","add","10.25.2.0/30","via","10.25.1.1");call("s","ip","route","add","10.25.3.0/30","via","10.25.1.1")
        call("o","ip","route","add","10.66.0.0/24","via","10.90.0.1")
        call("s","sysctl","-qw","net.ipv4.ip_forward=1");call("s","iptables","-P","FORWARD","DROP")
        for a,b in (("lan","wbds0"),("wbds0","lan")):call("s","iptables","-A","FORWARD","-i",a,"-o",b,"-j","ACCEPT")
        for n,flag in (("a","--dport"),("b","--dport"),("s","--sport")):call(n,"iptables","-A","OUTPUT","-o","wan0","-p","tcp",flag,"443","--tcp-flags","RST","RST","-j","DROP")
        r["underlay"]={n:call(n,"ping","-c","2","-W","2",under["s"]).stdout for n in ("a","b")}
        users={n:secrets.token_hex(20) for n in ("a","b")};(tmp/"users.json").write_text(json.dumps(users));(tmp/"users.json").chmod(0o600)
        for n,pw in users.items():(tmp/(n+".pw")).write_text(pw);(tmp/(n+".pw")).chmod(0o600)
        call("s","openssl","req","-x509","-newkey","rsa:2048","-sha256","-days","1","-nodes","-keyout",tmp/"key.pem","-out",tmp/"cert.pem","-subj","/CN=h3284.example.test","-addext","subjectAltName=DNS:h3284.example.test")
        call("s",root/"wbd-v4-server","--init-route-key-file",tmp/"route.hex")
        server=start("server","s",root/"wbd-v4-server","--raw-interface","wan0","--local-ip",under["s"],"--local-port",443,"--tun-name","wbds0","--tun-ipv4","10.66.0.1/24","--lease-pool","10.66.0.128/25","--users-file",tmp/"users.json","--tls-cert",tmp/"cert.pem","--tls-key",tmp/"key.pem","--full-cone=false",*common,native=True)
        wait("server","V4_PUBLIC_MULTI_SERVER_READY role=server")
        sampler=threading.Thread(target=sample,daemon=True);sampler.start();mark("server-cold");time.sleep(8)
        a,b=connect("a"),connect("b");assert lease["a"]!=lease["b"]
        r["leases"]=dict(lease);r["owned_routes"]={n:routes(n) for n in ("a","b")};r["server_starttime"]=h.proc_stat(f"/proc/{server.pid}/stat")["starttime"]
        r["native_env"]={role:{k:v for k,v in (item.split("=",1) for item in h.read(f"/proc/{p.pid}/environ").split("\0") if "=" in item) if k.startswith(("WBD_","MALLOC_")) or k in ("GODEBUG","GOGC","GOMEMLIMIT","LD_PRELOAD")} for role,p in (("server",server),("a",a),("b",b))}
        assert all(x=={"GODEBUG":"gctrace=1"} for x in r["native_env"].values())
        for dev in ("ra0","rb0","rs0"):call("r","tc","qdisc","replace","dev",dev,"root","netem","delay","200ms","loss","gemodel","7.10714%","25%","90%","0.1%","limit",262144)
        # Two client links use independent weak uplink/downlink router qdisc.
        # Common server link has its own netem; measure actual qdisc counts.
        r["qdisc_before"]={dev:json.loads(call("r","tc","-s","-j","qdisc","show","dev",dev).stdout) for dev in ("ra0","rb0","rs0")}
        mark("both-connected-idle");time.sleep(20)
        gate=h.now()+4_000_000_000;r["gate_ns"]=gate
        oa=start("origin-a","o",sys.executable,"-u",APP,"app","origin",lease["a"],gate,A_SECONDS,0);wait("origin-a","APP_READY",4)
        ob=start("origin-b","o",sys.executable,"-u",APP,"app","origin",lease["b"],gate,B_SECONDS,32);wait("origin-b","APP_READY",4)
        aa=start("app-a","a",sys.executable,"-u",APP,"app","client",lease["a"],gate,A_SECONDS,0)
        ab=start("app-b","b",sys.executable,"-u",APP,"app","client",lease["b"],gate,B_SECONDS,32)
        mark("A-and-B-load");h.sleep_until(gate+A_SECONDS*1_000_000_000)
        for p in (oa,aa):p.wait(timeout=h.DRAIN_TIMEOUT_S)
        r["A"]=account(out,"origin-a","app-a",A_SECONDS)
        r["a_idle_started_ns"]=h.now();mark("A-idle-B-load");time.sleep(A_IDLE)
        r["a_stop_started_ns"]=h.now();r["stop"]["a"]=stop("a");mark("A-stop-B-load");assert r["stop"]["a"]==0
        end=time.monotonic()+RETIRE
        while time.monotonic()<end:
            if not routes("a"):break
            time.sleep(.5)
        r["a_retired_ns"]=h.now();r["a_remote_route_after"]=routes("a");r["b_route_during_a_retire"]=routes("b");r["b_running_at_a_retire"]=all(p.poll() is None for p in (ob,ab,b))
        mark("A-retired-B-still-load")
        for p in (ob,ab):p.wait(timeout=B_SECONDS+h.DRAIN_TIMEOUT_S)
        r["B"]=account(out,"origin-b","app-b",B_SECONDS);r["b_actual_done_ns"]=h.now();mark("B-idle-start");time.sleep(B_IDLE);mark("B-idle-end");r["b_idle_end_ns"]=h.now()
        ping=call("b","ping","-n","-c","5","-i","0.2","-w","8","10.66.0.1",timeout=12,check=False);(out/"b-post-idle-ping.log").write_text(ping.stdout+ping.stderr);r["b_post_idle_ping_ok"]=ping.returncode==0 or bool(re.search(r"[1-5] received",ping.stdout))
        time.sleep(2)
        r["stop"]["b"]=stop("b");mark("B-stop-remote-observe");time.sleep(RETIRE)
        r["b_remote_route_after"]=routes("b");mark("remote-idle-end")
        r["server_same_pid"]=h.proc_stat(f"/proc/{server.pid}/stat").get("starttime")==r["server_starttime"]
        r["qdisc_after"]={dev:json.loads(call("r","tc","-s","-j","qdisc","show","dev",dev).stdout) for dev in ("ra0","rb0","rs0")}
        r["phase"]="complete"
    except Exception as e:r["errors"].append(repr(e));r["traceback"]=traceback.format_exc()
    finally:
        halt.set()
        if sampler:sampler.join(timeout=5)
        for key in procs:
            if key not in ("server","a","b") and procs[key].poll() is None:stop(key)
        for key in ("a","b","server"):
            if key in procs and key not in r["stop"]:r["stop"][key]=stop(key)
        for t in log_threads:t.join(timeout=3)
        r["tun_removed"]={n:call(n,"ip","link","show","dev",dev,check=False).returncode!=0 for n,dev in (("a","wbdca"),("b","wbdcb"),("s","wbds0")) if n in created}
        r["cleanup"]={n:call(None,"ip","netns","del",names[n],check=False).returncode==0 for n in reversed(created)}
        for l in links:call(None,"ip","link","del",l,check=False)
        secret.cleanup()
        r["reclaim"]={n:[v for l in h.read(out/(n+"-events.jsonl")).splitlines() if "H3284_MEMORY_RECLAIM " in (v:=json.loads(l)).get("line","")] for n in ("server","a","b")}
        if "gate_ns" in r and "B" in r and "b_actual_done_ns" in r:
            server_events=r["reclaim"]["server"]
            r["server_reclaim_during_b_load"]=[e for e in server_events if r["gate_ns"]-2_000_000_000<=e["monotonic_ns"]<=r["b_actual_done_ns"]]
            r["server_reclaim_during_b_idle"]=[e for e in server_events if r["b_actual_done_ns"]<e["monotonic_ns"]<=r["b_idle_end_ns"]]
            # Actual receiver bins must show B remained busy throughout A
            # idle + local stop + actual remote lease retirement. No assumption
            # based only on live process state.
            lo=max(0,int((r["a_idle_started_ns"]-r["gate_ns"])/1e9));hi=min(B_SECONDS,int((r["a_retired_ns"]-r["gate_ns"])/1e9)+1)
            b=r["B"];bins=[sum(f["rx_bins"][i] for f in b["flows"]) for i in range(B_SECONDS)]
            udp=[sum(b["udp"][d]["rx_bins"][i] for d in ("up","down")) for i in range(B_SECONDS)]
            windows=[dict(start=i,bytes=sum(bins[i:min(hi,i+5)]),udp=sum(udp[i:min(hi,i+5)])) for i in range(lo,hi,5)]
            r["b_overlap_witness"]=dict(start_second=lo,end_second=hi,windows=windows,positive=bool(windows) and all(w["bytes"]>0 and w["udp"]>0 for w in windows))
        samples=[json.loads(l) for l in h.read(out/"samples.jsonl").splitlines()]
        def med(rows):return {k:round(st.median(p["smaps"].get(k,0) for p in rows)/1024,3) for k in ("Rss","Pss","Anonymous")} if rows else None
        r["server_reclaim_independent"]=[]
        for e in r.get("server_reclaim_during_b_idle",[]):
            t=e["monotonic_ns"];pre=[];post=[]
            for q in samples:
                p=q.get("process",{}).get("server")
                if not p or not p.get("smaps",{}).get("Rss"):continue
                if t-6_000_000_000<=q["monotonic_ns"]<=t-850_000_000:pre.append(p)
                if t+850_000_000<=q["monotonic_ns"]<=t+6_000_000_000:post.append(p)
            x,y=med(pre),med(post);r["server_reclaim_independent"].append(dict(event=e,before=x,after=y,drop_mib={k:round(x[k]-y[k],3) for k in x} if x and y else None))
        r["sample_counts"]={role:sum(bool(q.get("process",{}).get(role)) for q in samples) for role in ("server","a","b")}
        r["sample_qualification"]=r["sample_counts"]["server"]>=350 and r["sample_counts"]["a"]>=80 and r["sample_counts"]["b"]>=300
        r["reclaim_policy"]={role:[l for l in log(role).splitlines() if "H3284_MEMORY_RECLAIM_POLICY " in l] for role in ("server","a","b")}
        r["policy_valid"]=all(any(all(k in l for k in ("scope=process","enabled=1","quiet_ms=25000","floor_anon_kib=32768","delta_anon_kib=16384","tick_ms=5000")) for l in ls) for ls in r["reclaim_policy"].values())
        def event_good(e):
            x=dict(re.findall(r"([a-zA-Z_][a-zA-Z_0-9]*)=([^\s]+)",e["line"]))
            try:return x["scope"]=="process" and x["reason"]=="connected_idle" and int(x["active_owners"])>=1 and int(x["busy_owners"])==0 and int(x["anon_before_kib"])>=32768 and int(x["elapsed_us"])>=0 and int(x["result"]) in (0,1)
            except (ValueError,KeyError):return False
        r["b_idle_event_valid"]=len(r.get("server_reclaim_during_b_idle",[]))==1 and all(event_good(e) for e in r["server_reclaim_during_b_idle"])
        r["native_m4"]={k:[l for l in log(k).splitlines() if "WBD_M0_TCP_M4_CLOCK" in l or "WBD_M0_WORK_CREDIT_STOP" in l or "H3284_MEMORY_RECLAIM" in l or "H3284_FEC_IDLE_STOP" in l] for k in ("server","a","b")}
        r["qualification"]=r["sample_qualification"] and r.get("phase")=="complete" and not r["errors"] and all(all(f["exact"] for f in r[n]["flows"]) and all(q["offer_qualified"] for q in r[n]["udp"].values()) for n in ("A","B")) and r.get("b_running_at_a_retire") and r.get("b_overlap_witness",{}).get("positive") and not r.get("a_remote_route_after") and not r.get("b_remote_route_after") and r.get("b_route_during_a_retire")==r.get("owned_routes",{}).get("b") and not r.get("server_reclaim_during_b_load") and r["policy_valid"] and r["b_idle_event_valid"] and r.get("server_same_pid") and r.get("b_post_idle_ping_ok") and len(r["tun_removed"])==3 and all(r["tun_removed"].values()) and len(r["cleanup"])==5 and all(r["cleanup"].values()) and len(r["stop"])==3 and all(v==0 for v in r["stop"].values())
        h.save(out/"receipt.json",r)
        print("H3284_MULTI_RESULT",json.dumps({k:v for k,v in r.items() if k not in ("A","B","native_m4","b_overlap_witness")}),flush=True)
    return 0 if r["qualification"] else 1
if __name__=="__main__":
    assert os.geteuid()==0 and os.environ.get("GITHUB_ACTIONS")=="true"
    raise SystemExit(runner(P(sys.argv[1]).resolve(),P(sys.argv[2]).resolve(),sys.argv[3],sys.argv[4]))
