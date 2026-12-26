#!/usr/bin/env python3
"""H3284 clean fixture-only native process memory study, no product knobs."""
import ctypes,json,os,socket,struct,subprocess,sys,threading,time
from pathlib import Path
from m0_winxdp_pressure_tcp import exchange
WIN,LIN="10.66.0.2","10.66.0.1"
PORT,UDP=46112,45901
SECONDS,STREAMS,UDP_BYTES,UDP_PPS=25,1,128,20

def emit(f,row):f.write(json.dumps(row,sort_keys=True)+"\n");f.flush()

def phase(path):return path.read_text().strip() or "transition"

def linux_sample(pid,phase_path,finish,out):
    proc=Path("/proc")/str(pid)
    identity=None
    def fields(path):
        rows={}
        for ln in path.read_text().splitlines():
            if ":" in ln:
                k,v=ln.split(":",1); words=v.split()
                if words and words[0].isdigit():rows[k]=int(words[0])
        return rows
    with out.open("w",encoding="utf-8") as f:
        while not finish.exists():
            row={"unix_s":time.time(),"monotonic_s":time.monotonic(),"phase":phase(phase_path),"pid":pid}
            try:
                sid=(proc/"stat").read_text().rsplit(")",1)[1].split()[19]
                if identity is None:identity=sid
                assert sid==identity,"server PID reused"
                sm=fields(proc/"smaps_rollup");st=fields(proc/"status")
                row.update(alive=True,start_ticks=sid,rollup_kib={k:sm.get(k) for k in
                   ("Rss","Pss","Pss_Anon","Pss_File","Pss_Shmem","Anonymous","Private_Clean","Private_Dirty","Swap","SwapPss")},
                   status_kib={k:st.get(k) for k in ("VmRSS","VmSize","RssAnon","RssFile","RssShmem","VmData","VmSwap","Threads")})
                assert all(sm.get(k) is not None for k in ("Rss","Pss","Anonymous","Private_Dirty"))
            except (FileNotFoundError,ProcessLookupError):row["alive"]=False
            host=fields(Path("/proc/meminfo"))
            row["guest_system_kib"]={k:host.get(k) for k in ("MemAvailable","MemFree","Committed_AS","Slab","SReclaimable","SUnreclaim","KernelStack","AnonPages","Mapped","Cached")}
            emit(f,row);time.sleep(1)

def windows_sample(p,phase_path,stop,out):
    from ctypes import wintypes
    from m0_wl_native_resource_sampler import _Memory
    class Perf(ctypes.Structure):
        _fields_=[("cb",wintypes.DWORD)]+[(x,ctypes.c_size_t) for x in
          ("CommitTotal","CommitLimit","CommitPeak","PhysicalTotal","PhysicalAvailable","SystemCache","KernelTotal","KernelPaged","KernelNonpaged","PageSize")]+[(x,wintypes.DWORD) for x in ("HandleCount","ProcessCount","ThreadCount")]
    ps=ctypes.WinDLL("psapi",use_last_error=True)
    mem=ps.GetProcessMemoryInfo;mem.argtypes=[ctypes.c_void_p,ctypes.POINTER(_Memory),wintypes.DWORD];mem.restype=wintypes.BOOL
    perf=ps.GetPerformanceInfo;perf.argtypes=[ctypes.POINTER(Perf),wintypes.DWORD];perf.restype=wintypes.BOOL
    handle=ctypes.c_void_p(int(p._handle))
    with out.open("w",encoding="utf-8") as f:
        while not stop.is_set():
            row={"unix_s":time.time(),"monotonic_s":time.monotonic(),"phase":phase(phase_path),"pid":p.pid,"alive":p.poll() is None}
            if row["alive"]:
                m=_Memory();m.cb=ctypes.sizeof(m)
                if mem(handle,ctypes.byref(m),m.cb):
                    row.update(private_bytes=int(m.private_bytes),working_set_bytes=int(m.working_set),process_commit_bytes=int(m.pagefile),peak_working_set_bytes=int(m.peak_working_set),process_quota_paged_pool=int(m.quota_paged_pool),process_quota_nonpaged_pool=int(m.quota_nonpaged_pool))
                else:row["process_read_error"]=ctypes.get_last_error()
            q=Perf();q.cb=ctypes.sizeof(q)
            assert perf(ctypes.byref(q),q.cb),"GetPerformanceInfo failed"
            row["host_system_bytes"]={k:int(getattr(q,k))*int(q.PageSize) for k in ("CommitTotal","CommitLimit","CommitPeak","PhysicalTotal","PhysicalAvailable","SystemCache","KernelTotal","KernelPaged","KernelNonpaged")}
            emit(f,row);stop.wait(1)

