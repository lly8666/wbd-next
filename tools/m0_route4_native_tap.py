"""One bounded GE0 pressure observer. Stock libpcap, IPv4/TCP header snapshots only."""
from collections import defaultdict
from pathlib import Path
import ipaddress
import json
import os
import re
import select
import signal
import struct
import subprocess
import sys
import tempfile
import time

from m0_w3_route_taps import certify

CAP=1<<19
TAPS=(("l4router0","in"),("eth0","out"))
PIN_PACKAGE="tcpdump\t4.99.4-3ubuntu4.24.04.1\nlibpcap0.8t64\t1.10.4-4.1ubuntu3.2\n"
KEY=struct.Struct("<IIIII")
UNION=struct.Struct("<IHHIIIIII")
NO_TIME=(1<<32)-1

def pcap(path):
    rows=defaultdict(list);count=0;nondata=0;incompatible=0
    with path.open("rb") as f:
        g=f.read(24)
        endian,unit={b"\xd4\xc3\xb2\xa1":("<",1000),b"\xa1\xb2\xc3\xd4":(">",1000),
                     b"\x4d\x3c\xb2\xa1":("<",1),b"\xa1\xb2\x3c\x4d":(">",1)}[g[:4]]
        assert len(g)==24 and struct.unpack(endian+"II",g[16:24])==(54,1),"unexpected link type/header snap"
        hdr=struct.Struct(endian+"IIII")
        while p:=f.read(hdr.size):
            sec,sub,cap,wire=hdr.unpack(p)
            h=f.read(cap);count+=1
            assert count<=CAP and cap<=54 and wire>=cap and len(h)==cap,"unexpected capture bounds"
            if cap!=54 or h[12:15]!=b"\x08\x00\x45" or h[23]!=6 or (int.from_bytes(h[20:22],"big")&0x3fff):
                incompatible+=1;continue
            off=(h[46]>>4)*4
            total=int.from_bytes(h[16:18],"big")
            if off<20 or total<20+off or wire<14+total:
                incompatible+=1;continue
            n=total-20-off
            if not n:
                nondata+=1;continue
            if off!=20:
                incompatible+=1;continue
            k=(int.from_bytes(h[38:42],"big"),n)
            rows[k].append((sec*1_000_000_000+sub*unit,h[22]))
    return rows,count,nondata,incompatible

