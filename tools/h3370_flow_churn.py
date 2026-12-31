#!/usr/bin/env python3
"""H3358 real Linux root namespaces: physical path interruption/reconnect, persistent UDP socket."""
import contextlib,hashlib,json,os,pathlib,re,secrets,select,signal,socket,struct,subprocess as sp,sys,tempfile,time
P=pathlib.Path
def text(p):return p.read_text(errors="replace") if p.exists() else ""
import asyncio,resource
COUNT=4608
def raise_fd():
    soft,hard=resource.getrlimit(resource.RLIMIT_NOFILE)
    if soft<COUNT+1024:resource.setrlimit(resource.RLIMIT_NOFILE,(min(hard,COUNT+1024),hard))
    assert resource.getrlimit(resource.RLIMIT_NOFILE)[0]>=COUNT+1024
async def origin_async():
    raise_fd()
    async def h(r,w):
        try:
            token=await r.readexactly(8);w.write(token);await w.drain()
            await r.read()
            w.close();await w.wait_closed()
        except (OSError,asyncio.IncompleteReadError):w.close()
    srv=await asyncio.start_server(h,"10.90.0.2",18491,backlog=8192)
    print("H3370_ORIGIN_READY",flush=True)
    async with srv:await srv.serve_forever()
async def churn_async(out):
    raise_fd(); out=P(out); flows=[]
    async def create(i):
        r,w=await asyncio.wait_for(asyncio.open_connection("10.90.0.2",18491),15)
        token=struct.pack("!Q",i+1)
        w.write(token);await w.drain()
        assert await asyncio.wait_for(r.readexactly(8),15)==token
        return r,w
    for n in range(0,COUNT,64):
        flows.extend(await asyncio.gather(*(create(i) for i in range(n,min(n+64,COUNT)))))
    assert len(flows)==COUNT
    print("H3370_OPEN_EXACT "+str(len(flows)),flush=True)
    end=time.monotonic()+60
    while text(out/"phase").strip()!="close":
        assert time.monotonic()<end
        await asyncio.sleep(.1)
    async def close(r,w):
        w.write_eof()
        assert await asyncio.wait_for(r.read(),15)==b""
        w.close();await w.wait_closed()
    for n in range(0,COUNT,64):
        await asyncio.gather(*(close(r,w) for r,w in flows[n:n+64]))
    print("H3370_CLOSE_EXACT "+str(len(flows)),flush=True)
def probe():
    with socket.create_connection(("10.90.0.2",18491),10) as s:
        b=b"postcool";s.sendall(b);s.shutdown(socket.SHUT_WR)
        got=b""
        while len(got)<len(b):
            x=s.recv(8);assert x;got+=x
        assert got==b
    print("H3370_POSTCOOL_EXACT",flush=True)
