#!/usr/bin/env python3
"""H3284: paired default native same-session pressure/idle/reclaim/rewarm qualification."""
import concurrent.futures as cf, hashlib, json, os, pathlib, re, secrets, socket, struct, subprocess as sp, sys, tempfile, threading, time, traceback, statistics as stat
P=pathlib.Path
SELF=P(__file__).resolve()
HOST="10.90.0.2"
PORT=18480
UDP=18491
FLOWS=8
LOAD_S=30
IDLE_S=45
FINAL_IDLE_S=120
TCP_TIMEOUT_S=65
DRAIN_TIMEOUT_S=115
READY_S=20
COLD_S=10
RETIRE_S=125
UDP_SIZE=192
PPS=1302
HZ=os.sysconf("SC_CLK_TCK")
def now():return time.monotonic_ns()
def save(p,x):p.write_text(json.dumps(x,indent=2)+"\n")
def sleep_until(t):
    while now()<t:time.sleep(min(.02,max(0,(t-now())/1e9)))
def tcp_io(s,send,gate,seconds,token):
    block=hashlib.shake_256(token.encode()).digest(65536)
    sha=hashlib.sha256();total=0;errors=[];end="none";bins=[0]*(seconds+1)
    s.settimeout(TCP_TIMEOUT_S);sleep_until(gate)
    try:
        if send:
            while now()<gate+seconds*1_000_000_000:
                s.sendall(block);sha.update(block);total+=len(block)
                k=min(seconds,max(0,int((now()-gate)/1e9)));bins[k]+=len(block)
            s.shutdown(socket.SHUT_WR);end="sent_fin"
            if s.recv(1)==b"":end="eof"
            else:errors.append("unexpected_reply")
        else:
            while True:
                b=s.recv(65536)
                if not b:end="eof";break
                sha.update(b);total+=len(b);k=min(seconds,max(0,int((now()-gate)/1e9)));bins[k]+=len(b)
            s.shutdown(socket.SHUT_WR)
    except OSError as e:errors.append(repr(e))
    return dict(bytes=total,sha256=sha.hexdigest(),bins=bins,end=end,errors=errors,send=send)
def percentiles(samples):
    if not samples:return {}
    a=sorted(samples)
    return {k:round(a[min(len(a)-1,int((len(a)-1)*v))]/1e6,3) for k,v in (("p50_ms",.50),("p95_ms",.95),("p99_ms",.99),("max_ms",1.0))}
def udp_io(local,remote,gate,seconds,port_offset=0):
    s=socket.socket(socket.AF_INET,socket.SOCK_DGRAM)
    s.setsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF,2*1024*1024)
    s.bind((local,UDP+port_offset));s.settimeout(.2)
    offered=0;seen=set();rx_error=0;offered_err=0;rx_by_s=[0]*(seconds+3);latencies=[]
    def rx():
        nonlocal rx_error
        while now()<gate+(seconds+2)*1_000_000_000:
            try:b,peer=s.recvfrom(2048)
            except socket.timeout:continue
            except OSError:rx_error+=1;continue
            if len(b)==UDP_SIZE and peer==(remote,UDP+port_offset) and b[16:]==bytes(UDP_SIZE-16):
                i=int.from_bytes(b[:8],"big")
                if i not in seen:
                    stamp=int.from_bytes(b[8:16],"big");age=now()-stamp
                    if age<0 or stamp<gate-10_000_000:rx_error+=1;continue
                    seen.add(i);k=min(seconds+2,max(0,int((now()-gate)/1e9)));rx_by_s[k]+=1;latencies.append(age)
            else:rx_error+=1
    t=threading.Thread(target=rx);t.start();sleep_until(gate)
    for i in range(PPS*seconds):
        sleep_until(gate+i*1_000_000_000//PPS)
        if now()>gate+seconds*1_000_000_000:break
        try:s.sendto(i.to_bytes(8,"big")+now().to_bytes(8,"big")+bytes(UDP_SIZE-16),(remote,UDP+port_offset));offered+=1
        except OSError:offered_err+=1
    t.join();s.close()
    return dict(offered=offered,offer_errors=offered_err,received=len(seen),rx_error=rx_error,rx_by_s=rx_by_s,rx_seq_min=min(seen) if seen else None,rx_seq_max=max(seen) if seen else None,expected=PPS*seconds,size=UDP_SIZE,latency=percentiles(latencies),latency_samples=len(latencies))
def app(role,lease,gate,seconds,port_offset=0):
    local=(HOST if role=="origin" else lease);remote=(lease if role=="origin" else HOST)
    def task(i,s=None):
        with (s if s is not None else socket.socket()) as conn:
            send=(role=="client")== (i<4)
            if role=="client":
                conn.settimeout(10);conn.bind((lease,0));conn.connect((HOST,PORT+i+port_offset))
            return tcp_io(conn,send,gate,seconds,"h3283:"+str(i))
    with cf.ThreadPoolExecutor(max_workers=FLOWS+1) as pool:
        if role=="origin":
            listeners=[]
            for i in range(FLOWS):
                s=socket.socket();s.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1);s.bind((HOST,PORT+i+port_offset));s.listen(1);s.settimeout(15);listeners.append(s)
            print("APP_READY",flush=True)
            uf=pool.submit(udp_io,local,remote,gate,seconds,port_offset)
            fs=[pool.submit(task,i,s.accept()[0]) for i,s in enumerate(listeners)]
            for s in listeners:s.close()
        else:
            uf=pool.submit(udp_io,local,remote,gate,seconds,port_offset)
            fs=[pool.submit(task,i) for i in range(FLOWS)]
        print("APP_RESULT "+json.dumps(dict(role=role,flows=[f.result() for f in fs],udp=uf.result())),flush=True)
