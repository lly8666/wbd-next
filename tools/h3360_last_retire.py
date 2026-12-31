#!/usr/bin/env python3
"""H3360 exact production server process memory lifecycle, no forced trim."""
import json,os,pathlib,re,secrets,signal,socket,subprocess as sp,sys,tempfile,time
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
def actual(root,out,source):
    assert os.geteuid()==0 and os.environ["GITHUB_ACTIONS"]=="true" and os.environ["GITHUB_REF"]=="refs/heads/experiment/m0-h3317-linux-fec-audit"
    root=P(root).resolve();out=P(out).resolve();out.mkdir(parents=True,exist_ok=True)
    m=json.loads((root/"manifest.json").read_text());assert m["source_sha"]==source and m["production_release"] and not m["test_probe_exports"]
    assert set(m["rust_features"])=={"m0_v4_embedded_go","fec2_product_record","native_fec_acceleration"}
    env={k:v for k,v in os.environ.items() if not k.startswith(("WBD_","MALLOC_")) and k not in ("GODEBUG","GOGC","GOMEMLIMIT","LD_PRELOAD")}
    env["LD_LIBRARY_PATH"]=str(root);env["WBD_M0_QOS_FIXTURE_RAW"]="1"
    diagnostic=os.environ.get("H3360_DIAGNOSTIC")=="1"
    tag=secrets.token_hex(3);names={k:"h3358"+tag+k for k in "abcrso"};created=[];links=[];procs={}
    receipt={"source":source,"case":"shared server, 2x Normal Fixed6 + 1x Game4 Fixed6, actual RAW","status":"INCOMPLETE"}
    def call(n,*args,check=True,timeout=15):
        return sp.run((["ip","netns","exec",names[n]] if n else [])+list(map(str,args)),capture_output=True,text=True,timeout=timeout,check=check,env=env)
    def start(k,n,*args):
        with (out/(k+".log")).open("w") as f:procs[k]=sp.Popen(["ip","netns","exec",names[n],*map(str,args)],stdout=f,stderr=sp.STDOUT,env=(dict(env,GODEBUG="gctrace=1,scavtrace=1") if diagnostic and k=="server" else env))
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
        snapshot("server-no-clients")
        mappings("cold")
        self=P(__file__).resolve()
        start("echo","o",sys.executable,"-u",self,"echo");wait("echo","ECHO_READY")
        for i,n in enumerate("abc",2):
            extra=["--mode","fec-fixed","--fec-profile","6"] if n!="c" else ["--mode","game4","--game-fec","fixed6"]
            p=start(n,n,root/"wbd-v4-client","--raw-interface","wan0","--local-ip",f"10.25.{i}.2","--local-port","44100","--peer-ip","10.25.1.2","--peer-port","443","--tun-name","wbdc0","--username",n,"--password-file",tmp/"pw","--auto-ip","--installation-id-file",tmp/(n+".install"),"--tls-ca-pem",tmp/"cert.pem","--tls-verify-server","--rotation-interval","0s",*common,*extra)
            wait(n,"V4_PUBLIC_PATH_NEW_GENERATION_READY role=client generation=1",60)
            addr=json.loads(call(n,"ip","-j","-4","addr","show","dev","wbdc0").stdout)[0]["addr_info"]
            leases[n]=next(a["local"] for a in addr if a["family"]=="inet")
            call(n,"ip","route","replace","10.90.0.2/32","dev","wbdc0")
            q=call(n,sys.executable,"-u",self,"probe",1,1)
            assert json.loads(q.stdout.strip())["ok"],q.stdout
            snapshot("connected-"+n)
        assert len(set(leases.values()))==3
        tick("connected-baseline",30)
        if diagnostic:
            for dev in ("rs0","ra0","rb0","rc0"):call("r","tc","qdisc","replace","dev",dev,"root","netem","delay","200ms")
        load_seconds=120 if diagnostic else 60
        loads={}
        for i,n in enumerate("abc",18501):
            start("iperf-server-"+n,"o","iperf3","-s","-B","10.90.0.2","-p",i,"-1","-J")
            time.sleep(.3)
            loads[n]=start("iperf-client-"+n,n,"iperf3","-c","10.90.0.2","-p",i,"-P","4","--bidir","-t",str(load_seconds),"-J")
        tick("load",load_seconds)
        receipt["business"]={}
        for n,p in loads.items():
            assert p.wait(timeout=40)==0,text(out/("iperf-client-"+n+".log"))[-1000:]
            result=json.loads(text(out/("iperf-client-"+n+".log")))
            streams=result.get("end",{}).get("streams",[])
            assert sum(x.get("receiver",{}).get("bytes",0) for x in streams)>0
            receipt["business"][n]={"streams":len(streams),"receiver_bytes":sum(x.get("receiver",{}).get("bytes",0) for x in streams)}
        if not diagnostic:
            # One active low-rate UDP client, other two remain connected. No test traffic on silent tail.
            sparse=start("sparse","a",sys.executable,"-u",self,"probe",180,1)
            tick("one-client-sparse",180)
            assert sparse.wait(timeout=5)==0
            ss=[json.loads(l) for l in text(out/"sparse.log").splitlines()]
            receipt["sparse"]={"sent":len(ss),"exact_echo":sum(x["ok"] for x in ss)}
            latency=sorted(x["rtt_ms"] for x in ss if x["ok"])
            receipt["sparse"]["rtt_ms"]={str(p):latency[min(len(latency)-1,int((len(latency)-1)*p/100))] for p in (50,95,99,100)} if latency else {}
            assert len(ss)==180 and receipt["sparse"]["exact_echo"]>=170
            tick("all-health-only",120)
            for n in "abc":
                q=call(n,sys.executable,"-u",self,"probe",1,1)
                assert json.loads(q.stdout.strip())["ok"]
                assert procs[n].poll() is None and text(out/(n+".log")).count("V4_PUBLIC_PATH_NEW_GENERATION_READY role=client")==1
            receipt["post_silent_all_three_echo"]=True
        else:
            for dev in ("rs0","ra0","rb0","rc0"):call("r","tc","qdisc","del","dev",dev,"root")
        # All actual client processes terminate; keep same server alive until exact zero flows.
        for n in "abc":
            p=procs[n]
            if p.poll() is None:p.terminate()
        for n in "abc":assert procs[n].wait(timeout=30)==0
        deadline=time.monotonic()+150
        proof=[]
        while time.monotonic()<deadline:
            snapshot("wait-native-zero")
            proof=[l for l in text(out/"server.log").splitlines() if re.search(r"V4_PUBLIC_(GAME_GROUP|MIXED_NORMAL)_STOP_DRAINED reason=.*remaining_flows=0\b",l)]
            if proof:break
            time.sleep(5)
        receipt["native_zero_proof"]=proof
        receipt["native_zero_confirmed"]=bool(proof)
        if proof:
            mappings("native-zero")
            tick("native-zero-idle",60)
            mappings("native-zero-plus60")
        else:
            mappings("zero-unconfirmed")
        assert proof,"actual server owner zero not confirmed"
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
    else:assert cmd=="actual";actual(*sys.argv[2:])
