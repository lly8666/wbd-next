#!/usr/bin/env python3
"""H3454: owned, finite one-record loss witness for authenticated Normal Off.
No packet injection, protocol changes, decryption, or product instrumentation.
Linux calibration reuses the exact H3415 authenticated production fixture.
"""
import hashlib, json, os, re, secrets, select, signal, socket, struct, subprocess, sys, time
from pathlib import Path
from contextlib import contextmanager
from collections import Counter
PORT_A,PORT_B=46241,46242

def event(label, **fields):
    print(json.dumps(dict(event=label,ns=time.time_ns(),**fields)),flush=True)

def payload(nonce):
    return bytes.fromhex(nonce)*68  # 1088 A bytes, independent B nonce only

def business(role,host,nonce,gate):
    a=payload(nonce);b=bytes.fromhex(nonce)
    if role in ("origin","origin-android"):
        with socket.socket() as listener,socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as udp:
            listener.bind((host,PORT_A));listener.listen(1);listener.settimeout(15);udp.bind((host,PORT_B))
            event("bound");c,_=listener.accept()
            with c:
                c.settimeout(10)
                assert c.recv(1)==b"W";c.sendall(b"W");event("warm")
                if role=="origin-android":
                    deadline=time.monotonic()+12
                    while not Path(gate).exists():
                        assert time.monotonic()<deadline;time.sleep(.005)
                    event("host_armed");c.sendall(b"G")
                accumulated=b"";seen=False;deadline=time.monotonic()+15
                while time.monotonic()<deadline and (len(accumulated)!=len(a) or not seen):
                    for s in select.select([c,udp],[],[],.2)[0]:
                        if s is c:
                            if len(accumulated)==len(a):continue
                            data=c.recv(len(a)-len(accumulated));assert data
                            if not accumulated:event("a_first_byte")
                            accumulated+=data
                            if len(accumulated)==len(a):
                                assert accumulated==a
                                event("a_complete",sha256=hashlib.sha256(a).hexdigest());c.sendall(b"A")
                        else:
                            data,peer=udp.recvfrom(256);assert data==b and not seen
                            seen=True;event("b_arrived",sha256=hashlib.sha256(b).hexdigest());udp.sendto(b,peer)
                assert accumulated==a and seen
    else:
        with socket.create_connection((host,PORT_A),10) as c,socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as udp:
            c.settimeout(10);udp.settimeout(10);c.sendall(b"W");assert c.recv(1)==b"W";event("warm")
            deadline=time.monotonic()+10
            while not Path(gate).exists():
                assert time.monotonic()<deadline;time.sleep(.005)
            event("a_send",sha256=hashlib.sha256(a).hexdigest());c.sendall(a)
            time.sleep(.010);event("b_send",sha256=hashlib.sha256(b).hexdigest());udp.sendto(b,(host,PORT_B))
            assert udp.recvfrom(256)[0]==b;event("b_echo")
            assert c.recv(1)==b"A";event("a_ack")

def run(ns,*args,**kw):
    return subprocess.run(["ip","netns","exec",ns,*map(str,args)],check=True,text=True,capture_output=True,**kw).stdout

def wait(log,token,proc):
    end=time.monotonic()+12
    while time.monotonic()<end:
        if token in log.read_text(errors="replace"):return
        assert proc.poll() is None,(token,log.read_text())
        time.sleep(.025)
    raise TimeoutError(token)

@contextmanager
def capture(ns,dev,out,tuple_):
    src,dst,sp,dp=tuple_
    with out.with_suffix(".stderr").open("w") as err,out.open("wb") as cap:
        prefix=([] if os.geteuid()==0 else ["sudo","-n"])+(["ip","netns","exec",ns] if ns else [])
        p=subprocess.Popen(prefix+["tcpdump","--immediate-mode","-n","-p","-U","-s","1600","-i",dev,"-w","-","tcp and src host "+src+" and dst host "+dst+" and src port "+str(sp)+" and dst port "+str(dp)],stderr=err,stdout=cap)
        try:
            wait(out.with_suffix(".stderr"),"listening on",p);yield
        finally:
            if p.poll() is None:p.send_signal(signal.SIGINT);p.wait(timeout=8)
    assert p.returncode==0
    msg=out.with_suffix(".stderr").read_text()
    assert re.search(r"(?m)^0 packets dropped by kernel$",msg),msg

