#!/usr/bin/env python3
"""One same-product real TLS/Rust M4 wire-limit witness for two FEC modes."""
import collections, hashlib, json, os, pathlib, re, secrets, socket, struct, subprocess as sp, sys, tempfile, time
from h3281_mixed_mtu import SITE,UDP,TCP,HOST,GATE,GW,serve,tcp_probe,payload,digest
P=pathlib.Path
SELF=P(__file__).resolve()
SHA="5715585dd3c9738f6aac12fa77f8e6893c3c3043"
def burst(src,dst,total,count,token):
    want={}
    with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as s:
        s.setsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF,4*1024*1024)
        s.bind((src,0));s.connect((dst,UDP))
        # Ordinary DF1 UDP at the exact authenticated business IP MTU.
        s.setsockopt(socket.IPPROTO_IP,10,2)
        for i in range(count):
            b=payload(total-28,f"{token}-{i}")
            want[hashlib.sha256(b).digest()]=digest(b)
            assert s.send(b)==len(b)
        received=set();deadline=time.monotonic()+10
        while len(received)<count:
            remain=deadline-time.monotonic()
            if remain<=0:break
            s.settimeout(remain)
            try:answer=s.recv(128)
            except socket.timeout:break
            assert answer in want,"invalid application receipt"
            received.add(answer)
    print(json.dumps({"offered":count,"received":len(received),"inner_ip_total":total,"exact":len(received)==count}),flush=True)

def wire_rows(path,src,dst):
    data=path.read_bytes();magic=data[:4]
    assert magic in (b"\xd4\xc3\xb2\xa1",b"\x4d\x3c\xb2\xa1",b"\xa1\xb2\xc3\xd4",b"\xa1\xb2\x3c\x4d")
    endian="<" if magic in (b"\xd4\xc3\xb2\xa1",b"\x4d\x3c\xb2\xa1") else ">"
    link=struct.unpack_from(endian+"I",data,20)[0]&0xffff;off={1:14,101:0,113:16,228:0,276:20}[link]
    pos=24
    while pos+16<=len(data):
        sec,frac,n,original=struct.unpack_from(endian+"IIII",data,pos);pos+=16
        pkt=data[pos:pos+n][off:];pos+=n
        if len(pkt)<20 or pkt[0]>>4!=4:continue
        if socket.inet_ntoa(pkt[12:16])!=src or socket.inet_ntoa(pkt[16:20])!=dst:continue
        h=(pkt[0]&15)*4;total=int.from_bytes(pkt[2:4],"big");frag=int.from_bytes(pkt[6:8],"big")
        assert 20<=h<=total<=len(pkt) and n==original,(h,total,len(pkt),n,original)
        payload_bytes=0;ports=None
        if pkt[9]==6 and not frag&0x1fff:
            tcp_h=(pkt[h+12]>>4)*4
            assert tcp_h>=20 and total>=h+tcp_h
            ports=[int.from_bytes(pkt[h:h+2],"big"),int.from_bytes(pkt[h+2:h+4],"big")]
            payload_bytes=total-h-tcp_h
        yield {"total":total,"proto":pkt[9],"fragmented":bool(frag&0x3fff),"ports":ports,"tcp_payload_bytes":payload_bytes}
    assert pos==len(data),"truncated pcap"
