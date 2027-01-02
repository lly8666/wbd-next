"""Standard UDP nonce witness on one explicitly owned private fixture address."""
import json,socket,sys,time
address,nonce,peer=sys.argv[1:4]
assert (address,peer) in (("10.248.79.2","10.248.79.3"),("198.19.79.2","10.248.79.2"))
assert len(nonce)==32 and all(c in "0123456789abcdef" for c in nonce)
allowed={f"owned/{nonce}/{i}".encode():i for i in range(3)}
with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as s:
    s.bind((address,45921));s.settimeout(60)
    print(json.dumps({"event":"bound","local":s.getsockname()}),flush=True)
    seen=set()
    while len(seen)<3:
        data,remote=s.recvfrom(256)
        if data not in allowed or remote[0]!=peer:continue
        t=time.time();n=s.sendto(b"reply/"+data,remote);k=allowed[data];seen.add(k)
        print(json.dumps({"event":"rx_reply","id":k,"peer":remote,"local":s.getsockname(),"timestamp":t,"reply_timestamp":time.time(),"reply_bytes":n}),flush=True)
    print(json.dumps({"event":"complete","ids":sorted(seen)}),flush=True)
