#!/usr/bin/env python3
"""H3363 ARM AF_XDP repeated lane rotations on one live server, natural lifecycle and allocator accounting."""
import json,os,pathlib,re,secrets,signal,socket,subprocess as sp,sys,tempfile,time,shutil,xml.etree.ElementTree as ET
P=pathlib.Path
def text(p):return p.read_text(errors="replace") if p.exists() else ""
def echo():
    with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as s:
        s.bind(("10.90.0.2",18491))
        print("ECHO_READY",flush=True)
        while True:
            b,p=s.recvfrom(65535)
            s.sendto(b,p)
def probe(seconds,interval):
    with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as s:
        s.connect(("10.90.0.2",18491));s.settimeout(.8)
        token=secrets.token_hex(16);start=time.monotonic();n=0
        while n*interval<seconds:
            now=start+n*interval
            time.sleep(max(0,now-time.monotonic()))
            b=(token+"/"+str(n)).encode();ok=False;sent_at=time.monotonic()
            try:s.send(b);ok=s.recv(2048)==b
            except OSError:pass
            print(json.dumps({"n":n,"ok":ok,"monotonic":time.monotonic(),"rtt_ms":(time.monotonic()-sent_at)*1000 if ok else None}),flush=True)
            n+=1
def tcp_echo():
    import socketserver
    class Handler(socketserver.BaseRequestHandler):
        def handle(self):
            self.request.settimeout(10)
            b=b""
            while len(b)<1024:
                c=self.request.recv(1024-len(b))
                if not c:break
                b+=c
            self.request.sendall(b)
    class Server(socketserver.ThreadingTCPServer):
        daemon_threads=True
        allow_reuse_address=True
    with Server(("10.90.0.2",18492),Handler) as s:
        print("TCP_ECHO_READY",flush=True);s.serve_forever()
def tcp_churn(total,workers):
    import concurrent.futures
    def one(i):
        token=(str(i)+":").encode().ljust(1024,b"x")
        try:
            with socket.create_connection(("10.90.0.2",18492),timeout=4) as s:
                s.settimeout(4);s.sendall(token);b=b""
                while len(b)<len(token):
                    c=s.recv(len(token)-len(b))
                    if not c:break
                    b+=c
                return b==token
        except OSError:return False
    with concurrent.futures.ThreadPoolExecutor(max_workers=workers) as pool:
        result=list(pool.map(one,range(total)))
    print(json.dumps({"attempted":total,"ok":sum(result)}),flush=True)
