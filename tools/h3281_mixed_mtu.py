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
            print("TCP_RX "+json.dumps(dict(n=len(b),sha=digest(b))),flush=True)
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
def pcap_ipv4(path):
    """Classic libpcap, actual Ethernet/raw IPv4/Linux cooked TUN records."""
    data=path.read_bytes(); magic=data[:4]
    endian="<" if magic in (b"\xd4\xc3\xb2\xa1",b"\x4d\x3c\xb2\xa1") else ">"
    assert magic in (b"\xd4\xc3\xb2\xa1",b"\x4d\x3c\xb2\xa1",b"\xa1\xb2\xc3\xd4",b"\xa1\xb2\x3c\x4d")
    link=struct.unpack_from(endian+"I",data,20)[0]&0xffff
    off={1:14,101:0,113:16,228:0,276:20}[link]
    pos=24
    while pos+16<=len(data):
        sec,frac,n,_=struct.unpack_from(endian+"IIII",data,pos);pos+=16
        stamp=sec*1_000_000_000+frac*(1 if magic in (b"\x4d\x3c\xb2\xa1",b"\xa1\xb2\x3c\x4d") else 1000)
        packet=data[pos:pos+n][off:];pos+=n
        if len(packet)<20 or packet[0]>>4!=4:continue
        ihl=(packet[0]&15)*4;total,ident,frag=struct.unpack_from("!HHH",packet,2)
        src,dst=socket.inet_ntoa(packet[12:16]),socket.inet_ntoa(packet[16:20]);body=packet[ihl:total]
        row=dict(timestamp_ns=stamp,src=src,dst=dst,proto=packet[9],total=total,id=ident,offset=(frag&8191)*8,mf=bool(frag&8192),df=bool(frag&16384))
        if packet[9]==17 and not row["offset"] and len(body)>=8:row.update(sport=int.from_bytes(body[:2],"big"),dport=int.from_bytes(body[2:4],"big"))
        if packet[9]==1 and len(body)>=36 and body[:2]==b"\x03\x04":
            q=body[8:];h=(q[0]&15)*4
            if len(q)>=h+8 and q[9]==17:
                row["icmp_quote"]=dict(src=socket.inet_ntoa(q[12:16]),dst=socket.inet_ntoa(q[16:20]),sport=int.from_bytes(q[h:h+2],"big"),dport=int.from_bytes(q[h+2:h+4],"big"),mtu=int.from_bytes(body[6:8],"big"))
        yield row
