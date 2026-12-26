#!/usr/bin/env python3
"""H3285 true two-OS continuous native tunnel workload (fixture only)."""
import concurrent.futures as cf, hashlib, json, os, re, socket, struct, subprocess as sp, sys, threading, time
from pathlib import Path
WIN,LIN="10.66.0.2","10.66.0.1"
SECONDS=110
PORT=45920
UDP=45901
PPS=20
FLOWS=4
UP_FLOWS=int(os.environ.get('H3285_WIN_UP_FLOWS','3'))

def write(p,x):p.write_text(json.dumps(x,indent=2)+"\n")
def until(t):
    while time.monotonic()<t:time.sleep(max(0,min(.03,t-time.monotonic())))
def wait_file(p,t=30):
    deadline=time.monotonic()+t
    while not p.exists():
        assert time.monotonic()<deadline,p
        time.sleep(.03)
def percentile(x,q):
    return sorted(x)[min(len(x)-1,int(q*(len(x)-1)))] if x else None
def recv_eof(s,n):
    b=bytearray()
    while len(b)<=n:
        d=s.recv(n+1-len(b))
        if not d:return bytes(b),True
        b+=d
    return bytes(b),False
def tcp(s,send,start,i):
    sha=hashlib.sha256();n=0;bins=[0]*(SECONDS+1);block=hashlib.shake_256(("h3285:"+str(i)).encode()).digest(65536)
    s.settimeout(65)
    try:
        if send:
            while time.monotonic()<start+SECONDS:
                s.sendall(block);sha.update(block);n+=len(block);bins[max(0,min(SECONDS,int(time.monotonic()-start)))]+=len(block)
            s.shutdown(socket.SHUT_WR);assert s.recv(1)==b""
        else:
            while True:
               b=s.recv(65536)
               if not b:break
               sha.update(b);n+=len(b);bins[max(0,min(SECONDS,int(time.monotonic()-start)))]+=len(b)
            s.shutdown(socket.SHUT_WR)
        return dict(bytes=n,sha256=sha.hexdigest(),bins=bins,eof=True)
    except Exception as e:return dict(bytes=n,sha256=sha.hexdigest(),bins=bins,eof=False,error=repr(e))
    finally:s.close()
