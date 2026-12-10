"""Isolated WSL AF_PACKET direction and queue-retirement proof, no WBD or payload."""
import collections
import ctypes as C
import json
import os
import select
import socket
import struct
import subprocess as sp
import sys
import time

A=("192.0.2.1",54393)
B=("192.0.2.2",5402)
SOL_PACKET, PACKET_STATISTICS, SO_ATTACH_FILTER=263,6,26
IP_RECVTOS=getattr(socket,"IP_RECVTOS",13)
PRE=8
POST=range(32,48)
HEADER=42

class Filter(C.Structure):
    _fields_=[("code",C.c_ushort),("jt",C.c_ubyte),("jf",C.c_ubyte),("k",C.c_uint32)]

class Program(C.Structure):
    _fields_=[("len",C.c_ushort),("filter",C.POINTER(Filter))]

def instructions(direction):
    """Both exact tuple directions are in scope; the selected socket also filters pkttype."""
    ops=[]; labels={}
    def op(c,k):ops.append((c,0,0,k))
    def eq(k,yes=0,no="reject"):ops.append((0x15,yes,no,k))
    def check(c,off,k):op(c,off);eq(k)
    def label(k):labels[k]=len(ops)
    addr=lambda endpoint:int.from_bytes(socket.inet_aton(endpoint[0]),"big")
    if direction is not None:check(0x20,0xfffff004,direction)  # SKF_AD_PKTTYPE.
    check(0x28,12,0x0800)
    check(0x30,14,0x45)
    check(0x28,16,28)
    op(0x28,20);op(0x54,0x3fff);eq(0)
    check(0x30,23,17)
    check(0x28,38,8)  # Header-only UDP, no payload on the wire.
    op(0x20,26);eq(addr(A),no="reverse")
    check(0x20,30,addr(B))
    check(0x28,34,A[1]);check(0x28,36,B[1]);op(0x06,HEADER)
    label("reverse")
    check(0x20,26,addr(B));check(0x20,30,addr(A))
    check(0x28,34,B[1]);check(0x28,36,A[1]);op(0x06,HEADER)
    label("reject");op(0x06,0)
    out=[(c,labels[j]-i-1 if isinstance(j,str) else j,labels[f]-i-1 if isinstance(f,str) else f,k)
         for i,(c,j,f,k) in enumerate(ops)]
    assert all(0<=j<=255 and 0<=f<=255 for _,j,f,_ in out)
    return out

def attach(s,ops):
    arr=(Filter*len(ops))(*(Filter(*r) for r in ops))
    program=Program(len(ops),arr)
    if C.CDLL(None,use_errno=True).setsockopt(s.fileno(),socket.SOL_SOCKET,SO_ATTACH_FILTER,C.byref(program),C.sizeof(program)):
        raise OSError(C.get_errno(),"owned SO_ATTACH_FILTER")

def tap(direction):
    s=socket.socket(socket.AF_PACKET,socket.SOCK_RAW,0)
    try:
        attach(s,instructions(direction))
        s.bind(("sealright",3))
        s.setblocking(False)
        return s
    except BaseException:
        s.close();raise

def stats(s):
    return struct.unpack("=II",s.getsockopt(SOL_PACKET,PACKET_STATISTICS,8))

def header(s,flags=0):
    p,addr=s.recvfrom(HEADER,flags)
    assert len(p)==HEADER and p[14]==0x45 and p[16:18]==b"\x00\x1c" and p[38:40]==b"\x00\x08"
    kind=addr[2]
    assert kind in (0,4),"unexpected packet type"
    return kind,p[15]>>2

def datagram(s):
    b,anc,flags,peer=s.recvmsg(1,32)
    assert b==b"" and not flags
    [mark]=[v[0] for level,kind,v in anc if level==socket.IPPROTO_IP and kind==socket.IP_TOS]
    return mark>>2,peer

def emit(s,mark,peer):
    s.setsockopt(socket.IPPROTO_IP,socket.IP_TOS,mark<<2)
    assert s.sendto(b"",peer)==0

def produce():
    with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as s:
        s.bind(A);s.setsockopt(socket.IPPROTO_IP,IP_RECVTOS,1)
        sent=[]
        for i in range(1,32):
            emit(s,i,B);sent.append(i)
            if select.select([0],[],[],.06)[0]:
                assert sys.stdin.readline().strip()=="SEALED"
                break
        else:raise RuntimeError("producer never received the owned seal acknowledgement")
        for i in POST:
            emit(s,i,B);sent.append(i);time.sleep(.02)
        s.settimeout(3)
        got=[]
        for _ in sent:
            mark,peer=datagram(s);assert peer==B
            got.append(mark)
        assert sorted(got)==sorted(sent),"peer delivery did not continue after seal"
        print(json.dumps({"pre_sent":len(sent)-len(POST),"post_delivered":len(POST),"zero_payload":True}),flush=True)

