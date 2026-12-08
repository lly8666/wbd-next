"""Fixture-only one-way UDP offered-load probe in either direction. No echo, TCP or product changes."""
import json, os, pathlib, socket, struct, sys, time

SIZE=1200
RATE=int(os.environ.get("WBD_UDP_RATE_MBPS","400"))*1_000_000
SECONDS=60
COUNT=RATE*SECONDS//(8*SIZE)
BURST=32
PORT=5403
PADDING=b"U"*(SIZE-8)
SAMPLE_LATENCY=os.environ.get("WBD_UDP_SAMPLE_LATENCY")=="1"

def await_load_gate():
    gate=os.environ.get("WBD_M0_FIXTURE_LOAD_GO")
    if gate:
        print("LOAD_READY",flush=True)
        stop=time.monotonic()+90
        while not pathlib.Path(gate).exists():
            if time.monotonic()>=stop:raise TimeoutError("business load gate")
            time.sleep(.02)

def send(host,local):
    with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as s:
        s.setsockopt(socket.SOL_SOCKET,socket.SO_SNDBUF,1024*1024)
        s.settimeout(2)
        s.bind((local,0))
        s.connect((host,PORT))
        return send_connected(s,host)

def send_connected(s,host,*,seconds=None,rate_bps=None):
        mixed=seconds is not None
        if not mixed:await_load_gate()
        seconds=SECONDS if seconds is None else seconds
        rate=RATE if rate_bps is None else rate_bps
        count_limit=rate*seconds//(8*SIZE) if mixed else COUNT
        window_start_unix=time.time()
        packet=bytearray(b"\0"*8+PADDING)
        count=0
        error=None
        start=time.monotonic()
        cpu=time.process_time()
        while count<count_limit and time.monotonic()<start+seconds:
            for _ in range(min(BURST,count_limit-count)):
                struct.pack_into("!Q",packet,0,count)
                if SAMPLE_LATENCY and not mixed:
                    if count%1024==0:struct.pack_into("!Q",packet,8,time.monotonic_ns())
                    elif count%1024==1:packet[8:16]=PADDING[:8]
                try:
                    if s.send(packet)!=SIZE:raise RuntimeError("short datagram send")
                except (OSError,RuntimeError) as e:
                    error=repr(e)
                    break
                count+=1
            if error:break
            due=start+count*SIZE*8/rate
            remaining=due-time.monotonic()
            if remaining>0:time.sleep(remaining)
        elapsed=time.monotonic()-start
        return {"kind":"udp-up-sender","host":host,"local":s.getsockname(),"remote":s.getpeername(),
                "sent":count,"size":SIZE,"target_mbps":rate/1e6,
                "seconds":seconds,"elapsed_s":elapsed,"window_start_unix":window_start_unix,
                **({"window_start_monotonic_s":start} if mixed else {}),
                "offer_mbps":count*SIZE*8/elapsed/1e6,
                "offer_qualified":count>=.95*count_limit and elapsed>=.95*seconds,
                "sndbuf":s.getsockopt(socket.SOL_SOCKET,socket.SO_SNDBUF),
                "app_cpu_s":time.process_time()-cpu,"error":error}

def receive(host):
    with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as s:
        s.setsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF,4*1024*1024)
        s.bind((host,PORT))
        s.settimeout(1)
        print("UDP_READY",flush=True)
        return receive_bound(s,host)

