"""One bounded header-only AF_PACKET load qualification; no packet archive."""
import collections
import json
import os
from pathlib import Path
import re
import select
import socket
import struct
import sys
import time

from m0_route4_native_tap import CAP,TAPS,certify,wait_at,write_union
from m0_wsl_header_seal import attach,stats

SO_TIMESTAMPNS=35  # x86_64 Linux SO_TIMESTAMPNS_OLD, struct timespec.
ROW=struct.Struct("<QIHBB")
IP_BE=struct.Struct("!I")
U16_BE=struct.Struct("!H")
KERNEL_TS=struct.Struct("=qq")

def filter_for(host,direction):
    p=[]
    def op(c,k):p.append((c,0,0,k))
    def eq(k):p.append((0x15,0,-1,k))
    def check(c,off,k):op(c,off);eq(k)
    check(0x20,0xfffff004,direction)  # Linux SKF_AD_PKTTYPE.
    check(0x28,12,0x0800);check(0x30,14,0x45);check(0x30,23,6)
    op(0x28,20);op(0x54,0x3fff);eq(0)
    check(0x20,26,int.from_bytes(socket.inet_aton("10.248.82.2"),"big"))
    check(0x20,30,int.from_bytes(socket.inet_aton(host),"big"))
    check(0x28,34,443);check(0x28,36,41031)
    op(0x30,46);op(0x54,0xf0);p.append((0x35,0,-1,80))  # TCP header >=20 bytes.
    op(0x06,54);op(0x06,0)  # Ether + fixed IPv4 + minimum TCP only.
    return [(c,j,len(p)-i-2 if f==-1 else f,k) for i,(c,j,f,k) in enumerate(p)]

class Tap:
    def __init__(self,dev,direction,host):
        direction={"in":0,"out":4}[direction]  # Linux PACKET_HOST / PACKET_OUTGOING.
        self.s=socket.socket(socket.AF_PACKET,socket.SOCK_RAW,0)
        self.direction=direction
        self.raw=bytearray(CAP*ROW.size)
        self.buf=bytearray(54);self.iov=(self.buf,)
        self.n=0;self.rows=0;self.bad=0;self.acks=0
        self.invalid_reasons=dict.fromkeys(("capture_size_or_flags","direction","ip_tcp_lengths","timestamp","data_tcp_options"),0)
        try:
            self.s.setsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF,4<<20) # local observer only; no system limits changed.
            self.rmem=self.s.getsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF)
            self.s.setsockopt(socket.SOL_SOCKET,SO_TIMESTAMPNS,1)
            attach(self.s,filter_for(host,direction))
            self.s.bind((dev,3));self.s.setblocking(False)
        except BaseException:
            self.s.close();raise
    def invalid(self,reason):
        self.bad+=1;self.invalid_reasons[reason]+=1
    def drain_batch(self,maximum):
        for _ in range(maximum):
            try:
                n,anc,flags,addr=self.s.recvmsg_into(self.iov,32)
            except BlockingIOError:
                return
            self.n+=1
            assert self.n<CAP,"observer cap exhausted"
            b=self.buf
            # No bytes other than numeric header fields and timestamp are retained.
            if flags&(socket.MSG_TRUNC|socket.MSG_CTRUNC) or n!=54:
                self.invalid("capture_size_or_flags");continue
            if addr[2]!=self.direction:self.invalid("direction");continue
            off=b[46]>>4
            length=U16_BE.unpack_from(b,16)[0]-20-off*4
            if off<5 or length<0:self.invalid("ip_tcp_lengths");continue
            ts=[v for level,kind,v in anc if level==socket.SOL_SOCKET and kind==SO_TIMESTAMPNS]
            if len(ts)!=1 or len(ts[0])!=16:self.invalid("timestamp");continue
            sec,ns=KERNEL_TS.unpack(ts[0])
            if sec<=0 or not 0<=ns<1_000_000_000:self.invalid("timestamp");continue
            # Nondata needs no option bytes for the witness key; DATA keeps the fixed-header gate.
            if not length:self.acks+=1;continue
            if off!=5:self.invalid("data_tcp_options");continue
            ROW.pack_into(self.raw,self.rows*ROW.size,sec*1_000_000_000+ns,IP_BE.unpack_from(b,38)[0],length,b[22],0)
            self.rows+=1
    def table(self):
        out=collections.defaultdict(list)
        for stamp,seq,n,ttl,_ in ROW.iter_unpack(memoryview(self.raw)[:self.rows*ROW.size]):
            out[seq,n].append((stamp,ttl))
        return out