def actual(root,out,source):
    assert os.geteuid()==0 and os.environ["GITHUB_ACTIONS"]=="true" and os.environ["GITHUB_REF"]=="refs/heads/experiment/m0-h3317-linux-fec-audit"
    root=P(root).resolve();out=P(out).resolve();out.mkdir(parents=True,exist_ok=True)
    m=json.loads((root/"manifest.json").read_text());assert m["source_sha"]==source and m["production_release"] and not m["test_probe_exports"]
    assert set(m["rust_features"])=={"m0_v4_embedded_go","fec2_product_record","native_fec_acceleration"}
    env={k:v for k,v in os.environ.items() if not k.startswith(("WBD_","MALLOC_")) and k not in ("GODEBUG","GOGC","GOMEMLIMIT","LD_PRELOAD")}
    env["LD_LIBRARY_PATH"]=str(root)
    if os.environ.get("H3361_BACKEND","raw")=="raw":env["WBD_M0_QOS_FIXTURE_RAW"]="1"
    diagnostic=False
    rotate=True
    tune=os.environ.get("H3364_TUNE","baseline")
    assert tune in ("baseline","mmap128","arena4")
    knobs={"baseline":[],"mmap128":["MALLOC_MMAP_THRESHOLD_=131072"],"arena4":["MALLOC_ARENA_MAX=4"]}[tune]
    reportdir=out/"allocator";reportdir.mkdir()
    diaglib=P(os.environ["H3363_MALLOC_LIB"]).resolve();assert diaglib.is_file()
    tag=secrets.token_hex(3);names={k:"h3358"+tag+k for k in "abcrso"};created=[];links=[];procs={}
    receipt={"source":source,"case":"ARM AF_XDP client A only, Normal FEC4 load/rotation/health loss and same-PID reconnect; stock vs candidate","rotation_enabled":rotate,"malloc_tune":tune,"backend":os.environ.get("H3361_BACKEND","raw"),"status":"INCOMPLETE","rounds":[]}
    def call(n,*args,check=True,timeout=15):
        return sp.run((["ip","netns","exec",names[n]] if n else [])+list(map(str,args)),capture_output=True,text=True,timeout=timeout,check=check,env=env)
    def start(k,n,*args):
        with (out/(k+".log")).open("w") as f:procs[k]=sp.Popen(["ip","netns","exec",names[n],*(["env","LD_PRELOAD="+str(diaglib),"H3363_MALLOC_REPORT_DIR="+str(reportdir),*knobs] if k=="a" else []),*map(str,args)],stdout=f,stderr=sp.STDOUT,env=(dict(env,GODEBUG="gctrace=1,scavtrace=1") if k=="a" else env))
        return procs[k]
    def wait(k,mark,seconds=30):
        end=time.monotonic()+seconds
        while time.monotonic()<end:
            if mark in text(out/(k+".log")):return
            if procs[k].poll() is not None:raise RuntimeError(k+" exited before "+mark+" "+text(out/(k+".log"))[-1000:])
            time.sleep(.05)
        raise TimeoutError(k+" "+mark)
    def stop(k,seconds=20):
        p=procs.get(k)
        if p is None:return None
        if p.poll() is None:p.terminate()
        try:return p.wait(timeout=seconds)
        except sp.TimeoutExpired:p.kill();p.wait();return "FORCED"
    def pair(x,y,a,b,ip1,ip2):
        l="x"+a+tag;r="y"+b+tag
        call(None,"ip","link","add",l,"type","veth","peer","name",r);links.extend([l,r])
        for dev,n,name,addr in ((l,x,a,ip1),(r,y,b,ip2)):
            call(None,"ip","link","set",dev,"netns",names[n]);links.remove(dev)
            call(n,"ip","link","set",dev,"name",name);call(n,"ip","addr","add",addr,"dev",name);call(n,"ip","link","set",name,"up")
            call(n,"ethtool","-K",name,"gro","off","gso","off","tso","off")
    def phase(v):(out/"phase").write_text(v)
    self=P(__file__).resolve()
    try:
      with tempfile.TemporaryDirectory(prefix="h3360-mem-") as d:
        tmp=P(d)
        for n in names:
            call(None,"ip","netns","add",names[n]);created.append(n);call(n,"ip","link","set","lo","up")
        for i,n in enumerate("abc",2):
            pair(n,"r","wan0","r"+n+"0",f"10.25.{i}.2/30",f"10.25.{i}.1/30")
            call(n,"ip","route","add","10.25.1.0/30","via",f"10.25.{i}.1")
        pair("s","r","wan0","rs0","10.25.1.2/30","10.25.1.1/30")
        pair("s","o","lan","origin","10.90.0.1/24","10.90.0.2/24")
        call("r","sysctl","-qw","net.ipv4.ip_forward=1");call("r","iptables","-P","FORWARD","ACCEPT")
        for dev in ("ra0","rb0","rc0","rs0"):call("r","tc","qdisc","replace","dev",dev,"root","netem","delay","200ms","limit",262144)
        for i in range(2,5):call("s","ip","route","add",f"10.25.{i}.0/30","via","10.25.1.1")
        call("o","ip","route","add","10.66.0.0/24","via","10.90.0.1")
        call("s","sysctl","-qw","net.ipv4.ip_forward=1");call("s","iptables","-P","FORWARD","DROP")
        for a,b in (("lan","wbds0"),("wbds0","lan")):call("s","iptables","-A","FORWARD","-i",a,"-o",b,"-j","ACCEPT")
        for n in "abc":call(n,"iptables","-A","OUTPUT","-o","wan0","-p","tcp","--dport","443","--tcp-flags","RST","RST","-j","DROP")
        call("s","iptables","-A","OUTPUT","-o","wan0","-p","tcp","--sport","443","--tcp-flags","RST","RST","-j","DROP")
        pw=secrets.token_hex(20);(tmp/"users.json").write_text(json.dumps({n:pw for n in "abc"}));(tmp/"pw").write_text(pw)
        for f in (tmp/"users.json",tmp/"pw"):f.chmod(0o600)
        call("s","openssl","req","-x509","-newkey","rsa:2048","-sha256","-days","1","-nodes","-keyout",tmp/"key.pem","-out",tmp/"cert.pem","-subj","/CN=h3357.example.test","-addext","subjectAltName=DNS:h3357.example.test")
        call("s",root/"wbd-v4-server","--init-route-key-file",tmp/"route.hex")
        common=["--outer-repair","on","--server-name","h3357.example.test","--route-key-hex-file",tmp/"route.hex","--outer-mtu",1460]
        srv=start("server","s",root/"wbd-v4-server","--raw-interface","wan0","--local-ip","10.25.1.2","--local-port",443,"--tun-name","wbds0","--tun-ipv4","10.66.0.1/24","--lease-pool","10.66.0.128/25","--users-file",tmp/"users.json","--tls-cert",tmp/"cert.pem","--tls-key",tmp/"key.pem","--full-cone=false","--mode","shared",*common)
        wait("server","V4_PUBLIC_MIXED_MULTI_SERVER_READY")
        pid=srv.pid
        samples=[];leases={}
        def snapshot(label):
            assert procs["a"].poll() is None
            path=P("/proc")/str(pid)
            assert "wbd-v4-client" in (path/"comm").read_text()
            def kb(file,keys):
                d={}
                for l in (path/file).read_text().splitlines():
                    k,_,v=l.partition(":")
                    if k in keys:d[k]=int(v.split()[0])
                return d
            data={"phase":label,"time_mono":time.monotonic(),"client_pid":pid,
                  "status_kib":kb("status",("VmRSS","VmHWM","RssAnon","RssFile","RssShmem","VmSwap","VmData","Threads")),
                  "smaps_kib":kb("smaps_rollup",("Rss","Pss","Pss_Anon","Pss_File","Pss_Shmem","Anonymous","Private_Dirty","Private_Clean","Shared_Clean","Shared_Dirty","Swap","SwapPss"))}
            cgroup=(path/"cgroup").read_text();data["cgroup"]=cgroup
            cg=next((x.split(":",2)[2] for x in cgroup.splitlines() if x.startswith("0::")),None)
            if cg is not None:
                cp=P("/sys/fs/cgroup")/cg.lstrip("/")
                for name in ("memory.current","memory.stat","memory.swap.current","cgroup.procs"):
                    if (cp/name).is_file():data[name]=(cp/name).read_text()
                data["cgroup_scope"]="observed actual cgroup, possibly shared with runner, NOT process RSS"
            data["reclaim_markers"]=[l for l in text(out/"server.log").splitlines() if "H3284_MEMORY_RECLAIM" in l]
            data["native_sessions"]={n:{"pid":procs[n].pid,"alive":procs[n].poll() is None,"lease":leases[n],"ready_count":text(out/(n+".log")).count("V4_PUBLIC_PATH_NEW_GENERATION_READY role=client")} for n in leases}
            raw=(path/"stat").read_text().split(") ",1)[1].split()
            data["cpu_ticks"]=int(raw[11])+int(raw[12])
            data["clock_ticks_per_second"]=os.sysconf("SC_CLK_TCK")
            link=json.loads(call("a","ip","-j","-s","link","show","dev","wan0").stdout)[0]
            st=link.get("stats64",link.get("stats",{})); data["outer_bytes"]=int(st["rx"]["bytes"])+int(st["tx"]["bytes"])
            data["fd_count"]=len(list((path/"fd").iterdir()))
            data["task_count"]=len(list((path/"task").iterdir()))
            data["map_count"]=sum(1 for _ in (path/"maps").open())
            data["route_count"]=len(json.loads(call("s","ip","-j","-4","route","show",check=False).stdout))
            data["server_link_stats"]=call("s","ip","-s","link","show",check=False).stdout
            data["server_socket_stats"]=call("s","ss","-m","-s",check=False).stdout
            samples.append(data)
            with (out/"samples.jsonl").open("a") as f:f.write(json.dumps(data)+"\n")
            print("H3360_SAMPLE "+json.dumps({k:v for k,v in data.items() if k not in ("memory.stat","cgroup.procs","server_link_stats","server_socket_stats")},separators=(",",":")),flush=True)
            return data
        def tick(label,seconds,period=5):
            t=time.monotonic()
            while time.monotonic()-t<seconds:
                snapshot(label);time.sleep(min(period,max(0,t+seconds-time.monotonic())))
            snapshot(label+"-end")
        def mappings(label):
            # Classify separately: private anonymous/heap, file, device-backed UMEM, special.
            buckets={}
            bucket="other"
            for l in (P("/proc")/str(pid)/"smaps").read_text().splitlines():
                if re.match(r"^[0-9a-f]+-[0-9a-f]+\s",l):
                    p=l.split(None,5); name=p[5] if len(p)>5 else ""
                    bucket=("heap" if name=="[heap]" else "anon" if not name or name.startswith("[anon:") else "device_or_xdp" if name.startswith("/dev/") or "xdp" in name.lower() else "special" if name.startswith("[") else "file")
                    buckets.setdefault(bucket,{})
                else:
                    k,_,v=l.partition(":")
                    if k in ("Rss","Pss","Anonymous","Private_Dirty","Private_Clean","Shared_Clean","Shared_Dirty","Swap"):
                        buckets[bucket][k]=buckets[bucket].get(k,0)+int(v.split()[0])
            (out/("smaps-"+label+".json")).write_text(json.dumps(buckets,indent=2))
            print("H3360_SMAPS "+json.dumps({"label":label,"buckets":buckets}),flush=True)
            (out/("smaps-"+label+".txt")).write_text((P("/proc")/str(pid)/"smaps").read_text())
        def allocator(label):
            n=len(receipt.setdefault("allocator",[]))+1
            (reportdir/"trigger.tmp").write_text(str(n))
            os.replace(reportdir/"trigger.tmp",reportdir/"trigger")
            xml=reportdir/(str(n)+".xml")
            deadline=time.monotonic()+5
            while not xml.exists() and time.monotonic()<deadline:time.sleep(.1)
            assert xml.is_file(),"malloc_info diagnostic did not return"
            tree=ET.parse(xml).getroot()
            total={t.attrib["type"]:int(t.attrib["size"]) for t in tree.findall("total")}
            system={t.attrib["type"]:int(t.attrib["size"]) for t in tree.findall("system")}
            row={"label":label,"heaps":len(tree.findall("heap")),"total_bytes":total,"system_bytes":system,
                 "estimated_nonfree_arena_bytes":system["current"]-total.get("fast",0)-total.get("rest",0),
                 "mmap_bytes":total.get("mmap",0)}
            receipt["allocator"].append(row)
            print("H3363_ALLOCATOR "+json.dumps(row),flush=True)
            return row
        start("echo","o",sys.executable,"-u",self,"echo");wait("echo","ECHO_READY")
        start("tcp-echo","o",sys.executable,"-u",self,"tcp-echo");wait("tcp-echo","TCP_ECHO_READY")
        for i,n in enumerate("abc",2):
            extra=("--mode","fec-fixed","--fec-profile",("5" if n=="b" else "4"))
            seconds=(17+3*(i-2)) if rotate else 0
            start(n,n,root/"wbd-v4-client","--raw-interface","wan0","--local-ip",f"10.25.{i}.2","--local-port",44100,"--peer-ip","10.25.1.2","--peer-port","443","--tun-name","wbdc0","--username",n,"--password-file",tmp/"pw","--auto-ip","--installation-id-file",tmp/(n+".install"),"--tls-ca-pem",tmp/"cert.pem","--tls-verify-server","--rotation-interval",f"{seconds}s",*common,*extra)
            wait(n,"V4_PUBLIC_PATH_NEW_GENERATION_READY role=client generation=1",60)
            addr=json.loads(call(n,"ip","-j","-4","addr","show","dev","wbdc0").stdout)[0]["addr_info"]
            leases[n]=next(a["local"] for a in addr if a["family"]=="inet")
            call(n,"ip","route","replace","10.90.0.2/32","dev","wbdc0")
            q=call(n,sys.executable,"-u",self,"probe",1,1)
            assert json.loads(q.stdout.strip())["ok"],q.stdout
        assert len(set(leases.values()))==3
        pid=procs["a"].pid
        snapshot("all-connected");allocator("all-connected")
        for cycle in range(1,3):
            phase("cycle-"+str(cycle))
            cr={"cycle":cycle,"business":{},"short":{},"udp":{}}
            loads={}
            a=snapshot(f"cycle-{cycle}-load-start")
            for i,n in enumerate("abc",18501):
                start("iperf-server-"+n,"o","iperf3","-s","-B","10.90.0.2","-p",i,"-1","-J")
                time.sleep(.3)
                loads[n]=start("iperf-client-"+n,n,"iperf3","-c","10.90.0.2","-p",i,"-P","4","--bidir","-t","35","-J")
                start("short-"+n,n,sys.executable,"-u",self,"tcp-churn",100,4)
            tick(f"cycle-{cycle}-load",35)
            for n,p in loads.items():
                try:rc=p.wait(timeout=35)
                except sp.TimeoutExpired:rc=stop("iperf-client-"+n,2)
                try:
                    result=json.loads(text(out/("iperf-client-"+n+".log")))
                    streams=result.get("end",{}).get("streams",[])
                    amount=sum(x.get("receiver",{}).get("bytes",0) for x in streams)
                except ValueError:amount=0;streams=[]
                cr["business"][n]={"streams":len(streams),"receiver_bytes":amount,"rc":rc}
                stop("iperf-server-"+n,2)
                try:procs["short-"+n].wait(timeout=35)
                except sp.TimeoutExpired:stop("short-"+n,2)
                try:cr["short"][n]=json.loads(text(out/("short-"+n+".log")).strip())
                except ValueError:cr["short"][n]={"error":"unfinished"}
                q=call(n,sys.executable,"-u",self,"probe",3,1)
                cr["udp"][n]=[json.loads(l)["ok"] for l in q.stdout.splitlines()]
            b=snapshot(f"cycle-{cycle}-load-end")
            cr["load_end"]=b["smaps_kib"]
            cr["outer_bytes"]=b["outer_bytes"]-a["outer_bytes"]
            cr["cpu_seconds"]=(b["cpu_ticks"]-a["cpu_ticks"])/b["clock_ticks_per_second"]
            cr["cpu_s_per_outer_gib"]=cr["cpu_seconds"]*2**30/max(1,cr["outer_bytes"])
            allocator(f"cycle-{cycle}-load-end")
            tick(f"cycle-{cycle}-idle",45)
            cr["idle_end"]=snapshot(f"cycle-{cycle}-idle-end")["smaps_kib"]
            allocator(f"cycle-{cycle}-idle-end");mappings(f"cycle-{cycle}-idle-end")
            for k in ("iperf-client-a","iperf-client-b","iperf-client-c","iperf-server-a","iperf-server-b","iperf-server-c","short-a","short-b","short-c"):
                shutil.copyfile(out/(k+".log"),out/(f"cycle-{cycle}-"+k+".log"))
            receipt["rounds"].append(cr)
            (out/"receipt.json").write_text(json.dumps(receipt,indent=2))
            print("H3363_ROUND "+json.dumps(cr,separators=(",",":")),flush=True)
        receipt["client_rotation_marks"]={n:[l for l in text(out/(n+".log")).splitlines() if ("ROTATE" in l or "REKEY" in l or "NEW_GENERATION_READY" in l) and ("READY" in l or "PASS" in l or "REKEY" in l)] for n in "abc"}
        # Keep the Linux client process alive through a genuine peer-health
        # timeout and unsuccessful cold reconnects. No native owner can
        # survive a normal Stop fence; only then sample the retained heap.
        for n in "bc":procs[n].terminate()
        for n in "bc":assert procs[n].wait(timeout=30)==0
        before=len(text(out/"a.log").splitlines())
        drop1=["-s","10.25.2.2","-j","DROP"];drop2=["-d","10.25.2.2","-j","DROP"]
        call("r","iptables","-I","FORWARD","1",*drop1)
        call("r","iptables","-I","FORWARD","1",*drop2)
        deadline=time.monotonic()+180;proof=[]
        while time.monotonic()<deadline:
            snapshot("wait-native-zero")
            lines=text(out/"a.log").splitlines()[before:]
            proof=[l for l in lines if ("WBD_DUAL_RUST_TCP_OWNER_STOP " in l and "flows_and_sockets_dropped=1" in l) or ("H3284_MEMORY_RECLAIM " in l and "active_owners=0" in l and "reason=last_retire" in l)]
            if proof:break
            time.sleep(5)
        assert proof,"actual client owner zero not confirmed"
        receipt["native_zero_proof"]=proof
        mappings("zero");allocator("zero")
        tick("zero-idle",120)
        receipt["zero_tail"]=snapshot("zero-plus120")
        mappings("zero-plus120");allocator("zero-plus120")
        receipt["native_zero_confirmed"]=True
        assert procs["a"].poll() is None and procs["a"].pid==pid
        call("r","iptables","-D","FORWARD",*drop1);call("r","iptables","-D","FORWARD",*drop2)
        deadline=time.monotonic()+120;ok=False
        while time.monotonic()<deadline:
            lines=text(out/"a.log").splitlines()[before:]
            if any("WBD_RECONNECT_READY" in l for l in lines):
                p=call("a","ip","route","replace","10.90.0.2/32","dev","wbdc0",check=False)
                if p.returncode==0:
                    echo=call("a",sys.executable,"-u",self,"probe",3,1,check=False)
                    if echo.returncode==0 and all(json.loads(l)["ok"] for l in echo.stdout.splitlines()):
                        ok=True;break
            time.sleep(2)
        assert ok,"same PID client reconnect actual echo failed"
        receipt["same_pid_reconnect"]=True
        receipt["client_exit"]=stop("a",30);assert receipt["client_exit"]==0
        receipt["server_backend_markers"]=[l for l in text(out/"a.log").splitlines() if ("XDP" in l or "RAW" in l) and ("READY" in l or "STOP" in l or "carrier=" in l)][:80]
        receipt["stop_server"]=stop("server",30)
        assert receipt["stop_server"]==0
        receipt["status"]="PASS_REAL_MEMORY_LIFECYCLE"
        assert any(x["receiver_bytes"]>0 for c in receipt["rounds"] for x in c["business"].values()) or sum(x.get("ok",0) for c in receipt["rounds"] for x in c["short"].values())>=100
        receipt["samples"]=len(samples)
    finally:
        for k in list(procs):stop(k,3)
        for l in links:call(None,"ip","link","del",l,check=False)
        for n in reversed(created):call(None,"ip","netns","del",names[n],check=False)
        rem=call(None,"ip","netns","list").stdout
        receipt["namespace_cleanup"]=all(v not in rem for v in names.values())
        (out/"receipt.json").write_text(json.dumps(receipt,indent=2))
        print("H3360_MEMORY_ACTUAL "+json.dumps(receipt,separators=(",",":")),flush=True)
    assert receipt["namespace_cleanup"] and receipt["status"]=="PASS_REAL_MEMORY_LIFECYCLE"
if __name__=="__main__":
    cmd=sys.argv[1]
    if cmd=="echo":echo()
    elif cmd=="probe":probe(*map(float,sys.argv[2:]))
    elif cmd=="tcp-echo":tcp_echo()
    elif cmd=="tcp-churn":tcp_churn(*map(int,sys.argv[2:]))
    else:assert cmd=="actual";actual(*sys.argv[2:])