@contextmanager
def one_loss(router,tuple_,out):
    # All commands confined to the named private fixture network namespace.
    # Token bucket starts with exactly one token; no refill in finite test.
    src,dst,sp,dp=tuple_
    table="h3454_"+secrets.token_hex(4)
    run(router,"nft","add","table","inet",table)
    try:
        run(router,"nft","add","chain","inet",table,"forward","{","type","filter","hook","forward","priority","0",";","policy","accept",";","}")
        run(router,"nft","add","rule","inet",table,"forward","ip","saddr",src,"ip","daddr",dst,"tcp","sport",sp,"tcp","dport",dp,"ip","length",">=","950","limit","rate","1/hour","burst","1","packets","counter","drop")
        yield
        stats=run(router,"nft","-j","list","table","inet",table)
        out.write_text(stats)
        counters=[e["counter"] for x in json.loads(stats)["nftables"] for e in x.get("rule",{}).get("expr",[]) if "counter" in e]
        assert len(counters)==1 and counters[0]["packets"]==1,counters
    finally:
        run(router,"nft","delete","table","inet",table)

def packets(path,tuple_):
    raw=path.read_bytes();magic=raw[:4];end,scale={b"\xd4\xc3\xb2\xa1":("<",1000),b"\xa1\xb2\xc3\xd4":(">",1000),b"\x4d\x3c\xb2\xa1":("<",1),b"\xa1\xb2\x3c\x4d":(">",1)}[magic]
    assert struct.unpack_from(end+"I",raw,20)[0]==1
    off=24;rows=[]
    while off<len(raw):
        sec,frac,n,w=struct.unpack_from(end+"IIII",raw,off);off+=16
        d=raw[off:off+n];off+=n
        assert len(d)==n==w and d[12:14]==b"\x08\x00", (n,w)
        ip=d[14:];ihl=(ip[0]&15)*4;total=int.from_bytes(ip[2:4],"big")
        assert ip[9]==6 and len(ip)>=total and int.from_bytes(ip[6:8],"big")&0x3fff==0
        tcp=ip[ihl:total];thl=(tcp[12]>>4)*4;data=tcp[thl:]
        identity=(socket.inet_ntoa(ip[12:16]),socket.inet_ntoa(ip[16:20]),*struct.unpack_from("!HH",tcp))
        assert identity==tuple_,identity
        if data:
            rows.append(dict(ns=sec*10**9+frac*scale,seq=int.from_bytes(tcp[4:8],"big"),ipid=int.from_bytes(ip[4:6],"big"),payload=len(data),ip_len=total,sha256=hashlib.sha256(data).hexdigest(),tls_like=len(data)>=5 and data[:3]==b"\x17\x03\x03" and int.from_bytes(data[3:5],"big")==len(data)-5))
    return rows

def events(path):
    return {x["event"]:x for x in map(json.loads,path.read_text().splitlines())}