def write_union(path,tables,raw_start,lo,hi):
    """Each selected key records both multiplicities, including a real zero."""
    with Path(path).open("wb") as stream:
        stream.write(struct.pack("<4sQQQ",b"RTF2",raw_start,lo,hi))
        for k in tables[0].keys()|tables[1].keys():
            sides=[];edge=False
            for t in tables:
                good=[]
                for stamp,ttl in t.get(k,()):
                    if lo<=stamp<=hi:good.append((stamp,ttl))
                    else:edge=True
                sides.append(good)
            a,b=sides
            flags=int(edge)
            if len(a)==len(b)==1 and (a[0][0]>b[0][0] or a[0][1]!=b[0][1]+1):flags|=2
            def span(x):
                if not x:return NO_TIME,NO_TIME
                stamps=[(t-raw_start)//1000 for t,_ in x]
                assert 0<=min(stamps)<=max(stamps)<NO_TIME
                return min(stamps),max(stamps)
            stream.write(UNION.pack(*k,flags,len(a),len(b),*span(a),*span(b)))

def wait_at(target,wall,mono):
    deadline=mono+target-wall
    while True:
        remain=deadline-time.monotonic_ns()
        if remain<=0:break
        time.sleep(min(remain/1e9,.25))
    assert abs(time.time_ns()-target)<100_000_000,"capture clock did not stay aligned"

def collect(dst,out,mode=""):
    retire=mode=="witness52-retire"
    natural_end=mode in ("witness52-tail","witness52-retire")
    witness=natural_end or mode in ("witness80","witness180")
    timed=natural_end or mode=="witness180"
    quiet_wait_ns=None
    timed_plan=None
    assert ipaddress.IPv4Address(dst).is_private and not ipaddress.IPv4Address(dst).is_loopback
    packages=subprocess.check_output(["dpkg-query","-W","-f=${binary:Package}\\t${Version}\\n","tcpdump","libpcap0.8t64"],text=True,timeout=5)
    assert sorted(x.replace(":amd64","") for x in packages.splitlines())==sorted(PIN_PACKAGE.splitlines()),packages
    assert Path("/usr/bin/tcpdump").is_file()
    if timed:
        print(json.dumps({"status":"READY","capture":"armed only on the owned schedule","cap":CAP,"snap":54}),flush=True)
        assert select.select([0],[],[],55)[0],"no owned timed arm"
        tag,token,a,b=sys.stdin.readline().split()
        assert tag=="M0RTO1" and re.fullmatch(r"[0-9]+:[1-5]",token)
        a,b=int(a)*1000,int(b)*1000
        assert 13_000_000_000<=b-a<=17_500_000_000
        arm_wall=time.time_ns();arm_mono=time.monotonic_ns()
        assert 500_000_000<=a-arm_wall<=145_000_000_000
        timed_plan=[token,a,b,arm_wall]
        wait_at(a,arm_wall,arm_mono)
    # IPv4 min 20 and TCP min 20 guarantee snapshot cannot include payload.
    filt=f"ip and src host 10.248.82.2 and dst host {dst} and tcp src port 443 and tcp dst port 41031 and (ip[0] & 15 >= 5) and (tcp[12] & 240 >= 80)"
    with tempfile.TemporaryDirectory(prefix="m0-own-header-pressure-") as folder:
        root=Path(folder);ps=[]
        try:
            for i,(dev,direction) in enumerate(TAPS):
                log=root/f"{i}.log"
                with log.open("wb") as err:
                    p=subprocess.Popen(["/usr/bin/tcpdump","-n","-p","-i",dev,"-Q",direction,"-y","EN10MB",
                       "-B","16384","-s","54","-c",str(CAP),"-w",str(root/f"{i}.pcap"),filt],
                       stdout=subprocess.DEVNULL,stderr=err,env={**os.environ,"LC_ALL":"C"})
                ps.append((p,log))
            ready=time.monotonic()+7
            while not all("listening on " in log.read_text(errors="replace") for p,log in ps):
                assert time.monotonic()<ready and all(p.poll() is None for p,log in ps),[log.read_text(errors="replace") for p,log in ps]
                time.sleep(.05)
            start=time.time_ns();begin=time.monotonic_ns()
            if timed:
                assert start<a+1_000_000_000,"both tap sockets not listening close to the plan"
                print(json.dumps({"status":"TIMED_LISTENING","token":token,"guest_ns":start}),flush=True)
                if natural_end:
                    # Bound extent by the owned arm and CAP, but close only
                    # after real EOF + a matching quiet, empty qdisc receipt.
                    hard=arm_mono+a-arm_wall+24_000_000_000
                    rem=max(0,(hard-time.monotonic_ns())/1e9)
                    assert select.select([0],[],[],rem)[0],"no complete natural EOF observation"
                    assert sys.stdin.buffer.readline()==b"stop\n","natural-end capture aborted"
                else:wait_at(b,arm_wall,arm_mono)
            else:
                print(json.dumps({"status":"READY","capture":"pinned libpcap","cap":CAP,"snap":54,"kernel":os.uname().release}),flush=True)
                if not select.select([0],[],[],65 if witness else 50)[0] or sys.stdin.buffer.readline().strip()!=b"stop":
                    raise RuntimeError("no authorized owned pressure Stop")
            stop=time.time_ns()
            if retire:
                # tcpdump 4.99.4 uses a 1000ms read timeout unless overridden.
                # After the proven quiet tail, allow the final partial block
                # to retire; the unchanged exact capture-count gate decides.
                wait_start=time.monotonic_ns();time.sleep(1.35)
                quiet_wait_ns=time.monotonic_ns()-wait_start
            elif not timed or natural_end:time.sleep(.35 if natural_end else .65)
            deadline=time.monotonic()+7;stats=[]
            for p,log in ps:
                assert p.poll() is None,"capture exhausted or exited before Stop"
                p.send_signal(signal.SIGINT)
            for p,log in ps:
                assert p.wait(max(.1,deadline-time.monotonic()))==0,log.read_text(errors="replace")
                m=re.search(r"(?m)^(\d+) packets captured\n(\d+) packets received by filter\n(\d+) packets dropped by kernel(?:\n|$)",log.read_text())
                assert m,log.read_text(errors="replace")
                stats.append(tuple(map(int,m.groups())))
            a,n0,ack0,bad0=pcap(root/"0.pcap");b,n1,ack1,bad1=pcap(root/"1.pcap")
            lo,hi=start+500_000_000,stop-500_000_000
            sameclock=abs((time.time_ns()-start)-(time.monotonic_ns()-begin))<50_000_000
            join=certify(a,b,lo,hi,True,True)
            assert hi-lo>=10_000_000_000
            healthy=(stats==[(n0,n0,0),(n1,n1,0)] and max(n0,n1)<CAP and not (bad0 or bad1) and sameclock)
            if witness:
                write_union(out,(a,b),start,lo,hi)
                ok=healthy and join["matched"]>=64
                join.pop("keys");join.pop("ambiguous_keys")
            else:
                ok=healthy and join["matched"]>=64 and join["unmatched"]==join["order_or_ttl"]==0
                with Path(out).open("wb") as stream:
                    stream.write(b"RTF1")
                    for k in join.pop("keys"):stream.write(KEY.pack(*k,1,1,0))
                    for k,(x,y) in join.pop("ambiguous_keys"):stream.write(KEY.pack(*k,x,y,1))
        finally:
            for p,_ in ps:
                if p.poll() is None:p.kill();p.wait(3)
    print(json.dumps({"status":("ROUTE_TWO_TAP_WITNESS" if witness else "ROUTE_TWO_TAP_POSITIVE") if ok else "ROUTE_TWO_TAP_INCOMPLETE",
       **({"clock_ns":[start,lo,hi,stop],"union_row_width":UNION.size} if witness else {}),
       **({"timed_plan":timed_plan,"natural_end":natural_end} if timed else {}),
       **({"post_quiet_wait_ns":quiet_wait_ns} if retire else {}),
      "scope":"one owned 80M GE20 short witness, header snap54" if witness else "12s owned 100M GE0 pressure only, header snap54","kernel":os.uname().release,
      "tuple":["10.248.82.2",443,dst,41031],"pkttypes":[0,4],"pcap_stats":stats,
      "packets_and_drops":[[x,z] for x,y,z in stats],"data_rows":[n0-ack0,n1-ack1],
      "truncated":[bad0,bad1],"overflow":[int(n0>=CAP),int(n1>=CAP)],"positive_common_s":(hi-lo)/1e9,
      "clock_consistent":sameclock,"sockets_closed":True,"pcap_deleted":True,**join}),flush=True)
    return 0 if ok else 2

if __name__=="__main__":
    assert sys.argv[3:] in ([],["witness80"],["witness180"],["witness52-tail"],["witness52-retire"])
    sys.exit(collect(sys.argv[1],sys.argv[2],sys.argv[3] if len(sys.argv)==4 else ""))
