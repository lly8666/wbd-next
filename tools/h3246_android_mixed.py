"""H3246 actual ordinary Android UID workload. No product changes or WAN cap."""
import concurrent.futures, hashlib, json, os, re, socket, struct, subprocess, sys, threading, time
from pathlib import Path
from statistics import median

HOST="198.19.79.2"; PEER="10.248.79.2"; SECONDS=20; PAYLOAD=192; PPS=50; BULK_N=8; SHORT_N=40; SHORT_PORT=16440

def origin(direction):
    gate=threading.Barrier(BULK_N+1)
    start=[0.]
    gate=threading.Barrier(BULK_N+1,action=lambda:start.__setitem__(0,time.monotonic()))
    listeners=[]
    for port in range(46000,46000+BULK_N):
        s=socket.socket();s.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1);s.bind((HOST,port));s.listen(1);s.settimeout(35);listeners.append(s)
    udp=socket.socket(socket.AF_INET,socket.SOCK_DGRAM);udp.bind((HOST,45942));udp.settimeout(30)
    short_listener=socket.socket();short_listener.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1);short_listener.bind((HOST,SHORT_PORT));short_listener.listen(128);short_listener.settimeout(.25)
    def flow(i,listener):
        sock,peer=listener.accept()
        with sock:
            assert peer[0]==PEER,peer
            sock.settimeout(45)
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
    def short_data(seq,n,salt):
        return struct.pack("!II",seq,0x32730000+salt)+bytes((seq+i*17+salt)%251 for i in range(8,n))
    def short_connection(sock,peer):
        with sock:
            seq=None;got=bytearray();ok=False;error=None
            try:
                assert peer[0]==PEER,peer;sock.settimeout(9)
                while True:
                    block=sock.recv(128)
                    if not block:break
                    got.extend(block);assert len(got)<=128
                assert len(got)==128
                seq=struct.unpack_from("!I",got)[0];assert 0<=seq<SHORT_N and got==short_data(seq,128,9)
                reply=short_data(seq,4096,37);sock.sendall(reply);sock.shutdown(socket.SHUT_WR);ok=True
            except Exception as e:error=repr(e)
            return dict(seq=seq,request_bytes=len(got),request_sha256=hashlib.sha256(got).hexdigest(),reply_sha256=hashlib.sha256(short_data(seq,4096,37)).hexdigest() if seq is not None and 0<=seq<SHORT_N else None,ok=ok,error=error)
    def shorts():
        deadline=time.monotonic()+40
        while not start[0] and time.monotonic()<deadline:time.sleep(.02)
        jobs=[]
        with concurrent.futures.ThreadPoolExecutor(max_workers=24) as ex:
            while time.monotonic()<start[0]+SECONDS+10:
                try:conn,peer=short_listener.accept()
                except socket.timeout:continue
                jobs.append(ex.submit(short_connection,conn,peer))
                if len(jobs)>=SHORT_N:break
            return [j.result(timeout=12) for j in jobs]
    print("H3246_READY",flush=True)
    with concurrent.futures.ThreadPoolExecutor(max_workers=BULK_N+2) as ex:
        jobs=[ex.submit(flow,i,s) for i,s in enumerate(listeners)];u=ex.submit(udp_echo);q=ex.submit(shorts)
        result=dict(tcp=[f.result(timeout=110) for f in jobs],udp=u.result(timeout=35),short=q.result(timeout=45),seconds=SECONDS)
    for l in listeners:l.close()
    udp.close();short_listener.close();print(json.dumps(result),flush=True)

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
    sent,received=map(int,m.groups());assert 18<=sent<=20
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
            stop=threading.Event();samples=[];monitor=None
            try:
                wait_for(lambda:"H3246_READY" in path.read_text(),10,"mixed origin no ready")
                pid=guest("cat",guest_dir+"/pid").strip();assert pid.isdecimal()
                server_pid=exact_server_pid(server.pid)
                def snap():
                    try:
                        row=dict(ns=time.monotonic_ns(),server_ticks=proc_stat(Path(f"/proc/{server_pid}/stat").read_text()),client_ticks=proc_stat(guest("cat",f"/proc/{pid}/stat")),host_cores=cpu_core(Path("/proc/stat").read_text()),guest_cores=cpu_core(guest("cat","/proc/stat")))
                        samples.append(row)
                    except Exception as e:samples.append({"error":repr(e)})
                snap()
                def watch():
                    while not stop.wait(1):snap()
                monitor=threading.Thread(target=watch,daemon=True);monitor.start()
                trace=adb("shell","am","instrument","-w","-r","-e","phase","h3246-mixed","-e","direction",direction,"-e","lease",lease,traffic_class,timeout=145)
                (d/"ordinary-app.log").write_text(trace)
                snap()
                obs=instrumentation_fields(trace);assert "INSTRUMENTATION_CODE: -1" in trace and obs.get("result")=="PASS" and obs["uid"]==net["uid"],trace[-2000:]
                assert p.wait(timeout=12)==0,path.read_text()[-2000:]
            finally:
                stop.set()
                if monitor:monitor.join(15)
                (d/"cpu.json").write_text(json.dumps(samples))
                if p.poll() is None:p.terminate();p.wait(timeout=10)
        app=json.loads(obs["h3246_mixed"]);peer=json.loads(path.read_text().splitlines()[-1]);assert app["lease"]==lease
        tcp_exact=len(app["tcp"])==len(peer["tcp"])==BULK_N and all(a["bytes"]==b["bytes"]>0 and a["sha256"]==b["sha256"] and a["eof"] and b["eof"] for a,b in zip(app["tcp"],peer["tcp"]))
        tx,rx=(app["tcp"],peer["tcp"]) if direction=="up" else (peer["tcp"],app["tcp"])
        assert all(len(r["bins"])==SECONDS for r in rx)
        sent=app["udp"]["sent"];seen=set(peer["udp"]["seen"]);echo=set(peer["udp"]["sent"]);received=set(app["udp"]["seqs"])
        assert sent>=.95*SECONDS*PPS and received<=echo==seen<=set(range(sent)),(sent,len(received),len(seen))
        assert len(app["udp"]["rtt_ms"])==len(received)
        valid=[x for x in samples if "server_ticks" in x];assert len(valid)>=3 and valid[-1]["ns"]>valid[0]["ns"],samples
        elapsed=(valid[-1]["ns"]-valid[0]["ns"])/1e9
        stats=dict(elapsed=elapsed,server_ticks=valid[-1]["server_ticks"]-valid[0]["server_ticks"],client_ticks=valid[-1]["client_ticks"]-valid[0]["client_ticks"],host_hz=os.sysconf("SC_CLK_TCK"),android_hz="typically100; raw ticks retained")
        # Real app source and server peer addresses prove the data path; formal window
        # throughput only uses receiver bins; full transfer may include drain tail.
        try: ping=ping_fields(app["ping"])
        except AssertionError: ping={"qualification":"UNQUALIFIED","raw":app["ping"]}
        short_rows=app["short"];origin_short={q["seq"]:q for q in peer["short"] if q["seq"] is not None}
        assert len(short_rows)==SHORT_N and {q["seq"] for q in short_rows}==set(range(SHORT_N))
        assert len(origin_short)==len([q for q in peer["short"] if q["seq"] is not None]),peer["short"]
        assert all(q["seq"] in origin_short and origin_short[q["seq"]]["ok"] and q["request_sha256"]==origin_short[q["seq"]]["request_sha256"] and q["expected_reply_sha256"]==origin_short[q["seq"]]["reply_sha256"] for q in short_rows if q["ok"]),short_rows
        lat=sorted(q["elapsed_ms"] for q in short_rows if q["ok"]);short_stats=dict(attempted=len(short_rows),origin_accepted=len(peer["short"]),origin_OK=sum(q["ok"] for q in peer["short"]),within2=sum(q["within_2"] for q in short_rows),within5=sum(q["within_5"] for q in short_rows),within8=sum(q["within_8"] for q in short_rows),exact_success=len(lat),p50=percent(lat,50),p95=percent(lat,95),p99=percent(lat,99),launch_late_p95=percent(sorted(q["launch_late_ms"] for q in short_rows),95),offer_qualified=sum(q["launch_late_ms"]<=500 for q in short_rows)>=38)
        row=dict(direction=direction,seconds=SECONDS,tcp_exact=tcp_exact,short=short_stats,tcp_mbps=sum(sum(x["bins"]) for x in rx)*8/SECONDS/1e6,tcp_total_bytes=sum(x["bytes"] for x in rx),tcp_formal_bytes=sum(sum(x["bins"]) for x in rx),udp_sent=sent,udp_origin_received=len(seen),udp_app_received=len(received),udp_uplink_loss=sent-len(seen),udp_downlink_loss=len(echo)-len(received),udp_echo_p99_ms=percent(app["udp"]["rtt_ms"],99),ping=ping,cpu=stats,app=app,origin=peer)
        (d/"receipt.json").write_text(json.dumps(row));allrows.append(row)
        print("H3246_MIXED",json.dumps({k:v for k,v in row.items() if k not in ("app","origin")}),flush=True)
    assert all(r["tcp_exact"] and "received" in r["ping"] and r["short"]["offer_qualified"] for r in allrows), "mixed exact TCP/EOF or actual ICMP qualification failed"
    return allrows
if __name__=="__main__":
    assert sys.argv[1]=="--origin" and sys.argv[2] in ("up","down")
    origin(sys.argv[2])
