"""Rate-unlimited and one-request-at-a-time directional controls on the owned peer."""
from contextlib import contextmanager, nullcontext
import hashlib
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import time

PORT=46069
BLOCK=130000
DATA=bytes(range(250))*(BLOCK//250)


def exact(sock,n):
    b=bytearray(n)
    p=0
    while p<n:
        j=sock.recv_into(memoryview(b)[p:])
        if j==0:
            if p:
                raise EOFError("partial body")
            return b""
        p+=j
    return b


def workload(sock,side,arm,shape):
    bulk=shape=="bulk"
    sending=side==("client" if arm=="up" else "origin")
    sock.setsockopt(socket.IPPROTO_TCP,socket.TCP_NODELAY,1)
    sock.settimeout(50)
    start=time.monotonic()
    n=0
    sha=hashlib.sha256()
    bins=[0]*25
    longest=0.0
    last=start
    sizes=0
    source_wait=0.0
    source_longest=0.0
    def count(piece):
        nonlocal n,last,longest
        n+=len(piece);sha.update(piece)
        t=time.monotonic()
        e=t-start
        if e<25:
            bins[int(e)]+=len(piece)
        if n>len(piece):
            longest=max(longest,t-last)
        last=t
    if bulk:
        if sending:
            while time.monotonic()-start<25:
                t=time.monotonic()
                sent=sock.send(DATA)
                delta=time.monotonic()-t
                source_wait+=delta;source_longest=max(source_longest,delta)
                if sent<=0:
                    raise RuntimeError("bulk sender made no progress")
                count(memoryview(DATA)[:sent])
            sock.shutdown(socket.SHUT_WR)
        else:
            buf=bytearray(262144)
            while q:=sock.recv_into(buf):
                count(memoryview(buf)[:q])
    elif arm=="up":
        if sending:
            while time.monotonic()-start<16:
                sock.sendall(DATA)
                if sock.recv(1)!=b"A":
                    raise EOFError("missing owned upload receipt")
                count(DATA);sizes+=1
            sock.shutdown(socket.SHUT_WR)
        else:
            while part:=exact(sock,BLOCK):
                count(part);sizes+=1;sock.sendall(b"A")
    else:
        if sending:
            while sock.recv(1)==b"G":
                sock.sendall(DATA)
                count(DATA);sizes+=1
            sock.shutdown(socket.SHUT_WR)
        else:
            while time.monotonic()-start<16:
                sock.sendall(b"G")
                part=exact(sock,BLOCK)
                if len(part)!=BLOCK:
                    raise EOFError("missing owned download body")
                count(part);sizes+=1
            sock.shutdown(socket.SHUT_WR)
            if sock.recv(1)!=b"":
                raise RuntimeError("unexpected owned bytes after half close")
    return {"kind":shape,"direction":arm,"side":side,"sending":sending,"bytes":n,"sha256":sha.hexdigest(),
            "elapsed_s":round(time.monotonic()-start,5),"one_s_bytes":bins,"block_count":sizes,
            "max_app_gap_ms":round(1000*longest,3),"bulk_sender_total_send_call_s":round(source_wait,5),
            "bulk_sender_max_send_call_ms":round(1000*source_longest,3),
            "sndbuf":sock.getsockopt(socket.SOL_SOCKET,socket.SO_SNDBUF),
            "rcvbuf":sock.getsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF)}


def endpoint(role,address,local,arm,work):
    if role=="origin":
        with socket.socket() as s:
            s.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)
            s.bind((address,PORT));s.listen(1);s.settimeout(25)
            print("H3087_OWNED_READY",flush=True)
            peer,_=s.accept()
            with peer:
                peer.settimeout(20)
                if peer.recv(1)!=b"S":
                    raise ValueError("owned barrier")
                peer.sendall(b"R")
                j=workload(peer,role,arm,work)
    else:
        with socket.socket() as s:
            s.settimeout(25);s.bind((local,0));s.connect((address,PORT))
            s.sendall(b"S")
            if s.recv(1)!=b"R":
                raise ValueError("owned barrier")
            j=workload(s,role,arm,work)
    print(json.dumps(j),flush=True)


def ready(log,proc):
    for _ in range(70):
        if "H3087_OWNED_READY" in log.read_text(encoding="utf-8",errors="replace"):
            return
        if proc.poll() is not None:
            break
        time.sleep(.13)
    raise RuntimeError("owned origin unavailable")


def measure(out, server_cmd, client_cmd, guest_path, source, address, shape, *, taps=None):
    from m0_h3087_headtrace import witnesses
    d=out/"h3087-control"
    d.mkdir(exist_ok=False)
    script=Path(__file__).resolve()
    rows=[]
    profile_before=os.environ["WBD_OUTER_STRESS"]
    order=("down","up") if sys.platform.startswith("linux") else ("up","down")
    try:
        for profile,work in (("delay400","bulk"),("ge20","bulk"),("ge20","blocks")):
            os.environ["WBD_OUTER_STRESS"]=profile
            for arm in order:
                title=f"{profile}-{work}-{arm}"
                log=d/(title+".log")
                with log.open("w",encoding="utf-8") as f:
                    p=subprocess.Popen(server_cmd("python3","-u",guest_path(script),"origin",address,"-",arm,work),
                                       stdout=f,stderr=subprocess.STDOUT)
                    try:
                        ready(log,p)
                        if taps:
                            watcher=witnesses(d,title,taps,guest_path)
                        else:
                            watcher=nullcontext([])
                        with watcher as headers, shape() as loss:
                            client_text=subprocess.check_output(client_cmd(sys.executable,"-u",str(script),"client",
                                 address,source,arm,work),text=True,timeout=113)
                            p.wait(timeout=20)
                            if p.returncode!=0:
                                raise RuntimeError("owned origin payload run failed")
                        client=json.loads(client_text)
                        origin=json.loads(log.read_text(encoding="utf-8").splitlines()[-1])
                    finally:
                        if p.poll() is None:
                            p.terminate()
                            p.wait(timeout=9)
                tx=client if arm=="up" else origin
                rx=origin if arm=="up" else client
                assert tx["sending"] and not rx["sending"] and tx["sha256"]==rx["sha256"]
                assert tx["bytes"]==rx["bytes"] and rx["bytes"]>0
                goodput=(sum(rx["one_s_bytes"][5:20])*8/15e6 if work=="bulk" else
                         rx["bytes"]*8/((client["elapsed_s"])*1e6))
                row={"profile":profile,"shape":work,"direction":arm,"application_mbps":goodput,
                     "sha256_and_eof":"PASS","sender":tx,"receiver":rx,"impairment":loss,
                     "header_witnesses":headers}
                rows.append(row)
                (d/"summary.json").write_text(json.dumps({"rows":rows},indent=2)+"\n",encoding="utf-8")
                print("H3087_OWNED_DIRECTION "+json.dumps({k:row[k] for k in
                        ("profile","shape","direction","application_mbps","sha256_and_eof")} |
                        {"gap_ms":rx["max_app_gap_ms"],"socket_sender_wait_s":tx["bulk_sender_total_send_call_s"],
                         "tx_bytes":tx["bytes"],"rx_seconds_6_to_20":rx["one_s_bytes"][5:20]}),flush=True)
        return {"status":"MEASURED","samples":len(rows)}
    finally:
        os.environ["WBD_OUTER_STRESS"]=profile_before


if __name__=="__main__":
    endpoint(*sys.argv[1:])