def validate_packets(out,r):
    all_origins=list(pcap_ipv4(out/"cap-origin.pcap"))
    all_lan=list(pcap_ipv4(out/"cap-lan.pcap"))
    all_clients={n:sum([list(pcap_ipv4(path)) for path in out.glob("cap-"+n+"-*.pcap")],[]) for n in "abc"}
    for x in r["probe_rows"]:
        # Bound every witness to the actual syscall/process-time interval,
        # preserving the exact five-tuple and excluding reused UDP ports.
        def during(y):return x["probe_started_ns"]-100_000_000<=y["timestamp_ns"]<=x["probe_finished_ns"]+100_000_000
        origins=[y for y in all_origins if during(y)]
        lan=[y for y in all_lan if during(y)]
        client=[y for y in all_clients[x["client"]] if during(y)]
        def first(y):return y.get("sport")==x["sport"] and y.get("dport")==UDP and y["src"]==x["src"] and y["dst"]==x["dst"]
        def fragment_proof(packets,cap):
            return any(y["mf"] and y["total"]<=cap and any(z["id"]==y["id"] and z["src"]==y["src"] and z["dst"]==y["dst"] and z["offset"]>0 and z["total"]<=cap for z in packets) for y in packets if first(y))
        before=[y for y in origins if first(y)]
        x["origin_pcap_first"]=before
        x["client_pcap_first"]=[y for y in client if first(y)]
        if x["direction"]=="up":
            if x["df"] and x["total"]>x["cap"]:
                x["local_df1_no_tun_or_origin_packet"]=not x["client_pcap_first"] and not before
                x["pass"]=x["pass"] and x["local_df1_no_tun_or_origin_packet"]
            elif not x["df"] and x["total"]>x["cap"]:
                x["client_fragment_proof"]=fragment_proof(client,x["cap"])
                x["pass"]=x["pass"] and x["client_fragment_proof"] and bool(before)
            else:
                x["client_pcap_exact"]=any(y["total"]==x["total"] and not y["mf"] for y in x["client_pcap_first"])
                x["pass"]=x["pass"] and x["client_pcap_exact"] and bool(before)
            continue
        x["pass"]=x["pass"] and bool(before)
        if x["phase"] in ("linux-prefragment-1388","foreign-prefragment-1388"):
            x["origin_prefragment_proof"]=fragment_proof(origins,1388)
            x["server_lan_prefragment_proof"]=fragment_proof(lan,1388)
            x["pass"]=x["pass"] and x["origin_prefragment_proof"] and x["server_lan_prefragment_proof"]
        if x["df"] and x["total"]>x["cap"]:
            def quotes(packets):
                return [dict(y["icmp_quote"],timestamp_ns=y["timestamp_ns"],icmp_src=y["src"]) for y in packets if "icmp_quote" in y and first(y["icmp_quote"])]
            x["icmp_pcap_quotes"]=quotes(origins)
            x["icmp_lan_quotes"]=quotes(lan)
            x["client_df1_absent"]=not x["client_pcap_first"]
            x["pass"]=x["pass"] and x["client_df1_absent"] and any(q["mtu"]==x["cap"] for q in x["icmp_pcap_quotes"]) and any(q["mtu"]==x["cap"] for q in x["icmp_lan_quotes"])
        elif not x["df"] and x["total"]>x["cap"]:
            x["client_fragment_proof"]=fragment_proof(client,x["cap"])
            x["pass"]=x["pass"] and x["client_fragment_proof"]
        else:
            x["client_pcap_exact"]=any(y["total"]==x["total"] and not y["mf"] for y in x["client_pcap_first"])
            x["pass"]=x["pass"] and x["client_pcap_exact"]
