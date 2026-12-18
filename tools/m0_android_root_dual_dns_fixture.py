"""Two distinguishable, nonrecursive, fixture-only DNS authorities.

Run each copy inside a different disposable namespace. The physical role
belongs on the Android Wi-Fi wire; the tunnel role is reachable only on the
Linux peer's business egress. Neither is the WBD TLS/bootstrap endpoint.
This process does not set DNS, routes, credentials, or application policy.
"""
import argparse
import json
import re
import selectors
import socket
import struct

ROLES={
    "physical":("10.248.79.4","192.0.2.41"),
    "tunnel":("198.19.79.53","192.0.2.42"),
}
CASES={"cn":"CN","global":"GLOBAL","missing":"NXDOMAIN","truncated":"TRUNCATED",
       "tc-cn":"TCP_CN","tc-global":"TCP_GLOBAL","stream-cn":"STREAM_CN","stream-global":"STREAM_GLOBAL"}
MAX_DNS=4096
BOOTSTRAP_PEER="10.248.79.2"


def readn(conn,n):
    out=bytearray()
    while len(out)<n:
        part=conn.recv(n-len(out))
        if not part:
            raise EOFError()
        out.extend(part)
    return bytes(out)


def answer(query,role,nonce,tcp=False,*,bootstrap_nonce=None):
    if len(query)<17 or len(query)>MAX_DNS:
        raise ValueError("bounded query")
    txid,flags,count,_,_,_=struct.unpack_from("!6H",query)
    if count!=1 or flags&0xf800:
        raise ValueError("ordinary single DNS question required")
    labels=[]
    end=12
    while end<len(query):
        n=query[end]
        end+=1
        if n==0:
            break
        if n>63 or n>len(query)-end or end+n>254:
            raise ValueError("bounded uncompressed query")
        labels.append(query[end:end+n].decode("ascii").lower())
        end+=n
    nonces={nonce} if isinstance(nonce,str) else nonce
    if end+4>len(query) or len(labels)!=4 or labels[2:]!=["m0","test"] or labels[1] not in nonces:
        raise ValueError("not an owned case name")
    bootstrap=labels[0]=="boot" and role=="physical" and labels[1]==bootstrap_nonce
    if not bootstrap and labels[0] not in CASES:
        raise ValueError("not an owned case name")
    kind,dnsclass=struct.unpack_from("!HH",query,end)
    if dnsclass!=1 or kind not in (1,28):
        raise ValueError("only owned A/AAAA tests")
    trunc=labels[0] in ("truncated","tc-cn","tc-global") and not tcp
    missing=labels[0]=="missing"
    has_a=not trunc and not missing and kind==1
    status=0x8400|(flags&0x0100)|(0x0200 if trunc else 0)|(3 if missing else 0)
    response=struct.pack("!6H",txid,status,1,int(has_a),0,0)+query[12:end+4]
    if has_a:
        response+=struct.pack("!HHHLH",0xc00c,1,1,0,4)+socket.inet_aton(BOOTSTRAP_PEER if bootstrap else ROLES[role][1])
    return response,{"authority":role.upper(),"fixture_nonce":labels[1],"case":"BOOTSTRAP" if bootstrap else CASES[labels[0]],"qtype":"A" if kind==1 else "AAAA",
                     "transport":"TCP" if tcp else "UDP","outcome":"TC" if trunc else "NXDOMAIN" if missing else "A" if has_a else "NODATA"}


def serve(role,nonce,*,bootstrap_nonce=None):
    bind,_=ROLES[role]
    with selectors.DefaultSelector() as poll, socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as udp, \
            socket.socket(socket.AF_INET,socket.SOCK_STREAM) as tcp:
        tcp.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)
        udp.bind((bind,53))
        tcp.bind((bind,53))
        tcp.listen(8)
        poll.register(udp,selectors.EVENT_READ)
        poll.register(tcp,selectors.EVENT_READ)
        print(json.dumps({"fixture":"M0_OWNED_DUAL_DNS","authority":role.upper(),"status":"LISTENING"}),flush=True)
        while True:
            for key,_ in poll.select(timeout=10):
                try:
                    if key.fileobj is udp:
                        data,peer=udp.recvfrom(MAX_DNS+1)
                        response,event=answer(data,role,nonce,bootstrap_nonce=bootstrap_nonce)
                        if udp.sendto(response,peer)!=len(response):
                            continue
                    else:
                        conn,peer=tcp.accept()
                        with conn:
                            conn.settimeout(2)
                            n,=struct.unpack("!H",readn(conn,2))
                            if not 17<=n<=MAX_DNS:
                                continue
                            response,event=answer(readn(conn,n),role,nonce,tcp=True,bootstrap_nonce=bootstrap_nonce)
                            conn.sendall(struct.pack("!H",len(response))+response)
                    # The harness checks this fixture-scope source but publishes
                    # only typed role/cardinality, never this raw authority log.
                    event["fixture_source_ip"]=peer[0]
                    print(json.dumps(event),flush=True)
                except (EOFError,ValueError,OSError):
                    continue


def main():
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--role",choices=tuple(ROLES),required=True)
    cli.add_argument("--nonce",required=True,action="append")
    cli.add_argument("--bootstrap-nonce")
    p=cli.parse_args()
    if not 1<=len(p.nonce)<=4 or not all(re.fullmatch(r"[0-9a-f]{16}",n) for n in p.nonce):
        cli.error("use up to four fresh 16-hex fixture nonces")
    if p.bootstrap_nonce and (p.role!="physical" or p.bootstrap_nonce not in p.nonce):
        cli.error("only a known private physical nonce can be used for bootstrap")
    serve(p.role,frozenset(p.nonce),bootstrap_nonce=p.bootstrap_nonce)


if __name__=="__main__":
    main()