def run(host,out):
    import ipaddress
    assert ipaddress.IPv4Address(host).is_private and not ipaddress.IPv4Address(host).is_loopback
    assert "microsoft" in os.uname().release.lower()
    print(json.dumps({"status":"READY","observer":"owned AF_PACKET bounded live seal","cap":CAP,"snap":54}),flush=True)
    assert select.select([0],[],[],55)[0],"no owned capture plan"
    tag,token,a,b=sys.stdin.readline().split()
    assert tag=="M0RTO1" and re.fullmatch(r"[0-9]+:1",token)
    a,b=int(a)*1000,int(b)*1000
    wall=time.time_ns();mono=time.monotonic_ns()
    assert b-a==16_000_000_000 and 500_000_000<=a-wall<=50_000_000_000
    taps=[]
    try:
        wait_at(a,wall,mono)
        for dev,d in TAPS:taps.append(Tap(dev,d,host))
        start=time.time_ns()
        assert a<=start<a+1_000_000_000
        print(json.dumps({"status":"TIMED_LISTENING","token":token,"guest_ns":start}),flush=True)
        until=mono+b-wall
        sockets=[t.s for t in taps]
        while time.monotonic_ns()<until:
            left=max(0,(until-time.monotonic_ns())/1e9)
            r,_,_=select.select(sockets,[],[],min(.035,left))
            for t in taps:
                if t.s in r:t.drain_batch(128)
        stop=time.time_ns()
        assert abs(stop-b)<100_000_000,"clock/observer exceeded seal bound"
        # Keep the original two queues; atomically replace their admission filters.
        fds=[t.s.fileno() for t in taps]
        for t in taps:attach(t.s,[(0x06,0,0,0)])
        seal_complete=time.time_ns()
        assert fds==[t.s.fileno() for t in taps]
        deadline=time.monotonic()+2
        while True:
            r,_,_=select.select(sockets,[],[],.075)
            if not r:break
            assert time.monotonic()<deadline,"owned post-seal queues did not drain"
            for t in taps:
                if t.s in r:t.drain_batch(512)
        at_drain=[stats(t.s) for t in taps]
        still,_,_=select.select(sockets,[],[],.075)
        final=[stats(t.s) for t in taps]
        healthy=not still and final==[(0,0),(0,0)] and all(
            t.bad==0 and pair==(t.n,0) for pair,t in zip(at_drain,taps))
    finally:
        for t in taps:t.s.close()
    sameclock=abs((time.time_ns()-wall)-(time.monotonic_ns()-mono))<50_000_000
    lo,hi=start+500_000_000,stop-500_000_000
    assert hi-lo>=10_000_000_000
    frozen=time.time_ns()
    print(json.dumps({"status":"SEALED_WAITING_FOR_EOF","token":token,"sockets_closed":True,
                      "seal_complete_guest_ns":seal_complete,"frozen_guest_ns":frozen}),flush=True)
    assert select.select([0],[],[],75)[0],"no EOF release for sealed observer"
    assert sys.stdin.readline().split()==["M0RTO1_RELEASE",token],"wrong or absent EOF release for sealed observer"
    cold_start=time.time_ns();cold_cpu=time.process_time_ns()
    maps=tuple(t.table() for t in taps)
    report=certify(*maps,lo,hi,False,False)
    healthy=healthy and sameclock and report["matched"]>=64
    write_union(out,maps,start,lo,hi)
    cold_end=time.time_ns();cold_cpu=time.process_time_ns()-cold_cpu
    print(json.dumps({"status":"ROUTE_TWO_TAP_WITNESS" if healthy else "ROUTE_TWO_TAP_INCOMPLETE",
        "observer":"AF_PACKET_OWNED_SEAL", "scope":"one 70s 80M GE20 arm, about 16s observed; header numbers only",
        "tuple":["10.248.82.2",443,host,41031],"pkttypes":[0,4],"kernel":os.uname().release,
        "admission_counts":[[t.n,admitted,drops] for t,(admitted,drops) in zip(taps,at_drain)],
        "stats_after_drain":final,"cap":CAP,"receive_buffers":[t.rmem for t in taps],
        "truncated":[t.bad for t in taps],"invalid_reasons":[t.invalid_reasons for t in taps],
        "nondata":[t.acks for t in taps],"overflow":[int(t.n>=CAP) for t in taps],
        "clock_consistent":sameclock,"sockets_closed":True,"payload_disk_bytes":0,
        "positive_common_s":(hi-lo)/1e9,"clock_ns":[start,lo,hi,stop],"timed_plan":[token,a,b,wall],
        "seal_complete_guest_ns":seal_complete,"cold_after_eof":{"frozen_guest_ns":frozen,
            "start_guest_ns":cold_start,"end_guest_ns":cold_end,"process_cpu_ns":cold_cpu},**report}),flush=True)
    return 0 if healthy else 2

if __name__=="__main__":
    assert len(sys.argv)==3
    sys.exit(run(*sys.argv[1:]))