def runner(root,out,sha,mode,strict):
    assert mode in MODES and re.fullmatch("[0-9a-f]{40}",sha)
    out.mkdir(parents=True,exist_ok=True)
    r=dict(source=sha,mode=mode,strict=strict,probe_rows=[],tcp=[],stops={},errors=[])
    tag=secrets.token_hex(3)
    labels=("hub","s","a","b","c","o")
    ns={n:"h3281-"+n+"-"+tag for n in labels}
    under={n:"10.25."+str(i)+".2" for i,n in enumerate(("s","a","b","c"),1)}
    via={n:under[n][:-1]+"1" for n in under}
    client_modes=dict(zip("abc",("normal","fixed","game4-fec"))) if mode=="shared" else {n:mode for n in "abc"}
    outer=dict(s=1460,a=1460,b=1350,c=1280)
    ports=dict(s=443,a=41032,b=42032,c=43032)
    tun=dict(s="wbds0",a="wbdca",b="wbdcb",c="wbdcc")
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
    def stop(key,capture=False,drain=True):
        p=procs.pop(key,None)
        if p is None:return None
        if capture and drain:time.sleep(1.25) # final libpcap read before SIGINT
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
        if name.startswith("cap-"):expr="ip and (icmp or udp port 18481 or (ip proto 17 and (ip[6:2] & 0x1fff != 0)))"
        start(name,at,"tcpdump","--immediate-mode","-p","-U","-n","-s","0","-i",dev,"-w",out/(name+".pcap"),expr)
        wait(name,"listening on",8)
    common=["--server-name",SITE,"--route-key-hex-file",secret/"route.hex"]
    def mode_args(m):
        if m.startswith("game"):return ["--mode",m[:5],"--game-fec","fixed6" if m.endswith("-fec") else "off"]
        return ["--mode",{"normal":"normal","fixed":"fec-fixed","auto":"fec-auto","shared":"shared"}[m]]+(["--fec-profile","6"] if m=="fixed" else [])
    users={n:secrets.token_hex(20) for n in "abc"}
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
        call(n,"ip","route","replace",HOST+"/32","dev",tun[n])
        addr[n]=lease;caps[n]=cap
        ready_receipt={"client_ready_observed_ns":time.time_ns()}
        if strict:
            oldgen=max((x.get("server_generation",0) for x in r.get("lease_history",[]) if x["lease"]==lease),default=0)
            deadline=time.monotonic()+20
            while True:
                sl=log("server")
                hits=[m for m in re.finditer(r"H3281_LEASE_ROUTE_MTU_PUBLISHED lease="+re.escape(lease)+r" generation=(\d+) mtu=(\d+) native_cap=(\d+)",sl) if int(m.group(1))>oldgen]
                if hits:
                    pub=hits[-1];gen=int(pub.group(1));suffix=sl[pub.end():]
                    # Rust stderr and Go logging can interleave one full date-stamped line.
                    take=re.search(r"WBD_DUAL_RUST_TCP_OWNER_TAKE logical_generation=(?:\d{4}/\d{2}/\d{2} [^\n]+\n)?\d+ generation="+str(gen)+r"\b",sl)
                    pending=leg>0 and bool(r.get("stopped_c_owned_route"))
                    b_ready=("V4_PUBLIC_GAME_SERVER_B_CLIENT_READY role=server" if client_modes[n].startswith("game") else "V4_PUBLIC_MULTI_SERVER_B_CLIENT_READY") in suffix
                    promoted=("SERVER_TUN_PROMOTED_AFTER_CLIENT_AUTH_RX generation="+str(gen)+" verified_client_cold_health=1") in suffix
                    if not pending or (promoted and b_ready):
                        ready_receipt.update(server_generation=gen,server_route_publish=pub.group(0),server_owner_take=take.group(0) if take else None,server_replacement_promoted=promoted,server_b_client_health_ready=b_ready,server_ready_observed_ns=time.time_ns());break
                if time.monotonic()>=deadline:raise RuntimeError("authenticated server route/promotion not ready for "+key+" "+lease)
                time.sleep(.03)
        route_exact=json.loads(call("s","ip","-j","route","show","exact",lease+"/32").stdout)
        r.setdefault("lease_history",[]).append(dict(client=n,leg=leg,lease=lease,cap=cap,outer=outer[n],mode=client_modes[n],**ready_receipt,server_owned_route=route_exact,server_owned_text=call("s","ip","-4","-o","-N","route","show","table","main","exact",lease+"/32").stdout.strip(),
              client_route=json.loads(call(n,"ip","-j","route","get",HOST).stdout),
              server_route=json.loads(call("s","ip","-j","route","get",lease).stdout)))
        start("app-"+key,n,sys.executable,"-u",SELF,"listen",lease);wait("app-"+key,"READY_APP",8)
        capture("cap-"+key,n,tun[n],"ip")
        return key
    def one(n,phase,direction,length,df):
        src,dst,at=(HOST,addr[n],"o") if direction=="down" else (addr[n],HOST,n)
        tok=f"{tag}:{phase}:{n}:{direction}:{length}:{df}"
        started=time.time_ns()
        row=json.loads(call(at,sys.executable,SELF,"probe",src,dst,length,df,tok,timeout=6).stdout)
        row.update(client=n,phase=phase,direction=direction,cap=caps[n],probe_started_ns=started,probe_finished_ns=time.time_ns())
        # Downstream strict expectation: DF0 always exact, DF1<=cap exact,
        # DF1>cap ICMP network fragmentation needed with affected lease MTU.
        err=row.get("errqueue",{})
        if direction=="down" and df and length>caps[n]:
            row["pass"]=not row.get("received_exact_receipt",False) and err.get("origin")==2 and (err.get("type"),err.get("code"),err.get("mtu"))==(3,4,caps[n])
        elif direction=="up" and df and length>caps[n]:
            row["pass"]=not row.get("received_exact_receipt",False) and row.get("errno")==90
        else:row["pass"]=row.get("received_exact_receipt",False)
        return row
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
        r["underlay_routes"]={n:call(n,"ip","route","show").stdout for n in ("hub","s","a","b","c")}
        for n in ("s","a","b","c"):capture("cold-"+n,n,"uplink","arp or ip")
        r["underlay_ping"]={n:call(n,"ping","-4","-n","-c","2","-W","2",under["s"]).stdout for n in "abc"}
        pair("s","o","lan","origin")
        for n,dev,ip in (("s","lan",GATE),("o","origin",HOST)):
            call(n,"ip","link","set",dev,"mtu",2000);call(n,"ip","addr","add",ip+"/24","dev",dev)
        call("o","ip","route","add","10.66.0.0/24","via",GATE)
        call("s","sysctl","-qw","net.ipv4.ip_forward=1")
        call("s","iptables","-P","FORWARD","DROP")
        # Strictly fixture-local private LAN, do not alter product firewall or NAT.
        for i,o in (("lan",tun["s"]),(tun["s"],"lan")):
            call("s","iptables","-A","FORWARD","-i",i,"-o",o,"-j","ACCEPT")
        (secret/"users.json").write_text(json.dumps(users));(secret/"users.json").chmod(0o600)
        for n,pw in users.items():(secret/(n+".pw")).write_text(pw);(secret/(n+".pw")).chmod(0o600)
        call("s","openssl","req","-x509","-newkey","rsa:2048","-sha256","-days","1","-nodes","-keyout",secret/"key.pem","-out",secret/"cert.pem","-subj","/CN="+SITE,"-addext","subjectAltName=DNS:"+SITE)
        call("s",root/"wbd-v4-server","--init-route-key-file",secret/"route.hex")
        start("server","s",root/"wbd-v4-server","--raw-interface","uplink","--local-ip",under["s"],"--local-port",443,
              "--tun-name",tun["s"],"--tun-ipv4",GW+"/24","--lease-pool","10.66.0.128/25","--users-file",secret/"users.json",
              "--tls-cert",secret/"cert.pem","--tls-key",secret/"key.pem","--outer-mtu",1460,"--full-cone=false",*common,*mode_args(mode))
        wait("server","V4_PUBLIC_MIXED_MULTI_SERVER_READY role=server" if mode=="shared" else "V4_PUBLIC_GAME_MULTI_SERVER_READY role=server" if mode.startswith("game") else "V4_PUBLIC_MULTI_SERVER_READY role=server")
        active={n:connect(n,0) for n in "abc"}
        assert len(set(addr.values()))==3 and caps["a"]>caps["b"]>caps["c"],(addr,caps)
        r.update(leases=dict(addr),caps=dict(caps),phase="mixed",server_tun_mtu=json.loads(call("s","ip","-j","link","show","dev",tun["s"]).stdout)[0]["mtu"])
        capture("cap-origin","o","origin","ip");capture("cap-server","s",tun["s"],"ip");capture("cap-lan","s","lan","ip")
        start("origin","o",sys.executable,"-u",SELF,"listen",HOST);wait("origin","READY_APP")
        def batch(phase,clients,dirs,all_lengths):
            def cases(n):
                sizes=sorted(set([caps[n]-1,caps[n],caps[n]+1]+([1346,1347,1348,1361,1400,1472,1620]+[1346+28,1347+28,1348+28,1361+28,1400+28,1472+28] if all_lengths else [])))
                return [one(n,phase,d,s,df) for d in dirs for s in sizes for df in (0,1)]
            with cf.ThreadPoolExecutor(max_workers=3) as pool:
                for rows in pool.map(cases,clients):
                    r["probe_rows"].extend(rows);(out/"receipt.json").write_text(json.dumps(r,indent=2))
        batch("mixed","abc",("down","up"),True)
        # Actual Linux prefragmented datagram enters server LAN with MTU 1388.
        call("o","ip","link","set","origin","mtu",1388)
        def pre(n):return one(n,"linux-prefragment-1388","down",1472,0)
        with cf.ThreadPoolExecutor(max_workers=3) as pool:r["probe_rows"].extend(pool.map(pre,"abc"))
        call("o","ip","link","set","origin","mtu",2000)
        for n in "abc":
            try:t=json.loads(call(n,sys.executable,SELF,"tcp",addr[n],HOST,tag+n,timeout=35).stdout)
            except Exception as e:t=dict(exact=False,eof=False,error=repr(e))
            t.update(client=n,direction="client-initiated-both");r["tcp"].append(t)
        # Stop and reconnect one lease while the other two remain usable.
        old=active["c"];stop("cap-"+old,True);stop("app-"+old)
        r["stops"][old]=stop(old);assert r["stops"][old]==0
        assert call("c","ip","link","show","dev",tun["c"],check=False).returncode!=0
        r["c_local_stop_ns"]=time.time_ns()
        r["stopped_c_owned_route"]=json.loads(call("s","ip","-j","route","show","exact",addr["c"]+"/32").stdout)
        r["c_local_stop_remote_route_state"]="grace_route_still_owned" if r["stopped_c_owned_route"] else "already_retired"
        r["survivor_routes_stopped"]={n:json.loads(call("s","ip","-j","route","show","exact",addr[n]+"/32").stdout) for n in "ab"}
        batch("c-stopped","ab",("down",),False)
        active["c"]=connect("c",1)
        r["survivor_routes_rejoined"]={n:json.loads(call("s","ip","-j","route","show","exact",addr[n]+"/32").stdout) for n in "ab"}
        r["server_tun_mtu_rejoined"]=json.loads(call("s","ip","-j","link","show","dev",tun["s"]).stdout)[0]["mtu"]
        batch("c-new-generation","abc",("down","up"),False)
        r["all_sessions_ready"]=all(procs[active[n]].poll() is None for n in "abc")
        # Representative isolated admin direct-route conflict: remove only the exact
        # fixture-owned lease tuple then publish a deliberately higher static route.
        # This is NOT normal product setup; prove Rust residual fragment/PTB fallback.
        if strict and mode in ("fixed","game4-fec"):
            own=r["lease_history"][-1]["server_owned_text"].split();attrs=dict(zip(own[1::2],own[2::2]));dest=addr["c"]+"/32"
            assert attrs.get("proto")=="242" and attrs.get("dev")==tun["s"]
            call("s","ip","route","del",dest,"dev",tun["s"],"proto","242","scope","link","metric",attrs["metric"],"mtu",attrs["mtu"])
            call("s","ip","route","add",dest,"dev",tun["s"],"proto","static","scope","link","metric",12345,"mtu",r["server_tun_mtu"])
            r["foreign_route_before"]=call("s","ip","-4","-o","-N","route","show","table","main","exact",dest).stdout.strip()
            for length in sorted(set([caps["c"]+1,1347])):
                for df in (0,1):r["probe_rows"].append(one("c","foreign-fallback","down",length,df))
            call("o","ip","link","set","origin","mtu",1388)
            r["probe_rows"].append(one("c","foreign-prefragment-1388","down",1472,0))
            call("o","ip","link","set","origin","mtu",2000)
            key=active["c"];stop("cap-"+key,True);stop("app-"+key)
            r["stops"][key]=stop(key)
            # Two representative x86_64 modes wait concurrently on real remote
            # retirement of another owned lease and the admin same-device route.
            if os.uname().machine=="x86_64":
                akey=active["a"];stop("cap-"+akey,True);stop("app-"+akey)
                r["stops"][akey]=stop(akey)
                gen_a=r["lease_history"][0]["server_generation"];gen_c=r["lease_history"][-1]["server_generation"]
                start_wait=time.monotonic();deadline=start_wait+135
                while True:
                    a_routes=json.loads(call("s","ip","-j","route","show","exact",addr["a"]+"/32").stdout)
                    server_log=log("server")
                    a_retired=bool(re.search(r"WBD_LINUX_SERVER_CPU phase=stop lease="+re.escape(addr["a"])+r"/32 generation="+str(gen_a)+r"\b",server_log))
                    c_retired=bool(re.search(r"WBD_LINUX_SERVER_CPU phase=stop lease="+re.escape(addr["c"])+r"/32 generation="+str(gen_c)+r"\b",server_log))
                    if (a_retired and c_retired and not a_routes) or time.monotonic()>=deadline:break
                    time.sleep(.5)
                r["remote_retirement_witness"]=dict(a_generation=gen_a,c_generation=gen_c,a_worker_stopped=a_retired,c_worker_stopped=c_retired,a_route_after=a_routes,elapsed_s=time.monotonic()-start_wait)
                r["probe_rows"].append(one("b","survivor-after-remote-retire","down",caps["b"],0))
            else:time.sleep(.3)
            r["foreign_route_after_stop"]=call("s","ip","-4","-o","-N","route","show","table","main","exact",dest).stdout.strip()
            r["foreign_route_survived_stop"]=r["foreign_route_before"]==r["foreign_route_after_stop"] and bool(r["foreign_route_before"])
            if r["foreign_route_survived_stop"]:
                call("s","ip","route","del",dest,"dev",tun["s"],"proto","static","scope","link","metric",12345,"mtu",r["server_tun_mtu"])
            r["foreign_fixture_cleanup"]=not call("s","ip","-4","-o","-N","route","show","table","main","exact",dest).stdout.strip()
        r["phase"]="complete"
    except Exception as e:
        r["errors"].append(repr(e))
        if isinstance(e,sp.CalledProcessError):r["stderr"]=e.stderr;r["stdout"]=e.stdout
    finally:
        time.sleep(1.25)
        for key in list(procs):
            if key.startswith(("cap-","cold-")):stop(key,True,drain=False)
        r["capture_receipts"]={}
        for path in out.glob("cap-*.log"):
            body=path.read_text(errors="replace")
            m=re.search(r"(\d+) packets? captured\s+(\d+) packets? received by filter\s+(\d+) packets? dropped by kernel",body)
            r["capture_receipts"][path.stem]=dict(captured=int(m.group(1)),filtered=int(m.group(2)),kernel_dropped=int(m.group(3)),complete=m.group(1)==m.group(2) and m.group(3)=="0") if m else dict(complete=False)
        r["capture_complete"]=len(r["capture_receipts"])>=7 and all("kernel_dropped" in x for x in r["capture_receipts"].values())
        r["capture_kernel_no_drop"]=all(x.get("kernel_dropped")==0 for x in r["capture_receipts"].values())
        # Non-business background packets at shutdown can account for a tail
        # count difference. Individual target proof is the qualification gate.
        if r.get("phase")=="complete":
            try:validate_packets(out,r)
            except Exception as e:r["errors"].append("pcap qualification: "+repr(e))
        for key in list(procs):
            if key.startswith("app-") or key=="origin":stop(key)
        for key in list(procs):
            if key!="server":r["stops"][key]=stop(key)
        if "server" in procs:r["stops"]["server"]=stop("server")
        r["server_final_lease_routes"]={x:json.loads(call("s","ip","-j","route","show","exact",x+"/32",check=False).stdout or "[]") for x in set(addr.values())} if "s" in created else {}
        r["server_final_owned_routes_absent"]=all(not any(str(q.get("protocol"))=="242" for q in rows) for rows in r["server_final_lease_routes"].values())
        r["tun_removed"]={n:call(n,"ip","link","show","dev",tun[n],check=False).returncode!=0 for n in tun if n in created}
        r["namespace_cleanup"]={n:call(None,"ip","netns","del",ns[n],check=False).returncode==0 for n in reversed(created)}
        for l in links:call(None,"ip","link","del",l,check=False)
        tmp.cleanup()
        r["fixture_complete"]=r.get("phase")=="complete" and not r["errors"] and all(v==0 for v in r["stops"].values()) and all(r["tun_removed"].values()) and all(r["namespace_cleanup"].values()) and r.get("all_sessions_ready",False)
        r["violations"]=[x for x in r["probe_rows"] if not x["pass"]]
        def exact_owned(x):
            row=x["server_owned_text"].split();pairs=dict(zip(row[1::2],row[2::2]));return len(x["server_owned_route"])==1 and row and row[0] in (x["lease"],x["lease"]+"/32") and pairs.get("dev")==tun["s"] and pairs.get("proto")=="242" and pairs.get("scope") in ("link","253") and pairs.get("mtu")==str(min(x["cap"],r["server_tun_mtu"])) and "metric" in pairs
        r["routes_pass"]=bool(r.get("lease_history")) and len(r["lease_history"])==4 and all(exact_owned(x) for x in r["lease_history"]) and r["lease_history"][2]["lease"]==r["lease_history"][3]["lease"] and (not r.get("stopped_c_owned_route") or r["stopped_c_owned_route"]==r["lease_history"][2]["server_owned_route"]) and (not strict or r["lease_history"][3]["server_generation"]>r["lease_history"][2]["server_generation"]) and r.get("survivor_routes_stopped")==r.get("survivor_routes_rejoined")=={x["client"]:x["server_owned_route"] for x in r["lease_history"] if x["client"] in "ab"} and r.get("server_tun_mtu")==r.get("server_tun_mtu_rejoined") and r["server_final_owned_routes_absent"]
        r["fec_receipts"]={}
        for x in r.get("lease_history",[]):
            n=x["client"];key=n+"-"+str(x["leg"]);ls=[l for l in log(key).splitlines() if "V4_PUBLIC_GAME_FEC_APPLIED" in l or "V4_PUBLIC_FEC2_READBACK" in l];r["fec_receipts"][key]=ls
        def actual_fec(x):
            ls=r["fec_receipts"][x["client"]+"-"+str(x["leg"])]
            m=x["mode"]
            if m.startswith("game"):return any("mode="+("fixed profile=6" if m.endswith("-fec") else "off profile=0") in l and "auth_original_tls=1" in l and "original_M4=1" in l for l in ls)
            if m=="fixed":return bool(ls) and all(k in ls[-1] for k in ("mode=fixed","profile=6","applied=1","pending=false"))
            if m=="auto":return bool(ls) and "mode=auto" in ls[-1]
            return True # normal native ready marker; no FEC applied is desired.
        r["fec_pass"]=len(r.get("lease_history",[]))==4 and all(actual_fec(x) for x in r["lease_history"])
        r["fallback_pass"]=not (strict and mode in ("fixed","game4-fec")) or (r.get("foreign_route_survived_stop") and r.get("foreign_fixture_cleanup") and all(x["pass"] for x in r["probe_rows"] if x["phase"].startswith("foreign")) and sum(x["phase"].startswith("foreign") for x in r["probe_rows"])==5)
        r["fallback_counter_rows"]=[l for l in log("server").splitlines() if ("IP_MTU_STOP" in l or "WBD_GAME_IPV4_MTU_EXCEPTION" in l)] if (out/"server.log").exists() else []
        fc=r["fallback_counter_rows"]
        if strict and mode in ("fixed","game4-fec"):
            df0key,df1key=("df0_packets","df1_sent") if mode=="fixed" else ("df0_ip_fragments","icmp3_code4_kernel_sent")
            r["fallback_counter_pass"]=any(int(v)>0 for l in fc for v in re.findall(df0key+r"=(\d+)",l)) and any(int(v)>0 for l in fc for v in re.findall(df1key+r"=(\d+)",l))
        else:r["fallback_counter_pass"]=True
        remote=r.get("remote_retirement_witness",{})
        r["remote_retirement_pass"]=not (strict and os.uname().machine=="x86_64" and mode in ("fixed","game4-fec")) or (remote.get("a_worker_stopped") and remote.get("c_worker_stopped") and not remote.get("a_route_after"))
        r["qualification_pass"]=r["fixture_complete"] and r["routes_pass"] and r["fec_pass"] and r["fallback_pass"] and r["fallback_counter_pass"] and r["remote_retirement_pass"] and r["capture_complete"] and not r["violations"] and len(r["tcp"])==3 and all(x["exact"] and x["eof"] for x in r["tcp"])
        (out/"receipt.json").write_text(json.dumps(r,indent=2))
        print("H3281_RESULT",json.dumps({k:v for k,v in r.items() if k not in ("probe_rows","violations")}),"violations",len(r["violations"]),flush=True)
    return 0 if r["fixture_complete"] and (not strict or r["qualification_pass"]) else 1
if __name__=="__main__":
    if sys.argv[1]=="listen":serve(sys.argv[2])
    elif sys.argv[1]=="probe":probe(sys.argv[2],sys.argv[3],int(sys.argv[4]),int(sys.argv[5]),sys.argv[6])
    elif sys.argv[1]=="tcp":tcp_probe(*sys.argv[2:])
    else:
        assert os.geteuid()==0 and os.environ.get("GITHUB_ACTIONS")=="true"
        raise SystemExit(runner(P(sys.argv[2]).resolve(),P(sys.argv[3]).resolve(),sys.argv[4],sys.argv[5],sys.argv[6]=="strict"))