def observe(source):
    assert source.startswith("m0seal") and source.endswith("l")
    with tap(0) as selected,tap(None) as independent,socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as rx:
        rx.bind(B);rx.setsockopt(socket.IPPROTO_IP,IP_RECVTOS,1)
        ready=sp.Popen(["ip","netns","exec",source,sys.executable,"-u",os.path.abspath(__file__),"produce"],
                      stdin=sp.PIPE,stdout=sp.PIPE,text=True)
        seen=[];drained=[];before=None
        try:
            end=time.monotonic()+8
            pending=None
            while time.monotonic()<end:
                socks=[independent,rx] if before is None else [independent,rx,selected]
                r,_,_=select.select(socks,[],[],.045)
                if rx in r:
                    mark,peer=datagram(rx);assert peer==A
                    emit(rx,mark,peer)
                for s,out in ((independent,seen),(selected,drained)):
                    if s in r:
                        while True:
                            try:out.append(header(s))
                            except BlockingIOError:break
                            assert len(out)<128,"the owned proof bound was exceeded"
                if before is None and set(seen).issuperset({(d,m) for d in (0,4) for m in range(1,PRE+1)}):
                    pending=header(selected,socket.MSG_PEEK)
                    assert pending==(0,1) and not drained
                    before=stats(selected)
                    assert before[0]>=PRE and before[1]==0
                    fd=selected.fileno()
                    attach(selected,[(0x06,0,0,0)])  # Seal future admission on the same socket.
                    assert selected.fileno()==fd and header(selected,socket.MSG_PEEK)==pending
                    ready.stdin.write("SEALED\n");ready.stdin.flush()
                if before is not None and ready.poll() is not None and set(seen).issuperset({(d,m) for d in (0,4) for m in POST}):
                    break
            else:raise RuntimeError("continued same-tuple production not independently seen")
            assert ready.wait(timeout=1)==0
            sent=json.loads(ready.stdout.read());n=sent["pre_sent"]
            assert PRE<=n<32 and sent["post_delivered"]==len(POST) and sent["zero_payload"]
            while True:
                try:drained.append(header(selected))
                except BlockingIOError:break
                assert len(drained)<128
            after=stats(selected)
            assert not select.select([selected],[],[],.04)[0]
            stable=stats(selected)
            shadow=stats(independent)
            expect=collections.Counter((d,m) for d in (0,4) for m in (*range(1,n+1),*POST))
            assert collections.Counter(seen)==expect and shadow==(len(seen),0)
            # Samples emitted while the producer learns about the seal are
            # not used as a negative certificate. The acknowledged post
            # phase is disjoint from the known queued positive prefix.
            assert len(set(drained))==len(drained) and all(d==0 and 1<=k<=n for d,k in drained)
            assert {(0,k) for k in range(1,PRE+1)}.issubset(drained)
            assert after[1]==stable[1]==0 and stable[0]==0 and before[0]+after[0]==len(drained), (before,after,stable,len(drained))
            result={"status":"OWNED_SEAL_DRAIN_EXACT","scope":"synthetic veth ordinary AF_PACKET queue; not WBD or a general concurrent cut",
                    "kernel":os.uname().release,"queued_before_seal_known":PRE,"preseal_stats":before,
                    "stats_since_preseal_snapshot":after,"stable_after_drain_stats":stable,"same_socket_drained":len(drained),
                    "transition_unclassified":n-len(drained),
                    "independent_stats":shadow,"excluded_opposite_headers":n+len(POST),
                    "proved_target_direction_after_seal":len(POST),"proved_opposite_direction_after_seal":len(POST),
                    "pkttypes":{"selected":0,"opposite":4},"udp_payload_bytes":0}
        finally:
            if ready.poll() is None:ready.kill();ready.wait(timeout=3)
            ready.stdin.close();ready.stdout.close()
    print(json.dumps({**result,"sockets_closed":True}),flush=True)

def ip(*args):
    return sp.run(["ip",*args],check=True,text=True,capture_output=True,timeout=5).stdout

def smoke():
    assert "microsoft" in os.uname().release.lower(),"not the actual WSL2 kernel"
    left,right=(f"m0seal{os.getpid()}{x}" for x in "lr")
    owned=[]
    try:
        for ns in (left,right):
            ip("netns","add",ns);owned.append(ns)
        ip("-n",left,"link","add","sealleft","type","veth","peer","name","sealright","netns",right)
        for ns,device,addr in ((left,"sealleft",A[0]),(right,"sealright",B[0])):
            ip("-n",ns,"addr","add",addr+"/30","dev",device)
            ip("-n",ns,"link","set",device,"up")
        sp.run(["ip","netns","exec",right,sys.executable,"-u",os.path.abspath(__file__),"observe",left],check=True,timeout=15)
    finally:
        for ns in reversed(owned):ip("netns","del",ns)
        assert not set(owned)&{x.split()[0] for x in ip("netns","list").splitlines()}
        print(json.dumps({"status":"OWNED_NETNS_REMOVED","namespaces":len(owned)}),flush=True)

if __name__=="__main__":
    if sys.argv[1:]==["produce"]:produce()
    elif len(sys.argv)==3 and sys.argv[1]=="observe":observe(sys.argv[2])
    else:assert len(sys.argv)==1;smoke()
