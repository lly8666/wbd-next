#!/usr/bin/env python3
"""H3281: private Linux real authenticated heterogeneous lease MTU oracle."""
import concurrent.futures as cf
import hashlib, ipaddress, json, os, pathlib, re, secrets, socket, struct, subprocess as sp, sys, tempfile, threading, time
P=pathlib.Path
SELF=P(__file__).resolve()
SITE="h3281.example.test"
UDP=18481
TCP=18480
HOST="10.90.0.2"
GATE="10.90.0.1"
GW="10.66.0.1"
MODES=("normal","fixed","auto","game2","game2-fec","game4","game4-fec","shared")
IP_MTU_DISCOVER=10
IP_RECVERR=11
IP_PMTUDISC_PROBE=3
IP_PMTUDISC_OMIT=5 # Ignore cached route PMTU, still honor interface MTU and allow kernel fragmentation.
def digest(b):return hashlib.sha256(b).hexdigest()
def payload(n, token):return hashlib.shake_256(token.encode()).digest(n)
def serve(ip):
    udp=socket.socket(socket.AF_INET,socket.SOCK_DGRAM)
    udp.bind((ip,UDP))
    tcp=socket.socket()
    tcp.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)
    tcp.bind((ip,TCP));tcp.listen(16)
    def ud():
        while True:
            b,peer=udp.recvfrom(65535)
            print("UDP_RX "+json.dumps(dict(peer=peer,n=len(b),sha=digest(b))),flush=True)
            # Return only a small exact receipt, not the original datagram, so
            # one-direction MTU success is independent from reverse direction.
            udp.sendto(hashlib.sha256(b).digest(),peer)
    def td(c):
        with c:
            c.settimeout(15); b=bytearray()
            while True:
                v=c.recv(32768)
                if not v:break
                b.extend(v)
            print("TCP_RX "+json.dumps(dict(peer=c.getpeername(),n=len(b),sha=digest(b))),flush=True)
            c.sendall(payload(196613,digest(b)));c.shutdown(socket.SHUT_WR)
    threading.Thread(target=ud,daemon=True).start()
    print("READY_APP",flush=True)
    while True:
        c,_=tcp.accept();threading.Thread(target=td,args=(c,),daemon=True).start()
def probe(src,dst,n,df,token):
    b=payload(n-28,token)
    r=dict(src=src,dst=dst,total=n,payload=len(b),df=df,sha=digest(b))
    with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as s:
        s.bind((src,0));s.connect((dst,UDP));r["sport"]=s.getsockname()[1]
        s.setsockopt(socket.IPPROTO_IP,IP_MTU_DISCOVER,IP_PMTUDISC_PROBE if df else IP_PMTUDISC_OMIT)
        s.setsockopt(socket.IPPROTO_IP,IP_RECVERR,1);s.settimeout(1.5)
        try:
            s.sendall(b);r["sent"]=True
            ans=s.recv(64);r["received_exact_receipt"]=ans==hashlib.sha256(b).digest()
        except OSError as e:
            r.update(error=type(e).__name__,errno=e.errno)
            try:
                msg,anc,flags,addr=s.recvmsg(65535,512,socket.MSG_ERRQUEUE|socket.MSG_DONTWAIT)
                for level,kind,data in anc:
                    if level==socket.IPPROTO_IP and kind==IP_RECVERR and len(data)>=16:
                        errno,origin,typ,code,pad,info,extra=struct.unpack("=IBBBBII",data[:16])
                        r["errqueue"]=dict(errno=errno,origin=origin,type=typ,code=code,mtu=info,quote_matches=bool(msg and b.startswith(msg)))
                        if len(data)>=24:r["errqueue"]["offender"]=socket.inet_ntoa(data[20:24])
            except OSError:pass
    print(json.dumps(r),flush=True)
def tcp_probe(src,dst,token):
    b=payload(131101,token)
    with socket.create_connection((dst,TCP),timeout=12,source_address=(src,0)) as s:
        s.settimeout(15);s.sendall(b);s.shutdown(socket.SHUT_WR);a=bytearray()
        while True:
            v=s.recv(32768)
            if not v:break
            a+=v
    expected=payload(196613,digest(b))
    print(json.dumps(dict(exact=a==expected,up_bytes=len(b),up_sha=digest(b),down_bytes=len(a),down_sha=digest(a),expected_down=digest(expected),eof=True)))