def bounded_socket_peer(side,port,total,token,gate,ready,done):
    import hashlib
    local,remote=(WIN,LIN) if side=="windows" else (LIN,WIN)
    block=hashlib.sha256(token.encode()).digest()*2048
    udp=socket.socket(socket.AF_INET,socket.SOCK_DGRAM);udp.bind((local,45901));udp.settimeout(.05)
    udp_rows={"sent":0,"received":0,"bad":0};errors=[];stopped=threading.Event()
    def udp_peer():
        prefix=token.encode()
        try:
            if side=="linux":
                while not stopped.is_set():
                    try:d,p=udp.recvfrom(2048)
                    except socket.timeout:continue
                    if p!=(remote,45901) or len(d)!=128 or not d.startswith(prefix):udp_rows["bad"]+=1;continue
                    udp_rows["received"]+=1;udp.sendto(d,p);udp_rows["sent"]+=1
            else:
                start=time.monotonic();seq=0;seen=set();sent={}
                while not stopped.is_set():
                    now=time.monotonic()
                    if now>=start+seq/20:
                        d=prefix+struct.pack("!I",seq)+bytes([seq&255])*(128-len(prefix)-4)
                        if udp.sendto(d,(remote,45901))==len(d):sent[seq]=d;udp_rows["sent"]+=1
                        seq+=1
                    try:d,p=udp.recvfrom(2048)
                    except socket.timeout:continue
                    if p!=(remote,45901) or len(d)!=128 or not d.startswith(prefix):udp_rows["bad"]+=1;continue
                    i=struct.unpack_from("!I",d,len(prefix))[0]
                    if sent.get(i)!=d or i in seen:udp_rows["bad"]+=1;continue
                    seen.add(i);udp_rows["received"]+=1
        except Exception as e:errors.append(repr(e))
    t=None
    try:
        if side=="linux":
            with socket.socket() as listener:
                listener.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)
                listener.bind((local,port));listener.listen(1);listener.settimeout(30);ready.touch()
                sock,peer=listener.accept()
                assert peer[0] in (WIN,LIN),peer # Rust origin socket may use server address
                with sock:
                    sock.settimeout(30);t=threading.Thread(target=udp_peer);t.start()
                    h=hashlib.sha256();n=0;start=time.monotonic()
                    while True:
                        d=sock.recv(65536)
                        if not d:break
                        n+=len(d);assert n<=total;h.update(d)
                    assert n==total,(n,total)
                    receipt={"bytes":n,"sha256":h.hexdigest(),"eof":True}
                    sock.sendall(json.dumps(receipt).encode()+b"\n");sock.shutdown(socket.SHUT_WR)
                    done.touch()
                    return receipt|{"elapsed_s":time.monotonic()-start,"udp":udp_rows}
        else:
            with socket.socket() as sock:
                sock.settimeout(30);sock.bind((local,0));sock.connect((remote,port))
                until=time.monotonic()+20
                while not gate.exists():assert time.monotonic()<until;time.sleep(.05)
                t=threading.Thread(target=udp_peer);t.start()
                h=hashlib.sha256();n=0;start=time.monotonic()
                while n<total:
                    due=start+n*8/20_000_000
                    if due>time.monotonic():time.sleep(due-time.monotonic())
                    data=block[:min(len(block),total-n)];sock.sendall(data);h.update(data);n+=len(data)
                sock.shutdown(socket.SHUT_WR)
                chunks=[];length=0
                while True:
                    d=sock.recv(2048)
                    if not d:break
                    length+=len(d);assert length<=2048;chunks.append(d)
                ack=json.loads(b"".join(chunks));assert ack=={"bytes":n,"sha256":h.hexdigest(),"eof":True},ack
                return ack|{"elapsed_s":time.monotonic()-start,"udp":udp_rows}
    finally:
        stopped.set()
        if t:t.join(2)
        udp.close();assert not errors and not udp_rows["bad"],(errors,udp_rows)

def json_tail(p):
    return json.loads(next(ln for ln in reversed(p.read_text().splitlines()) if ln.startswith("{")))

