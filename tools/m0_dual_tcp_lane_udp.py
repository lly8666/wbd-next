#!/usr/bin/env python3
"""One unchanged UDP socket alongside the original 60s TCP session."""
import json,socket,sys,time
role,host,port=sys.argv[1],sys.argv[2],int(sys.argv[3])
with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as sock:
    if role=="origin":
        sock.bind((host,port))
        print("UDP_READY",flush=True)
        while True:
            b,peer=sock.recvfrom(4096)
            sock.sendto(b,peer)
    else:
        sock.connect((host,port))
        sock.settimeout(.2)
        start=time.monotonic();sent=0;received=set();receipts=[]
        while time.monotonic()-start<60:
            now=time.monotonic()
            data=("M0-LANE-UDP/"+str(sent)).encode()
            sock.send(data);sent+=1
            try:
                b=sock.recv(4096)
                if b.startswith(b"M0-LANE-UDP/"):
                    seq=int(b.split(b"/")[-1])
                    if seq not in received:
                        received.add(seq);receipts.append(time.monotonic()-start)
            except socket.timeout:pass
            time.sleep(max(0,.1-(time.monotonic()-now)))
        end=time.monotonic()+.4
        while len(received)<sent and time.monotonic()<end:
            try:
                b=sock.recv(4096);seq=int(b.split(b"/")[-1])
                if seq not in received:received.add(seq);receipts.append(time.monotonic()-start)
            except socket.timeout:pass
        print(json.dumps({"sent":sent,"received":len(received),"max_gap_s":max((b-a for a,b in zip(receipts,receipts[1:])),default=60),"receipts":receipts}),flush=True)