def assess(out,tuple_,android=None):
    pre,post=[packets(out/(x+".pcap"),tuple_) for x in ("before","after")]
    s=events(out/"origin.jsonl")
    if android is None:
        c=events(out/"client.jsonl");start=c["a_send"]["ns"]
    else:
        # Guest monotonic timestamps are never placed on a host pcap clock.
        assert int(android["guest_b_send_monotonic_ns"])>int(android["guest_a_send_monotonic_ns"])
        c={"a_send":{"sha256":android["a_sha256"]},"b_send":{"sha256":android["b_sha256"]},"android":android}
        start=s["host_armed"]["ns"]
    def key(p):return p["seq"],p["payload"],p["sha256"]
    during=[p for p in pre if p["ns"]>=start and p["ip_len"]>=950]
    assert during,"no qualifying A outer data"
    missing=during[0]
    assert missing["tls_like"],missing
    def frame_key(p):return (*key(p),p["ipid"])
    # Count only the finite experiment interval; no exact replay is inferred
    # from a mere difference in capture counts or a normal forwarding delay.
    first=missing["ns"]; last=s["a_complete"]["ns"]
    assert last>first
    pre_keys=Counter(frame_key(p) for p in pre if first<=p["ns"]<=last)
    post_keys=Counter(frame_key(p) for p in post if first<=p["ns"]<=last)
    assert (pre_keys-post_keys)[frame_key(missing)]==1,(missing,pre_keys-post_keys)
    matches=[p for p in post if key(p)==key(missing)]
    assert not any(p["ns"]<=missing["ns"] for p in matches)
    # Exact original encrypted record missing until first identical wire replay,
    # not merely its next inner TCP transmission, not a claimed internal PN.
    replay=matches[0] if matches else None
    later=[p for p in post if 0<((p["seq"]-missing["seq"])&0xffffffff)<0x80000000 and p["ns"]>missing["ns"] and p["ns"]<=s["b_arrived"]["ns"] and p["tls_like"]]
    proof=dict(missing=missing,identical_record_replay=replay,later_records_before_udp= later,
               origin=s,client=c,outer_pn="NOT_OBSERVED",wire_identity="seq,record_length,protected_payload_sha256")
    assert s["a_complete"]["sha256"]==c["a_send"]["sha256"] and s["b_arrived"]["sha256"]==c["b_send"]["sha256"]
    # B must actually traverse after the original missing packet and before A.
    proof["independent_udp_before_a"]=missing["ns"] < s["b_arrived"]["ns"] < s["a_complete"]["ns"] and bool(later) and (android is not None or missing["ns"] < c["b_send"]["ns"] <= s["b_arrived"]["ns"])
    proof["independent_udp_before_identical_record_replay"]=bool(replay and proof["independent_udp_before_a"] and s["b_arrived"]["ns"]<replay["ns"]<=s["a_complete"]["ns"])
    proof["verdict"]="PASS_EXACT_RECORD_REPLAY_NO_OUTER_HOL" if proof["independent_udp_before_identical_record_replay"] else ("PASS_BUSINESS_INDEPENDENT_RECOVERY_RECORD_NOT_PROVEN" if proof["independent_udp_before_a"] and replay is None else "INCONCLUSIVE")
    (out/"witness.json").write_text(json.dumps(proof,indent=2)+"\n");return proof

def linux_exchange(out,_origin_args,_client_args,_str,_lease,origin,_exit,_mtu):
    import h3415_gateway_audit as fixture
    h=fixture.h;d=out/"one-loss";d.mkdir();nonce=secrets.token_hex(16);gate=d/"armed"
    tuple_=("10.248.81.2","10.248.82.2",44100,443)
    children=[]
    try:
        for role,ns in (("origin",h.T),("client",h.C)):
            log=d/(role+".jsonl")
            with log.open("w") as f:
                p=subprocess.Popen(["ip","netns","exec",ns,sys.executable,__file__,role,origin,nonce,str(gate)],stdout=f)
            children.append(p);wait(log,'"event": "'+("bound" if role=="origin" else "warm")+'"',p)
        time.sleep(.25)
        with capture(h.R,"rc0",d/"before.pcap",tuple_),capture(h.R,"rs0",d/"after.pcap",tuple_),one_loss(h.R,tuple_,d/"drop-rule.json"):
            gate.touch()
            assert all(p.wait(timeout=20)==0 for p in children)
            time.sleep(.1)
        proof=assess(d,tuple_)
        assert proof["independent_udp_before_a"],proof["verdict"]
        return proof
    finally:
        for p in children:
            if p.poll() is None:p.terminate();p.wait(timeout=5)

def main():
    import h3415_gateway_audit as fixture
    fixture.CASES=(("normal","A"),)
    fixture.exchange=linux_exchange
    return fixture.main()

if __name__=="__main__":
    if len(sys.argv)>1:business(*sys.argv[1:])
    else:raise SystemExit(main())
