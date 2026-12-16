"""Fixture-only one-way UDP offered-load probe in either direction. No echo, TCP or product changes."""
from array import array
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

def send_connected(s,host,*,seconds=None,rate_bps=None,second_bins=False,sample_stride=0):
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
        completed_by_second=[0]*(seconds+1) if second_bins else None
        while count<count_limit and time.monotonic()<start+seconds:
            if second_bins:before=count
            for _ in range(min(BURST,count_limit-count)):
                struct.pack_into("!Q",packet,0,count)
                stride=sample_stride or (1024 if SAMPLE_LATENCY and not mixed else 0)
                if stride:
                    if count%stride==0:struct.pack_into("!Q",packet,8,time.monotonic_ns())
                    elif count%stride==1:packet[8:16]=PADDING[:8]
                try:
                    if s.send(packet)!=SIZE:raise RuntimeError("short datagram send")
                except (OSError,RuntimeError) as e:
                    error=repr(e)
                    break
                count+=1
            if second_bins:
                completed_by_second[min(seconds,int(time.monotonic()-start))]+=count-before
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
                "app_cpu_s":time.process_time()-cpu,"error":error,
                **({"completed_bursts_packet_counts_by_local_s":completed_by_second[:-1],
                    "completed_bursts_tail_packets":completed_by_second[-1]} if second_bins else {})}

def receive(host):
    with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as s:
        s.setsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF,4*1024*1024)
        s.bind((host,PORT))
        s.settimeout(1)
        print("UDP_READY",flush=True)
        return receive_bound(s,host)

