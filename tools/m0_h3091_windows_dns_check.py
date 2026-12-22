"""Two owned DNS responders and a default-socket Windows route witness."""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import json
import os
import selectors
import socket
import struct
import subprocess
import sys
import threading
import time

PHYSICAL="192.0.2.153"
PHYSICAL_ANSWER="192.0.2.41"
TUN="10.66.0.1"
TUN_ANSWER="192.0.2.42"
SUFFIX=".h3091.test."
LEASE="10.66.0.2"


def exact(sock,n):
    result=bytearray()
    while len(result)<n:
        b=sock.recv(n-len(result))
        if not b: raise EOFError()
        result.extend(b)
    return bytes(result)


def split(q,suffix=SUFFIX):
    if len(q)<17 or q[4:6]!=b"\x00\x01": return
    i=12; labels=[]
    while i<len(q) and q[i]:
        n=q[i];i+=1
        if n>63 or i+n>=len(q):return
        try: labels.append(q[i:i+n].decode("ascii").lower())
        except UnicodeError:return
        i+=n
    if i+5>len(q):return
    host=".".join(labels)+"."
    if not host.endswith(suffix):return
    qtype,clas=struct.unpack_from("!HH",q,i+1)
    if qtype not in (1,28) or clas!=1:return
    return host,qtype,i+5


def authority(out,role,*,endpoint=None,suffix=SUFFIX,fixture="h3091"):
    out=Path(out)
    dest,answer=endpoint or ((PHYSICAL,PHYSICAL_ANSWER) if role=="physical" else (TUN,TUN_ANSWER))
    with selectors.DefaultSelector() as p, socket.socket(socket.AF_INET,socket.SOCK_STREAM) as tcp, socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as udp:
        # The TUN /24 is created later by the actual authenticated Linux peer.
        if role=="tunnel":
            tcp.setsockopt(socket.IPPROTO_IP,15,1) # Linux IP_FREEBIND, only in the isolated server netns
            udp.setsockopt(socket.IPPROTO_IP,15,1)
        tcp.bind((dest,53));tcp.listen(8);udp.bind((dest,53))
        p.register(tcp,selectors.EVENT_READ);p.register(udp,selectors.EVENT_READ)
        with (out/f"{fixture}-{role}-authority.jsonl").open("x",buffering=1) as log:
            (out/f"{fixture}-{role}-authority.ready").touch(exist_ok=False)
            log_guard=threading.Lock()
            slots=threading.BoundedSemaphore(8)
            def respond(q,remote,proto):
                row=split(q,suffix)
                if row is None:return None
                name,qtype,limit=row
                with log_guard:
                    log.write(json.dumps({"name":name,"qtype":qtype,"proto":proto,"source":remote[0]})+"\n")
                count=1 if qtype==1 else 0
                rr=(b"\xc0\x0c\x00\x01\x00\x01\x00\x00\x00\x00\x00\x04"+socket.inet_aton(answer)) if count else b""
                return q[:2]+struct.pack("!5H",0x8180,1,count,0,0)+q[12:limit]+rr
            def tcp_once(c,peer):
                try:
                    with c:
                        # A Windows background DNS client can open an idle
                        # connection; it must not hold up the next probe.
                        c.settimeout(2)
                        size=struct.unpack("!H",exact(c,2))[0]
                        if size>2048:return
                        reply=respond(exact(c,size),peer,"tcp")
                        if reply is not None:c.sendall(struct.pack("!H",len(reply))+reply)
                except (EOFError,OSError):
                    pass
                finally:
                    slots.release()
            pool=ThreadPoolExecutor(max_workers=8)
            while True:
                for k,_ in p.select():
                    if k.fileobj is udp:
                        req,peer=udp.recvfrom(2048)
                        reply=respond(req,peer,"udp")
                        if reply is not None:udp.sendto(reply,peer)
                    else:
                        c,peer=tcp.accept()
                        if slots.acquire(blocking=False):pool.submit(tcp_once,c,peer)
                        else:c.close()


def query(dest, phase, proto, qtype, expected, *, suffix=SUFFIX):
    name=f"{phase}-{proto}-{qtype}"+suffix
    body=b"".join(bytes([len(s)])+s.encode("ascii") for s in name.rstrip(".").split("."))+b"\0"+struct.pack("!HH",qtype,1)
    tag=0x3091+qtype
    req=struct.pack("!6H",tag,0x100,1,0,0,0)+body
    with socket.socket(socket.AF_INET,socket.SOCK_STREAM if proto=="tcp" else socket.SOCK_DGRAM) as s:
        s.settimeout(8 if proto=="tcp" else 5)
        stage="connect"
        try:
            s.connect((dest,53))
            stage="write"
            if proto=="tcp":
                s.sendall(struct.pack("!H",len(req))+req)
                stage="reply-length"
                size=struct.unpack("!H",exact(s,2))[0]
                stage="reply-body"
                reply=exact(s,size)
            else:
                s.send(req)
                stage="reply"
                reply=s.recv(2048)
        except (OSError,EOFError) as e:
            raise RuntimeError((name,dest,stage,type(e).__name__)) from e
    ident,flags,qd,an,ns,ar=struct.unpack_from("!6H",reply)
    assert ident==tag and flags&0x800F==0x8000 and flags&0x0200==0 and qd==1
    assert reply[12:12+len(body)]==body
    if qtype==28:
        assert an==0, (name,an)
    else:
        assert an==1 and socket.inet_ntoa(reply[-4:])==expected,(name,reply[-4:])
    return name


