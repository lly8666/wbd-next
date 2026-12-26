#!/usr/bin/env python3
"""H3283 fixture-only native process memory study, no product knobs."""
import ctypes,json,os,socket,struct,subprocess,sys,threading,time
from pathlib import Path
from m0_winxdp_pressure_tcp import exchange
WIN,LIN="10.66.0.2","10.66.0.1"
PORT,UDP=46112,45901
SECONDS,STREAMS,UDP_BYTES,UDP_PPS=40,4,192,250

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
            except FileNotFoundError:row["alive"]=False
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

def json_tail(p):
    return json.loads(next(ln for ln in reversed(p.read_text().splitlines()) if ln.startswith("{")))

class MemoryRun:
    def __init__(self,root,out,server_cmd,unix,w,s):
        self.root,self.out,self.server_cmd,self.unix,self.w,self.s=root,out,server_cmd,unix,w,s
        self.helper=root/"tools"/"m0_h3283_win_memory.py"
        self.pid=int((out/"linux-server.pid").read_text())
        self.phase_path=out/"h3283-memory-phase.txt";self.phase_path.write_text("baseline_idle")
        self.finish=out/"h3283-memory-finish.flag";assert not self.finish.exists()
        self.stop=threading.Event()
        self.wpath=out/"h3283-memory-win.jsonl";self.lpath=out/"h3283-memory-linux.jsonl"
        self.err=(out/"h3283-memory-linux-monitor.log").open("w")
        self.lmon=subprocess.Popen(server_cmd("python3","-u",unix(self.helper),"linux_sample",str(self.pid),unix(self.phase_path),unix(self.finish),unix(self.lpath)),stdout=self.err,stderr=subprocess.STDOUT)
        self.wmon=threading.Thread(target=windows_sample,args=(w,self.phase_path,self.stop,self.wpath),daemon=True);self.wmon.start()
        self.rounds=[]
    def idle(self,name,seconds,live=True):
        self.phase_path.write_text(name);end=time.monotonic()+seconds
        while time.monotonic()<end:
            if live:assert self.w.poll() is None and self.s.poll() is None,"native process exited before idle"
            assert self.lmon.poll() is None and self.wmon.is_alive(),"native memory sampler stopped"
            time.sleep(min(1,max(0,end-time.monotonic())))
    def run(self):
        import secrets
        script=self.root/"tools"/"m0_h2955_wl_mixed.py"
        scenario="weak-up" # exact existing four-flow 40s unlimited fixture; direction separately down
        self.idle("baseline_idle",30)
        for i in (1,2,3):
            self.phase_path.write_text("setup_"+str(i))
            stem=self.out/("h3283-memory-round-"+str(i))
            gate=stem.with_suffix(".gate");token="H3283-"+secrets.token_hex(10)
            lp=stem.with_suffix(".linux.log");wp=stem.with_suffix(".win.log")
            def observe(path,marker,proc,seconds):
                until=time.monotonic()+seconds
                while marker not in path.read_text(errors="replace"):
                    assert proc.poll() is None and time.monotonic()<until,(marker,path.read_text(errors="replace")[-1600:])
                    time.sleep(.1)
            with lp.open("w") as lf,wp.open("w") as wf:
                l=subprocess.Popen(self.server_cmd("python3","-u",self.unix(script),"linux","down",LIN,WIN,self.unix(gate),token,scenario),stdout=lf,stderr=subprocess.STDOUT)
                p=None
                try:
                    observe(lp,"H2947_SERVER_LISTEN",l,30)
                    p=subprocess.Popen([sys.executable,"-u",str(script),"windows","down",WIN,LIN,str(gate),token,scenario],stdout=wf,stderr=subprocess.STDOUT)
                    observe(lp,"H2947_LOAD_READY",l,90);observe(wp,"H2947_LOAD_READY",p,90)
                    self.phase_path.write_text("load_"+str(i));gate.write_text(token)
                    until=time.monotonic()+SECONDS
                    while time.monotonic()<until:
                        assert self.w.poll() is None and self.s.poll() is None
                        time.sleep(min(.2,max(0,until-time.monotonic())))
                    self.phase_path.write_text("drain_"+str(i))
                    assert p.wait(timeout=190)==0,wp.read_text(errors="replace")[-1800:]
                    assert l.wait(timeout=30)==0,lp.read_text(errors="replace")[-1800:]
                finally:
                    for child in (p,l):
                        if child is not None and child.poll() is None:child.kill();child.wait(timeout=4)
            a,b=json_tail(wp),json_tail(lp)
            assert len(a["tcp"]["flows"])==len(b["tcp"]["flows"])==4
            for x,y in zip(a["tcp"]["flows"],b["tcp"]["flows"]):
                assert x["flow_id"]==y["flow_id"] and not x["errors"] and not y["errors"] and x["rx_end"]==y["rx_end"]=="eof",(x,y)
                assert y["sent"]==x["received"]>0 and y["tx_sha256"]==x["rx_sha256"],(x,y)
            assert b["udp"]["sent"]>=.9*2_000_000*SECONDS/(8*192),b["udp"]
            assert a["udp"]["received"]<=b["udp"]["sent"] and not a["udp"]["bad"] and not a["udp"]["outside"],a["udp"]
            row={"round":i,"windows":a,"linux":b,"tcp_hash_eof_pass":True,
                 "down_mbps":sum(a["tcp"]["rx_bytes_per_second"])*8/SECONDS/1e6}
            self.rounds.append(row);(self.out/"h3283-memory-rounds.json").write_text(json.dumps(self.rounds,indent=2))
            print("H3283_MEMORY_ROUND_PRECHECK_PASS round="+str(i)+" down_mbps="+str(row["down_mbps"]),flush=True)
            self.idle("idle_"+str(i),120 if i==3 else 60)
        self.phase_path.write_text("stop_transition")
        return {"rounds_completed":len(self.rounds),"client_pid":self.w.pid,"server_pid":self.pid,"same_process":True,"tcp_hash_eof_pass":True,"direction":"down","original_fixture":"m0_h2955_wl_mixed.py weak-up four-flow single-direction"}
    def finish_after_stop(self):
        assert self.w.poll() is not None and self.s.poll() is not None
        try:self.idle("post_stop",30,live=False)
        finally:self.close()
        rows_w=[json.loads(x) for x in self.wpath.read_text().splitlines()]
        rows_l=[json.loads(x) for x in self.lpath.read_text().splitlines()]
        for rows,n,pid in ((rows_w,"windows",self.w.pid),(rows_l,"linux",self.pid)):
            assert all(x["pid"]==pid for x in rows)
            for key,secs in (("baseline_idle",30),("load_1",40),("idle_1",60),("load_2",40),("idle_2",60),("load_3",40),("idle_3",120)):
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