def receive_bound(s,host,*,windows_tcp_start=None,count_limit=None):
        mixed=windows_tcp_start is not None
        seen=bytearray(COUNT if count_limit is None else count_limit)
        if mixed:
            end=windows_tcp_start+30
            deadline=end+12
            in_window=tail=steady=0
            rx_tcp_window_bins=[0]*30
            gaps=[]
            previous_arrival=None
        buf=bytearray(SIZE+1)
        unique=duplicates=bad=outside=0
        maximum=-1
        first=last=None
        peer=s.getpeername() if mixed else None
        latency=[]
        start=time.monotonic()
        cpu=time.process_time()
        while not mixed or time.monotonic()<deadline:
            try:
                if mixed:n,src=s.recv_into(buf),peer
                else:n,src=s.recvfrom_into(buf)
            except socket.timeout:
                now=time.monotonic()
                if not mixed and ((last is not None and now-last>=3) or (last is None and now-start>=100)):break
                continue
            now=time.monotonic()
            if mixed and now>=deadline:break
            if first is None:first=now
            last=now
            if peer is None:peer=src
            seq=struct.unpack_from("!Q",buf)[0] if n>=8 else -1
            sampled=SAMPLE_LATENCY and not mixed and seq>=0 and seq%1024==0
            if src!=peer or n!=SIZE or (buf[16:SIZE]!=PADDING[8:] if sampled else buf[8:SIZE]!=PADDING):
                bad+=1
                continue
            if sampled:latency.append((time.monotonic_ns()-struct.unpack_from("!Q",buf,8)[0])/1e6)
            if seq<0 or seq>=len(seen):outside+=1;continue
            maximum=max(maximum,seq)
            if seen[seq]:duplicates+=1
            else:
                seen[seq]=1;unique+=1
                if mixed:
                    if now<end:
                        offset=now-windows_tcp_start
                        in_window+=1
                        rx_tcp_window_bins[int(offset)]+=1
                        if 10<=offset<25:steady+=1
                        if previous_arrival is not None:gaps.append((now-previous_arrival)*1000)
                        previous_arrival=now
                    else:tail+=1
        drops=None
        if sys.platform.startswith("linux"):
            inode=os.readlink("/proc/self/fd/"+str(s.fileno()))[8:-1]
            for line in pathlib.Path("/proc/net/udp").read_text().splitlines()[1:]:
                fields=line.split()
                if fields[9]==inode:drops=int(fields[-1]);break
        latency.sort()
        if mixed:gaps.sort()
        return {"kind":"udp-up-receiver","host":host,"peer":peer,
                "latency_sample_count":len(latency),"sample_oneway_p99_ms":latency[min(len(latency)-1,(99*len(latency)+99)//100-1)] if latency else None,
                "received":unique,"max_seq":maximum,"duplicates":duplicates,
                "bad":bad,"outside":outside,"size":SIZE,
                "rcvbuf":s.getsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF),
                "socket_drops":drops,"app_cpu_s":time.process_time()-cpu,
                "receive_span_s":None if first is None else last-first,
                **({"tcp_window_received":in_window,"tcp_steady_received":steady,"tail_received":tail,
                    "tail_budget_s":12,"tcp_window_bins":rx_tcp_window_bins,
                    "rx_only_interarrival_samples":len(gaps),
                    "rx_only_interarrival_p99_ms":gaps[(99*len(gaps)+99)//100-1] if gaps else None,
                    "first_rx_offset_s":None if first is None else first-windows_tcp_start,
                    "last_rx_offset_s":None if last is None else last-windows_tcp_start}
                   if mixed else {})}

# The download origin learns the real routed peer from one UDP request.
# No reverse business stream or TCP connection participates in the sample.
REQUEST=b"H2792-UDP-DOWN"

def send_after_request(host):
    with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as s:
        s.setsockopt(socket.SOL_SOCKET,socket.SO_SNDBUF,1024*1024)
        s.bind((host,PORT))
        s.settimeout(100)
        print("UDP_READY",flush=True)
        request,peer=s.recvfrom(64)
        assert request==REQUEST
        s.connect(peer)
        s.settimeout(2)
        return send_connected(s,host)

def receive_from_origin(host,local):
    with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as s:
        s.setsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF,4*1024*1024)
        s.bind((local,0))
        s.connect((host,PORT))
        s.settimeout(1)
        s.send(REQUEST)
        return receive_bound(s,host)

def account(a,b):
    assert a["kind"]=="udp-up-sender" and b["kind"]=="udp-up-receiver"
    assert a["size"]==b["size"]==SIZE and a["seconds"]==SECONDS
    assert a["offer_qualified"] and not a["error"] and a["sent"]>0,a
    assert b["peer"] and b["host"]==a["host"],b
    assert 0<b["received"]<=a["sent"] and b["max_seq"]<a["sent"],(a,b)
    assert not(b["bad"] or b["outside"] or b["duplicates"]),b
    return {"sent":a["sent"],"received":b["received"],
            "missing":a["sent"]-b["received"],"loss_pct":100*(a["sent"]-b["received"])/a["sent"],
            "offer_mbps":a["offer_mbps"],
            "delivered_mbps":b["received"]*SIZE*8/a["elapsed_s"]/1e6,
            "receiver_socket_drops":b["socket_drops"],
            "sequence_accounted":True,
            "receiver_app_qualified":b["socket_drops"]==0}

def fixture_smoke():
    # One cheap real-socket qualification before fan-out, not a product or
    # throughput gate. Both directions exercise the exact shared send loop.
    import subprocess
    code=("import m0_udp_up_capacity as u,sys,json;"
          "u.RATE=9_600_000;u.SECONDS=1;u.COUNT=u.RATE*u.SECONDS//(8*u.SIZE);"
          "op=sys.argv[1];h='127.0.0.1';"
          "print(json.dumps({'receiver':lambda:u.receive(h),'sender':lambda:u.send(h,h),"
          "'download-origin':lambda:u.send_after_request(h),'download-client':lambda:u.receive_from_origin(h,h)}[op]()),flush=True)")
    for origin,client in (("receiver","sender"),("download-origin","download-client")):
        with subprocess.Popen([sys.executable,"-u","-c",code,origin],
                              cwd=pathlib.Path(__file__).resolve().parent,
                              stdout=subprocess.PIPE,text=True) as p:
            assert p.stdout.readline().strip()=="UDP_READY"
            r=subprocess.run([sys.executable,"-u","-c",code,client],
                             cwd=pathlib.Path(__file__).resolve().parent,
                             capture_output=True,text=True,check=True,timeout=20)
            a=json.loads(r.stdout.strip().splitlines()[-1])
            out,_=p.communicate(timeout=20)
            assert p.returncode==0
            b=json.loads(out.strip().splitlines()[-1])
            sender,receiver=(a,b) if client=="sender" else (b,a)
            assert sender["offer_qualified"] and not sender["error"]
            assert sender["sent"]==receiver["received"]==1000
            assert not (receiver["duplicates"] or receiver["bad"] or receiver["outside"] or receiver["socket_drops"])
            assert list(sender["local"])==list(receiver["peer"])
            print(json.dumps({"direction":client,"sender":sender,"receiver":receiver}),flush=True)

if __name__=="__main__":
    op=sys.argv[1]
    if op=="fixture-smoke":
        fixture_smoke()
        sys.exit(0)
    if op=="receiver":result=receive(sys.argv[2])
    elif op=="sender":result=send(sys.argv[2],sys.argv[3])
    elif op=="download-origin":result=send_after_request(sys.argv[2])
    elif op=="download-client":result=receive_from_origin(sys.argv[2],sys.argv[3])
    else:raise ValueError(op)
    print(json.dumps(result),flush=True)
