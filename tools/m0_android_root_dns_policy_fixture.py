"""Owned, nonrecursive DNS and HTTP endpoints for the H3047 policy fixture."""
import argparse
import hashlib
from http.server import BaseHTTPRequestHandler, HTTPServer
import ipaddress
import json
import re
import selectors
import socket
import struct

LOCAL_DNS="10.248.79.4"
CUSTOM_PHYSICAL="10.248.79.5"
CUSTOM_TUNNEL="198.19.79.54"
PEER="10.248.79.2"
HTTP_ORIGIN="198.19.79.2"
HTTP_PORT=45917
HTTP_BODY=bytes((i*17+i//251+13)&255 for i in range(4099))
ROLES={
    "platform":(LOCAL_DNS,"192.0.2.41","2001:db8::41"),
    "physical":(CUSTOM_PHYSICAL,"192.0.2.43","2001:db8::43"),
    "tunnel":(CUSTOM_TUNNEL,"192.0.2.42","2001:db8::42"),
}
CASES={"boot","a","aaaa","alias","missing","refused","servfail","stream","large-udp",
       "tc-large","no-tc","fetch","cn-a","global-a","v6","tls-valid","tls-wrong","tls-reset"}
MAX_QUERY=4096
DEF_UDP_MAX=512
TOKEN=re.compile(r"[0-9a-f]{16}")


def readn(conn,n):
    b=bytearray()
    while len(b)<n:
        more=conn.recv(n-len(b))
        if not more:
            raise EOFError("owned fixture stream closed")
        b.extend(more)
    return bytes(b)


def name_bytes(name):
    return b"".join(bytes((len(part),))+part.encode("ascii") for part in name.split("."))+b"\0"


def decode_query(packet,nonces):
    if not 17<=len(packet)<=MAX_QUERY:
        raise ValueError("bounded owned query")
    opaque,flags,qd,an,ns,ar=struct.unpack_from("!6H",packet)
    if qd!=1 or an or ns or ar not in (0,1) or flags&0xf800:
        raise ValueError("single ordinary DNS query")
    pos=12
    names=[]
    for _ in range(5):
        n=packet[pos]
        pos+=1
        if not n:
            break
        if n>63 or pos+n>len(packet):
            raise ValueError("bounded name")
        names.append(packet[pos:pos+n].decode("ascii").lower())
        pos+=n
    if len(names)!=4 or names[0] not in CASES or names[1] not in nonces or names[2:]!=["m0","test"]:
        raise ValueError("not an owned case name")
    kind,qclass=struct.unpack_from("!2H",packet,pos)
    if kind not in (1,16,28) or qclass!=1:
        raise ValueError("bounded owned query type")
    end=pos+4
    edns=None
    if ar:
        zero,opt,edns,_,rdlen=struct.unpack_from("!BHHIH",packet,end)
        if zero or opt!=41 or end+11+rdlen!=len(packet):
            raise ValueError("ordinary OPT RR required")
    elif end!=len(packet):
        raise ValueError("trailing DNS bytes")
    return opaque,flags,names[0],names[1],kind,end,edns


def rr(kind,data,owner=b"\xc0\x0c"):
    return owner+struct.pack("!HHIH",kind,1,0,len(data))+data


def txt_set(count):
    return [rr(16,bytes([230])+(f"{i:02d}-".encode("ascii")+b"x"*227)) for i in range(count)]


def answer(packet,role,nonces,*,tcp=False):
    opaque,query_flags,label,nonce,kind,end,edns=decode_query(packet,nonces)
    if label=="boot" and role!="platform":
        raise ValueError("bootstrap physical endpoint only")
    if label in ("large-udp","tc-large") and kind!=16:
        raise ValueError("ordinary TXT sizing probe")
    if label not in ("large-udp","tc-large") and kind==16:
        raise ValueError("ordinary A/AAAA probe")
    rows=[]
    rcode={"missing":3,"refused":5,"servfail":2}.get(label,0)
    outcome="RCODE" if rcode else "NODATA"
    ar=0
    opt=b""
    if label in ("large-udp","tc-large") and edns:
        # No unusual EDNS options: negotiated response size, no cookies/padding.
        opt=struct.pack("!BHHIH",0,41,min(4096,max(512,edns)),0,0)
        ar=1
    if not rcode:
        if label in ("large-udp","tc-large"):
            rows=txt_set(8 if label=="large-udp" else 19)
            outcome="LARGE"
        elif label=="alias" and kind==1:
            cname=name_bytes(f"target.{nonce}.m0.test")
            rows=[rr(5,cname),rr(1,socket.inet_aton(ROLES[role][1]),cname)]
            outcome="CNAME_A"
        elif label=="v6":
            if kind==28:
                rows=[rr(28,ipaddress.IPv6Address("fd42:b0d:79::2").packed)]
                outcome="AAAA"
        elif kind==1:
            addr=PEER if label=="boot" else HTTP_ORIGIN if label=="fetch" or label.startswith("tls-") else ROLES[role][1]
            rows=[rr(1,socket.inet_aton(addr))]
            outcome="A"
        elif kind==28 and label=="aaaa":
            rows=[rr(28,ipaddress.IPv6Address(ROLES[role][2]).packed)]
            outcome="AAAA"
    flags=0x8400|(query_flags&0x0100)|rcode
    data=struct.pack("!6H",opaque,flags,1,len(rows),0,ar)+packet[12:end]+b"".join(rows)+opt
    cap=DEF_UDP_MAX if edns is None else min(4096,max(512,edns))
    if not tcp and len(data)>cap:
        # Ordinary RFC TC and no partial resource record.
        data=struct.pack("!6H",opaque,flags|0x0200,1,0,0,ar)+packet[12:end]+opt
        outcome="TC"
    # One otherwise ordinary request with no UDP answer models a path that
    # loses a datagram before TC can be delivered. No foreign packets/traffic.
    if label=="no-tc" and not tcp:
        data=None
        outcome="NO_UDP_REPLY"
    event={"role":role,"case":label,"nonce":nonce,"transport":"TCP" if tcp else "UDP",
           "qtype":kind,"edns":edns,"rcode":rcode,"outcome":outcome,"dns_bytes":len(data or b"")}
    return data,event


def dns(role,nonces):
    bind=ROLES[role][0]
    with selectors.DefaultSelector() as sel, socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as udp, \
            socket.socket(socket.AF_INET,socket.SOCK_STREAM) as tcp:
        tcp.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)
        udp.bind((bind,53));tcp.bind((bind,53));tcp.listen(8)
        sel.register(udp,selectors.EVENT_READ);sel.register(tcp,selectors.EVENT_READ)
        print(json.dumps({"role":role,"status":"LISTENING"}),flush=True)
        while True:
            for k,_ in sel.select(timeout=5):
                try:
                    if k.fileobj is udp:
                        q,remote=udp.recvfrom(MAX_QUERY+1)
                        reply,event=answer(q,role,nonces)
                        if reply is not None and udp.sendto(reply,remote)!=len(reply):
                            continue
                    else:
                        conn,remote=tcp.accept()
                        with conn:
                            conn.settimeout(2)
                            n,=struct.unpack("!H",readn(conn,2))
                            reply,event=answer(readn(conn,n),role,nonces,tcp=True)
                            conn.sendall(struct.pack("!H",len(reply))+reply)
                    event["fixture_source"]=remote[0]
                    print(json.dumps(event),flush=True)
                except (EOFError,ValueError,OSError,IndexError,struct.error):
                    continue


def http(nonce):
    expect=f"fetch.{nonce}.m0.test:{HTTP_PORT}"
    class OwnedHTTP(BaseHTTPRequestHandler):
        def setup(self):
            self.request.settimeout(3)
            super().setup()
        def log_message(self,*args):
            pass
        def do_GET(self):
            if self.path!="/owned" or self.headers.get("Host")!=expect:
                self.send_error(404)
                return
            self.send_response(200)
            self.send_header("Content-Length",str(len(HTTP_BODY)))
            self.send_header("Content-Type","application/octet-stream")
            self.send_header("Connection","close")
            self.end_headers()
            self.wfile.write(HTTP_BODY)
            self.wfile.flush()
            print(json.dumps({"status":"FETCHED","nonce":nonce,"fixture_source":self.client_address[0],
                              "body_bytes":len(HTTP_BODY),"body_sha256":hashlib.sha256(HTTP_BODY).hexdigest()}),
                  flush=True)
    with HTTPServer((HTTP_ORIGIN,HTTP_PORT),OwnedHTTP) as server:
        print(json.dumps({"status":"LISTENING"}),flush=True)
        server.serve_forever(poll_interval=.25)


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--role",choices=(*ROLES,"http"),required=True)
    p.add_argument("--nonce",action="append",required=True)
    opts=p.parse_args()
    if not 1<=len(opts.nonce)<=2 or any(TOKEN.fullmatch(x) is None for x in opts.nonce):
        p.error("only one or two scoped fixture nonces")
    if opts.role=="http":
        if len(opts.nonce)!=1:
            p.error("one HTTP fixture nonce")
        http(opts.nonce[0])
    else:
        dns(opts.role,frozenset(opts.nonce))


if __name__=="__main__":
    main()
