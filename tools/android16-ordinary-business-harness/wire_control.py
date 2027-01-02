"""Ordinary TCP peer at the owned fixture tuple. Not WBD and no TLS."""
import json,socket,sys,time
n=sys.argv[1];assert len(n)==32 and all(c in '0123456789abcdef' for c in n)
with socket.socket() as s:
    s.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1);s.bind(("10.248.79.2",443));s.listen(1);s.settimeout(60)
    print(json.dumps({"event":"bound","scope":"STANDARD_TCP_CONTROL_NOT_WBD","local":s.getsockname()}),flush=True)
    c,p=s.accept()
    with c:
        c.settimeout(10);b=b''
        while True:
            x=c.recv(128)
            if not x:break
            b+=x;assert len(b)<=80
        assert p[0]=="10.248.79.3" and b==("wire/"+n).encode()
        t=time.time();c.sendall(b"reply/"+b);c.shutdown(socket.SHUT_WR)
        print(json.dumps({"event":"rx_reply","scope":"STANDARD_TCP_CONTROL_NOT_WBD","peer":p,"timestamp":t,"reply_bytes":len(b)+6}),flush=True)
