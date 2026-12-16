#!/usr/bin/env python3
"""Real native Linux data path; clean/GE20 on same runner, isolated namespaces."""
import hashlib,json,os,pathlib,re,select,socket,subprocess,sys,tempfile,time
import m0_dual_rust_tcp_local as h
ROOT=pathlib.Path("linux-plan029-public-bundle").resolve()
SIZE=1000
RATE=5_000_000
SECONDS=20
TARGET=SECONDS*RATE//(SIZE*8)
STRESS=os.environ.get('H2972_STRONG_WEAKNET')=='1'
HOST="198.18.77.2"
PORT=5301
def message(role,n):
    return b"H2968UDP"+role.encode()+n.to_bytes(8,"big")+bytes([(n*17+ord(role))%251])*(SIZE-17)
def peer(role,gate):
    with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as s:
        s.setsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF,4*1024*1024)
        s.setsockopt(socket.SOL_SOCKET,socket.SO_SNDBUF,1024*1024)
        s.settimeout(15)
        if role=="C":
            s.connect((HOST,PORT));s.send(b"H2968-NONCE");assert s.recv(128)==b"H2968-ACK"
        else:
            s.bind((HOST,PORT));print("LISTEN",flush=True)
            data,addr=s.recvfrom(128);assert data==b"H2968-NONCE";s.connect(addr);s.send(b"H2968-ACK")
        print("READY",flush=True)
        gate=pathlib.Path(gate);deadline=time.monotonic()+30
        while not gate.exists():
            assert time.monotonic()<deadline;time.sleep(.01)
        start=int(gate.read_text())/1e9;end=start+SECONDS
        s.setblocking(False);seen=set();sent=duplicates=bad=0
        remote="S" if role=="C" else "C"
        while time.monotonic()<end+4:
            now=time.monotonic()
            if sent<TARGET and now<end and now>=start+sent*SIZE*8/RATE:
                try:s.send(message(role,sent));sent+=1
                except BlockingIOError:pass
            while True:
                try:data=s.recv(4096)
                except BlockingIOError:break
                if len(data)!=SIZE or data[:9]!=b"H2968UDP"+remote.encode():
                    bad+=1;continue
                n=int.from_bytes(data[9:17],"big")
                if n>=TARGET or data!=message(remote,n):bad+=1;continue
                if n in seen:duplicates+=1
                seen.add(n)
            next_send=start+sent*SIZE*8/RATE if sent<TARGET and now<end else end+4
            select.select([s],[],[],max(0,min(.001,next_send-time.monotonic())))
        inode=os.readlink("/proc/self/fd/"+str(s.fileno())).split("[")[-1].rstrip("]")
        row=next((l.split() for l in pathlib.Path("/proc/net/udp").read_text().splitlines()[1:] if l.split()[9]==inode),None)
        print(json.dumps({"role":role,"target":TARGET,"sent":sent,"received":sorted(seen),"duplicates":duplicates,"bad":bad,
                          "socket_drops":int(row[-1]) if row else None}),flush=True)
def last_json(path):return json.loads(path.read_text().splitlines()[-1])
def shape(weak):
    for dev in ("rc0","rs0"):
        args=["tc","qdisc","replace","dev",dev,"root","netem","delay","0ms"]
        if weak:
            delay,jitter,loss=(400,150,30) if STRESS else (200,50,20)
            args=["tc","qdisc","replace","dev",dev,"root","netem","delay",f"{delay}ms",f"{jitter}ms","50%","distribution","paretonormal",
                  "loss","gemodel",f"{25*(loss-.1)/(90-loss):.8f}%","25%","90%","0.1%"]
        h.ns(h.R,*args,"limit","65536")