def peer(side,gate,ready,connected,up_flows):
    win=side=="windows"; local,remote=(WIN,LIN) if win else (LIN,WIN)
    ud=socket.socket(socket.AF_INET,socket.SOCK_DGRAM);ud.bind((local,UDP));ud.settimeout(.1)
    def listener(p):
        s=socket.socket();s.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1);s.bind((local,p));s.listen(32);s.settimeout(30);return s
    def conn(p):
        s=socket.socket();s.settimeout(25);s.bind((local,0));s.connect((remote,p));return s
    if win:
        wait_file(ready);socks=[conn(PORT+i) for i in range(FLOWS)];connected.touch()
    else:
        ls=[listener(PORT+i) for i in range(FLOWS)];short_l=listener(PORT+FLOWS);ready.touch()
        socks=[s.accept()[0] for s in ls]
        for s in ls:s.close()
    wait_file(gate);start=time.monotonic()
    def udp():
        seen=set();rtts=[];sent=0;bad=0;end=start+SECONDS+5
        rx_bins=[0]*(SECONDS+6)
        def rx():
            nonlocal bad
            while time.monotonic()<end:
                try:b,a=ud.recvfrom(2048)
                except socket.timeout:continue
                if a!=(remote,UDP) or len(b)!=128:bad+=1;continue
                seq,stamp=struct.unpack_from("!IQ",b)
                if seq>=SECONDS*PPS or b[12:]!=bytes([seq&255])*116:bad+=1;continue
                if seq in seen:continue
                seen.add(seq);rx_bins[min(SECONDS+5,max(0,int(time.monotonic()-start)))]+=1
                if win:rtts.append((time.monotonic_ns()-stamp)/1e6)
                else:ud.sendto(b,a)
        t=threading.Thread(target=rx);t.start()
        if win:
            for i in range(SECONDS*PPS):
                until(start+i/PPS)
                if time.monotonic()>=start+SECONDS:break
                d=struct.pack("!IQ",i,time.monotonic_ns())+bytes([i&255])*116
                sent+=int(ud.sendto(d,(remote,UDP))==len(d))
        t.join();ud.close()
        return dict(sent=sent if win else len(seen),seen=sorted(seen),bad=bad,rx_bins=rx_bins,p99=percentile(rtts,.99))
    def short():
        count=22
        def data(i):return struct.pack("!I",i)+hashlib.shake_256(("short:"+str(i)).encode()).digest(124)
        def response(b):return hashlib.shake_256(b+b"reply").digest(4096)
        def call(i):
            until(start+1+i*5);t=time.monotonic()
            try:
                with conn(PORT+FLOWS) as s:
                    s.settimeout(8);b=data(i);s.sendall(b);s.shutdown(socket.SHUT_WR);got,eof=recv_eof(s,4096)
                    return dict(i=i,exact=eof and got==response(b),elapsed_s=time.monotonic()-t)
            except Exception as e:return dict(i=i,exact=False,error=repr(e),elapsed_s=time.monotonic()-t)
        def handle(s):
            try:
                with s:
                    s.settimeout(8);b,eof=recv_eof(s,128);i=struct.unpack_from("!I",b)[0]
                    assert 0<=i<count and eof and b==data(i);s.sendall(response(b));s.shutdown(socket.SHUT_WR)
                    return dict(i=i,exact=True)
            except Exception as e:return dict(exact=False,error=repr(e))
        with cf.ThreadPoolExecutor(max_workers=8) as ex:
            if win:
                fs=[]
                for i in range(count):
                    until(start+1+i*5);fs.append(ex.submit(call,i))
            else:
                fs=[];short_l.settimeout(.3)
                while time.monotonic()<start+SECONDS+10 and len(fs)<count:
                    try:s,_=short_l.accept()
                    except socket.timeout:continue
                    fs.append(ex.submit(handle,s))
                short_l.close()
            return [f.result() for f in fs]
    with cf.ThreadPoolExecutor(max_workers=FLOWS+2) as ex:
        u=ex.submit(udp);sh=ex.submit(short)
        ts=[ex.submit(tcp,s,(i<up_flows)==win,start,i) for i,s in enumerate(socks)]
        result=dict(start_epoch=time.time()-(time.monotonic()-start),seconds=SECONDS,tcp=[f.result() for f in ts],udp=u.result(),short=sh.result())
    print(json.dumps(result),flush=True)
def linux_sample(pid,finish,out):
    with out.open("w",encoding="utf-8") as f:
        while not finish.exists():
            try:
                p=Path("/proc")/str(pid)
                stat=(p/"stat").read_text().rsplit(")",1)[1].split()
                row=dict(epoch=time.time(),pid=pid,start=stat[19],ticks=int(stat[11])+int(stat[12]),host=Path("/proc/stat").read_text().split("intr")[0],
                         threads={x.name:(x/"stat").read_text() for x in (p/"task").glob("[0-9]*") if (x/"stat").exists()})
            except OSError as e:row=dict(epoch=time.time(),error=repr(e))
            f.write(json.dumps(row)+"\n");f.flush();time.sleep(1)
