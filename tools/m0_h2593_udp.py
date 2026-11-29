#!/usr/bin/env python3
"""Pipelined numbered datagrams: one socket, independent send clock, raw monotonic receipts, no retransmission."""
import json,os,select,signal,socket,struct,sys,time
role,host,port,duration,out=sys.argv[1],sys.argv[2],int(sys.argv[3]),int(sys.argv[4]),sys.argv[5]
period=2_000_000
recv={};sent={};duplicates=0;echo_sent=0;stop=False
def done(*_):
    global stop
    stop=True
signal.signal(signal.SIGTERM,done)
with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as s:
    s.setsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF,4*1024*1024)
    s.setblocking(False)
    if role=="origin":
        s.bind((host,port))
        print("UDP_READY",flush=True)
        while not stop:
            if not select.select([s],[],[],.1)[0]:continue
            b,peer=s.recvfrom(4096);t=time.monotonic_ns()
            assert len(b)==256
            k=struct.unpack_from("!Q",b)[0]
            if k in recv:duplicates+=1
            else:recv[k]=t
            assert s.sendto(b,peer)==len(b)
            echo_sent+=1
    else:
        s.connect((host,port))
        start=time.monotonic_ns();end=start+duration*1_000_000_000;due=start
        drain=end+3_000_000_000
        while not stop:
            now=time.monotonic_ns()
            if now>=drain or (now>=end and len(recv)==len(sent)):break
            if now<end and now>=due:
                k=len(sent);b=struct.pack("!Q",k)+bytes(248)
                assert s.send(b)==len(b)
                sent[k]=time.monotonic_ns()
                due+=period
                if due<=now:due=now+period
            timeout=max(0,min(.1,((due if now<end else drain)-time.monotonic_ns())/1e9))
            if select.select([s],[],[],timeout)[0]:
                while True:
                    try:b=s.recv(4096)
                    except BlockingIOError:break
                    t=time.monotonic_ns()
                    assert len(b)==256 and b[8:]==bytes(248)
                    k=struct.unpack_from("!Q",b)[0]
                    assert k in sent
                    if k in recv:duplicates+=1
                    else:recv[k]=t
with open(out,"w") as f:json.dump({"send":sent,"receive":recv,"duplicates":duplicates,"echo_sent":echo_sent},f)