def qdisc():return {d:json.loads(h.ns(h.R,"tc","-s","-j","qdisc","show","dev",d)) for d in ("rc0","rs0")}
def leg(root,mode,weak,certs):
    h.O=root;root.mkdir(parents=True)
    procs=[];captures=[]
    def spawn(space,name,*cmd):
        p=h.spawn(space,root/name,*cmd);procs.append(p);return p
    def capture(space,dev,name):
        p=spawn(space,name+".capture.log","tcpdump","-n","-p","-Q","in","-i",dev,"-s","1600","-B","8192","-w",root/(name+".pcap"),"ip and tcp port 443")
        captures.append(p);h.until(p,lambda:"listening on" in p.fixture_log.read_text())
    result={"mode":mode,"weak":weak,"status":"INCOMPLETE","source":os.environ["WBD_PRODUCT_SOURCE"],"harness_source":os.environ["GITHUB_SHA"],"offer_mbps_each":5,"seconds":SECONDS,"weak_profile":"GE30-rtt800-j150" if STRESS else "GE20-rtt400-j50"}
    try:
        h.make();shape(False)
        for space,dev,name in ((h.R,"rc0","pre-c"),(h.R,"rs0","pre-s"),(h.S,"wan0","post-s"),(h.C,"wan0","post-c")):capture(space,dev,name)
        for role in ("client","server"):(root/role).mkdir()
        game=mode.startswith("game")
        common=["--server-name","wbd-h2228.example.test","--route-key-hex-file",certs/"route-key.hex","--outer-mtu","1460",
                "--mode",mode[:5] if game else "fec-"+mode]+(["--game-fec","fixed6"] if game else ["--fec-profile","6"] if mode=="fixed" else [])
        def env(role):return ["env","-u","WBD_FEC_MAX_PIPELINE","LD_LIBRARY_PATH="+str(ROOT),"WBD_H2968_TRACE_DIR="+str(root/role)]
        s=spawn(h.S,"server.log",*env("server"),ROOT/"wbd-v4-server","--raw-interface","wan0","--local-ip","10.248.82.2",
                "--local-port","443","--tun-name","wbds0","--tun-ipv4","10.66.0.1/24","--users-file",certs/"users.json",
                "--lease-pool","10.66.0.128/25","--tls-cert",certs/"cert.pem","--tls-key",certs/"key.pem",*common)
        h.until(s,lambda:("V4_PUBLIC_GAME_MULTI_SERVER_READY role=server port=443" if game else "V4_PUBLIC_MULTI_SERVER_READY role=server port=443") in s.fixture_log.read_text())
        c=spawn(h.C,"client.log",*env("client"),ROOT/"wbd-v4-client","--raw-interface","wan0","--local-ip","10.248.81.2",
                "--local-port","44100","--peer-ip","10.248.82.2","--peer-port","443","--tun-name","wbdc0",
                "--username","bench","--password","DUAL-TCP-FIXTURE","--auto-ip","--installation-id-file",certs/("install-"+str(weak)),
                "--rotation-interval","0s",*common)
        h.until(c,lambda:("V4_ORIGINAL_GO_GAME_NATIVE_READY role=client" if game else "V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client") in c.fixture_log.read_text())
        h.until(s,lambda:"WBD_DUAL_RUST_TCP_OWNER_START" in s.fixture_log.read_text())
        h.ns(h.C,"ip","route","replace",HOST+"/32","dev","wbdc0")
        script=pathlib.Path(__file__).resolve();gate=root/"gate"
        ap_s=spawn(h.T,"app-s.log",sys.executable,script,"peer","S",gate)
        h.until(ap_s,lambda:"LISTEN" in ap_s.fixture_log.read_text())
        ap_c=spawn(h.C,"app-c.log",sys.executable,script,"peer","C",gate)
        for p in (ap_s,ap_c):h.until(p,lambda p=p:"READY" in p.fixture_log.read_text())
        shape(weak);result["qdisc_before"]=qdisc()
        gate.write_text(str(time.monotonic_ns()+250_000_000))
        for p in (ap_c,ap_s):assert p.wait(SECONDS+20)==0,p.fixture_log
        result["app_c"]=last_json(ap_c.fixture_log);result["app_s"]=last_json(ap_s.fixture_log)
        result["qdisc_after"]=qdisc()
        for p in (c,s):h.stop(p)
        for p in captures:h.stop(p)
        for role in ("client","server"):
            log=(root/(role+".log")).read_text()
            stops=re.findall(r"WBD_M0_ARCH_L4_STOP published=(\d+) completed=(\d+) full=\d+ kicks=\d+ pending=(\d+)",log)
            result.setdefault("stop_observations",{})[role]={"owner_stop":"WBD_DUAL_RUST_TCP_OWNER_STOP" in log,"tun_stop":"V4_PUBLIC_SHARED_TUN_STOP" in log,"l4_stops":stops}
        result["status"]="MEASURED"
    finally:
        for p in reversed(procs):
            if p.poll() is None:
                try:h.stop(p)
                except Exception as e:result.setdefault("cleanup_errors",[]).append(repr(e))
        h.save(root/"result.json",result)
        for n in reversed(h.N):subprocess.run(["ip","netns","del",n],check=False,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
    return result
def main():
    mode=os.environ["H2968_MODE"];assert mode in ("fixed","auto","game2-fec","game4-fec")
    base=h.O
    with tempfile.TemporaryDirectory(prefix="h2968-cold-") as tmp:
        d=pathlib.Path(tmp)
        (d/"route-key.hex").write_text(hashlib.sha256(("H2968"+os.environ["GITHUB_RUN_ID"]).encode()).hexdigest()+"\n")
        (d/"users.json").write_text(json.dumps({"bench":"DUAL-TCP-FIXTURE"}))
        h.run("openssl","req","-x509","-newkey","rsa:2048","-sha256","-days","1","-nodes","-out",d/"cert.pem","-keyout",d/"key.pem","-subj","/CN=wbd-h2228.example.test","-addext","subjectAltName=DNS:wbd-h2228.example.test")
        for name in ("route-key.hex","users.json","key.pem"):(d/name).chmod(0o600)
        failures=[]
        for weak in ((True,) if STRESS else (False,True)):
            label=("ge30" if STRESS else "ge20") if weak else "clean"
            try:leg(base/label,mode,weak,d)
            except Exception as e:failures.append((label,repr(e)));print("H2968_LEG_ERROR",label,repr(e),flush=True)
        assert not failures,failures
if __name__=="__main__":
    if len(sys.argv)>1:peer(*sys.argv[2:])
    else:main()
