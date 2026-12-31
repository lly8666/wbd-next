#!/usr/bin/env python3
"""H3357 actual Linux root network namespaces: DNS cold retry, TCP and Stop."""
import contextlib,hashlib,json,os,pathlib,re,secrets,select,signal,socket,struct,subprocess as sp,sys,tempfile,time
P=pathlib.Path
NAME=b"\x03vpn\x07example\x04test\x00"
RETRY="V4_PUBLIC_BOOTSTRAP_DNS_RETRY role=client"
def text(p):return p.read_text(errors="replace") if p.exists() else ""
def dns(out):
    out=P(out)
    phase=None;dropped=False
    with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as u,socket.socket(socket.AF_INET,socket.SOCK_STREAM) as t:
        u.bind(("10.25.1.2",53));t.bind(("10.25.1.2",53));t.listen(4)
        print("H3357_DNS_READY",flush=True)
        def exact(c,n):
            b=b""
            while len(b)<n:
                q=c.recv(n-len(b))
                if not q:raise EOFError
                b+=q
            return b
        def reply(q,transport,peer):
            nonlocal phase,dropped
            if peer[0]!="10.25.2.2" or len(q)!=12+len(NAME)+4 or q[4:6]!=b"\0\1" or q[12:-4].lower()!=NAME:return None
            typ,cls=struct.unpack("!HH",q[-4:])
            if cls!=1 or typ not in (1,28):return None
            step=text(out/"dns-phase").strip()
            if step!=phase:phase=step;dropped=False
            action="drop";flags=0x8180;answer=b""
            if phase=="restore":
                if typ==28:action="nodata"
                elif transport=="udp":
                    if not dropped:dropped=True
                    else:action="tc";flags=0x8380
                else:
                    action="A";answer=b"\xc0\x0c"+struct.pack("!HHIH",1,1,2,4)+socket.inet_aton("10.25.1.2")
            print("H3357_DNS_PACKET "+json.dumps(dict(phase=phase,transport=transport,source=peer[0],port=peer[1],id=q[:2].hex(),typ=typ,action=action)),flush=True)
            if action=="drop":return None
            return q[:2]+struct.pack("!5H",flags,1,int(bool(answer)),0,0)+q[12:]+answer
        end=time.monotonic()+120
        while time.monotonic()<end:
            for sk in select.select([u,t],[],[],.15)[0]:
                if sk is u:
                    q,peer=u.recvfrom(4096);b=reply(q,"udp",peer)
                    if b:u.sendto(b,peer)
                else:
                    c,peer=t.accept()
                    with c:
                        c.settimeout(.5)
                        try:
                            n=struct.unpack("!H",exact(c,2))[0]
                            if not 12<=n<=4096:continue
                            b=reply(exact(c,n),"tcp",peer)
                            if b:c.sendall(struct.pack("!H",len(b))+b)
                        except (OSError,EOFError):pass
def echo():
    with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as s:
        s.bind(("10.90.0.2",18491));print("H3357_ECHO_READY",flush=True)
        s.settimeout(90)
        while True:
            b,p=s.recvfrom(2048);s.sendto(b,p)
def business():
    with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as s:
        s.connect(("10.90.0.2",18491));s.settimeout(.6)
        n=0;token=secrets.token_hex(16).encode()
        for i in range(40):
            b=token+struct.pack("!I",i);s.send(b)
            try:
                if s.recv(2048)==b:n+=1
            except socket.timeout:pass
        print(json.dumps({"sent":40,"exact_echo":n}),flush=True)
        assert n>=39