def read(p):
    try:return P(p).read_text(errors="replace")
    except OSError:return ""
def pairs(txt):
    r={}
    for l in txt.splitlines():
        a=l.replace(":"," ").split()
        if len(a)>1:
            try:r[a[0]]=int(a[1])
            except ValueError:pass
    return r
def proc_stat(p):
    t=read(p).rsplit(")",1)
    if len(t)<2:return {}
    f=t[1].split()
    return dict(ticks=int(f[11])+int(f[12]),user=int(f[11]),system=int(f[12]),starttime=int(f[19]),rss_pages=int(f[21]),cpu=int(f[36]))
def sample_proc(pid):
    d=P("/proc")/str(pid)
    stat=proc_stat(d/"stat")
    if not stat:return None
    status=pairs(read(d/"status"))
    roll=pairs(read(d/"smaps_rollup"))
    if not roll:return None
    fd=collections_count_fd(d/"fd")
    return dict(pid=pid,stat=stat,status={k:status.get(k) for k in ("VmRSS","VmHWM","VmSize","VmData","RssAnon","RssFile","RssShmem","VmSwap","Threads","FDSize")},smaps=roll,
        threads={t.name:dict(comm=read(t/"comm").strip(),**proc_stat(t/"stat")) for t in (d/"task").glob("[0-9]*") if proc_stat(t/"stat")},
        fd=fd,sockstat=read(d/"net/sockstat"),sockstat6=read(d/"net/sockstat6"),packet_sockets=read(d/"net/packet"),netdev=read(d/"net/dev"))
def collections_count_fd(path):
    r={}
    for p in path.glob("*"):
        try:v=os.readlink(p)
        except OSError:continue
        k="socket" if v.startswith("socket:") else "anon_inode" if v.startswith("anon_inode:") else "tun" if "/dev/net/tun" in v else "memfd" if "memfd:" in v else "other"
        r[k]=r.get(k,0)+1
    return r
