"""Actual Direct real-IP TCP half-close and exact bidirectional bytes."""
import hashlib,json,socket,sys
DATA=bytes(range(256))*4096
def read_all(s):
    out=bytearray()
    while True:
        b=s.recv(65536)
        if not b:return bytes(out)
        out.extend(b)
def client(host,port,local):
    with socket.socket() as s:
        s.settimeout(45);s.bind((local,0));s.connect((host,port))
        peer=s.getpeername()[0];source=s.getsockname()[0]
        s.sendall(DATA);s.shutdown(socket.SHUT_WR);reply=read_all(s)
    return {"exact":reply==DATA and peer==host and source==local,"peer":peer,"source":source,"sent":len(DATA),"received":len(reply),"sha256":hashlib.sha256(reply).hexdigest(),"eof":True}
def server(host,port):
    with socket.socket() as l:
        l.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1);l.bind((host,port));l.listen(1);l.settimeout(120)
        print("DIRECT_ECHO_READY",flush=True)
        s,peer=l.accept()
        with s:
            s.settimeout(45);data=read_all(s);s.sendall(data);s.shutdown(socket.SHUT_WR)
    print(json.dumps({"exact":data==DATA,"peer":peer[0],"received":len(data),"sha256":hashlib.sha256(data).hexdigest(),"eof":True}),flush=True)
if __name__=="__main__":server(sys.argv[1],int(sys.argv[2]))
