#!/usr/bin/env python3
"""H3358 real Linux root namespaces: physical path interruption/reconnect, persistent UDP socket."""
import contextlib,hashlib,json,os,pathlib,re,secrets,select,signal,socket,struct,subprocess as sp,sys,tempfile,time
P=pathlib.Path
def text(p):return p.read_text(errors="replace") if p.exists() else ""
def echo():
    with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as s:
        s.bind(("10.90.0.2",18491));print("H3357_ECHO_READY",flush=True)
        s.settimeout(90)
        while True:
            b,p=s.recvfrom(2048);s.sendto(b,p)
def business(out):
    out=P(out)
    with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as s:
        s.connect(("10.90.0.2",18491));s.settimeout(.18)
        token=secrets.token_hex(16).encode()
        print("H3358_APP_SOCKET "+json.dumps(dict(pid=os.getpid(),fd=s.fileno(),local=s.getsockname(),token=token.decode())),flush=True)
        deadline=time.monotonic()+100
        i=0
        while time.monotonic()<deadline:
            phase=text(out/"phase").strip()
            if phase=="done":return
            b=token+struct.pack("!I",i);now=time.monotonic();ok=False
            try:
                s.send(b)
                while time.monotonic()<now+.18:
                    s.settimeout(max(.001,now+.18-time.monotonic()))
                    if s.recv(2048)==b:ok=True;break
            except OSError:pass
            print("H3358_APP_ECHO "+json.dumps(dict(i=i,phase=phase,ok=ok,when=now,elapsed_ms=(time.monotonic()-now)*1000)),flush=True)
            i+=1
            time.sleep(max(0,now+.2-time.monotonic()))
