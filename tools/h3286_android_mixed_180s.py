"""H3246 actual ordinary Android UID workload. No product changes or WAN cap."""
import concurrent.futures, hashlib, json, os, re, socket, struct, subprocess, sys, threading, time
from pathlib import Path
from statistics import median

HOST="198.19.79.2"; PEER="10.248.79.2"; SECONDS=180; PAYLOAD=192; PPS=50

def origin(direction):
    gate=threading.Barrier(3)
    start=[0.]
    gate=threading.Barrier(3,action=lambda:start.__setitem__(0,time.monotonic()))
    listeners=[]
    for port in (45940,45941):
        s=socket.socket();s.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1);s.bind((HOST,port));s.listen(1);s.settimeout(35);listeners.append(s)
    udp=socket.socket(socket.AF_INET,socket.SOCK_DGRAM);udp.bind((HOST,45942));udp.settimeout(30)
    def flow(i,listener):
        sock,peer=listener.accept()
        with sock:
            assert peer[0]==PEER,peer
            sock.settimeout(65)
            assert sock.recv(1)==(b"U" if direction=="up" else b"D")
            gate.wait(timeout=30);sock.sendall(b"G")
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
                assert count>0
                eof=True
            except Exception as e:error=repr(e)
            return dict(flow=i,bytes=count,sha256=digest.hexdigest(),bins=bins,eof=eof,error=error,peer=peer)
    def udp_echo():
        marker,peer=udp.recvfrom(2048);assert marker==bytes([77,88,1,2]) and peer[0]==PEER,(marker,peer)
        udp.sendto(marker,peer);gate.wait(timeout=30);udp.settimeout(.25);seen=set();sent=set()
        while time.monotonic()<start[0]+SECONDS+5:
            try: data,source=udp.recvfrom(2048)
            except socket.timeout:continue
            assert source==peer and len(data)==PAYLOAD
            seq,stamp=struct.unpack_from("!Iq",data);assert 0<=seq<SECONDS*PPS and data[12:]==bytes((seq+k)%251 for k in range(12,PAYLOAD))
            seen.add(seq);assert udp.sendto(data,source)==len(data);sent.add(seq)
        return dict(seen=sorted(seen),sent=sorted(sent),peer=peer)
    short=socket.socket();short.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1);short.bind((HOST,45943));short.listen(8);short.settimeout(.3)
    def short_exchange():
        result=[];deadline=time.monotonic()+SECONDS+30
        while len(result)<8 and time.monotonic()<deadline:
            try:s,a=short.accept()
            except socket.timeout:continue
            with s:
                s.settimeout(8);data=b""
                try:
                    while len(data)<129:
                        b=s.recv(129-len(data))
                        if not b:break
                        data+=b
                    i=int.from_bytes(data[:4],"big")
                    assert len(data)==128 and 0<=i<8 and data[4:]==bytes([i])*124
                    s.sendall(bytes([i])*4096);s.shutdown(socket.SHUT_WR)
                    result.append(dict(i=i,exact=True))
                except Exception as e:result.append(dict(exact=False,error=repr(e)))
        short.close();return result
    print("H3246_READY",flush=True)
    with concurrent.futures.ThreadPoolExecutor(max_workers=4) as ex:
        jobs=[ex.submit(flow,i,s) for i,s in enumerate(listeners)];u=ex.submit(udp_echo);sh=ex.submit(short_exchange)
        result=dict(tcp=[f.result(timeout=290) for f in jobs],udp=u.result(timeout=205),short=sh.result(timeout=25),seconds=SECONDS,gate_monotonic_ns=int(start[0]*1e9))
    for l in listeners:l.close()
    udp.close();print(json.dumps(result),flush=True)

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
    sent,received=map(int,m.groups());assert SECONDS-5<=sent<=SECONDS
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
            p=subprocess.Popen(["sudo","-n","ip","netns","exec",origin_ns,sys.executable,"-u",str(Path(__file__).resolve()),"--origin",direction],stdout=f,stderr=subprocess.STDOUT)
            stop=threading.Event();samples=[];monitor=None;events=[];positions={name:(out/name).stat().st_size for name in ("android-root-client.log","linux-server.log")};start=time.monotonic()
            try:
                wait_for(lambda:"H3246_READY" in path.read_text(),10,"mixed origin no ready")
                pid=guest("cat",guest_dir+"/pid").strip();assert pid.isdecimal()
                server_pid=exact_server_pid(server.pid)
                def snap():
                    try:
                        row=dict(ns=time.monotonic_ns(),server_ticks=proc_stat(Path(f"/proc/{server_pid}/stat").read_text()),client_ticks=proc_stat(guest("cat",f"/proc/{pid}/stat")),host_cores=cpu_core(Path("/proc/stat").read_text()),guest_cores=cpu_core(guest("cat","/proc/stat")))
                        # Only low-rate read-only kernel counters every fifth CPU tick.
                        # These are not a sendmsg errno oracle and do not enable any product probe.
                        if len(samples)%5==0:
                            try:
                                row["android_kernel_raw_snapshot"]=guest("sh","-c","cat /proc/net/raw /proc/net/raw6 /proc/net/snmp; echo H3285_FDS; ls -l /proc/"+pid+"/fd; echo H3285_ROUTE; ip -4 route get 10.248.79.2")
                            except Exception as e:row["kernel_snapshot_error"]=repr(e)
                        samples.append(row)
                        for name in positions:
                            with (out/name).open("rb") as f:
                                f.seek(positions[name]);data=f.read();cut=data.rfind(b"\n")+1;positions[name]+=cut
                            for line in data[:cut].decode(errors="replace").splitlines():
                                if "H3285_" in line or "H3286_" in line:events.append(dict(role=name,at_ns=time.monotonic_ns(),line=line))
                    except Exception as e:samples.append({"error":repr(e)})
                pause_row={}
                def reverse_pause():
                    # PID was independently verified as the single real native
                    # server; use ONLY its fixture-owned namespace.
                    rule=["OUTPUT","-p","tcp","--sport","443","-m","comment","--comment","h3286-reverse-pause","-j","DROP"]
                    cmd=["sudo","-n","nsenter","-t",str(server_pid),"-n","--","iptables","-w"]
                    try:
                        subprocess.run(cmd+["-I",rule[0],"1"]+rule[1:],check=True,timeout=5)
                        pause_row["installed_ns"]=time.monotonic_ns()
                        try:
                            time.sleep(2)
                            pause_row["counters"]=subprocess.check_output(cmd+["-L","OUTPUT","-n","-v","-x"],text=True,timeout=5)
                        finally:
                            subprocess.run(cmd+["-D"]+rule,check=True,timeout=5)
                            pause_row["removed_ns"]=time.monotonic_ns()
                    except Exception as exc:pause_row["error"]=repr(exc)
                    finally:(d/"h3286-reverse-pause.json").write_text(json.dumps(pause_row))
                snap()
                def watch():
                    while not stop.wait(1):
                        snap()
                        if len(samples)==30 and os.environ.get("H3286_REVERSE_PAUSE")=="1":threading.Thread(target=reverse_pause,daemon=True).start()
                monitor=threading.Thread(target=watch,daemon=True);monitor.start()
                trace=adb("shell","am","instrument","-w","-r","-e","phase","h3246-mixed","-e","direction",direction,"-e","lease",lease,traffic_class,timeout=370)
                (d/"ordinary-app.log").write_text(trace)
                snap()
                obs=instrumentation_fields(trace);assert "INSTRUMENTATION_CODE: -1" in trace and obs.get("result")=="PASS" and obs["uid"]==net["uid"],trace[-2000:]
                assert p.wait(timeout=25)==0,path.read_text()[-2000:]
            finally:
                stop.set()
                if monitor:monitor.join(15)
                (d/"cpu.json").write_text(json.dumps(samples));(d/"h3285-health-events.json").write_text(json.dumps(events))
                if p.poll() is None:p.terminate();p.wait(timeout=10)
        app=json.loads(obs["h3246_mixed"]);peer=json.loads(path.read_text().splitlines()[-1]);assert app["lease"]==lease
        for event in events:event["t"]=(event["at_ns"]-peer["gate_monotonic_ns"])/1e9
        (d/"h3285-health-events.json").write_text(json.dumps(events))
        tcp_exact=len(app["tcp"])==len(peer["tcp"])==2 and all(a["bytes"]==b["bytes"]>0 and a["sha256"]==b["sha256"] and a["eof"] and b["eof"] for a,b in zip(app["tcp"],peer["tcp"]))
        tx,rx=(app["tcp"],peer["tcp"]) if direction=="up" else (peer["tcp"],app["tcp"])
        assert all(len(r["bins"])==SECONDS for r in rx)
        sent=app["udp"]["sent"];seen=set(peer["udp"]["seen"]);echo=set(peer["udp"]["sent"]);received=set(app["udp"]["seqs"])
        assert sent>=.95*SECONDS*PPS and received<=echo==seen<=set(range(sent)),(sent,len(received),len(seen))
        assert len(app["udp"]["rtt_ms"])==len(received)
        short={x["i"] for x in app["short"] if x.get("exact")} & {x["i"] for x in peer["short"] if x.get("exact")}
        valid=[x for x in samples if "server_ticks" in x];assert len(valid)>=3 and valid[-1]["ns"]>valid[0]["ns"],samples
        elapsed=(valid[-1]["ns"]-valid[0]["ns"])/1e9
        stats=dict(elapsed=elapsed,server_ticks=valid[-1]["server_ticks"]-valid[0]["server_ticks"],client_ticks=valid[-1]["client_ticks"]-valid[0]["client_ticks"],host_hz=os.sysconf("SC_CLK_TCK"),android_hz="typically100; raw ticks retained")
        # Real app source and server peer addresses prove the data path; formal window
        # throughput only uses receiver bins; full transfer may include drain tail.
        try: ping=ping_fields(app["ping"])
        except AssertionError: ping={"qualification":"UNQUALIFIED","raw":app["ping"]}
        row=dict(short_exact=len(short),direction=direction,seconds=SECONDS,tcp_exact=tcp_exact,tcp_mbps=sum(sum(x["bins"]) for x in rx)*8/SECONDS/1e6,tcp_total_bytes=sum(x["bytes"] for x in rx),tcp_formal_bytes=sum(sum(x["bins"]) for x in rx),udp_sent=sent,udp_origin_received=len(seen),udp_app_received=len(received),udp_uplink_loss=sent-len(seen),udp_downlink_loss=len(echo)-len(received),udp_echo_p99_ms=percent(app["udp"]["rtt_ms"],99),ping=ping,cpu=stats,app=app,origin=peer)
        (d/"receipt.json").write_text(json.dumps(row));allrows.append(row)
        print("H3246_MIXED",json.dumps({k:v for k,v in row.items() if k not in ("app","origin")}),flush=True)
    assert all(r["tcp_exact"] and r["short_exact"]==8 and "received" in r["ping"] for r in allrows), "mixed exact TCP/EOF, short transactions or actual ICMP qualification failed"
    return allrows
if __name__=="__main__":
    assert sys.argv[1]=="--origin" and sys.argv[2] in ("up","down")
    origin(sys.argv[2])
