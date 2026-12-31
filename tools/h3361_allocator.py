#!/usr/bin/env python3
"""H3361 repeated authenticated lifecycle on one real server PID; no forced trim."""
import json,os,pathlib,re,secrets,signal,socket,subprocess as sp,sys,tempfile,time,shutil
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
    tag=secrets.token_hex(3);names={k:"h3358"+tag+k for k in "abcrso"};created=[];links=[];procs={}
    receipt={"source":source,"case":"shared server repeated lifecycle; Normal Fixed6, Normal Off, Game4 Fixed6","backend":os.environ.get("H3361_BACKEND","raw"),"status":"INCOMPLETE","rounds":[]}
    def call(n,*args,check=True,timeout=15):
        return sp.run((["ip","netns","exec",names[n]] if n else [])+list(map(str,args)),capture_output=True,text=True,timeout=timeout,check=check,env=env)
    def start(k,n,*args):
        with (out/(k+".log")).open("w") as f:procs[k]=sp.Popen(["ip","netns","exec",names[n],*map(str,args)],stdout=f,stderr=sp.STDOUT,env=(dict(env,GODEBUG="gctrace=1,scavtrace=1") if k=="server" else env))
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
        common=["--outer-repair","off","--server-name","h3357.example.test","--route-key-hex-file",tmp/"route.hex","--outer-mtu",1460]
        srv=start("server","s",root/"wbd-v4-server","--raw-interface","wan0","--local-ip","10.25.1.2","--local-port",443,"--tun-name","wbds0","--tun-ipv4","10.66.0.1/24","--lease-pool","10.66.0.128/25","--users-file",tmp/"users.json","--tls-cert",tmp/"cert.pem","--tls-key",tmp/"key.pem","--full-cone=false","--mode","shared",*common)
        wait("server","V4_PUBLIC_MIXED_MULTI_SERVER_READY")
        pid=srv.pid
        samples=[];leases={}
        def snapshot(label):
            assert srv.poll() is None
            path=P("/proc")/str(pid)
            assert "wbd-v4-server" in (path/"comm").read_text()
            def kb(file,keys):
                d={}
                for l in (path/file).read_text().splitlines():
                    k,_,v=l.partition(":")
                    if k in keys:d[k]=int(v.split()[0])
                return d
            data={"phase":label,"time_mono":time.monotonic(),"server_pid":pid,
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
        # Isolated diagnostic only: no product changes, no trim, no forced garbage collection.
        def allocator_info(label):
            xml=out/("allocator-"+label+".xml")
            g=sp.run(["gdb","-nx","-batch","-p",str(pid),"-ex","set pagination off","-ex","set scheduler-locking off","-ex","set language c","-ex",f'set $fp=(void*)fopen("{xml}","w")',"-ex","call (int)malloc_info(0,$fp)","-ex","call (int)fclose($fp)","-ex","detach"],capture_output=True,text=True,timeout=25)
            (out/("allocator-"+label+".gdb.log")).write_text(g.stdout+"\n"+g.stderr)
            assert g.returncode==0 and xml.exists(),g.stdout[-500:]+g.stderr[-500:]
            import xml.etree.ElementTree as ET
            x=ET.parse(xml).getroot()
            totals={e.attrib["type"]:int(e.attrib["size"]) for e in x.findall("total")}
            syscur=next(int(e.attrib["size"]) for e in x.findall("system") if e.attrib["type"]=="current")
            v=dict(label=label,arena_count=len(x.findall("heap")),system_current=syscur,totals=totals,estimated_nonfree=syscur-totals.get("fast",0)-totals.get("rest",0)+totals.get("mmap",0))
            print("H3361_ALLOCATOR "+json.dumps(v),flush=True)
            return v
        snapshot("server-no-clients")
        receipt["allocator_cold"]=allocator_info("cold")
        mappings("cold")
        self=P(__file__).resolve()
        start("echo","o",sys.executable,"-u",self,"echo");wait("echo","ECHO_READY")
        start("tcp-echo","o",sys.executable,"-u",self,"tcp-echo");wait("tcp-echo","TCP_ECHO_READY")
        for cycle in range(1,4):
            phase("cycle-"+str(cycle));leases.clear()
            before=len(text(out/"server.log").splitlines())
            cr={"cycle":cycle,"business":{},"short":{}}
            for i,n in enumerate("abc",2):
                extra=(["--mode","fec-fixed","--fec-profile","6"] if n=="a" else ["--mode","normal"] if n=="b" else ["--mode","game4","--game-fec","fixed6"])
                # Keep generation and tuple distinct; same user install IDs and lease pool reused.
                start(n,n,root/"wbd-v4-client","--raw-interface","wan0","--local-ip",f"10.25.{i}.2","--local-port",44100+cycle*64,"--peer-ip","10.25.1.2","--peer-port","443","--tun-name","wbdc0","--username",n,"--password-file",tmp/"pw","--auto-ip","--installation-id-file",tmp/(n+".install"),"--tls-ca-pem",tmp/"cert.pem","--tls-verify-server","--rotation-interval","0s",*common,*extra)
                wait(n,"V4_PUBLIC_PATH_NEW_GENERATION_READY role=client generation=1",60)
                addr=json.loads(call(n,"ip","-j","-4","addr","show","dev","wbdc0").stdout)[0]["addr_info"]
                leases[n]=next(a["local"] for a in addr if a["family"]=="inet")
                call(n,"ip","route","replace","10.90.0.2/32","dev","wbdc0")
                q=call(n,sys.executable,"-u",self,"probe",1,1)
                assert json.loads(q.stdout.strip())["ok"],q.stdout
            assert len(set(leases.values()))==3
            cr["connected"]=snapshot(f"cycle-{cycle}-connected")["smaps_kib"]
            loads={}
            # Repeated independent real TCP short connections concurrently with multi-stream bulk.
            for i,n in enumerate("abc",18501):
                start("iperf-server-"+n,"o","iperf3","-s","-B","10.90.0.2","-p",i,"-1","-J")
                time.sleep(.3)
                loads[n]=start("iperf-client-"+n,n,"iperf3","-c","10.90.0.2","-p",i,"-P","4","--bidir","-t","25","-J")
                start("short-"+n,n,sys.executable,"-u",self,"tcp-churn",100,4)
            tick(f"cycle-{cycle}-load",25)
            for n,p in loads.items():
                assert p.wait(timeout=40)==0,text(out/("iperf-client-"+n+".log"))[-1000:]
                result=json.loads(text(out/("iperf-client-"+n+".log")))
                streams=result.get("end",{}).get("streams",[])
                amount=sum(x.get("receiver",{}).get("bytes",0) for x in streams)
                assert amount>0
                cr["business"][n]={"streams":len(streams),"receiver_bytes":amount}
                assert procs["short-"+n].wait(timeout=80)==0
                cr["short"][n]=json.loads(text(out/("short-"+n+".log")).strip())
                assert cr["short"][n]["ok"]>=90
                q=call(n,sys.executable,"-u",self,"probe",1,1)
                assert json.loads(q.stdout.strip())["ok"]
            cr["load_end"]=snapshot(f"cycle-{cycle}-load-end")["smaps_kib"]
            # 4 cycles deliberately through the real Health retirement path, not synthetic counters.
            for n in "abc":procs[n].terminate()
            for n in "abc":assert procs[n].wait(timeout=30)==0
            deadline=time.monotonic()+150;proof=[]
            while time.monotonic()<deadline:
                snapshot(f"cycle-{cycle}-wait-native-zero")
                proof=[l for l in text(out/"server.log").splitlines()[before:] if re.search(r"V4_PUBLIC_(GAME_GROUP|MIXED_NORMAL)_STOP_DRAINED reason=.*remaining_flows=0(?: |$)",l)]
                if proof:break
                time.sleep(5)
            assert proof,"actual server owner zero not confirmed"
            cr["native_zero_proof"]=proof
            # A newer actual last_retire marker (when above trim floor) is additional corroboration.
            cr["last_retire_markers"]=[l for l in text(out/"server.log").splitlines()[before:] if "H3284_MEMORY_RECLAIM scope=process reason=last_retire active_owners=0" in l]
            mappings("cycle-"+str(cycle)+"-zero")
            tick(f"cycle-{cycle}-zero-idle",45)
            end=snapshot(f"cycle-{cycle}-zero-tail")
            cr["zero_tail"]={k:end[k] for k in ("status_kib","smaps_kib","fd_count","task_count","map_count","route_count")}
            mappings("cycle-"+str(cycle)+"-zero-plus45")
            cr["allocator"]=allocator_info("cycle-"+str(cycle)+"-zero")
            for k in ("a","b","c","iperf-client-a","iperf-client-b","iperf-client-c","iperf-server-a","iperf-server-b","iperf-server-c","short-a","short-b","short-c"):
                shutil.copyfile(out/(k+".log"),out/(f"cycle-{cycle}-"+k+".log"))
            receipt["rounds"].append(cr)
            (out/"receipt.json").write_text(json.dumps(receipt,indent=2))
            print("H3361_ROUND "+json.dumps(cr,separators=(",",":")),flush=True)
        assert len(receipt["rounds"])==3
        receipt["native_zero_confirmed"]=True
        receipt["server_backend_markers"]=[l for l in text(out/"server.log").splitlines() if ("XDP" in l or "RAW" in l) and ("READY" in l or "STOP" in l or "carrier=" in l)][:80]
        receipt["stop_server"]=stop("server",30)
        assert receipt["stop_server"]==0
        receipt["status"]="PASS_REAL_MEMORY_LIFECYCLE"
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