def read_tail(path):return json.loads(path.read_text().splitlines()[-1])
def windows_host(stop,path):
    import ctypes
    class Cpu(ctypes.Structure):
        _fields_=[("idle",ctypes.c_int64),("kernel",ctypes.c_int64),("user",ctypes.c_int64),("dpc",ctypes.c_int64),("interrupt",ctypes.c_int64),("count",ctypes.c_uint32)]
    query=ctypes.WinDLL("ntdll").NtQuerySystemInformation
    query.argtypes=[ctypes.c_uint32,ctypes.c_void_p,ctypes.c_uint32,ctypes.POINTER(ctypes.c_uint32)];query.restype=ctypes.c_long
    a=(Cpu*(os.cpu_count() or 1))();used=ctypes.c_uint32()
    with path.open("w",encoding="utf-8") as f:
        while not stop.is_set():
            status=query(8,a,ctypes.sizeof(a),ctypes.byref(used))
            row=dict(epoch=time.time(),status=int(status),cpu_count=os.cpu_count())
            if status==0:
                n=used.value//ctypes.sizeof(Cpu)
                row["cores"]=[dict(idle=x.idle,kernel=x.kernel,user=x.user,dpc=x.dpc,interrupt=x.interrupt,count=x.count) for x in a[:min(len(a),n)]]
            f.write(json.dumps(row)+"\n");f.flush();stop.wait(1)
