#!/usr/bin/env python3
"""Real Wintun/L4 mixed load, fixture only. TCP stays active during UDP ramp."""
import concurrent.futures, json, os, pathlib, socket, struct, subprocess, sys, time
from m0_winxdp_pressure_tcp import exchange
from m0_udp_up_capacity import receive_bound, PADDING, SIZE

SECONDS=60
RATE=400_000_000
PHASES=[("tcp-only",0,10,0),("mixed-low",10,20,40),("mixed-pressure",20,50,400),("recovery",50,60,0)]

def udp_send(sock,start):
    seq=0
    bins=[0]*SECONDS
    for _,lo,hi,mbps in PHASES:
        if not mbps:
            time.sleep(max(0,start+hi-time.monotonic()))
            continue
        rate=mbps*1_000_000
        initial=seq
        limit=initial+rate*(hi-lo)//(8*SIZE)
        while seq<limit and time.monotonic()<start+hi:
            deadline=start+lo+(seq-initial)*8*SIZE/rate
            delay=deadline-time.monotonic()
            if delay>0:
                time.sleep(min(delay,.002))
                continue
            for _ in range(min(32,limit-seq)):
                if time.monotonic()>=start+hi:break
                second=int(time.monotonic()-start)
                packet=struct.pack("!Q",seq)+PADDING
                assert sock.send(packet)==SIZE
                bins[second]+=1;seq+=1
    return {"sent":seq,"tx_bins":bins}

def child(role,direction,local,remote,gate,token):
    windows=role=="windows"
    sending=(direction=="up")==windows
    listener=None
    with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as u:
        u.setsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF,4*1024*1024)
        u.setsockopt(socket.SOL_SOCKET,socket.SO_SNDBUF,1024*1024)
        u.bind((local,45901))
        u.settimeout(25)
        if windows:
            t=socket.socket(socket.AF_INET,socket.SOCK_STREAM)
            t.settimeout(30);t.bind((local,0));t.connect((remote,45902))
            u.connect((remote,45901));u.send(token.encode());assert u.recv(128)==token.encode()
        else:
            listener=socket.socket(socket.AF_INET,socket.SOCK_STREAM)
            listener.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)
            listener.bind((local,45902));listener.listen(1);listener.settimeout(30)
            print("H2947_SERVER_LISTEN",flush=True)
            t,_=listener.accept();listener.close()
            data,peer=u.recvfrom(128);assert data==token.encode()
            u.connect(peer);u.send(data)
        with t:
            t.setsockopt(socket.SOL_SOCKET,socket.SO_SNDBUF,16*1024*1024)
            t.setsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF,64*1024*1024)
            print("H2947_LOAD_READY",flush=True)
            until=time.monotonic()+40
            while not pathlib.Path(gate).exists():
                assert time.monotonic()<until,"gate timeout"
                time.sleep(.01)
            start=time.monotonic()+.25;epoch=time.time()+.25
            time.sleep(max(0,start-time.monotonic()))
            u.settimeout(2 if sending else .5)
            os.environ["WBD_W3_WEAK_MATRIX"]="1"
            with concurrent.futures.ThreadPoolExecutor(max_workers=1) as pool:
                fut=pool.submit(udp_send,u,start) if sending else pool.submit(receive_bound,u,local,count_limit=RATE*SECONDS//(8*SIZE),routed_window=(start,SECONDS,RATE,12))
                tcp=exchange(t,SECONDS,0,sending,not sending,windows,on_window_start=lambda _:None)
                udp=fut.result(timeout=30)
            print(json.dumps({"role":role,"direction":direction,"start_epoch":epoch,"tcp":tcp,"udp":udp}),flush=True)

def last_json(path):
    for line in reversed(path.read_text(errors="replace").splitlines()):
        if line.startswith("{"):return json.loads(line)
    raise AssertionError("missing measurement "+str(path))

def run_mode(root,out,server_cmd,unix,ready,w,s,linux_app4):
    script=root/"tools"/"m0_h2947_wl_mixed.py"
    rows=[]
    for direction in ("up","down"):
        gate=out/("h2947-"+direction+".gate")
        gate.unlink(missing_ok=True)
        token="H2947-"+direction+"-"+str(time.time_ns())
        lp=out/("h2947-"+direction+"-linux-app.log");wp=out/("h2947-"+direction+"-windows-app.log")
        with lp.open("w") as lf,wp.open("w") as wf:
            processes=[]
            try:
                linux=subprocess.Popen(server_cmd("python3","-u",unix(script),"linux",direction,linux_app4,"10.66.0.2",unix(gate),token),stdout=lf,stderr=subprocess.STDOUT)
                processes.append(linux);ready(lp,"H2947_SERVER_LISTEN",linux,30)
                win=subprocess.Popen([sys.executable,"-u",str(script),"windows",direction,"10.66.0.2",linux_app4,str(gate),token],stdout=wf,stderr=subprocess.STDOUT)
                processes.append(win)
                ready(lp,"H2947_LOAD_READY",linux,35);ready(wp,"H2947_LOAD_READY",win,35)
                gate.write_text(token)
                assert win.wait(timeout=190)==0 and linux.wait(timeout=30)==0
                assert w.poll() is None and s.poll() is None
            finally:
                for p in processes:
                    if p.poll() is None:p.kill();p.wait()
                gate.unlink(missing_ok=True)
        a,b=last_json(wp),last_json(lp)
        tx,rx=(a,b) if direction=="up" else (b,a)
        t,u=tx["tcp"],rx["tcp"]
        attempt={"direction":direction,"windows":a,"linux":b,"status":"UNQUALIFIED"}
        (out/("h2947-"+direction+"-attempt.json")).write_text(json.dumps(attempt,indent=2))
        assert t["sent"]==u["received"] and t["tx_sha256"]==u["rx_sha256"], ("TCP byte/hash mismatch",direction,t["sent"],u["received"])
        assert t["rx_end"]==u["rx_end"]=="eof" and not t["errors"] and not u["errors"], ("TCP EOF",direction,t["rx_end"],u["rx_end"],t["errors"],u["errors"])
        assert abs(a["start_epoch"]-b["start_epoch"])<2
        offered,received=tx["udp"],rx["udp"]
        assert received["received"]<=offered["sent"] and not received["bad"] and not received["outside"]
        assert len(u["rx_bytes_per_second"])==len(received["rx_unique_by_local_s"])==SECONDS
        phases=[]
        for name,lo,hi,target in PHASES:
            span=hi-lo
            tcp=sum(u["rx_bytes_per_second"][lo:hi])*8/span/1e6
            udp=sum(received["rx_unique_by_local_s"][lo:hi])*SIZE*8/span/1e6
            offer=sum(offered["tx_bins"][lo:hi])*SIZE*8/span/1e6
            phases.append({"phase":name,"tcp_mbps":tcp,"udp_mbps":udp,"total_mbps":tcp+udp,"udp_offered_mbps":offer,"udp_target_mbps":target,"tcp_zero_seconds":sum(v==0 for v in u["rx_bytes_per_second"][lo:hi]),"offer_qualified":not target or offer>=.95*target})
        rows.append({"direction":direction,"phases":phases,"windows":a,"linux":b,"status":"MEASURED" if phases[2]["offer_qualified"] else "MEASURED_GENERATOR_LIMITED"})
        (out/"h2947-mixed-result.json").write_text(json.dumps(rows,indent=2))
    return rows

if __name__=="__main__":
    child(*sys.argv[1:])