def runner(root,out,sha):
    assert re.fullmatch("[0-9a-f]{40}",sha)
    out.mkdir(parents=True,exist_ok=True)
    r=dict(source=sha,mode='shared-private',probe_rows=[],tcp=[],stops={},errors=[])
    tag=secrets.token_hex(3)
    labels=("hub","s","a","b")
    ns={n:"h3281-"+n+"-"+tag for n in labels}
    under={n:"10.25."+str(i)+".2" for i,n in enumerate(("s","a","b"),1)}
    via={n:under[n][:-1]+"1" for n in under}
    client_modes=dict(a="normal",b="game4-fec")
    outer=dict(s=1460,a=1460,b=1280)
    ports=dict(s=443,a=41032,b=42032)
    tun=dict(s="wbds0",a="wbdca",b="wbdcb")
    procs={};created=[];links=[];addr={};caps={}
    tmp=tempfile.TemporaryDirectory(prefix="h3281-private-");secret=P(tmp.name)
    env={k:v for k,v in os.environ.items() if not k.startswith("WBD_")}
    env["LD_LIBRARY_PATH"]=str(root)
    def call(at,*args,check=True,timeout=20):
        return sp.run((["ip","netns","exec",ns[at]] if at else [])+list(map(str,args)),capture_output=True,text=True,check=check,timeout=timeout,env=env)
    def start(key,at,*args):
        with (out/(key+".log")).open("w") as log:
            procs[key]=sp.Popen(["ip","netns","exec",ns[at]]+list(map(str,args)),stdout=log,stderr=sp.STDOUT,env=env,start_new_session=True)
    def log(key):return (out/(key+".log")).read_text(errors="replace")
    def wait(key,mark,t=30):
        end=time.monotonic()+t
        while time.monotonic()<end:
            if mark in log(key):return
            if procs[key].poll() is not None:raise RuntimeError(key+" exited: "+log(key)[-2000:])
            time.sleep(.1)
        raise RuntimeError(key+" timeout "+mark)
    def stop(key,capture=False):
        p=procs.pop(key,None)
        if p is None:return None
        if p.poll() is None:p.send_signal(2 if capture else 15)
        try:return p.wait(timeout=15)
        except sp.TimeoutExpired:p.kill();p.wait();return "FORCED"
    def pair(left,right,a,b):
        x,y="x"+a+tag,"y"+b+tag
        call(None,"ip","link","add",x,"type","veth","peer","name",y);links.extend([x,y])
        for l,n,dev in ((x,left,a),(y,right,b)):
            call(None,"ip","link","set",l,"netns",ns[n]);links.remove(l)
            call(n,"ip","link","set",l,"name",dev)
            call(n,"ip","link","set",dev,"up")
    def capture(name,at,dev,expr):
        start(name,at,"tcpdump","-p","-U","-n","-s","0","-i",dev,"-w",out/(name+".pcap"),expr)
        wait(name,"listening on",8)
    common=["--server-name",SITE,"--route-key-hex-file",secret/"route.hex"]
    def mode_args(m):
        if m.startswith("game"):return ["--mode",m[:5],"--game-fec","fixed6" if m.endswith("-fec") else "off"]
        return ["--mode",{"normal":"normal","fixed":"fec-fixed","auto":"fec-auto","shared":"shared"}[m]]+(["--fec-profile","6"] if m=="fixed" else [])
    users={n:secrets.token_hex(20) for n in "ab"}
    def connect(n,leg):
        key=n+"-"+str(leg)
        start(key,n,root/"wbd-v4-client","--raw-interface","uplink","--local-ip",under[n],"--local-port",ports[n]+leg*8,
              "--peer-ip",under["s"],"--peer-port",443,"--tun-name",tun[n],"--username",n,"--password-file",secret/(n+".pw"),
              "--auto-ip","--installation-id-file",secret/(n+".install"),"--tls-ca-pem",secret/"cert.pem","--tls-verify-server",
              "--rotation-interval","0s","--outer-mtu",outer[n],*common,*mode_args(client_modes[n]))
        wait(key,"V4_ORIGINAL_GO_GAME_NATIVE_READY role=client" if client_modes[n].startswith("game") else "V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client")
        rows=json.loads(call(n,"ip","-j","-4","addr","show","dev",tun[n]).stdout)
        lease=next(x["local"] for x in rows[0]["addr_info"] if x["family"]=="inet")
        assert ipaddress.ip_address(lease) in ipaddress.ip_network("10.66.0.128/25")
        cap=json.loads(call(n,"ip","-j","link","show","dev",tun[n]).stdout)[0]["mtu"]
        addr[n]=lease;caps[n]=cap
        route_exact=json.loads(call("s","ip","-j","route","show","exact",lease+"/32").stdout)
        r.setdefault("lease_history",[]).append(dict(client=n,leg=leg,lease=lease,cap=cap,outer=outer[n],mode=client_modes[n],server_owned_route=route_exact,server_owned_text=call("s","ip","-4","-o","-N","route","show","table","main","exact",lease+"/32").stdout.strip(),
              client_tun=rows,
              server_route=json.loads(call("s","ip","-j","route","get",lease).stdout)))
        start("app-"+key,n,sys.executable,"-u",SELF,"listen",lease);wait("app-"+key,"READY_APP",8)
        capture("cap-"+key,n,tun[n],"ip")
        return key
    try:
        for n in labels:
            call(None,"ip","netns","add",ns[n]);created.append(n);call(n,"ip","link","set","lo","up")
        call("hub","sysctl","-qw","net.ipv4.ip_forward=1")
        call("hub","iptables","-P","FORWARD","ACCEPT")
        for n in under:
            pair("hub",n,"h"+n,"uplink")
            call("hub","ip","addr","add",via[n]+"/30","dev","h"+n)
            call(n,"ip","addr","add",under[n]+"/30","dev","uplink")
            call(n,"ip","route","add","10.25.0.0/16","via",via[n],"dev","uplink")
            call(n,"iptables","-A","OUTPUT","-o","uplink","-s",under[n],"-p","tcp","--sport",str(ports[n])+":"+str(ports[n]+31),"--tcp-flags","RST","RST","-j","DROP")
        r["underlay_ping"]={n:call(n,"ping","-4","-n","-c","2","-W","2",under["s"]).stdout for n in "ab"}
        # Only the original product private TUN->same-TUN rule may allow
        # forwarding. Isolated server has no public forwarding allowance.
        call("s","sysctl","-qw","net.ipv4.ip_forward=1")
        call("s","iptables","-P","FORWARD","DROP")
        r["forward_before"]=call("s","iptables","-S","FORWARD").stdout
        (secret/"users.json").write_text(json.dumps(users));(secret/"users.json").chmod(0o600)
        for n,pw in users.items():(secret/(n+".pw")).write_text(pw);(secret/(n+".pw")).chmod(0o600)
        call("s","openssl","req","-x509","-newkey","rsa:2048","-sha256","-days","1","-nodes","-keyout",secret/"key.pem","-out",secret/"cert.pem","-subj","/CN="+SITE,"-addext","subjectAltName=DNS:"+SITE)
        call("s",root/"wbd-v4-server","--init-route-key-file",secret/"route.hex")
        start("server","s",root/"wbd-v4-server","--raw-interface","uplink","--local-ip",under["s"],"--local-port",443,
              "--tun-name",tun["s"],"--tun-ipv4",GW+"/15","--lease-pool","10.66.0.128/25","--users-file",secret/"users.json",
              "--tls-cert",secret/"cert.pem","--tls-key",secret/"key.pem","--outer-mtu",1460,"--full-cone=false",*common,*mode_args("shared"))
        wait("server","V4_PUBLIC_MIXED_MULTI_SERVER_READY role=server")
        active={n:connect(n,0) for n in "ab"}
        assert len(set(addr.values()))==2 and caps["a"]>caps["b"]>=576,(addr,caps)
        r.update(leases=dict(addr),caps=dict(caps),server_tun_mtu=json.loads(call("s","ip","-j","link","show","dev",tun["s"]).stdout)[0]["mtu"])
        r["forward_active"]=call("s","iptables","-S","FORWARD").stdout
        capture("cap-server","s",tun["s"],"ip")
        # Auto-leased /32s need an explicit test route just like the
        # original origin-host fixture; no public route or default change.
        r["gateway_route_before"]={}
        r["rp_filter"]={}
        for n,m in (("a","b"),("b","a")):
            call(n,"ip","route","replace",addr[m]+"/32","dev",tun[n])
            g=call(n,"ip","-j","route","get",GW,check=False)
            r["gateway_route_before"][n]=dict(rc=g.returncode,stdout=g.stdout,stderr=g.stderr)
            r["rp_filter"][n]={v:call(n,"sysctl","-n","net.ipv4.conf."+v+".rp_filter",check=False).stdout.strip() for v in ("all","default",tun[n])}
            # Existing native TUN routes only, no global default or
            # forwarding/rp_filter bypass. Needed for remote ICMP source.
            call(n,"ip","route","replace",GW+"/32","dev",tun[n])
        r["gateway_route_after"]={n:json.loads(call(n,"ip","-j","route","get",GW).stdout) for n in "ab"}
        r["peer_routes"]={n:json.loads(call(n,"ip","-j","route","get",addr[m]).stdout) for n,m in (("a","b"),("b","a"))}
        # Two independent real app-initiated OS TCP sessions, in both
        # directions. Original proxy-generated payload is not substituted.
        for n,m in (("a","b"),("b","a")):
            result=json.loads(call(n,sys.executable,SELF,"tcp",addr[n],addr[m],f"{tag}:{n}:{m}",timeout=35).stdout)
            result.update(src=n,dst=m)
            r["tcp"].append(result)
            print("H3281_PRIVATE_TCP",json.dumps(result),flush=True)
        # The larger DF0 datagram crosses the high lease into the low
        # destination; the opposite direction exercises legal Linux
        # source fragmentation. The two DF1 outcomes distinguish remote
        # PTB and local EMSGSIZE; below-cap DF1 must still deliver.
        large=min(caps["a"],caps["b"]+80)
        for n,m in (("a","b"),("b","a")):
            for length,df in ((128,0),(caps["b"]-1,1),(large,0),(large,1)):
                tok=f"{tag}:{n}:{m}:{length}:{df}"
                row=json.loads(call(n,sys.executable,SELF,"probe",addr[n],addr[m],length,df,tok,timeout=8).stdout)
                row.update(src_client=n,dst_client=m)
                err=row.get("errqueue",{})
                if df and length>caps[m] and length<=caps[n]:
                    row["pass"]=not row.get("received_exact_receipt",False) and err.get("origin")==2 and (err.get("type"),err.get("code"),err.get("mtu"))==(3,4,caps[m])
                elif df and length>caps[n]:
                    row["pass"]=not row.get("received_exact_receipt",False) and row.get("errno")==90
                else:row["pass"]=row.get("received_exact_receipt",False)
                r["probe_rows"].append(row)
                print("H3281_PRIVATE_UDP",json.dumps(row),flush=True)
        r["server_route_after_data"]={n:call("s","ip","-4","-o","-N","route","show","table","main","exact",addr[n]+"/32").stdout.strip() for n in "ab"}
        r["all_sessions_ready"]=all(procs[k].poll() is None for k in active.values())
        r["phase"]="complete"
    except Exception as e:
        r["errors"].append(repr(e))
        if isinstance(e,sp.CalledProcessError):r["stderr"]=e.stderr;r["stdout"]=e.stdout
    finally:
        for key in list(procs):
            if key.startswith("cap-"):stop(key,True)
        for key in list(procs):
            if key.startswith("app-"):stop(key)
        for key in list(procs):
            if key!="server":r["stops"][key]=stop(key)
        if "server" in procs:
            deadline=time.monotonic()+12
            while True:
                r["remaining_client_routes"]={n:call("s","ip","-4","-o","-N","route","show","table","main","exact",addr[n]+"/32",check=False).stdout.strip() for n in addr}
                if not any(r["remaining_client_routes"].values()) or time.monotonic()>=deadline:break
                time.sleep(.25)
            r["stops"]["server"]=stop("server")
            r["forward_after"]=call("s","iptables","-S","FORWARD",check=False).stdout
            r["final_server_routes"]={n:call("s","ip","-4","-o","-N","route","show","table","main","exact",addr[n]+"/32",check=False).stdout.strip() for n in addr}
        r["tun_removed"]={n:call(n,"ip","link","show","dev",tun[n],check=False).returncode!=0 for n in tun if n in created}
        r["namespace_cleanup"]={n:call(None,"ip","netns","del",ns[n],check=False).returncode==0 for n in reversed(created)}
        for l in links:call(None,"ip","link","del",l,check=False)
        tmp.cleanup()
        def exact_owned(x):
            row=x["server_owned_text"].split();pairs=dict(zip(row[1::2],row[2::2]))
            return len(x["server_owned_route"])==1 and row and row[0] in (x["lease"],x["lease"]+"/32") and pairs.get("dev")==tun["s"] and pairs.get("proto")=="242" and pairs.get("scope") in ("link","253") and pairs.get("mtu")==str(min(x["cap"],r["server_tun_mtu"])) and "metric" in pairs
        r["routes_pass"]=len(r.get("lease_history",[]))==2 and all(exact_owned(x) for x in r["lease_history"]) and r.get("server_route_after_data")=={x["client"]:x["server_owned_text"] for x in r["lease_history"]} and len(r.get("final_server_routes",{}))==2 and not any(r["final_server_routes"].values()) and all(r.get("peer_routes",{}).get(n,[{}])[0].get("dev")==tun[n] for n in "ab")
        r["guard_pass"]=r.get("forward_before")=="-P FORWARD DROP\n" and r.get("forward_after")==r.get("forward_before") and any("! -i "+tun["s"] in l and "-o "+tun["s"] in l and "-p tcp" in l and "-j DROP" in l and "wbd-next-peer-" in l for l in r.get("forward_active","").splitlines()) and any("-i "+tun["s"] in l and "-o "+tun["s"] in l and "-s 10.66.0.0/15" in l and "-d 10.66.0.0/15" in l and "-j ACCEPT" in l and "wbd-next-peer-forward-" in l for l in r.get("forward_active","").splitlines())
        r["fec_receipts"]=[l for l in log("b-0").splitlines() if "V4_PUBLIC_GAME_FEC_APPLIED" in l] if (out/"b-0.log").exists() else []
        r["fec_pass"]=any("mode=fixed profile=6" in l and "auth_original_tls=1" in l and "original_M4=1" in l for l in r["fec_receipts"])
        r["app_rx"]={n:[l for l in log("app-"+n+"-0").splitlines() if l.startswith(("TCP_RX ","UDP_RX "))] for n in "ab" if (out/("app-"+n+"-0.log")).exists()}
        app_pass=all(any(l.startswith("TCP_RX ") and json.loads(l[7:])["sha"]==x["up_sha"] and json.loads(l[7:])["n"]==x["up_bytes"] and json.loads(l[7:])["peer"][0]==addr[x["src"]] for l in r["app_rx"].get(x["dst"],[])) for x in r["tcp"])
        r["qualification_pass"]=r.get("phase")=="complete" and not r["errors"] and r.get("all_sessions_ready") and len(r["stops"])==3 and all(v==0 for v in r["stops"].values()) and all(r["tun_removed"].values()) and all(r["namespace_cleanup"].values()) and r["routes_pass"] and r["guard_pass"] and r["fec_pass"] and len(r["tcp"])==2 and all(x["exact"] and x["eof"] for x in r["tcp"]) and app_pass and len(r["probe_rows"])==8 and all(x["pass"] for x in r["probe_rows"])
        (out/"receipt.json").write_text(json.dumps(r,indent=2))
        print("H3281_PRIVATE_RESULT",json.dumps(r),flush=True)
    return 0 if r["qualification_pass"] else 1
if __name__=="__main__":
    if sys.argv[1]=="listen":serve(sys.argv[2])
    elif sys.argv[1]=="probe":probe(sys.argv[2],sys.argv[3],int(sys.argv[4]),int(sys.argv[5]),sys.argv[6])
    elif sys.argv[1]=="tcp":tcp_probe(*sys.argv[2:])
    else:
        assert os.geteuid()==0 and os.environ.get("GITHUB_ACTIONS")=="true"
        raise SystemExit(runner(P(sys.argv[2]).resolve(),P(sys.argv[3]).resolve(),sys.argv[4]))
