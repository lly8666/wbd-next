#!/usr/bin/env python3
"""Fixture-only UDP sequence observation on the three existing native interfaces."""
import re,signal,struct
from m0_dual_tcp_lane_stress_udp import expand,ranges

def read_pcap(path):
    up=set();down=set()
    with path.open("rb") as f:
        header=f.read(24)
        endian={b"\xd4\xc3\xb2\xa1":"<",b"\xa1\xb2\xc3\xd4":">",
                b"\x4d\x3c\xb2\xa1":"<",b"\xa1\xb2\x3c\x4d":">"}[header[:4]]
        link=struct.unpack_from(endian+"I",header,20)[0]&0xffff
        offset={1:14,101:0,228:0,113:16,276:20}[link]
        while True:
            record=f.read(16)
            if not record:break
            n=struct.unpack_from(endian+"I",record,8)[0]
            p=f.read(n)[offset:]
            if len(p)<28 or p[0]>>4!=4 or p[9]!=17:continue
            ihl=(p[0]&15)*4
            if len(p)<ihl+16:continue
            src,dst,udp_len=struct.unpack_from("!HHH",p,ihl)
            if udp_len!=1008:continue
            seq=struct.unpack_from("!Q",p,ihl+8)[0]
            if dst==5403:up.add(seq)
            if src==5403:down.add(seq)
    return up,down

class Capture:
    def __init__(self,h,d):
        self.h=h;self.d=d;self.processes={}
    def start(self):
        for name,space,dev in (("client",self.h.C,"wbdc0"),("server",self.h.S,"wbds0"),("origin",self.h.T,"app0")):
            p=self.h.spawn(space,self.d/(name+"-udp-pcap.log"),"tcpdump","-p","-n","-i",dev,"-s","96","-B","4096","-w",self.d/(name+"-udp.pcap"),"ip and udp port 5403")
            self.processes[name]=p
            self.h.until(p,lambda:"listening on" in p.fixture_log.read_text(errors="replace"))
    def stop(self):
        for p in self.processes.values():
            if p.poll() is None:
                p.send_signal(signal.SIGINT);p.wait(timeout=10)
    def finish(self,c,s):
        self.stop()
        observed={name:read_pcap(self.d/(name+"-udp.pcap")) for name in self.processes}
        drops={};returncodes={}
        for name,p in self.processes.items():
            m=re.search(r"(\d+) packets dropped by kernel",p.fixture_log.read_text(errors="replace"))
            drops[name]=int(m.group(1)) if m else None
            returncodes[name]=p.returncode
        up=[("app_sent",expand(c["sent_ranges"])),("client_tun",observed["client"][0]),("server_tun",observed["server"][0]),("origin_nic",observed["origin"][0]),("origin_app",expand(s["seen_ranges"]))]
        down=[("origin_echo",expand(s["echoed_ranges"])),("origin_nic",observed["origin"][1]),("server_tun",observed["server"][1]),("client_tun",observed["client"][1]),("client_app",expand(c["received_ranges"]))]
        def classify(stages):
            return {"counts":{k:len(v) for k,v in stages},
                    "adjacent":[{"from":a,"to":b,"missing_ranges":ranges(x-y),"unexpected_ranges":ranges(y-x)} for (a,x),(b,y) in zip(stages,stages[1:])],
                    "app_missing":[{"seq":i,"seen_at":[k for k,v in stages if i in v]} for i in sorted(stages[0][1]-stages[-1][1])]}
        return {"capture_drops":drops,"capture_rc":returncodes,
                "capture_qualified":all(x==0 for x in drops.values()) and all(x==0 for x in returncodes.values()),
                "up":classify(up),"down":classify(down),
                "scope":"Fixture-only interface observations, not an exact internal M1/M4 or driver identity; capture may perturb scheduling. No inference from absent packet if capture unqualified."}