def actual(root,out,source,mode):
    assert mode in ("baseline","candidate")
    assert os.geteuid()==0 and os.environ["GITHUB_ACTIONS"]=="true" and os.environ["GITHUB_REF"]=="refs/heads/experiment/m0-h3317-linux-fec-audit"
    root=P(root).resolve();out=P(out).resolve();out.mkdir(parents=True,exist_ok=True)
    m=json.loads((root/"manifest.json").read_text());assert m["source_sha"]==source and m["production_release"] and not m["test_probe_exports"]
    assert set(m["rust_features"])=={"m0_v4_embedded_go","fec2_product_record","native_fec_acceleration"}
    env={k:v for k,v in os.environ.items() if not k.startswith(("WBD_","MALLOC_")) and k not in ("GODEBUG","GOGC","GOMEMLIMIT","LD_PRELOAD")}
    env["LD_LIBRARY_PATH"]=str(root)
    tag=secrets.token_hex(3);names={k:"h3370"+tag+k for k in "crso"};created=[];links=[];procs={}
    receipt={"source":source,"case":mode+" real 4608 concurrent Normal Off TCP connections then actual close, same connected processes","status":"INCOMPLETE"}
    def call(n,*args,check=True,timeout=15):
        return sp.run((["ip","netns","exec",names[n]] if n else [])+list(map(str,args)),capture_output=True,text=True,timeout=timeout,check=check,env=env)
    def start(k,n,*args):
        with (out/(k+".log")).open("w") as f:procs[k]=sp.Popen(["ip","netns","exec",names[n],*map(str,args)],stdout=f,stderr=sp.STDOUT,env=env)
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
    def no_tun():
        return call("c","ip","link","show","dev","wbdc0",check=False).returncode!=0
    def phase(v):(out/"phase").write_text(v)
    self=P(__file__).resolve()
    try:
      with tempfile.TemporaryDirectory(prefix="h3358-path-") as d:
        tmp=P(d)
        for n in names:
            call(None,"ip","netns","add",names[n]);created.append(n);call(n,"ip","link","set","lo","up")
        pair("c","r","wan0","rc0","10.25.2.2/29","10.25.2.1/29")
        pair("s","r","wan0","rs0","10.25.1.2/30","10.25.1.1/30")
        pair("s","o","lan","origin","10.90.0.1/24","10.90.0.2/24")
        call("r","sysctl","-qw","net.ipv4.ip_forward=1");call("r","iptables","-P","FORWARD","ACCEPT")
        call("c","ip","route","add","10.25.1.0/30","via","10.25.2.1")
        call("s","ip","route","add","10.25.2.0/29","via","10.25.1.1")
        call("o","ip","route","add","10.66.0.0/24","via","10.90.0.1")
        call("s","sysctl","-qw","net.ipv4.ip_forward=1");call("s","iptables","-P","FORWARD","DROP")
        for a,b in (("lan","wbds0"),("wbds0","lan")):call("s","iptables","-A","FORWARD","-i",a,"-o",b,"-j","ACCEPT")
        for n,flag in (("c","--dport"),("s","--sport")):call(n,"iptables","-A","OUTPUT","-o","wan0","-p","tcp",flag,"443","--tcp-flags","RST","RST","-j","DROP")
        rc=call("c","ip","route","get","10.25.1.2").stdout;assert "dev wan0" in rc and "src 10.25.2.2" in rc
        receipt["resolver_route"]=rc
        pw=secrets.token_hex(20);(tmp/"users.json").write_text(json.dumps({"memory":pw}));(tmp/"pw").write_text(pw)
        for f in (tmp/"users.json",tmp/"pw"):f.chmod(0o600)
        call("s","openssl","req","-x509","-newkey","rsa:2048","-sha256","-days","1","-nodes","-keyout",tmp/"key.pem","-out",tmp/"cert.pem","-subj","/CN=h3357.example.test","-addext","subjectAltName=DNS:h3357.example.test")
        call("s",root/"wbd-v4-server","--init-route-key-file",tmp/"route.hex")
        common=["--outer-repair","off","--server-name","h3357.example.test","--route-key-hex-file",tmp/"route.hex","--outer-mtu",1460]
        start("server","s",root/"wbd-v4-server","--raw-interface","wan0","--local-ip","10.25.1.2","--local-port",443,"--tun-name","wbds0","--tun-ipv4","10.66.0.1/24","--lease-pool","10.66.0.128/25","--users-file",tmp/"users.json","--tls-cert",tmp/"cert.pem","--tls-key",tmp/"key.pem","--full-cone=false","--mode","shared",*common)
        wait("server","V4_PUBLIC_MIXED_MULTI_SERVER_READY")
        phase("open")
        client=start("client","c",root/"wbd-v4-client","--raw-interface","wan0","--local-ip","10.25.2.2","--local-port",44100,"--peer-ip","10.25.1.2","--peer-port",443,"--tun-name","wbdc0","--username","memory","--password-file",tmp/"pw","--auto-ip","--installation-id-file",tmp/"client.install","--tls-ca-pem",tmp/"cert.pem","--tls-verify-server","--rotation-interval","0s","--mode","normal",*common)
        wait("client","V4_PUBLIC_PATH_NEW_GENERATION_READY role=client generation=1",35)
        call("c","ip","route","replace","10.90.0.2/32","dev","wbdc0")
        start("origin","o",sys.executable,"-u",self,"origin");wait("origin","H3370_ORIGIN_READY")
        samples=[]
        def snap(label):
            row={"phase":label,"time_mono":time.monotonic()}
            for side in ("client","server"):
                proc=procs[side];assert proc.poll() is None
                procroot=P("/proc")/str(proc.pid);fields={}
                for l in (procroot/"smaps_rollup").read_text().splitlines():
                    if l.startswith(("Rss:","Pss:","Anonymous:","Private_Dirty:")):
                        k,v=l.split(":",1);fields[k]=int(v.split()[0])
                fields.update(pid=proc.pid,fd_count=len(list((procroot/"fd").iterdir())),threads=len(list((procroot/"task").iterdir())))
                row[side]=fields
            samples.append(row)
            with (out/"samples.jsonl").open("a") as stream:stream.write(json.dumps(row)+"\n")
            return row
        snap("cold-connected")
        app=start("churn","c",sys.executable,"-u",self,"churn",out)
        wait("churn","H3370_OPEN_EXACT "+str(COUNT),100)
        snap("all-live")
        phase("close")
        wait("churn","H3370_CLOSE_EXACT "+str(COUNT),100)
        assert app.wait(timeout=5)==0
        snap("all-app-closed")
        stop_at=time.monotonic()+125
        while time.monotonic()<stop_at:
            snap("connected-idle")
            time.sleep(min(10,max(0,stop_at-time.monotonic())))
        snap("connected-idle-plus125")
        receipt["exact_opened_and_app_closed"]=COUNT
        receipt["closed_native_flows_before_group_stop"]={}
        receipt["map_reclaim_markers"]={}
        for side in ("client","server"):
            raw=text(out/(side+".log"))
            receipt["closed_native_flows_before_group_stop"][side]=len(re.findall(r"H3299_MIDDLE_TCP_STOP [^\n]*state=Closed",raw))
            receipt["map_reclaim_markers"][side]=[l for l in raw.splitlines() if "H3370_TCP_FLOW_MAP_RECLAIM" in l]
        assert all(x>=COUNT-16 for x in receipt["closed_native_flows_before_group_stop"].values()),receipt
        if mode=="candidate":
            assert all(any("capacity_before=" in l and "value_bytes=" in l and int(re.search(r"value_bytes=(\d+)",l)[1])>1024 for l in a) for a in receipt["map_reclaim_markers"].values()),receipt
        else:assert not any(receipt["map_reclaim_markers"].values())
        q=call("c",sys.executable,"-u",self,"probe")
        assert "H3370_POSTCOOL_EXACT" in q.stdout
        receipt["post_cool_actual_echo"]=True
        receipt["samples"]=samples
        receipt["stop"]={k:stop(k) for k in ("client","server")}
        assert receipt["stop"]=={"client":0,"server":0} and no_tun()
        assert "V4_PUBLIC_MIXED_NORMAL_STOP_DRAINED" in text(out/"server.log")
        receipt["status"]="PASS_REAL_TCP_FLOW_CHURN_MEMORY"
    finally:
        for k in list(procs):stop(k,3)
        for l in links:call(None,"ip","link","del",l,check=False)
        for n in reversed(created):call(None,"ip","netns","del",names[n],check=False)
        rem=call(None,"ip","netns","list").stdout
        receipt["namespace_cleanup"]=all(v not in rem for v in names.values())
        (out/"receipt.json").write_text(json.dumps(receipt,indent=2))
        print("H3370_FLOW_MAP_ACTUAL "+json.dumps(receipt,separators=(",",":")),flush=True)
    assert receipt["namespace_cleanup"]
if __name__=="__main__":
    cmd=sys.argv[1]
    if cmd=="origin":asyncio.run(origin_async())
    elif cmd=="churn":asyncio.run(churn_async(*sys.argv[2:]))
    elif cmd=="probe":probe()
    else:assert cmd=="actual";actual(*sys.argv[2:])