def actual(root,out,source):
    assert os.geteuid()==0 and os.environ["GITHUB_ACTIONS"]=="true" and os.environ["GITHUB_REF"]=="refs/heads/experiment/m0-h3317-linux-fec-audit"
    root=P(root).resolve();out=P(out).resolve();out.mkdir(parents=True,exist_ok=True)
    m=json.loads((root/"manifest.json").read_text());assert m["source_sha"]==source and m["production_release"] and not m["test_probe_exports"]
    assert set(m["rust_features"])=={"m0_v4_embedded_go","fec2_product_record","native_fec_acceleration"}
    env={k:v for k,v in os.environ.items() if not k.startswith(("WBD_","MALLOC_")) and k not in ("GODEBUG","GOGC","GOMEMLIMIT","LD_PRELOAD")}
    env["LD_LIBRARY_PATH"]=str(root);env["WBD_M0_QOS_FIXTURE_RAW"]="1"
    tag=secrets.token_hex(3);names={k:"h3357"+tag+k for k in "crso"};created=[];links=[];procs={}
    receipt={"source":source,"case":"NormalOff genuine RAW, no GE/netem","status":"INCOMPLETE"}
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
    def phase(v):(out/"dns-phase").write_text(v)
    self=P(__file__).resolve()
    try:
      with tempfile.TemporaryDirectory(prefix="h3357-dns-") as d:
        tmp=P(d)
        for n in names:
            call(None,"ip","netns","add",names[n]);created.append(n);call(n,"ip","link","set","lo","up")
        pair("c","r","wan0","rc0","10.25.2.2/30","10.25.2.1/30")
        pair("s","r","wan0","rs0","10.25.1.2/30","10.25.1.1/30")
        pair("s","o","lan","origin","10.90.0.1/24","10.90.0.2/24")
        call("r","sysctl","-qw","net.ipv4.ip_forward=1");call("r","iptables","-P","FORWARD","ACCEPT")
        call("c","ip","route","add","10.25.1.0/30","via","10.25.2.1")
        call("s","ip","route","add","10.25.2.0/30","via","10.25.1.1")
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
        common=["--outer-repair","off","--server-name","h3357.example.test","--route-key-hex-file",tmp/"route.hex","--outer-mtu",1460,"--mode","normal"]
        phase("cancel");start("dns","s",sys.executable,"-u",self,"dns",out);wait("dns","H3357_DNS_READY")
        def client(k):
            return start(k,"c",root/"wbd-v4-client","--raw-interface","wan0","--local-ip","10.25.2.2","--local-port",44100,"--peer-ip","vpn.example.test","--dns.direct","10.25.1.2","--peer-port",443,"--tun-name","wbdc0","--username","memory","--password-file",tmp/"pw","--auto-ip","--installation-id-file",tmp/(k+".install"),"--tls-ca-pem",tmp/"cert.pem","--tls-verify-server","--rotation-interval","0s",*common)
        p=client("cancel");wait("dns",'"phase": "cancel"',10);assert no_tun()
        begin=time.monotonic();cancel_rc=stop("cancel",3);elapsed=time.monotonic()-begin
        receipt["cancel"]={"rc":cancel_rc,"elapsed_s":elapsed,"no_tun":no_tun(),"native_owner_marker":("V4_ORIGINAL_GO_CLIENT_NATIVE_READY" in text(out/"cancel.log"))}
        assert cancel_rc==0 and elapsed<3 and no_tun() and not receipt["cancel"]["native_owner_marker"]
        start("server","s",root/"wbd-v4-server","--raw-interface","wan0","--local-ip","10.25.1.2","--local-port",443,"--tun-name","wbds0","--tun-ipv4","10.66.0.1/24","--lease-pool","10.66.0.128/25","--users-file",tmp/"users.json","--tls-cert",tmp/"cert.pem","--tls-key",tmp/"key.pem","--full-cone=false",*common)
        wait("server","V4_PUBLIC_MULTI_SERVER_READY role=server")
        phase("fail");p=client("client");pid=p.pid
        wait("client",RETRY,20);assert no_tun() and p.poll() is None
        receipt["retry_pre_tun"]={"pid":pid,"native_owner_absent":no_tun(),"marker":next(l for l in text(out/"client.log").splitlines() if RETRY in l)}
        phase("restore");wait("client","V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client",25)
        assert p.pid==pid and p.poll() is None
        addr=json.loads(call("c","ip","-j","-4","addr","show","dev","wbdc0").stdout)[0]["addr_info"]
        lease=next(a["local"] for a in addr if a["family"]=="inet")
        wait("server","H3281_LEASE_ROUTE_MTU_PUBLISHED lease="+lease)
        call("c","ip","route","replace","10.90.0.2/32","dev","wbdc0")
        start("echo","o",sys.executable,"-u",self,"echo");wait("echo","H3357_ECHO_READY")
        actual=call("c",sys.executable,self,"business",timeout=35)
        receipt["business"]=json.loads(actual.stdout);receipt["lease"]=lease
        receipt["same_pid_after_recovery"]=p.pid==pid
        receipt["stop"]={k:stop(k) for k in ("client","server")}
        receipt["native_stop"]={k:[l for l in text(out/(k+".log")).splitlines() if "STOP" in l and ("SHARED_TUN" in l or "DUAL_RUST_TCP_OWNER" in l or "FEC" in l)] for k in ("client","server")}
        assert receipt["stop"]=={"client":0,"server":0} and no_tun()
        assert "V4_PUBLIC_SHARED_TUN_STOP_DRAINED role=client" in text(out/"client.log")
        packets=[json.loads(l.split(" ",1)[1]) for l in text(out/"dns.log").splitlines() if l.startswith("H3357_DNS_PACKET ")]
        receipt["dns_packets"]=packets
        assert any(x["phase"]=="fail" and x["transport"]=="tcp" and x["action"]=="drop" for x in packets)
        assert any(x["phase"]=="restore" and x["transport"]=="udp" and x["action"]=="drop" for x in packets)
        tc=[x for x in packets if x["phase"]=="restore" and x["action"]=="tc"]
        aa=[x for x in packets if x["phase"]=="restore" and x["action"]=="A"]
        assert tc and aa and tc[0]["id"]==aa[0]["id"] and aa[0]["transport"]=="tcp"
        assert any(x["phase"]=="restore" and x["transport"]=="udp" and x["action"]=="drop" and x["id"]==tc[0]["id"] and x["port"]==tc[0]["port"] for x in packets)
        receipt["status"]="PASS_REAL_DNS_RETRY_BUSINESS_CANCEL_STOP"
    finally:
        for k in list(procs):stop(k,3)
        for l in links:call(None,"ip","link","del",l,check=False)
        for n in reversed(created):call(None,"ip","netns","del",names[n],check=False)
        rem=call(None,"ip","netns","list").stdout
        receipt["namespace_cleanup"]=all(v not in rem for v in names.values())
        (out/"receipt.json").write_text(json.dumps(receipt,indent=2))
        print("H3357_LINUX_DNS_ACTUAL "+json.dumps(receipt,separators=(",",":")),flush=True)
    assert receipt["namespace_cleanup"]
if __name__=="__main__":
    cmd=sys.argv[1]
    if cmd=="dns":dns(*sys.argv[2:])
    elif cmd=="echo":echo()
    elif cmd=="business":business()
    else:assert cmd=="actual";actual(*sys.argv[2:])
