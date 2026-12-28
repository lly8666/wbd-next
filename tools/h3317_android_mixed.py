"""H3246 actual ordinary Android UID workload. No product changes or WAN cap."""
import base64, concurrent.futures, hashlib, json, os, re, socket, struct, subprocess, sys, threading, time
from pathlib import Path
from statistics import median
import ipaddress

HOST="198.19.79.2"; PEER="10.248.79.2"; SECONDS=40; PAYLOAD=192; PPS=100; BULK_PPS=200

def encode_seen(seen,total):
    bits=bytearray((total+7)//8)
    for n in seen:
        assert 0<=n<total
        bits[n//8]|=1<<(n%8)
    return base64.b64encode(bits).decode()
def decode_seen(row,total):
    raw=base64.b64decode(row["bits"],validate=True)
    assert len(raw)<=(total+7)//8
    return {i for i in range(min(total,len(raw)*8)) if raw[i//8]&(1<<(i%8))}
def packet(seq,stamp):
    return struct.pack("!Iq",seq,stamp)+bytes((seq+k)%251 for k in range(12,PAYLOAD))
def parse_packet(data,total):
    assert len(data)==PAYLOAD
    seq,stamp=struct.unpack_from("!Iq",data)
    assert 0<=seq<total and data[12:]==bytes((seq+k)%251 for k in range(12,PAYLOAD))
    return seq,stamp
def udp_worker(sock,peer,start,send,pps,echo):
    seen=set();rtt=[];bins=[0]*SECONDS;sent=0;late_max=0;late_over_10ms=0
    total=SECONDS*pps
    def receive():
        sock.settimeout(.2)
        while time.monotonic()<start+SECONDS+5:
            try:data,source=sock.recvfrom(2048)
            except socket.timeout:continue
            assert source==peer,(source,peer)
            seq,stamp=parse_packet(data,total)
            if seq not in seen:
                seen.add(seq)
                if send:rtt.append((time.monotonic_ns()-stamp)/1e6)
                if not send:
                    b=int(time.monotonic()-start)
                    if 0<=b<SECONDS:bins[b]+=1
            if not send and echo:assert sock.sendto(data,peer)==len(data)
    if send:
        ex=concurrent.futures.ThreadPoolExecutor(max_workers=1)
        job=ex.submit(receive) if echo else None
        try:
            start_ns=int(start*1e9)
            for seq in range(total):
                due=start_ns+seq*1_000_000_000//pps
                now=time.monotonic_ns()
                if due>now:time.sleep((due-now)/1e9)
                now=time.monotonic_ns()
                if now>=start_ns+SECONDS*1_000_000_000:break
                late=max(0,now-due);late_max=max(late_max,late);late_over_10ms+=late>10_000_000
                data=packet(seq,now)
                assert sock.sendto(data,peer)==len(data);sent+=1
                bins[min(SECONDS-1,int((now-start_ns)/1e9))]+=1
            if job:job.result(timeout=10)
        finally:ex.shutdown(wait=True)
    else:receive()
    return dict(sent=sent,bits=encode_seen(seen,total),received=len(seen),rtt_ms=sorted(rtt),bins=bins,late_max_ms=late_max/1e6,late_over_10ms=late_over_10ms,peer=peer,
                rcvbuf=sock.getsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF))
def origin(direction,release):
    start=[0.]
    release=Path(release)
    def ready():
        print("H3299_ARMED",flush=True)
        until=time.monotonic()+25
        while not release.is_file():
            if time.monotonic()>until:raise RuntimeError("owned netem did not become active")
            time.sleep(.025)
        start[0]=time.monotonic()
    gate=threading.Barrier(4,action=ready)
    listeners=[]
    for port in (45940,45941):
        s=socket.socket();s.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1);s.bind((HOST,port));s.listen(1);s.settimeout(35);listeners.append(s)
    udps=[]
    for port in (45942,45943):
        s=socket.socket(socket.AF_INET,socket.SOCK_DGRAM);s.bind((HOST,port));s.settimeout(30)
        s.setsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF,4<<20);udps.append(s)
    def flow(i,listener):
        sock,peer=listener.accept()
        with sock:
            assert peer[0]==PEER,peer
            sock.settimeout(120)
            assert sock.recv(1)==(b"U" if direction=="up" else b"D")
            gate.wait(timeout=40);sock.sendall(b"G")
            digest=hashlib.sha256();count=0;bins=[0]*SECONDS
            eof=False;error=None
            try:
                if direction=="down":
                    block=bytes((j*19+i*37)%251 for j in range(16384))
                    while time.monotonic()<start[0]+SECONDS:
                        sock.sendall(block);digest.update(block);count+=len(block)
                        b=int(time.monotonic()-start[0])
                        if 0<=b<SECONDS:bins[b]+=len(block)
                    sock.shutdown(socket.SHUT_WR);assert sock.recv(1)==b"K" and sock.recv(1)==b""
                else:
                    while True:
                        block=sock.recv(65536)
                        if not block:break
                        digest.update(block);count+=len(block)
                        b=int(time.monotonic()-start[0])
                        if 0<=b<SECONDS:bins[b]+=len(block)
                    sock.sendall(b"K");sock.shutdown(socket.SHUT_WR)
                assert count>0;eof=True
            except Exception as e:error=repr(e)
            return dict(flow=i,bytes=count,sha256=digest.hexdigest(),bins=bins,eof=eof,error=error,peer=peer)
    def worker(sock,i):
        marker,peer=sock.recvfrom(2048);assert marker==bytes([77,88,1,2+i]) and peer[0]==PEER,(marker,peer)
        sock.sendto(marker,peer);gate.wait(timeout=40)
        row=udp_worker(sock,peer,start[0],direction=="down",PPS if i==0 else BULK_PPS,i==0)
        print("H3289_UDP_TERMINAL "+json.dumps(dict(kind="voice" if i==0 else "bulk",receipt=row)),flush=True)
        return row
    print("H3246_READY",flush=True)
    with concurrent.futures.ThreadPoolExecutor(max_workers=4) as ex:
        jobs=[ex.submit(flow,i,s) for i,s in enumerate(listeners)]
        us=[ex.submit(worker,s,i) for i,s in enumerate(udps)]
        result=dict(tcp=[f.result(timeout=180) for f in jobs],voice=us[0].result(timeout=20),bulk=us[1].result(timeout=20),seconds=SECONDS)
    for l in listeners:l.close()
    for u in udps:u.close()
    print(json.dumps(result),flush=True)

def proc_stat(text):
    a=text[text.rfind(")")+2:].split();return int(a[11])+int(a[12])

def exact_server_pid(parent):
    rows=[l.split(None,2) for l in subprocess.check_output(["sudo","-n","ps","-eo","pid=,ppid=,comm="],text=True).splitlines()]
    descendants={parent}
    while True:
        more={int(a) for a,b,n in rows if int(b) in descendants}
        if more<=descendants:break
        descendants |= more
    matches=[int(a) for a,b,n in rows if int(a) in descendants and n=="wbd-v4-server"]
    assert len(matches)==1,(parent,matches)
    return matches[0]

def cpu_core(text):
    return {f[0]:[int(x) for x in f[1:9]] for l in text.splitlines() if re.match(r"^cpu\d+ ",l) for f in [l.split()]}

def ping_fields(row):
    raw=row["raw"];m=re.search(r"(\d+) packets transmitted,\s*(\d+) (?:packets )?received",raw)
    assert m is not None and row["exit"] in (0,1),row
    sent,received=map(int,m.groups());assert SECONDS-3<=sent<=SECONDS
    vals=sorted(float(x) for x in re.findall(r"time[=<]([\d.]+)\s*ms",raw))
    assert len(vals)==received and received<=sent,(row,vals)
    return dict(sent=sent,received=received,p50=percent(vals,50),p95=percent(vals,95),p99=percent(vals,99),raw=raw)
def percent(vals,q):
    return vals[max(0,(q*len(vals)+99)//100-1)] if vals else None

def qualify(out,lease,net,server,guest_dir,*,adb,guest,wait_for,instrumentation_fields,traffic_class,origin_ns):
    allrows=[]
    for direction in (os.environ["H3246_DIRECTION"],):
        assert direction in ("up","down")
        d=out/("h3246-"+direction);d.mkdir()
        path=d/"origin.log"
        with path.open("w") as f:
            p=subprocess.Popen(["sudo","-n","ip","netns","exec",origin_ns,sys.executable,"-u",str(Path(__file__).resolve()),"--origin",direction,str(d/"netem-release")],stdout=f,stderr=subprocess.STDOUT)
            stop=threading.Event();samples=[];monitor=None;shape=None;shape_errors=[];shaped=[]
            topology={};selectors={}
            try:
                wait_for(lambda:"H3246_READY" in path.read_text(),10,"mixed origin no ready")
                pid=guest("cat",guest_dir+"/pid").strip();assert pid.isdecimal()
                server_pid=exact_server_pid(server.pid)
                def snap():
                    try:
                        row=dict(ns=time.monotonic_ns(),server_ticks=proc_stat(Path(f"/proc/{server_pid}/stat").read_text()),client_ticks=proc_stat(guest("cat",f"/proc/{pid}/stat")),host_cores=cpu_core(Path("/proc/stat").read_text()),guest_cores=cpu_core(guest("cat","/proc/stat")))
                        samples.append(row)
                    except Exception as e:samples.append({"error":repr(e)})
                def network(label):
                    capture={}
                    from m0_android_root_fixture import SERVER
                    for name,args in [('origin_qdisc',['sudo','-n','ip','netns','exec',origin_ns,'tc','-s','qdisc','show']),('server_qdisc',['sudo','-n','ip','netns','exec',SERVER,'tc','-s','qdisc','show']),('server_link',['sudo','-n','ip','netns','exec',SERVER,'ip','-s','link','show']),('origin_snmp',['sudo','-n','ip','netns','exec',origin_ns,'cat','/proc/net/snmp']),('host_qdisc',['tc','-s','qdisc','show'])]:
                        try:capture[name]=subprocess.check_output(args,text=True,stderr=subprocess.STDOUT,timeout=5)
                        except Exception as e:capture[name]=repr(e)
                    for name,args in [('guest_link',('ip','-s','link','show')),('guest_snmp',('cat','/proc/net/snmp'))]:
                        try:capture[name]=guest(*args)
                        except Exception as e:capture[name]=repr(e)
                    (d/f'network-{label}.json').write_text(json.dumps(capture))
                network('before');snap()
                def tc(*args):
                    return subprocess.check_output(["sudo","-n","tc",*args],text=True,stderr=subprocess.STDOUT,timeout=8)
                def one_ip(*args,namespace=None):
                    prefix=["sudo","-n","ip","netns","exec",namespace,"ip"] if namespace else ["sudo","-n","ip"]
                    result=json.loads(subprocess.check_output(prefix+["-j",*args],text=True,stderr=subprocess.STDOUT,timeout=8))
                    assert len(result)==1,result
                    return result[0]
                def route(ns,dst,src):
                    value=one_ip("-4","route","get",dst,namespace=ns)
                    assert value["dev"]=="wan0" and value.get("prefsrc",value.get("src"))==src,value
                    return value
                def exact_address(value,expected):
                    return ipaddress.ip_network(value if "/" in value else value+"/32",strict=True)==ipaddress.ip_network(expected+"/32")
                def checked_qdiscs(final=False):
                    report={dev:json.loads(tc("-j","-s","qdisc","show","dev",dev)) for dev in shaped}
                    filters={dev:json.loads(tc("-j","-s","filter","show","dev",dev,"parent","1:")) for dev in shaped}
                    suffix="final" if final else "active"
                    (d/("netem-"+suffix+".json")).write_text(json.dumps(report))
                    (d/("netem-filter-"+suffix+".json")).write_text(json.dumps(dict(topology=topology,selectors=selectors,filters=filters)))
                    assert len(report)==2
                    for dev,rows in report.items():
                        root,=[q for q in rows if q["kind"]=="prio" and q.get("root")]
                        assert root["handle"]=="1:" and root["options"]["bands"]==2 and root["options"]["priomap"]==[1]*16,root
                        clean=os.environ["H3299_GE"]=="0"
                        q,=[q for q in rows if q.get("handle")=="10:" and q.get("parent")=="1:1"]
                        if clean:
                            assert q["kind"]=="pfifo" and int(q["options"]["limit"])==262144,q
                        else:
                            assert q["kind"]=="netem",q
                            opt=q["options"];loss=opt["loss-gemodel"]
                            assert not opt.get("rate") and opt["limit"]==262144 and abs(opt["delay"]["delay"]-.2)<1e-6 and abs(loss["p"]-({"20":.0710714,"5":.01441176}[os.environ["H3299_GE"]]))<1e-6 and abs(loss["r"]-.25)<1e-6 and abs(loss["1-h"]-.9)<1e-6 and abs(loss["1-k"]-.001)<1e-6,q
                        bypass,=[v for v in rows if v["kind"]=="pfifo" and v.get("parent")=="1:2"]
                        assert bypass["handle"]=="20:" and int(bypass["options"]["limit"])==262144,bypass
                        rules=[v for v in filters[dev] if v.get("kind")=="flower" and v.get("options",{}).get("keys")]
                        rule,=rules; keys=rule["options"]["keys"]; selector=selectors[dev]
                        assert rule["protocol"]=="ip" and rule["pref"]==10 and rule["options"]["classid"]=="1:1",rule
                        assert keys["ip_proto"]=="tcp" and exact_address(keys["src_ip"],selector["src_ip"]) and exact_address(keys["dst_ip"],selector["dst_ip"]),rule
                        assert int(keys[selector["port_key"]])==443,rule
                        if final:
                            # All mismatches take band 2; only one classifier
                            # can feed band 1. Real child packet/drop counts
                            # therefore prove the selected tunnel was impaired.
                            assert q["packets"]>0 and q["overlimits"]==0,q
                            if clean: assert q["drops"]==0,q
                            else: assert q["drops"]>0,q
                            assert bypass["drops"]==0,bypass
                            if dev=="m0droids0":assert bypass["packets"]>0,bypass
                def arm_netem():
                    try:
                        wait_for(lambda:"H3299_ARMED" in path.read_text(),45,"native mixed sockets did not reach gate")
                        from m0_android_root_fixture import TAP,BRIDGE,SERVER,ORIGIN,SERVER4,CLIENT4,ORIGIN4
                        assert direction in ("up","down") and os.environ["H3299_GE"] in ("0","20")
                        assert TAP=="m0droidtap0" and BRIDGE=="m0droidbr0" and origin_ns==ORIGIN
                        assert net["network_ipv4"]==CLIENT4 and net["network_is_active"]=="true",net
                        devices={dev:one_ip("link","show","dev",dev) for dev in (TAP,"m0droids0","m0droido0")}
                        assert all(link["master"]==BRIDGE for link in devices.values()),devices
                        server_link=one_ip("link","show","dev","wan0",namespace=SERVER)
                        origin_link=one_ip("link","show","dev","wan0",namespace=ORIGIN)
                        for dev,link in (("m0droids0",server_link),("m0droido0",origin_link)):
                            assert devices[dev]["link_index"]==link["ifindex"] and link["link_index"]==devices[dev]["ifindex"],(devices,link)
                        for ns,src in ((SERVER,SERVER4),(ORIGIN,ORIGIN4)):
                            addr=one_ip("-4","addr","show","dev","wan0",namespace=ns)
                            assert any(x["family"]=="inet" and x["local"]==src for x in addr["addr_info"]),addr
                        topology.update(bridge=BRIDGE,client_ip=CLIENT4,server_ip=SERVER4,origin_ip=ORIGIN4,
                            server_wan_link=server_link,origin_wan_link=origin_link,device_links=devices,
                            server_route_to_origin=route(SERVER,ORIGIN4,SERVER4),
                            origin_route_to_server=route(ORIGIN,SERVER4,ORIGIN4),
                            server_route_to_client=route(SERVER,CLIENT4,SERVER4))
                        selectors.update({TAP:dict(src_ip=SERVER4,dst_ip=CLIENT4,ip_proto="tcp",classid="1:1",port_key="src_port"),
                            "m0droids0":dict(src_ip=CLIENT4,dst_ip=SERVER4,ip_proto="tcp",classid="1:1",port_key="dst_port")})
                        for dev,selector in selectors.items():
                            # Default all priorities to unshaped class 2.
                            # An exact IPv4 outer TCP tuple alone feeds GE20.
                            # Origin LAN TCP has source 198.19.79.2 and must
                            # never encounter this tunnel-underlay netem.
                            tc("qdisc","replace","dev",dev,"root","handle","1:","prio","bands","2","priomap",*(["1"]*16))
                            shaped.append(dev)
                            if os.environ["H3299_GE"]=="0":
                                tc("qdisc","replace","dev",dev,"parent","1:1","handle","10:","pfifo","limit","262144")
                            else:
                                tc("qdisc","replace","dev",dev,"parent","1:1","handle","10:","netem","delay","200ms","loss","gemodel","7.10714%","25%","90%","0.1%","limit","262144")
                            tc("qdisc","replace","dev",dev,"parent","1:2","handle","20:","pfifo","limit","262144")
                            tc("filter","add","dev",dev,"parent","1:","protocol","ip","pref","10","flower","skip_hw",
                               "src_ip",selector["src_ip"]+"/32","dst_ip",selector["dst_ip"]+"/32","ip_proto","tcp",selector["port_key"],"443","classid","1:1")
                        checked_qdiscs()
                        (d/"netem-release").write_text("owned bidirectional outer-only "+("clean" if os.environ["H3299_GE"]=="0" else "GE20 RTT400")+"; origin LAN unshaped")
                    except Exception as e:shape_errors.append(repr(e))
                shape=threading.Thread(target=arm_netem,daemon=True);shape.start()
                def watch():
                    while not stop.wait(2):snap()
                monitor=threading.Thread(target=watch,daemon=True);monitor.start()
                trace=adb("shell","am","instrument","-w","-r","-e","phase","h3246-mixed","-e","direction",direction,"-e","lease",lease,traffic_class,timeout=220)
                (d/"ordinary-app.log").write_text(trace)
                snap()
                obs=instrumentation_fields(trace);assert "INSTRUMENTATION_CODE: -1" in trace and obs.get("result")=="PASS" and obs["uid"]==net["uid"],trace[-2000:]
                assert shape is not None;shape.join(10);assert not shape.is_alive() and not shape_errors and len(shaped)==2,shape_errors
                network('after')
                assert p.wait(timeout=20)==0,path.read_text()[-2000:]
            finally:
                stop.set()
                if shape:shape.join(50)
                if shaped:
                    try:checked_qdiscs(final=True)
                    finally:
                        for dev in shaped:tc('qdisc','del','dev',dev,'root')
                if monitor:monitor.join(15)
                (d/"cpu.json").write_text(json.dumps(samples))
                if p.poll() is None:p.terminate();p.wait(timeout=10)
        app=json.loads(obs["h3246_mixed"]);peer=json.loads(path.read_text().splitlines()[-1]);assert app["lease"]==lease
        tcp_exact=len(app["tcp"])==len(peer["tcp"])==2 and all(a["bytes"]==b["bytes"]>0 and a["sha256"]==b["sha256"] and a["eof"] and b["eof"] for a,b in zip(app["tcp"],peer["tcp"]))
        tx,rx=(app["tcp"],peer["tcp"]) if direction=="up" else (peer["tcp"],app["tcp"])
        assert all(len(r["bins"])==SECONDS for r in rx)
        sender,receiver=(app,peer) if direction=="up" else (peer,app)
        def udp_receipt(role,pps,echo):
            src=sender[role];dst=receiver[role];sent=src["sent"]
            seen=decode_seen(dst,SECONDS*pps);assert len(seen)==dst["received"] and all(i<sent for i in seen)
            assert src["sent"]==sum(src["bins"]),src["bins"]
            offer_qualified=sent>=(.95 if echo else .75)*SECONDS*pps
            reflected=decode_seen(src,SECONDS*pps)
            assert reflected<=seen
            assert len(src["rtt_ms"])==len(reflected)
            assert not reflected or echo
            return dict(sent=sent,received=len(seen),loss=sent-len(seen),
                loss_pct=100*(sent-len(seen))/sent if sent else None,offer_qualified=offer_qualified,echo_received=len(reflected),
                echo_rtt_ms={str(q):percent(src["rtt_ms"],q) for q in (50,95,99)},echo_rtt_samples=len(reflected),
                tx_bins=src["bins"],rx_bins=dst["bins"],late_max_ms=src["late_max_ms"],late_over_10ms=src["late_over_10ms"],
                sender_rcvbuf=src["rcvbuf"],receiver_rcvbuf=dst["rcvbuf"])
        voice=udp_receipt("voice",PPS,True);bulk=udp_receipt("bulk",BULK_PPS,False)
        valid=[x for x in samples if "server_ticks" in x];assert len(valid)>=3 and valid[-1]["ns"]>valid[0]["ns"],samples
        elapsed=(valid[-1]["ns"]-valid[0]["ns"])/1e9
        stats=dict(elapsed=elapsed,server_ticks=valid[-1]["server_ticks"]-valid[0]["server_ticks"],client_ticks=valid[-1]["client_ticks"]-valid[0]["client_ticks"],host_hz=os.sysconf("SC_CLK_TCK"),android_hz="typically100; raw ticks retained")
        # Real app source and server peer addresses prove the data path; formal window
        # throughput only uses receiver bins; full transfer may include drain tail.
        try: ping=ping_fields(app["ping"])
        except AssertionError: ping={"qualification":"UNQUALIFIED","raw":app["ping"]}
        row=dict(direction=direction,seconds=SECONDS,tcp_exact=tcp_exact,tcp_mbps=sum(sum(x["bins"]) for x in rx)*8/SECONDS/1e6,tcp_total_bytes=sum(x["bytes"] for x in rx),tcp_formal_bytes=sum(sum(x["bins"]) for x in rx),voice=voice,bulk=bulk,ping=ping,cpu=stats,app=app,origin=peer)
        (d/"receipt.json").write_text(json.dumps(row));allrows.append(row)
        print("H3246_MIXED",json.dumps({k:v for k,v in row.items() if k not in ("app","origin")}),flush=True)
    assert all(r["tcp_exact"] for r in allrows), "mixed exact TCP/EOF qualification failed"
    return allrows
if __name__=="__main__":
    assert sys.argv[1]=="--origin" and sys.argv[2] in ("up","down")
    origin(sys.argv[2],sys.argv[3])
