"""Fixture-only one-way UDP offered-load probe in either direction. No echo, TCP or product changes."""
import json, os, pathlib, socket, struct, sys, time

SIZE=1200
RATE=400_000_000
SECONDS=60
COUNT=RATE*SECONDS//(8*SIZE)
BURST=32
PORT=5403
PADDING=b"U"*(SIZE-8)

def send(host,local):
    with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as s:
        s.setsockopt(socket.SOL_SOCKET,socket.SO_SNDBUF,1024*1024)
        s.settimeout(2)
        s.bind((local,0))
        s.connect((host,PORT))
        return send_connected(s,host)

def send_connected(s,host):
        packet=bytearray(b"\0"*8+PADDING)
        count=0
        error=None
        start=time.monotonic()
        cpu=time.process_time()
        while count<COUNT and time.monotonic()<start+SECONDS:
            for _ in range(min(BURST,COUNT-count)):
                struct.pack_into("!Q",packet,0,count)
                try:
                    if s.send(packet)!=SIZE:raise RuntimeError("short datagram send")
                except (OSError,RuntimeError) as e:
                    error=repr(e)
                    break
                count+=1
            if error:break
            due=start+count*SIZE*8/RATE
            if due>time.monotonic():time.sleep(due-time.monotonic())
        elapsed=time.monotonic()-start
        return {"kind":"udp-up-sender","host":host,"local":s.getsockname(),
                "sent":count,"size":SIZE,"target_mbps":RATE/1e6,
                "seconds":SECONDS,"elapsed_s":elapsed,
                "offer_mbps":count*SIZE*8/elapsed/1e6,
                "offer_qualified":count>=.95*COUNT and elapsed>=.95*SECONDS,
                "sndbuf":s.getsockopt(socket.SOL_SOCKET,socket.SO_SNDBUF),
                "app_cpu_s":time.process_time()-cpu,"error":error}

def receive(host):
    with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as s:
        s.setsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF,4*1024*1024)
        s.bind((host,PORT))
        s.settimeout(1)
        print("UDP_READY",flush=True)
        return receive_bound(s,host)

def receive_bound(s,host):
        seen=bytearray(COUNT)
        buf=bytearray(SIZE+1)
        unique=duplicates=bad=outside=0
        maximum=-1
        first=last=None
        peer=None
        start=time.monotonic()
        cpu=time.process_time()
        while True:
            try:n,src=s.recvfrom_into(buf)
            except socket.timeout:
                now=time.monotonic()
                if (last is not None and now-last>=3) or (last is None and now-start>=100):break
                continue
            now=time.monotonic()
            if first is None:first=now
            last=now
            if peer is None:peer=src
            if src!=peer or n!=SIZE or buf[8:SIZE]!=PADDING:
                bad+=1
                continue
            seq=struct.unpack_from("!Q",buf)[0]
            if seq>=COUNT:outside+=1;continue
            maximum=max(maximum,seq)
            if seen[seq]:duplicates+=1
            else:seen[seq]=1;unique+=1
        drops=None
        if sys.platform.startswith("linux"):
            inode=os.readlink("/proc/self/fd/"+str(s.fileno()))[8:-1]
            for line in pathlib.Path("/proc/net/udp").read_text().splitlines()[1:]:
                fields=line.split()
                if fields[9]==inode:drops=int(fields[-1]);break
        return {"kind":"udp-up-receiver","host":host,"peer":peer,
                "received":unique,"max_seq":maximum,"duplicates":duplicates,
                "bad":bad,"outside":outside,"size":SIZE,
                "rcvbuf":s.getsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF),
                "socket_drops":drops,"app_cpu_s":time.process_time()-cpu,
                "receive_span_s":None if first is None else last-first}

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

if __name__=="__main__":
    op=sys.argv[1]
    if op=="receiver":result=receive(sys.argv[2])
    elif op=="sender":result=send(sys.argv[2],sys.argv[3])
    elif op=="download-origin":result=send_after_request(sys.argv[2])
    elif op=="download-client":result=receive_from_origin(sys.argv[2],sys.argv[3])
    else:raise ValueError(op)
    print(json.dumps(result),flush=True)