def receive_bound(s,host,*,windows_tcp_start=None,count_limit=None,routed_window=None,sample_stride=0,clock_offset_ns=0,sample_clock_ns=None):
        mixed=windows_tcp_start is not None
        routed=routed_window is not None
        timed=mixed or routed
        seen=bytearray(COUNT if count_limit is None else count_limit)
        if routed:
            gate_start,routed_seconds,rate_bps,tail_s=routed_window
            end=gate_start+routed_seconds
            deadline=end+tail_s
            rx_bins=[0]*routed_seconds
            tail=reordered=0
            gaps=array("d")
            previous_arrival=None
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
        peer=s.getpeername() if timed else None
        latency=[]
        latency_bins=[[] for _ in range(routed_seconds)] if routed and sample_stride else None
        start=time.monotonic()
        cpu=time.process_time()
        while not timed or time.monotonic()<deadline:
            try:
                if timed:n,src=s.recv_into(buf),peer
                else:n,src=s.recvfrom_into(buf)
            except socket.timeout:
                now=time.monotonic()
                if not timed and ((last is not None and now-last>=3) or (last is None and now-start>=100)):break
                continue
            now=time.monotonic()
            if timed and now>=deadline:break
            if first is None:first=now
            last=now
            if peer is None:peer=src
            seq=struct.unpack_from("!Q",buf)[0] if n>=8 else -1
            stride=sample_stride or (1024 if SAMPLE_LATENCY and not timed else 0)
            sampled=bool(stride and seq>=0 and seq%stride==0)
            if src!=peer or n!=SIZE or (buf[16:SIZE]!=PADDING[8:] if sampled else buf[8:SIZE]!=PADDING):
                bad+=1
                continue
            if sampled:
                sample=((sample_clock_ns or time.monotonic_ns)()-struct.unpack_from("!Q",buf,8)[0]-clock_offset_ns)/1e6
                latency.append(sample)
                if latency_bins is not None and gate_start<=now<end:latency_bins[int(now-gate_start)].append(sample)
            if seq<0 or seq>=len(seen):outside+=1;continue
            maximum=max(maximum,seq)
            if seen[seq]:duplicates+=1
            else:
                seen[seq]=1;unique+=1
                if routed:
                    reordered+=seq<maximum
                    if now<end and (not sample_stride or now>=gate_start):
                        rx_bins[int(now-gate_start)]+=1
                        if previous_arrival is not None:gaps.append((now-previous_arrival)*1000)
                        previous_arrival=now
                    elif now>=end:tail+=1
                    else:rx_bins[0]+=1 # receiver clock/gate skew: preserve accounting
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
        routed_receipt={}
        if routed:
            ordered=sorted(gaps)
            bounds=[rate_bps*i//(8*SIZE) for i in range(routed_seconds+1)]
            routed_receipt={"rx_window_local_s":routed_seconds,"rx_within_local_window":sum(rx_bins),
                "rx_unique_by_local_s":rx_bins,"tail_received":tail,"tail_budget_s":tail_s,
                "rx_unique_by_seq_cohort":[sum(seen[lo:hi]) for lo,hi in zip(bounds,bounds[1:])],
                "rx_out_of_order_unique":reordered,"rx_only_interarrival_samples":len(ordered),
                "rx_only_interarrival_p99_ms":ordered[(99*len(ordered)+99)//100-1] if ordered else None,
                "rx_only_interarrival_max_ms":ordered[-1] if ordered else None,
                "first_rx_local_offset_s":None if first is None else first-gate_start,
                "last_rx_local_offset_s":None if last is None else last-gate_start}
        if sample_stride:
            import re
            first_seq=seen.find(b"\x01")
            max_internal=max((m.end()-m.start() for m in re.compile(b"\x00+").finditer(seen,max(0,first_seq),maximum+1)),default=0) if first_seq>=0 else 0
            routed_receipt.update(first_seq=first_seq,max_internal_missing_run=max_internal,
                latency_sample_stride=sample_stride,sample_oneway_by_local_s=latency_bins)
        return {"kind":"udp-up-receiver","host":host,"peer":peer,
                "latency_sample_count":len(latency),"sample_oneway_p99_ms":latency[min(len(latency)-1,(99*len(latency)+99)//100-1)] if latency else None,
                "received":unique,"max_seq":maximum,"duplicates":duplicates,
                "bad":bad,"outside":outside,"size":SIZE,
                "rcvbuf":s.getsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF),
                "socket_drops":drops,"app_cpu_s":time.process_time()-cpu,
                "receive_span_s":None if first is None else last-first,**routed_receipt,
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

def account(a,b,*,require_offer=True):
    assert a["kind"]=="udp-up-sender" and b["kind"]=="udp-up-receiver"
    assert a["size"]==b["size"]==SIZE and a["seconds"]==SECONDS
    assert (a["offer_qualified"] or not require_offer) and not a["error"] and a["sent"]>0,a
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

ROUTED_RATE=400_000_000
ROUTED_TAIL_S=12

def wait_routed_udp_gate(path):
    deadline=time.monotonic()+35
    while not path.exists() or path.read_text(encoding="ascii").strip()!="GE20_APPLIED":
        if time.monotonic()>=deadline:raise TimeoutError("routed UDP shape gate not released")
        time.sleep(.02)

def routed_upload(role,local,remote,token,wait_gate,*,seconds=SECONDS,rate_bps=ROUTED_RATE,tail_s=ROUTED_TAIL_S,down=False,
                  send_fn=send_connected,recv_fn=receive_bound):
    # The connected application sockets are held from clean locator through the
    # complete shaped one-way load. The locator is not a measured datagram.
    marker=(b"WBD-ROUTED-UDP-DOWN-" if down else b"WBD-ROUTED-UDP-UP-")+token.encode("ascii")
    ack=marker+b"-ACK"
    sender=role=="sender"
    with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as s:
        s.settimeout(8)
        if sender:s.setsockopt(socket.SOL_SOCKET,socket.SO_SNDBUF,1024*1024)
        else:s.setsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF,4*1024*1024)
        # The native Windows app always owns the pre-shape locator, including
        # downlink where it is the sink and Linux sends on the original socket.
        if sender!=down:
            s.bind((local,0))
            s.connect((remote,PORT))
            if s.send(marker)!=len(marker) or s.recv(96)!=ack:
                raise RuntimeError("routed UDP clean locator ACK mismatch")
        else:
            s.bind((local,PORT))
            print("UDP_ROUTED_SENDER_BOUND" if down else "UDP_ROUTED_RECEIVER_BOUND",flush=True)
            request,peer=s.recvfrom(96)
            # Match the confirmed routed downlink tuple exactly; the existing
            # uplink also permits the owned local NAT source identity.
            if request!=marker or peer[0] not in ((remote,) if down else (local,remote)):
                raise RuntimeError("routed UDP clean locator tuple/nonce mismatch")
            s.connect(peer)
            if s.send(ack)!=len(ack):raise RuntimeError("routed UDP clean locator short ACK")
        located={"scope":"PRE_SHAPE_SAME_SOCKET","token":token,"local":s.getsockname(),"peer":s.getpeername()}
        print("UDP_ROUTED_LOCATOR_READY",flush=True)
        wait_gate()
        local_gate_start=time.monotonic()
        if sender:
            s.settimeout(2)
            report=send_fn(s,remote,seconds=seconds,rate_bps=rate_bps,second_bins=True)
        else:
            s.settimeout(.5)
            report=recv_fn(s,local,count_limit=rate_bps*seconds//(8*SIZE),
                                 routed_window=(local_gate_start,seconds,rate_bps,tail_s))
        return {**report,"locator":located}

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
    elif op in ("routed-sender","routed-receiver","routed-down-sender","routed-down-receiver"):
        local,remote,token,path,*offer=sys.argv[2:]
        down=op.startswith("routed-down-")
        if offer not in ([],["50"] if down else ["100"]):
            raise ValueError("routed UDP offer must be default 400 or the scoped 50 down/100 up")
        result=routed_upload(op.rsplit("-",1)[-1],local,remote,token,
                             lambda:wait_routed_udp_gate(pathlib.Path(path)),
                             rate_bps=int(offer[0])*1_000_000 if offer else ROUTED_RATE,down=down)
    else:raise ValueError(op)
    print(json.dumps(result),flush=True)
