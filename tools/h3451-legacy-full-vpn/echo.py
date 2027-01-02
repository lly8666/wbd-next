"""Only AVD host alias -> loopback, unique nonce, no external bind."""
import socket,sys,json,time
nonce=sys.argv[1]
allowed={f"control/{nonce}".encode(),*(f"h3420/{nonce}/{i}".encode() for i in range(3))}
inner_owned={f"fullvpn/{nonce}/{role}/{i}".encode() for role in ("A","B") for i in range(120)}
with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as s:
    s.bind(("127.0.0.1",34320))
    print(json.dumps({"event":"bound","local":s.getsockname()}),flush=True)
    while True:
        data,peer=s.recvfrom(1024)
        if data in inner_owned:
            print(json.dumps({"event":"unexpected_vpn_payload","timestamp":time.time(),"payload":data.decode(),"peer":peer}),flush=True);continue
        if data not in allowed: continue
        n=s.sendto(b"reply/"+data,peer)
        print(json.dumps({"event":"rx_and_reply","timestamp":time.time(),"peer":peer,"local":s.getsockname(),"payload":data.decode(),"reply_bytes":n}),flush=True)