def ps(text):
    return json.loads(subprocess.check_output(["powershell.exe","-NoProfile","-Command",text],
        text=True,timeout=16))


def run(out,phase):
    assert os.name=="nt" and os.environ.get("GITHUB_ACTIONS")=="true"
    assert os.environ.get("GITHUB_EVENT_NAME")=="push" and os.environ.get("WBD_H3091_DNS")=="1"
    assert os.environ.get("GITHUB_REF")=="refs/heads/experiment/m0-win-android-integration-h3085"
    assert phase in ("before","during","after")
    out=Path(out)
    prefixes=(PHYSICAL+"/32","192.0.2.0/24")
    pairs=[]; row={}
    for prefix in prefixes:
        raw=ps("ConvertTo-Json -Compress -InputObject @((Get-NetRoute -ErrorAction SilentlyContinue "
            f"-PolicyStore ActiveStore -DestinationPrefix '{prefix}')|Select-Object InterfaceIndex,InterfaceAlias,NextHop,RouteMetric)")
        row[prefix]=raw;pairs.append(raw)
    keys,underlay=pairs
    assert len(underlay)==1 and underlay[0]["NextHop"]==os.environ["WBD_OUTER_GUEST4"],row
    active=phase=="during"
    captured=active and os.environ.get("WBD_H3091_BASELINE")!="1"
    assert len(keys)==int(captured), row
    if captured:
        assert keys[0]["InterfaceIndex"]!=underlay[0]["InterfaceIndex"] and keys[0]["NextHop"]=="0.0.0.0" and keys[0]["RouteMetric"]==4,row
    shown=TUN_ANSWER if captured else PHYSICAL_ANSWER
    names=set();canonical=set();no_upstream=set();errors=[]
    attempts=[(PHYSICAL,phase,proto,1,shown,names) for proto in ("udp","tcp")]
    if active:
        attempts.extend((TUN,"canonical",proto,1,TUN_ANSWER,canonical) for proto in ("udp","tcp"))
        attempts.extend((PHYSICAL if captured else TUN,phase,proto,28,None,no_upstream) for proto in ("udp","tcp"))
    for dest,label,proto,qtype,answer,seen_ok in attempts:
        try:
            seen_ok.add(query(dest,label,proto,qtype,answer))
        except (RuntimeError,AssertionError) as problem:
            errors.append({"target":dest,"label":label,"proto":proto,"qtype":qtype,"error":str(problem)[:300]})
    time.sleep(.1)
    def seen(role):
        return [json.loads(l) for l in (out/f"h3091-{role}-authority.jsonl").read_text().splitlines() if l]
    p,t=seen("physical"),seen("tunnel")
    def is_intended(r,is_tunnel):
        # UDP retains the original authenticated lease. The Linux original
        # TCP owner may proxy through its own local TUN endpoints, so a
        # correctly scoped TCP authority can observe the Linux lease.
        if not is_tunnel:return r["source"]==os.environ["WBD_OUTER_HOST4"]
        return r["source"]==LEASE or (r["proto"]=="tcp" and r["source"]==TUN)
    expected_tunnel=canonical|(names if captured else set())
    expected_physical=set() if captured else names
    matched=all(sum(r["name"]==n and is_intended(r,is_tunnel) for r in rows)==1
        for rows,expected,is_tunnel in ((p,expected_physical,False),(t,expected_tunnel,True)) for n in expected)
    wrongpath=any(r["name"] in expected_tunnel for r in p) or any(r["name"] in expected_physical for r in t)
    aaaa_wire=any(r["name"] in no_upstream for r in p+t)
    row.update(canonical_answers=len(canonical),capture_answers=len(names),
        matched_intended_receipts=matched,wrongpath=wrongpath,aaaa_wire=aaaa_wire,errors=errors)
    (out/f"h3091-{phase}.json").write_text(json.dumps(row,indent=2)+"\n")
    if errors or not matched or wrongpath or aaaa_wire:
        raise AssertionError((phase,row,p,t))
    # Observe the platform DNS client separately. No change to DNS on the
    # physical adapter, no server argument and no silent downgrade.
    if active:
        name="system-during"+SUFFIX
        try:
            result=ps("ConvertTo-Json -Compress -InputObject @(Resolve-DnsName -DnsOnly -NoHostsFile "
                f"-Type A -Name '{name}' -QuickTimeout -ErrorAction Stop|Where-Object IPAddress|Select-Object -ExpandProperty IPAddress)")
            row["windows_system_resolver"]=("TUNNEL_ANSWER" if result==[TUN_ANSWER] else "UNEXPECTED_OR_UNAVAILABLE")
        except (subprocess.SubprocessError,ValueError):
            row["windows_system_resolver"]="UNCONFIRMED"
        if row["windows_system_resolver"]=="TUNNEL_ANSWER":
            assert any(r["name"]==name and r["source"]==LEASE for r in seen("tunnel"))
        row["owned_physical_authority_seen_for_system"]=any(r["name"]==name for r in seen("physical"))
    row.update(proto="UDP_AND_TCP",answer=shown,physical_count=sum(x["name"] in names for x in p),
        tunnel_count=sum(x["name"] in names for x in t),local_aaaa_no_upstream=active)
    (out/f"h3091-{phase}.json").write_text(json.dumps(row,indent=2)+"\n")
    print("H3091_DNS_PHASE",phase,json.dumps(row),flush=True)


if __name__=="__main__":
    assert sys.argv[1] in ("physical","tunnel")
    authority(sys.argv[2],sys.argv[1])