def actual(root,out,source,mode):
    assert mode in ("game2","game4")
    lanes=int(mode[-1])
    assert os.geteuid()==0 and os.environ["GITHUB_ACTIONS"]=="true" and os.environ["GITHUB_REF"]=="refs/heads/experiment/m0-h3317-linux-fec-audit"
    root=P(root).resolve();out=P(out).resolve();out.mkdir(parents=True,exist_ok=True)
    m=json.loads((root/"manifest.json").read_text());assert m["source_sha"]==source and m["production_release"] and not m["test_probe_exports"]
    assert set(m["rust_features"])=={"m0_v4_embedded_go","fec2_product_record","native_fec_acceleration"}
    env={k:v for k,v in os.environ.items() if not k.startswith(("WBD_","MALLOC_")) and k not in ("GODEBUG","GOGC","GOMEMLIMIT","LD_PRELOAD")}
    env["LD_LIBRARY_PATH"]=str(root);env["WBD_M0_QOS_FIXTURE_RAW"]="1"
    tag=secrets.token_hex(3);names={k:"h3358"+tag+k for k in "crso"};created=[];links=[];procs={}
    receipt={"source":source,"case":mode+" Fixed6 genuine RAW physical link/address/route outage, persistent UDP socket; no probes","status":"INCOMPLETE"}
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
        common=["--outer-repair","off","--server-name","h3357.example.test","--route-key-hex-file",tmp/"route.hex","--outer-mtu",1460,"--mode",mode,"--game-fec","fixed6"]
        start("server","s",root/"wbd-v4-server","--raw-interface","wan0","--local-ip","10.25.1.2","--local-port",443,"--tun-name","wbds0","--tun-ipv4","10.66.0.1/24","--lease-pool","10.66.0.128/25","--users-file",tmp/"users.json","--tls-cert",tmp/"cert.pem","--tls-key",tmp/"key.pem","--full-cone=false",*common)
        wait("server","V4_PUBLIC_GAME_MULTI_SERVER_READY role=server")
        phase("before")
        p=start("client","c",root/"wbd-v4-client","--raw-interface","wan0","--local-ip","10.25.2.2","--local-port",44100,"--peer-ip","10.25.1.2","--peer-port",443,"--tun-name","wbdc0","--username","memory","--password-file",tmp/"pw","--auto-ip","--installation-id-file",tmp/"client.install","--tls-ca-pem",tmp/"cert.pem","--tls-verify-server","--rotation-interval","0s",*common)
        pid=p.pid
        wait("client","V4_PUBLIC_PATH_NEW_GENERATION_READY role=client generation=1",35)
        assert p.pid==pid and p.poll() is None
        addr=json.loads(call("c","ip","-j","-4","addr","show","dev","wbdc0").stdout)[0]["addr_info"]
        lease=next(a["local"] for a in addr if a["family"]=="inet")
        wait("server","V4_ORIGINAL_GO_GAME_NATIVE_READY role=server lanes="+str(lanes))
        call("c","ip","route","replace","10.90.0.2/32","dev","wbdc0")
        start("echo","o",sys.executable,"-u",self,"echo");wait("echo","H3357_ECHO_READY")
        app=start("business","c",sys.executable,"-u",self,"business",out)
        wait("business","H3358_APP_SOCKET")
        def rows():
            return [json.loads(l.partition(" ")[2]) for l in text(out/"business.log").splitlines() if l.startswith("H3358_APP_ECHO ") and l.endswith("}")]
        def await_echoes(label,n,seconds):
            end=time.monotonic()+seconds
            while time.monotonic()<end:
                assert p.poll() is None and app.poll() is None
                if sum(x["phase"]==label and x["ok"] for x in rows())>=n:return
                time.sleep(.05)
            raise TimeoutError("persistent socket echoes "+label)
        await_echoes("before",25,15)
        phase("outage")
        begin=time.monotonic()
        call("c","ip","route","del","10.25.1.0/30","via","10.25.2.1")
        call("c","ip","link","set","wan0","down")
        call("c","ip","addr","del","10.25.2.2/29","dev","wan0")
        lost=call("c","ip","route","get","10.25.1.2",check=False)
        receipt["outage_route"]={"rc":lost.returncode,"stdout":lost.stdout,"stderr":lost.stderr}
        assert lost.returncode!=0 or "dev wan0" not in lost.stdout
        time.sleep(3)
        assert p.poll() is None and app.poll() is None
        call("c","ip","addr","add","10.25.2.3/29","dev","wan0")
        call("c","ip","link","set","wan0","up")
        call("c","ip","route","replace","10.25.1.0/30","via","10.25.2.1","src","10.25.2.3")
        rc=call("c","ip","route","get","10.25.1.2").stdout
        receipt["restored_route"]=rc
        assert "dev wan0" in rc and "src 10.25.2.3" in rc
        phase("recovering")
        wait("client","V4_PUBLIC_PATH_NEW_GENERATION_READY role=client generation=2",40)
        receipt["reconnect_elapsed_s"]=time.monotonic()-begin
        # Old local terminal (if it naturally occurred) or old overlap retirement
        # are valid, but both require actual joined native old-owner receipt.
        wait("client","V4_PUBLIC_GAME_NATIVE_STOP_DRAINED role=client",25)
        logs=text(out/"client.log")
        if "V4_PUBLIC_PATH_NEW_GENERATION_READY role=client generation=2 old_generation=true" in logs:
            wait("client","V4_PUBLIC_PATH_OLD_EXACT_STOP role=client generation=1",25)
        else:
            assert "V4_PUBLIC_PATH_OLD_TERMINATED role=client generation=1" in logs
        assert "V4_PUBLIC_PATH_OLD_STOP_INCOMPLETE" not in text(out/"client.log")
        phase("after")
        await_echoes("after",25,15)
        phase("done")
        assert app.wait(timeout=3)==0 and p.poll() is None and p.pid==pid
        addr2=json.loads(call("c","ip","-j","-4","addr","show","dev","wbdc0").stdout)[0]["addr_info"]
        lease2=next(a["local"] for a in addr2 if a["family"]=="inet")
        assert lease2==lease
        rr=rows()
        receipt["lease"]=lease
        receipt["same_pid_after_recovery"]=p.pid==pid
        receipt["persistent_socket"]=[l for l in text(out/"business.log").splitlines() if l.startswith("H3358_APP_SOCKET ")]
        assert len(receipt["persistent_socket"])==1
        receipt["business"]={ph:{"sent":sum(x["phase"]==ph for x in rr),"exact_echo":sum(x["phase"]==ph and x["ok"] for x in rr)} for ph in ("before","outage","recovering","after")}
        assert receipt["business"]["outage"]["sent"]>receipt["business"]["outage"]["exact_echo"]
        receipt["reconnect_markers"]=[l for l in text(out/"client.log").splitlines() if any(x in l for x in ("V4_PUBLIC_PATH_NEW_GENERATION_READY","V4_PUBLIC_PATH_OLD_EXACT_STOP","V4_PUBLIC_PATH_OLD_TERMINATED","V4_PUBLIC_GAME_NATIVE_STOP_DRAINED","V4_PUBLIC_PATH_EFFECTIVE_CHANGED","V4_PUBLIC_PATH_UNAVAILABLE","local-workers-stopped"))]
        receipt["natural_worker_stopped_observed"]=any("local-workers-stopped" in l for l in receipt["reconnect_markers"])
        receipt["stop"]={k:stop(k) for k in ("client","server")}
        receipt["native_stop"]={k:[l for l in text(out/(k+".log")).splitlines() if "STOP" in l and ("SHARED_TUN" in l or "GAME_NATIVE" in l or "GAME_GROUP_STOP" in l or "DUAL_RUST_TCP_OWNER" in l or "FEC" in l)] for k in ("client","server")}
        assert receipt["stop"]=={"client":0,"server":0} and no_tun()
        assert text(out/"client.log").count("V4_PUBLIC_GAME_NATIVE_STOP_DRAINED role=client lanes="+str(lanes))>=2
        assert "V4_PUBLIC_GAME_GROUP_STOP_DRAINED" in text(out/"server.log")
        assert "V4_PUBLIC_SHARED_TUN_STOP_DRAINED role=client" in text(out/"client.log")
        receipt["status"]="PASS_REAL_GAME_PATH_RECONNECT_PERSISTENT_SOCKET"
    finally:
        for k in list(procs):stop(k,3)
        for l in links:call(None,"ip","link","del",l,check=False)
        for n in reversed(created):call(None,"ip","netns","del",names[n],check=False)
        rem=call(None,"ip","netns","list").stdout
        receipt["namespace_cleanup"]=all(v not in rem for v in names.values())
        (out/"receipt.json").write_text(json.dumps(receipt,indent=2))
        print("H3358_LINUX_PATH_ACTUAL "+json.dumps(receipt,separators=(",",":")),flush=True)
    assert receipt["namespace_cleanup"]
if __name__=="__main__":
    cmd=sys.argv[1]
    if cmd=="echo":echo()
    elif cmd=="business":business(*sys.argv[2:])
    else:assert cmd=="actual";actual(*sys.argv[2:])
