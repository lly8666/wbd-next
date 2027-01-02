"""Only owned Linux netns local interface UDP responder; exact random tokens."""
import json,socket,sys,time,struct
nonce=sys.argv[1];port=34320;host="10.248.79.2"
allowed={f"control/{nonce}".encode(),*(f"h3434/{nonce}/{i}".encode() for i in range(3))}
with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as s:
    s.setsockopt(socket.IPPROTO_IP,socket.IP_TTL,64)
    s.setsockopt(socket.IPPROTO_IP,12,1) # Linux IP_RECVTTL
    s.bind((host,port))
    print(json.dumps({"event":"bound","local":s.getsockname(),"reply_ttl":64}),flush=True)
    while True:
        data,anc,flags,peer=s.recvmsg(128,128)
        if data not in allowed:continue
        ttl=next((struct.unpack("i",v[:4])[0] for lvl,t,v in anc if lvl==socket.IPPROTO_IP and t==socket.IP_TTL and len(v)>=4),None)
        n=s.sendto(b"reply/"+data,peer)
        print(json.dumps({"event":"rx_and_reply","timestamp":time.time(),"peer":peer,"local":s.getsockname(),"payload":data.decode(),"received_ttl":ttl,"reply_bytes":n}),flush=True)