def map_summary(pid):
    raw=read(f"/proc/{pid}/smaps")
    groups={}; maps=[]
    for line in raw.splitlines():
        m=re.match(r"^([0-9a-f]+-[0-9a-f]+) (\S+) \S+ \S+ \d+\s*(.*)$",line)
        if m:
            name=m.group(3)
            g="heap" if name=="[heap]" else "anon" if not name or name.startswith("[anon") else "stack" if name.startswith("[stack") else "shared_or_device" if m.group(2).endswith("s") or name.startswith("/dev/") else "file_or_special"
            row=dict(name=name,permissions=m.group(2),category=g);maps.append(row)
        elif maps:
            k,v=next(iter(pairs(line).items()),(None,None))
            if k in ("Size","Rss","Pss","Pss_Anon","Private_Clean","Private_Dirty","Anonymous","Swap","Shared_Clean","Shared_Dirty"):maps[-1][k]=v
    for row in maps:
        d=groups.setdefault(row["category"],{})
        for k,v in row.items():
            if isinstance(v,int):d[k]=d.get(k,0)+v
    return dict(groups=groups,top=sorted(maps,key=lambda x:x.get("Rss",0),reverse=True)[:40])
def runner(root,out,product,built,mode,condition,variant):
    out.mkdir(parents=True,exist_ok=True)
    assert mode in ("normal","fixed","auto","game4-fec") and condition in ("clean","weak") and (condition=="clean" or mode=="fixed")
    r=dict(product_source=product,binary_source=built,mode=mode,condition=condition,variant=variant,cycles=[],errors=[],stop={},stage_markers=[],samples_file="samples.jsonl")
    procs={};created=[];links=[];secret=tempfile.TemporaryDirectory(prefix="h3283-private-");tmp=P(secret.name)
    tag=secrets.token_hex(3);names={k:"h3283-"+k+"-"+tag for k in "csro"}
    phase="setup";sampler_stop=threading.Event();sampler=None;lease=None;log_threads=[]
    env={k:v for k,v in os.environ.items() if not k.startswith(("WBD_","MALLOC_")) and k not in ("GODEBUG","GOGC","GOMEMLIMIT","LD_PRELOAD")};env["LD_LIBRARY_PATH"]=str(root)
    # Standard Go runtime GC observation only; no GOGC, GOMEMLIMIT, forced GC
    # or allocator trim. gctrace shows Go live bytes when an actual GC occurs.
    native_env=dict(env,GODEBUG="gctrace=1")
    cgline=next((l.split(":",2)[2] for l in read("/proc/self/cgroup").splitlines() if l.startswith("0::")),"/")
    cg=P("/sys/fs/cgroup")/cgline.lstrip("/")
    def call(at,*args,check=True,timeout=15):
        return sp.run((["ip","netns","exec",names[at]] if at else [])+list(map(str,args)),capture_output=True,text=True,check=check,timeout=timeout,env=env)
    def start(key,at,*args,native=False):
        command=["ip","netns","exec",names[at]]+list(map(str,args))
        if native:
            p=sp.Popen(command,stdout=sp.PIPE,stderr=sp.STDOUT,env=native_env)
            def capture():
                with (out/(key+".log")).open("wb",buffering=0) as raw, (out/(key+"-events.jsonl")).open("w",buffering=1) as timed:
                    for b in iter(p.stdout.readline,b""):
                        raw.write(b);timed.write(json.dumps(dict(monotonic_ns=now(),epoch_ns=time.time_ns(),phase=phase,line=b.decode(errors="replace").rstrip()))+"\n")
            t=threading.Thread(target=capture,daemon=True);t.start();log_threads.append(t)
            procs[key]=p
        else:
            with (out/(key+".log")).open("w") as log:procs[key]=sp.Popen(command,stdout=log,stderr=sp.STDOUT,env=env)
        return procs[key]
    def log(key):return read(out/(key+".log"))
    def wait(key,marker,t=30):
        for _ in range(t*10):
            if marker in log(key):return
            if procs[key].poll() is not None:raise RuntimeError(key+" exited "+log(key)[-1000:])
            time.sleep(.1)
        raise RuntimeError(key+" ready timeout "+marker)
    def ping_summary(t):
        values=[float(v) for v in re.findall(r"time[=<]([0-9.]+) ms",t)]
        m=re.search(r"(\d+) packets transmitted, (\d+) received",t)
        return dict(sent=int(m.group(1)) if m else None,received=int(m.group(2)) if m else len(values),first_ms=values[0] if values else None,**percentiles([int(x*1e6) for x in values]))
    def ping_now(key):
        p=call("c","ping","-n","-c","5","-i","0.2","-w","8","10.66.0.1",timeout=12,check=False)
        (out/(key+".log")).write_text(p.stdout+p.stderr);return ping_summary(p.stdout)
    def stop(key):
        p=procs.get(key)
        if p is None:return None
        if p.poll() is None:p.terminate()
        try:return p.wait(timeout=20)
        except sp.TimeoutExpired:p.kill();p.wait();return "FORCED"
    def pair(left,right,a,b,lip,rip):
        x,y="x"+a+tag,"y"+b+tag
        call(None,"ip","link","add",x,"type","veth","peer","name",y);links.extend([x,y])
        for l,n,dev,ip in ((x,left,a,lip),(y,right,b,rip)):
            call(None,"ip","link","set",l,"netns",names[n]);links.remove(l)
            call(n,"ip","link","set",l,"name",dev);call(n,"ip","addr","add",ip,"dev",dev);call(n,"ip","link","set",dev,"up")
            call(n,"ethtool","-K",dev,"gro","off","gso","off","tso","off")
    def samples():
        with (out/"samples.jsonl").open("w",buffering=1) as f:
            deadline=time.monotonic()
            while not sampler_stop.is_set():
                t=now()
                try:
                    p={role:sample_proc(procs[role].pid) for role in ("server","client") if role in procs and procs[role].poll() is None}
                    x=dict(monotonic_ns=t,epoch_ns=time.time_ns(),phase=phase,process=p,host_cpu=read("/proc/stat").split("intr")[0],host_mem=pairs(read("/proc/meminfo")),
                           cgroup=dict(path=str(cg),memory_current=read(cg/"memory.current").strip(),memory_stat=pairs(read(cg/"memory.stat")),memory_events=pairs(read(cg/"memory.events")),cpu=pairs(read(cg/"cpu.stat"))))
                    f.write(json.dumps(x)+"\n")
                except Exception as e:f.write(json.dumps(dict(monotonic_ns=t,phase=phase,error=repr(e)))+"\n")
                deadline+=1
                sampler_stop.wait(max(0,deadline-time.monotonic()))
    def mark(label,snapshot=True):
        nonlocal phase
        phase=label;r["stage_markers"].append(dict(phase=label,monotonic_ns=now(),epoch_ns=time.time_ns()))
        if snapshot:
            snap={}
            for role,at in (("server","s"),("client","c")):
                if role in procs and procs[role].poll() is None:
                    p=procs[role];snap[role]=dict(proc=sample_proc(p.pid),mapping=map_summary(p.pid),ss=call(at,"ss","-m","-a","-t","-u",check=False).stdout,
                      gc_lines=[l for l in log(role).splitlines() if re.match(r"gc \d+ @",l)][-20:])
            save(out/(label+"-snapshot.json"),snap)
        snap_q={dev:json.loads(call("r","tc","-s","-j","qdisc","show","dev",dev).stdout) for dev in ("rc0","rs0")} if "r" in created else {}
        r.setdefault("stage_qdisc",{})[label]=snap_q
        save(out/"receipt.json",r)
    try:
        for n in names:
            call(None,"ip","netns","add",names[n]);created.append(n);call(n,"ip","link","set","lo","up")
        pair("c","r","wan0","rc0","10.25.2.2/30","10.25.2.1/30")
        pair("s","r","wan0","rs0","10.25.1.2/30","10.25.1.1/30")
        pair("s","o","lan","origin","10.90.0.1/24",HOST+"/24")
        call("r","sysctl","-qw","net.ipv4.ip_forward=1");call("r","iptables","-P","FORWARD","ACCEPT")
        call("c","ip","route","add","10.25.1.0/30","via","10.25.2.1")
        call("s","ip","route","add","10.25.2.0/30","via","10.25.1.1")
        call("o","ip","route","add","10.66.0.0/24","via","10.90.0.1")
        call("s","sysctl","-qw","net.ipv4.ip_forward=1")
        call("s","iptables","-P","FORWARD","DROP")
        for a,b in (("lan","wbds0"),("wbds0","lan")):call("s","iptables","-A","FORWARD","-i",a,"-o",b,"-j","ACCEPT")
        for n,flag in (("c","--dport"),("s","--sport")):call(n,"iptables","-A","OUTPUT","-o","wan0","-p","tcp",flag,"443","--tcp-flags","RST","RST","-j","DROP")
        r["underlay_ping"]=call("c","ping","-c","2","-W","2","10.25.1.2").stdout
        r["topology"]={n:dict(route=call(n,"ip","route").stdout,qdisc=call(n,"tc","-j","qdisc","show").stdout) for n in names}
        # Match current kernel defaults; do not inflate socket buffers/sysctl.
        (tmp/"users.json").write_text(json.dumps({"memory":secrets.token_hex(20)}));(tmp/"users.json").chmod(0o600)
        (tmp/"pw").write_text(json.loads((tmp/"users.json").read_text())["memory"]);(tmp/"pw").chmod(0o600)
        call("s","openssl","req","-x509","-newkey","rsa:2048","-sha256","-days","1","-nodes","-keyout",tmp/"key.pem","-out",tmp/"cert.pem","-subj","/CN=h3283.example.test","-addext","subjectAltName=DNS:h3283.example.test")
        call("s",root/"wbd-v4-server","--init-route-key-file",tmp/"route.hex")
        common=["--server-name","h3283.example.test","--route-key-hex-file",tmp/"route.hex","--outer-mtu",1460,"--mode",{"normal":"normal","fixed":"fec-fixed","auto":"fec-auto","game4-fec":"game4"}[mode]]+(["--fec-profile","6"] if mode=="fixed" else ["--game-fec","fixed6"] if mode=="game4-fec" else [])
        s=start("server","s",root/"wbd-v4-server","--raw-interface","wan0","--local-ip","10.25.1.2","--local-port",443,"--tun-name","wbds0","--tun-ipv4","10.66.0.1/24","--lease-pool","10.66.0.128/25","--users-file",tmp/"users.json","--tls-cert",tmp/"cert.pem","--tls-key",tmp/"key.pem","--full-cone=false",*common,native=True)
        wait("server","V4_PUBLIC_GAME_MULTI_SERVER_READY role=server" if mode.startswith("game") else "V4_PUBLIC_MULTI_SERVER_READY role=server")
        sampler=threading.Thread(target=samples,daemon=True);sampler.start()
        mark("server-cold");time.sleep(COLD_S)
        c=start("client","c",root/"wbd-v4-client","--raw-interface","wan0","--local-ip","10.25.2.2","--local-port",44100,"--peer-ip","10.25.1.2","--peer-port",443,"--tun-name","wbdc0","--username","memory","--password-file",tmp/"pw","--auto-ip","--installation-id-file",tmp/"install","--tls-ca-pem",tmp/"cert.pem","--tls-verify-server","--rotation-interval","0s",*common,native=True)
        wait("client","V4_ORIGINAL_GO_GAME_NATIVE_READY role=client" if mode.startswith("game") else "V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client")
        lease=next(x["local"] for x in json.loads(call("c","ip","-j","-4","addr","show","dev","wbdc0").stdout)[0]["addr_info"] if x["family"]=="inet")
        wait("server","H3281_LEASE_ROUTE_MTU_PUBLISHED lease="+lease)
        call("c","ip","route","replace",HOST+"/32","dev","wbdc0")
        r["lease"]=lease;r["pids"]={k:v.pid for k,v in (("server",s),("client",c))};r["starttimes"]={k:proc_stat(f"/proc/{v.pid}/stat")["starttime"] for k,v in (("server",s),("client",c))}
        r["native_env"]={role:{k:v for k,v in (item.split("=",1) for item in read(f"/proc/{p.pid}/environ").split("\0") if "=" in item) if k.startswith(("WBD_","MALLOC_")) or k in ("GODEBUG","GOGC","GOMEMLIMIT","LD_PRELOAD")} for role,p in (("server",s),("client",c))}
        assert all(x=={"GODEBUG":"gctrace=1"} for x in r["native_env"].values())
        r["tun_readback"]={n:json.loads(call(n,"ip","-j","link","show","dev",dev).stdout) for n,dev in (("s","wbds0"),("c","wbdc0"))}
        r["route_readback"]=call("s","ip","-4","-o","-N","route","show","exact",lease+"/32").stdout
        if condition=="weak":
            for dev in ("rc0","rs0"):call("r","tc","qdisc","replace","dev",dev,"root","netem","delay","200ms","loss","gemodel","7.10714%","25%","90%","0.1%","limit",262144)
        r["cold_warmup_ping"]=ping_now("cold-first-ping")
        mark("connected-idle");time.sleep(READY_S);mark("connected-idle-end")
        for i in range(1,4):
            gate=now()+3_000_000_000
            o=start("origin-"+str(i),"o",sys.executable,"-u",SELF,"app","origin",lease,gate,LOAD_S);wait("origin-"+str(i),"APP_READY",4)
            a=start("app-"+str(i),"c",sys.executable,"-u",SELF,"app","client",lease,gate,LOAD_S)
            pping=start("ping-load-"+str(i),"c",sys.executable,"-u","-c","import os,sys,time; time.sleep(max(0,(int(sys.argv[1])-time.monotonic_ns())/1e9)); os.execvp(\"ping\",[\"ping\",\"-n\",\"-i\",\"0.5\",\"-c\",\"60\",\"-w\",\"35\",\"10.66.0.1\"])",gate)
            mark(f"load-{i}-start",False);sleep_until(gate+LOAD_S*1_000_000_000);mark(f"load-{i}-drain",False)
            for p in (o,a,pping):p.wait(timeout=DRAIN_TIMEOUT_S)
            rows=[json.loads(next(l[len("APP_RESULT "):] for l in log(k).splitlines() if l.startswith("APP_RESULT "))) for k in ("origin-"+str(i),"app-"+str(i))]
            x,y=rows;flows=[]
            for n,(u,v) in enumerate(zip(x["flows"],y["flows"])):
                tx,rx=(v,u) if n<4 else (u,v)
                flows.append(dict(flow=n,direction="up" if n<4 else "down",exact=tx["bytes"]==rx["bytes"] and tx["sha256"]==rx["sha256"] and tx["end"]==rx["end"]=="eof" and not tx["errors"] and not rx["errors"],bytes=rx["bytes"],window_bytes=sum(rx["bins"][:LOAD_S]),tail_bytes=rx["bins"][-1],sha256=rx["sha256"],tx_end=tx["end"],rx_end=rx["end"],tx_errors=tx["errors"],rx_errors=rx["errors"],rx_bins=rx["bins"]))
            udp={"up":dict(offered=y["udp"]["offered"],received=x["udp"]["received"],missing=y["udp"]["offered"]-x["udp"]["received"],offer_qualified=y["udp"]["offered"]>=.95*PPS*LOAD_S,latency=x["udp"]["latency"],latency_samples=x["udp"]["latency_samples"]),"down":dict(offered=x["udp"]["offered"],received=y["udp"]["received"],missing=x["udp"]["offered"]-y["udp"]["received"],offer_qualified=x["udp"]["offered"]>=.95*PPS*LOAD_S,latency=y["udp"]["latency"],latency_samples=y["udp"]["latency_samples"])}
            rr=dict(cycle=i,gate_ns=gate,seconds=LOAD_S,flows=flows,udp=udp,app_returncodes=[p.returncode for p in (o,a)],ping=ping_summary(log("ping-load-"+str(i))),tcp_mbps={d:sum(f["window_bytes"] for f in flows if f["direction"]==d)*8/LOAD_S/1e6 for d in ("up","down")})
            r["cycles"].append(rr);mark(f"idle-{i}-start");time.sleep(FINAL_IDLE_S if i==3 else IDLE_S);mark(f"idle-{i}-end")
        r["post_idle_warmup_ping"]=ping_now("post-idle-first-ping")
        mark("client-pre-stop");r["stop"]["client"]=stop("client");mark("remote-idle-start")
        end=time.monotonic()+RETIRE_S
        while time.monotonic()<end:
            rows=call("s","ip","-4","-o","-N","route","show","exact",lease+"/32").stdout.strip()
            if not rows and "retire_observed_s" not in r:r["retire_observed_s"]=RETIRE_S-(end-time.monotonic());mark("remote-retire-observed")
            time.sleep(.5)
        r["remote_route_after"]=call("s","ip","-4","-o","-N","route","show","exact",lease+"/32").stdout.strip()
        mark("remote-idle-end")
        r["server_same_pid_after"]=proc_stat(f"/proc/{s.pid}/stat").get("starttime")==r["starttimes"]["server"]
        # New authenticated association after original remote retirement: same
        # server process, fresh client process, no process restart to fake RSS.
        mark("rejoin-start")
        fresh=start("client-rejoin","c",root/"wbd-v4-client","--raw-interface","wan0","--local-ip","10.25.2.2","--local-port",44116,"--peer-ip","10.25.1.2","--peer-port",443,"--tun-name","wbdc0","--username","memory","--password-file",tmp/"pw","--auto-ip","--installation-id-file",tmp/"install","--tls-ca-pem",tmp/"cert.pem","--tls-verify-server","--rotation-interval","0s",*common,native=True)
        wait("client-rejoin","V4_ORIGINAL_GO_GAME_NATIVE_READY role=client" if mode.startswith("game") else "V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client")
        r["rejoin_lease"]=next(x["local"] for x in json.loads(call("c","ip","-j","-4","addr","show","dev","wbdc0").stdout)[0]["addr_info"] if x["family"]=="inet")
        end_rejoin=time.monotonic()+12
        while not call("s","ip","-4","-o","-N","route","show","exact",r["rejoin_lease"]+"/32").stdout.strip():
            if time.monotonic()>end_rejoin:raise RuntimeError("rejoin server lease route timeout")
            time.sleep(.05)
        call("c","ip","route","replace",HOST+"/32","dev","wbdc0")
        r["rejoin_ping"]=ping_now("rejoin-first-ping")
        gate=now()+3_000_000_000
        oo=start("origin-rejoin","o",sys.executable,"-u",SELF,"app","origin",r["rejoin_lease"],gate,5);wait("origin-rejoin","APP_READY",4)
        aa=start("app-rejoin","c",sys.executable,"-u",SELF,"app","client",r["rejoin_lease"],gate,5)
        for p in (oo,aa):p.wait(timeout=DRAIN_TIMEOUT_S)
        ox,ax=[json.loads(next(l[len("APP_RESULT "):] for l in log(k).splitlines() if l.startswith("APP_RESULT "))) for k in ("origin-rejoin","app-rejoin")]
        r["rejoin_exact"]=all(a["bytes"]==b["bytes"] and a["sha256"]==b["sha256"] and a["end"]==b["end"]=="eof" and not a["errors"] and not b["errors"] for a,b in zip(ox["flows"],ax["flows"])) and oo.returncode==aa.returncode==0
        r["rejoin_udp"]={"up":dict(offered=ax["udp"]["offered"],received=ox["udp"]["received"]),"down":dict(offered=ox["udp"]["offered"],received=ax["udp"]["received"])}
        r["stop"]["client-rejoin"]=stop("client-rejoin")
        r["phase"]="complete"
    except Exception as e:
        r["errors"].append(repr(e));r["traceback"]=traceback.format_exc()
    finally:
        sampler_stop.set()
        if sampler:sampler.join(timeout=5)
        for k in list(procs):
            if k not in ("server","client") and procs[k].poll() is None:stop(k)
        for k in ("client","server"):
            if k in procs and k not in r["stop"]:r["stop"][k]=stop(k)
        r["tun_removed"]={n:call(n,"ip","link","show","dev",dev,check=False).returncode!=0 for n,dev in (("s","wbds0"),("c","wbdc0")) if n in created}
        r["ns_cleanup"]={n:call(None,"ip","netns","del",names[n],check=False).returncode==0 for n in reversed(created)}
        for l in links:call(None,"ip","link","del",l,check=False)
        for t in log_threads:t.join(timeout=3)
        secret.cleanup()
        r["reclaim_events"]={role:[json.loads(l) for l in read(out/(role+"-events.jsonl")).splitlines() if "H3284_MEMORY_RECLAIM " in json.loads(l).get("line","")] for role in ("server","client","client-rejoin")}
        r["native_receipts"]={role:[l for l in log(role).splitlines() if any(k in l for k in ("WORK_CREDIT_STOP","M1_POOL","SOURCE_STOP","IP_MTU_STOP","FEC2_READBACK","FEC_EFFECTIVE","FEC_APPLIED","FEC_COUNTERS","FIXED_REPAIR_STOP","STOP_DRAINED","H3281_LEASE_ROUTE","H3271_MIDDLE_ADMISSION_STOP","M4_COPY_ABANDON","WBD_M0_TCP_OWNER","WBD_M0_TCP_INFO","WBD_M0_TCP_M4_CLOCK","WBD_M0_TCP_PUBLISH","WBD_M0_TCP_INGRESS_SERVICE_STOP"))] for role in ("server","client")}
        stage_counts={};same_pid=True
        for line in read(out/"samples.jsonl").splitlines():
            sample=json.loads(line)
            for role,p in sample.get("process",{}).items():
                if not p or not p.get("smaps",{}).get("Rss") or not p.get("smaps",{}).get("Pss"):continue
                key=sample["phase"]+":"+role;stage_counts[key]=stage_counts.get(key,0)+1
                if role in r.get("starttimes",{}) and p["stat"]["starttime"]!=r["starttimes"][role]:same_pid=False
        r["sample_counts"]=stage_counts
        r["sample_qualification"]=same_pid and stage_counts.get("server-cold:server",0)>=5 and all(stage_counts.get("connected-idle:"+role,0)>=12 for role in ("server","client")) and all(stage_counts.get(f"load-{i}-start:"+role,0)>=20 and stage_counts.get(f"idle-{i}-start:"+role,0)>=30 for i in range(1,4) for role in ("server","client")) and all(stage_counts.get("idle-3-start:"+role,0)>=100 for role in ("server","client")) and sum(stage_counts.get(k+":server",0) for k in ("remote-idle-start","remote-retire-observed"))>=90
        r["tcp_native_copy_witness"]={role:any(int(n)>0 for l in r["native_receipts"][role] for n in re.findall(r"WBD_M0_TCP_M4_CLOCK (?:carrier=game )?copied=(\d+)",l)) for role in ("server","client")}
        r["qualification"]=r["sample_qualification"] and all(r["tcp_native_copy_witness"].values()) and len(r["tun_removed"])==2 and len(r["ns_cleanup"])==4 and r.get("phase")=="complete" and not r["errors"] and len(r["cycles"])==3 and all(all(f["exact"] for f in q["flows"]) and all(u["offer_qualified"] for u in q["udp"].values()) and q["app_returncodes"]==[0,0] for q in r["cycles"]) and r.get("server_same_pid_after") and not r.get("remote_route_after") and r.get("rejoin_exact") and all(v["received"]>0 for v in r.get("rejoin_udp",{}).values()) and (r.get("cold_warmup_ping",{}).get("received") or 0)>0 and (r.get("post_idle_warmup_ping",{}).get("received") or 0)>0 and (r.get("rejoin_ping",{}).get("received") or 0)>0 and all(v==0 for v in r["stop"].values()) and all(r["tun_removed"].values()) and all(r["ns_cleanup"].values())
        save(out/"receipt.json",r)
        print("H3284_RESULT",json.dumps({k:v for k,v in r.items() if k not in ("native_receipts","topology")}),flush=True)
    return 0 if r["qualification"] else 1
if __name__=="__main__":
    if sys.argv[1]=="app":app(sys.argv[2],sys.argv[3],int(sys.argv[4]),int(sys.argv[5]),int(sys.argv[6]) if len(sys.argv)>6 else 0)
    else:
        assert os.geteuid()==0 and os.environ.get("GITHUB_ACTIONS")=="true"
        raise SystemExit(runner(P(sys.argv[2]).resolve(),P(sys.argv[3]).resolve(),sys.argv[4],sys.argv[5],sys.argv[6],sys.argv[7] if len(sys.argv)>7 else "clean",sys.argv[8] if len(sys.argv)>8 else "baseline"))