class MemoryRun:
    def __init__(self,root,out,server_cmd,unix,w,s):
        self.root,self.out,self.server_cmd,self.unix,self.w,self.s=root,out,server_cmd,unix,w,s
        self.helper=root/"tools"/"m0_h3284_win_memory.py"
        self.pid=int((out/"linux-server.pid").read_text())
        self.phase_path=out/"h3284-memory-phase.txt";self.phase_path.write_text("baseline_idle")
        self.finish=out/"h3284-memory-finish.flag";assert not self.finish.exists()
        self.stop=threading.Event()
        self.wpath=out/"h3284-memory-win.jsonl";self.lpath=out/"h3284-memory-linux.jsonl"
        self.err=(out/"h3284-memory-linux-monitor.log").open("w")
        self.lmon=subprocess.Popen(server_cmd("python3","-u",unix(self.helper),"linux_sample",str(self.pid),unix(self.phase_path),unix(self.finish),unix(self.lpath)),stdout=self.err,stderr=subprocess.STDOUT)
        self.wmon=threading.Thread(target=windows_sample,args=(w,self.phase_path,self.stop,self.wpath),daemon=True);self.wmon.start()
        self.rounds=[]
    def idle(self,name,seconds,live=True):
        self.phase_path.write_text(name);end=time.monotonic()+seconds
        while time.monotonic()<end:
            if live:assert self.w.poll() is None and self.s.poll() is None,"native process exited before idle"
            assert self.lmon.poll() is None and self.wmon.is_alive(),"native memory sampler stopped"
            time.sleep(min(1,max(0,end-time.monotonic())))
    def transfer(self,i,total):
        import secrets
        port=45920+i
        stem=self.out/("h3284-memory-round-"+str(i))
        gate=stem.with_suffix(".gate");ready=stem.with_suffix(".ready");done=stem.with_suffix(".done")
        token=secrets.token_hex(12);lp=stem.with_suffix(".linux.log");wp=stem.with_suffix(".win.log")
        with lp.open("w") as lf,wp.open("w") as wf:
            l=subprocess.Popen(self.server_cmd("python3","-u",self.unix(self.helper),"bounded","linux",str(port),str(total),token,*[self.unix(x) for x in (gate,ready,done)]),stdout=lf,stderr=subprocess.STDOUT)
            p=None
            try:
                until=time.monotonic()+20
                while not ready.exists():
                    assert l.poll() is None and time.monotonic()<until,lp.read_text(errors="replace")[-1000:];time.sleep(.1)
                p=subprocess.Popen([sys.executable,"-u",str(self.helper),"bounded","windows",str(port),str(total),token,*[str(x) for x in (gate,ready,done)]],stdout=wf,stderr=subprocess.STDOUT)
                self.phase_path.write_text("load_"+str(i) if i else "preflight");gate.touch()
                assert p.wait(timeout=120)==0,wp.read_text(errors="replace")[-1600:]
                assert l.wait(timeout=15)==0,lp.read_text(errors="replace")[-1600:]
            finally:
                for child in (p,l):
                    if child is not None and child.poll() is None:child.kill();child.wait(timeout=4)
        a,b=json_tail(wp),json_tail(lp)
        assert a["bytes"]==b["bytes"]==total and a["sha256"]==b["sha256"] and a["eof"] and b["eof"]
        assert a["udp"]["received"]<=a["udp"]["sent"] and a["udp"]["received"]>0 and b["udp"]["received"]>0
        assert a["udp"]["bad"]==b["udp"]["bad"]==0
        return {"round":i,"windows":a,"linux":b,"tcp_hash_eof_pass":True,"unique_bytes":total,
                "effective_mbps":total*8/a["elapsed_s"]/1e6}
    def run(self):
        # Native regular functional TCP/UDP already passed upstream; this
        # extra bounded 1MiB preflight checks the exact new paced entry.
        preflight=self.transfer(0,1024*1024)
        (self.out/"h3284-memory-preflight.json").write_text(json.dumps(preflight,indent=2))
        print("H3284_FIXED_PACED_PREFLIGHT_PASS",flush=True)
        self.idle("baseline_idle",30)
        for i in (1,2,3):
            row=self.transfer(i,64*1024*1024);self.rounds.append(row)
            (self.out/"h3284-memory-rounds.json").write_text(json.dumps(self.rounds,indent=2))
            print("H3284_MEMORY_ROUND_PRECHECK_PASS round="+str(i)+" actual_mbps="+str(row["effective_mbps"]),flush=True)
            self.idle("idle_"+str(i),120 if i==3 else 30)
        self.phase_path.write_text("stop_transition")
        return {"rounds_completed":len(self.rounds),"client_pid":self.w.pid,"server_pid":self.pid,"same_process":True,"tcp_hash_eof_pass":True,"direction":"up","app_paced_mbps":20,"preflight":preflight}
    def finish_after_stop(self):
        assert self.w.poll() is not None and self.s.poll() is not None
        try:self.idle("post_stop",30,live=False)
        finally:self.close()
        rows_w=[json.loads(x) for x in self.wpath.read_text().splitlines()]
        rows_l=[json.loads(x) for x in self.lpath.read_text().splitlines()]
        for rows,n,pid in ((rows_w,"windows",self.w.pid),(rows_l,"linux",self.pid)):
            assert all(x["pid"]==pid for x in rows)
            for key,secs in (("baseline_idle",30),("load_1",25),("idle_1",30),("load_2",25),("idle_2",30),("load_3",25),("idle_3",120)):
                rr=[x for x in rows if x["phase"]==key and x["alive"]]
                assert len(rr)>=secs*.85,(n,key,len(rr))
                assert all(("private_bytes" if n=="windows" else "rollup_kib") in x for x in rr)
            assert sum(x["phase"]=="post_stop" and not x["alive"] for x in rows)>=24
        return {"post_stop_samples_pass":True,"windows_rows":len(rows_w),"linux_rows":len(rows_l)}
    def close(self):
        self.finish.touch();self.stop.set();self.wmon.join(3)
        if self.lmon.poll() is None:
            try:self.lmon.wait(timeout=5)
            except subprocess.TimeoutExpired:self.lmon.kill();self.lmon.wait(timeout=3)
        self.err.close()

if __name__=="__main__":
    if sys.argv[1]=="linux_sample":
        linux_sample(int(sys.argv[2]),*[Path(p) for p in sys.argv[3:]])

    elif sys.argv[1]=="bounded":
        side,port,total,token,gate,ready,done=sys.argv[2:]
        print(json.dumps(bounded_socket_peer(side,int(port),int(total),token,Path(gate),Path(ready),Path(done))),flush=True)