def run(root,out,server_cmd,unix,w,s):
    script=root/"tools"/"h3285_win_health.py"
    gate,ready,connected,finish=[out/("h3285-"+n+".flag") for n in ("gate","ready","connected","finish")]
    lp,wp=[out/("h3285-"+n+".log") for n in ("linux","win")]
    pid=int((out/"linux-server.pid").read_text())
    lmon=sp.Popen(server_cmd("python3","-u",unix(script),"sample",str(pid),unix(finish),unix(out/"h3285-linux-cpu.jsonl")))
    from m0_wl_native_resource_sampler import sample_windows_original_process
    stop=threading.Event()
    wm=threading.Thread(target=sample_windows_original_process,args=(w,out/"h3285-win-cpu.jsonl",stop),daemon=True);wm.start()
    host=threading.Thread(target=windows_host,args=(stop,out/"h3285-win-host-cpu.jsonl"),daemon=True);host.start()
    shape=os.environ.get("H3285_WIN_SHAPE","clean")
    def netem(action):
        p=sp.run(["wsl.exe","-d","Ubuntu","-u","root","--","python3",unix(root/"tools"/"m0_wl_netem.py"),action,unix(out),"h3217-up50-ge20"],capture_output=True,text=True,timeout=35)
        (out/("h3285-netem-"+action+".txt")).write_text(p.stdout+p.stderr)
        assert p.returncode==0,p.stderr
    l=p=ping=None
    try:
        if shape=="weak":netem("arm")
        with lp.open("w") as lf,wp.open("w") as wf,(out/"h3285-ping.log").open("w") as pf:
            l=sp.Popen(server_cmd("python3","-u",unix(script),"peer","linux",*[unix(x) for x in (gate,ready,connected)],str(UP_FLOWS)),stdout=lf,stderr=sp.STDOUT)
            wait_file(ready);p=sp.Popen([sys.executable,"-u",str(script),"peer","windows",*[str(x) for x in (gate,ready,connected)],str(UP_FLOWS)],stdout=wf,stderr=sp.STDOUT)
            wait_file(connected);gate.touch()
            ping=sp.Popen(["ping.exe","-n","110","-w","1000",LIN],stdout=pf,stderr=sp.STDOUT)
            # Sample growing owner logs without touching sockets or debug knobs.
            start=time.monotonic();events=[]
            pause_done=False
            positions={name:(out/(name+".log")).stat().st_size for name in ("client","server")}
            while p.poll() is None or l.poll() is None:
                assert w.poll() is None and s.poll() is None,"native owner exited during sustained workload"
                assert time.monotonic()-start<270,"bounded data drain timeout"
                for name in positions:
                    with (out/(name+".log")).open("rb") as f:
                        f.seek(positions[name]);data=f.read();cut=data.rfind(b"\n")+1;positions[name]+=cut
                    for line in data[:cut].decode(errors="replace").splitlines():
                        if "H3285_" in line:events.append(dict(role=name,t=time.monotonic()-start,line=line))
                if os.environ.get("H3286_WIN_PAUSE")=="1" and not pause_done and time.monotonic()-start>=30:
                    pause_done=True
                    rule="OUTPUT -p tcp --sport 443 -m comment --comment h3286-reverse-pause -j DROP"
                    before=time.monotonic()
                    shell="set -eu; iptables -w -I "+rule+"; trap 'iptables -w -D "+rule+"' EXIT; sleep 2; iptables -w -L OUTPUT -n -v -x"
                    drop=sp.run(server_cmd("sh","-c",shell),capture_output=True,text=True,timeout=30)
                    rows=[x for x in drop.stdout.splitlines() if "h3286-reverse-pause" in x]
                    dropped=sum(int(x.split()[0]) for x in rows if x.split()[0].isdigit())
                    write(out/"h3286-reverse-pause.json",dict(start=before-start,end=time.monotonic()-start,dropped=dropped,stdout=drop.stdout,stderr=drop.stderr,exit=drop.returncode))
                    assert drop.returncode==0 and dropped>0,"reverse pause did not drop actual traffic"
                time.sleep(.5)
            write(out/"h3285-health-events.json",events)
            assert p.returncode==l.returncode==0,(p.returncode,l.returncode)
            ping.wait(timeout=130)
        if shape=="weak":netem("snapshot")
        a,b=read_tail(wp),read_tail(lp)
        exact=[x["bytes"]==y["bytes"]>0 and x["sha256"]==y["sha256"] and x["eof"] and y["eof"] for x,y in zip(a["tcp"],b["tcp"])]
        short={x["i"] for x in a["short"] if x.get("exact")} & {x["i"] for x in b["short"] if x.get("exact")}
        udp=a["udp"];r=dict(seconds=SECONDS,shape=shape,tcp_exact=exact,short_exact=len(short),short_by_2=sum(x.get("exact") and x["elapsed_s"]<=2 and x["i"] in short for x in a["short"]),short_by_5=sum(x.get("exact") and x["elapsed_s"]<=5 and x["i"] in short for x in a["short"]),
            udp_offered=udp["sent"],udp_echo=len(udp["seen"]),udp_origin=len(b["udp"]["seen"]),udp_p99_ms=udp["p99"],client_pid=w.pid,server_pid=pid,
            up_mbps=sum(sum(x["bins"][:SECONDS]) for x in b["tcp"][:UP_FLOWS])*8/SECONDS/1e6,down_mbps=sum(sum(x["bins"][:SECONDS]) for x in a["tcp"][UP_FLOWS:])*8/SECONDS/1e6)
        raw=(out/"h3285-ping.log").read_text(errors="replace")
        m=re.search(r"Sent\s*=\s*(\d+),\s*Received\s*=\s*(\d+)",raw,re.I)
        vals=[float(x) for x in re.findall(r"time[=<](\d+)ms",raw,re.I)]
        r["ping"]={"sent":int(m[1]) if m else None,"received":int(m[2]) if m else None,"sample_count":len(vals),"p99_ms_upper_bound_for_lt1":percentile(vals,.99)}
        write(out/"h3285-receipt.json",r)
        if os.environ.get("H3286_WIN_PAUSE")=="1":assert pause_done
        assert m and int(m[1])>=105 and int(m[2])>0 and len(exact)==FLOWS and all(exact) and len(short)==22 and udp["sent"]>=.95*SECONDS*PPS and set(udp["seen"])<=set(b["udp"]["seen"]) and len(udp["seen"])>0 and not (udp["bad"] or b["udp"]["bad"]),(r,a["short"],b["short"])
        return r
    finally:
        for child in (l,p,ping):
            if child is not None and child.poll() is None:child.terminate();child.wait(timeout=5)
        try:
            if shape=="weak":netem("cleanup")
        finally:
            finish.touch();stop.set();wm.join(5);host.join(5)
            try:lmon.wait(timeout=10)
            except sp.TimeoutExpired:lmon.kill();lmon.wait()
if __name__=="__main__":
    if sys.argv[1]=="peer":peer(sys.argv[2],*[Path(x) for x in sys.argv[3:6]],int(sys.argv[6]))
    elif sys.argv[1]=="sample":linux_sample(int(sys.argv[2]),*[Path(x) for x in sys.argv[3:]])