def mode_run(root,out,mode):
    out.mkdir(parents=True,exist_ok=True)
    names=("hub","s","a","o");tag=secrets.token_hex(3);ns={n:"h3281w-"+n+"-"+tag for n in names}
    under={"s":"10.25.1.2","a":"10.25.2.2"};via={"s":"10.25.1.1","a":"10.25.2.1"};tun={"s":"wbds0","a":"wbdca"};ports={"s":443,"a":41032}
    procs={};created=[];links=[];r={"source":SHA,"mode":mode,"server_config_outer":1400,"client_config_outer":1460,"errors":[]}
    tmp=tempfile.TemporaryDirectory(prefix="h3281-wire-private-");secret=P(tmp.name)
    env={k:v for k,v in os.environ.items() if not k.startswith("WBD_")};env["LD_LIBRARY_PATH"]=str(root)
    def call(at,*args,check=True,timeout=20):
        return sp.run((["ip","netns","exec",ns[at]] if at else [])+list(map(str,args)),capture_output=True,text=True,check=check,timeout=timeout,env=env)
    def start(key,at,*args):
        with (out/(key+".log")).open("w") as f:
            procs[key]=sp.Popen(["ip","netns","exec",ns[at]]+list(map(str,args)),stdout=f,stderr=sp.STDOUT,env=env,start_new_session=True)
    def log(key):return (out/(key+".log")).read_text(errors="replace")
    def wait(key,mark,t=30):
        deadline=time.monotonic()+t
        while time.monotonic()<deadline:
            if mark in log(key):return
            if procs[key].poll() is not None:raise RuntimeError(key+" exited: "+log(key)[-1500:])
            time.sleep(.05)
        raise RuntimeError(key+" timeout "+mark)
    def stop(key,signal=15):
        p=procs.pop(key,None)
        if p is None:return None
        if p.poll() is None:p.send_signal(signal)
        try:return p.wait(timeout=20)
        except sp.TimeoutExpired:p.kill();p.wait();return "FORCED"
    def pair(left,right,a,b):
        x,y="x"+a+tag,"y"+b+tag
        call(None,"ip","link","add",x,"type","veth","peer","name",y);links.extend([x,y])
        for l,n,dev in ((x,left,a),(y,right,b)):
            call(None,"ip","link","set",l,"netns",ns[n]);links.remove(l)
            call(n,"ip","link","set",l,"name",dev);call(n,"ip","link","set",dev,"up")
    mode_args=["--mode","game4","--game-fec","fixed6"] if mode=="game4-fec" else ["--mode","fec-fixed","--fec-profile","6"]
    lease=None
    try:
        for n in names:
            call(None,"ip","netns","add",ns[n]);created.append(n);call(n,"ip","link","set","lo","up")
        call("hub","sysctl","-qw","net.ipv4.ip_forward=1");call("hub","iptables","-P","FORWARD","ACCEPT")
        for n in under:
            pair("hub",n,"h"+n,"uplink")
            call("hub","ip","addr","add",via[n]+"/30","dev","h"+n);call(n,"ip","addr","add",under[n]+"/30","dev","uplink")
            call(n,"ip","route","add","10.25.0.0/16","via",via[n],"dev","uplink")
            call(n,"iptables","-A","OUTPUT","-o","uplink","-s",under[n],"-p","tcp","--sport",str(ports[n])+":"+str(ports[n]+31),"--tcp-flags","RST","RST","-j","DROP")
        r["physical_mtu"]={}
        for n,dev in (("s","uplink"),("a","uplink"),("hub","hs"),("hub","ha")):
            value=json.loads(call(n,"ip","-j","link","show","dev",dev).stdout)[0]["mtu"];assert value==1500
            r["physical_mtu"][n+":"+dev]=value
        # Capture on routed server-facing peer ingress, not the possible
        # TX-bypass XDP endpoint; no GRO coalescing of the observed frames.
        call("hub","ethtool","-K","hs","gro","off","gso","off","tso","off")
        r["capture_offloads"]=call("hub","ethtool","-k","hs").stdout
        assert re.search(r"generic-receive-offload:\s+off",r["capture_offloads"])
        pair("s","o","lan","origin")
        for n,dev,ip in (("s","lan",GATE),("o","origin",HOST)):
            call(n,"ip","link","set",dev,"mtu",2000);call(n,"ip","addr","add",ip+"/24","dev",dev)
        call("o","ip","route","add","10.66.0.0/24","via",GATE)
        call("s","sysctl","-qw","net.ipv4.ip_forward=1");call("s","iptables","-P","FORWARD","DROP")
        for i,o in (("lan",tun["s"]),(tun["s"],"lan")):
            call("s","iptables","-A","FORWARD","-i",i,"-o",o,"-j","ACCEPT")
        pw=secrets.token_hex(20);(secret/"users.json").write_text(json.dumps({"a":pw}));(secret/"users.json").chmod(0o600)
        (secret/"client.pw").write_text(pw);(secret/"client.pw").chmod(0o600)
        call("s","openssl","req","-x509","-newkey","rsa:2048","-sha256","-days","1","-nodes","-keyout",secret/"key.pem","-out",secret/"cert.pem","-subj","/CN="+SITE,"-addext","subjectAltName=DNS:"+SITE)
        call("s",root/"wbd-v4-server","--init-route-key-file",secret/"route.hex")
        common=["--server-name",SITE,"--route-key-hex-file",secret/"route.hex",*mode_args]
        start("server","s",root/"wbd-v4-server","--raw-interface","uplink","--local-ip",under["s"],"--local-port",443,"--tun-name",tun["s"],"--tun-ipv4",GW+"/24","--lease-pool","10.66.0.128/25","--users-file",secret/"users.json","--tls-cert",secret/"cert.pem","--tls-key",secret/"key.pem","--outer-mtu",1400,"--full-cone=false",*common)
        wait("server","V4_PUBLIC_GAME_MULTI_SERVER_READY role=server" if mode=="game4-fec" else "V4_PUBLIC_MULTI_SERVER_READY role=server")
        start("client","a",root/"wbd-v4-client","--raw-interface","uplink","--local-ip",under["a"],"--local-port",ports["a"],"--peer-ip",under["s"],"--peer-port",443,"--tun-name",tun["a"],"--username","a","--password-file",secret/"client.pw","--auto-ip","--installation-id-file",secret/"a.install","--tls-ca-pem",secret/"cert.pem","--tls-verify-server","--rotation-interval","0s","--outer-mtu",1460,*common)
        wait("client","V4_ORIGINAL_GO_GAME_NATIVE_READY role=client" if mode=="game4-fec" else "V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client")
        lease=next(x["local"] for x in json.loads(call("a","ip","-j","-4","addr","show","dev",tun["a"]).stdout)[0]["addr_info"] if x["family"]=="inet")
        r["lease"]=lease
        client_cap=json.loads(call("a","ip","-j","link","show","dev",tun["a"]).stdout)[0]["mtu"]
        server_cap=json.loads(call("s","ip","-j","link","show","dev",tun["s"]).stdout)[0]["mtu"]
        r["client_tun_mtu"]=client_cap;r["server_tun_mtu"]=server_cap
        call("a","ip","route","replace",HOST+"/32","dev",tun["a"])
        wait("server","H3281_LEASE_ROUTE_MTU_PUBLISHED lease="+lease)
        sl=log("server")
        m=re.search(r"H3281_LEASE_ROUTE_MTU_PUBLISHED lease="+re.escape(lease)+r" generation=(\d+) mtu=(\d+) native_cap=(\d+)",sl);assert m
        gen,route_mtu,native=map(int,m.groups());wait("server","WBD_DUAL_RUST_TCP_OWNER_TAKE logical_generation=")
        assert re.search(r"WBD_DUAL_RUST_TCP_OWNER_TAKE logical_generation=\d+ generation="+str(gen)+r"\b",log("server"))
        route=json.loads(call("s","ip","-j","route","show","exact",lease+"/32").stdout);r["route"]=route
        r["route_receipt"]=m.group(0);r["owned_route_text"]=call("s","ip","-4","-o","-N","route","show","table","main","exact",lease+"/32").stdout.strip()
        assert len(route)==1 and route[0].get("dev")==tun["s"] and str(route[0].get("protocol"))=="242"
        parts=r["owned_route_text"].split();attrs=dict(zip(parts[1::2],parts[2::2]))
        assert int(attrs["mtu"])==route_mtu==min(native,server_cap) and client_cap==native,(r,attrs)
        # The client's pre-TLS actual receive offer stays at its own 1460
        # outer budget; negotiated smaller peer affects its actual Wintun,
        # not the directional offer.
        cm=re.search(r"V4_PUBLIC_MTU_PREPARE role=client .*advertised_mss=(\d+) record_offer=(\d+)",log("client"));assert cm and tuple(map(int,cm.groups()))==(1420,1420)
        r["client_original_receive_offer"]=int(cm.group(2))
        start("origin","o",sys.executable,"-u",SELF,"listen",HOST);wait("origin","READY_APP")
        start("client-app","a",sys.executable,"-u",SELF,"listen",lease);wait("client-app","READY_APP")
        start("server-wire","hub","tcpdump","--immediate-mode","-p","-U","-n","-s","0","-i","hs","-Q","in","-w",out/"server-wire.pcap","ip and src host "+under["s"]+" and dst host "+under["a"])
        wait("server-wire","listening on",8)
        r["udp_down"]=json.loads(call("o",sys.executable,SELF,"burst",HOST,lease,str(native),"64",tag+"-down",timeout=15).stdout)
        r["udp_up"]=json.loads(call("a",sys.executable,SELF,"burst",lease,HOST,str(client_cap),"32",tag+"-up",timeout=15).stdout)
        assert r["udp_down"]["exact"] and r["udp_up"]["exact"]
        t=json.loads(call("a",sys.executable,SELF,"tcp",lease,HOST,tag+"-tcp",timeout=25).stdout);assert t["exact"] and t["eof"]
        r["tcp"]=t
        seen=[json.loads(l.split("TCP_RX ",1)[1]) for l in log("origin").splitlines() if l.startswith("TCP_RX ")]
        assert len(seen)==1 and seen[0]["sha"]==t["up_sha"] and seen[0]["n"]==t["up_bytes"]
        r["origin_tcp_hash"]=seen[0];time.sleep(1.5)
        assert stop("server-wire",2)==0;wire_log=log("server-wire")
        m=re.search(r"(\d+) packets? dropped by kernel",wire_log);assert m and int(m.group(1))==0
        rows=list(wire_rows(out/"server-wire.pcap",under["s"],under["a"]))
        counts=collections.Counter(x["total"] for x in rows);data=[x for x in rows if x["proto"]==6 and x["tcp_payload_bytes"]>0]
        r["wire"]={"outer_packets":len(rows),"data_record_packets":len(data),"max_outer_ip":max(counts),"near_1400_packets":sum(x["total"]>=1390 for x in data),"hist":dict(sorted(counts.items())),"capture_kernel_drops":0}
        assert len(data)>64 and max(counts)<=1400 and r["wire"]["near_1400_packets"]>0 and not any(x["fragmented"] for x in rows)
        r["stops"]={role:stop(role) for role in ("client","server")}
        assert all(v==0 for v in r["stops"].values())
        sl=log("server");cl=log("client")
        if mode=="game4-fec":
            assert "H3281_LOCAL_TX_OUTER_GAME" in sl and "local_configured=Some(1400)" in sl
            assert "V4_PUBLIC_GAME_FEC_APPLIED role=server lanes=4 mode=fixed profile=6" in sl
            assert "V4_PUBLIC_GAME_FEC_APPLIED role=client lanes=4 mode=fixed profile=6" in cl
            receipts=[l for l in sl.splitlines() if "WBD_GAME_FEC_PIPELINE_STOP" in l]
        else:
            assert "H3281_LOCAL_TX_OUTER_NORMAL" in sl and "configured=1400" in sl
            assert any(all(k in l for k in ("mode=fixed","profile=6","applied=1","pending=false")) for l in sl.splitlines())
            assert any(all(k in l for k in ("mode=fixed","profile=6","applied=1","pending=false")) for l in cl.splitlines())
            receipts=[l for l in sl.splitlines() if "WBD_FEC_MAX_PIPELINE_STOP" in l]
        r["fec_copied_receipts"]=receipts
        rep=sum(int(m) for l in receipts for m in re.findall(r"repair_copied=(\d+)",l))
        assert rep>0,(receipts,r["wire"])
        r["repair_copied"]=rep
        assert "V4_PUBLIC_SHARED_TUN_STOP_DRAINED role=server" in sl and "V4_PUBLIC_SHARED_TUN_STOP_DRAINED role=client" in cl
        r["route_after_stop"]=json.loads(call("s","ip","-j","route","show","exact",lease+"/32").stdout);assert not r["route_after_stop"]
        r["business_pass"]=True
    except Exception as e:r["errors"].append(repr(e))
    finally:
        for key in list(procs):
            stop(key,2 if key=="server-wire" else 15)
        r["namespace_cleanup"]={n:call(None,"ip","netns","del",ns[n],check=False).returncode==0 for n in reversed(created)}
        for l in links:call(None,"ip","link","del",l,check=False)
        tmp.cleanup()
        r["pass"]=bool(r.get("business_pass")) and not r["errors"] and all(r["namespace_cleanup"].values())
        (out/"receipt.json").write_text(json.dumps(r,indent=2))
        print("H3281_WIRE_CAP",json.dumps(r),flush=True)
    return r["pass"]
if __name__=="__main__":
    if sys.argv[1]=="listen":serve(sys.argv[2])
    elif sys.argv[1]=="tcp":tcp_probe(*sys.argv[2:])
    elif sys.argv[1]=="burst":burst(sys.argv[2],sys.argv[3],int(sys.argv[4]),int(sys.argv[5]),sys.argv[6])
    else:
        assert sys.argv[1]=="run" and os.geteuid()==0 and os.environ.get("GITHUB_ACTIONS")=="true"
        root,out=P(sys.argv[2]).resolve(),P(sys.argv[3]).resolve()
        assert json.loads((root/"manifest.json").read_text())["source_sha"]==SHA
        results=[mode_run(root,out/m,m) for m in ("fixed","game4-fec")]
        raise SystemExit(0 if all(results) else 1)
