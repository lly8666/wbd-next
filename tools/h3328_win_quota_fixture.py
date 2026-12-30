"""Fixture-only H3328 dual actual process CPU caps and wire witnesses."""
import ctypes as c
from ctypes import wintypes as w
import json
import os
from pathlib import Path
import re
import subprocess
import time

ROOT=Path("result/h3328-win-cpu-calibration.json")
CAL_RATIO=.55
MIN_CORES=.25


def call(argv):
    return subprocess.check_output(argv,text=True,encoding="utf-8",errors="strict",timeout=30)

GUEST_SETUP=r"""
from pathlib import Path as P
import sys,os,json,re,subprocess
pid=int(sys.argv[1]); host=sys.argv[2]; peer=sys.argv[3]; ns=sys.argv[4]
assert os.path.basename(os.readlink(f"/proc/{pid}/exe"))=="wbd-v4-server"
dev="l4router0"
def tc(*a):return subprocess.check_output(["tc",*a],text=True,timeout=5)
prev=json.loads(tc("-j","qdisc","show","dev",dev))
assert all(x.get("kind") not in ("clsact","ingress","netem","tbf","htb","prio") for x in prev),prev
assert not json.loads(tc("-j","filter","show","dev",dev))
# Preserve the historical no-GRO/GSO/TSO condition on fixture veth only.
for prefix,name in (([],dev),(["ip","netns","exec",ns],"wan0")):
    current=subprocess.check_output([*prefix,"ethtool","-k",name],text=True)
    for short,long in (("gro","generic-receive-offload"),("gso","generic-segmentation-offload"),("tso","tcp-segmentation-offload")):
        if re.search(r"(?m)^"+long+r": on\b",current):subprocess.check_call([*prefix,"ethtool","-K",name,short,"off"],stdout=subprocess.DEVNULL)
tc("qdisc","add","dev",dev,"clsact")
try:
    # One fixed pass-only classifier each direction on fixture-owned veth.
    tc("filter","add","dev",dev,"egress","protocol","ipv6","pref","41828","flower","skip_hw","ip_proto","tcp","src_ip",host+"/128","dst_ip",peer+"/128","dst_port","443","action","gact","pass")
    tc("filter","add","dev",dev,"ingress","protocol","ipv6","pref","41828","flower","skip_hw","ip_proto","tcp","src_ip",peer+"/128","dst_ip",host+"/128","src_port","443","action","gact","pass")
except BaseException:
    tc("qdisc","del","dev",dev,"clsact")
    raise
print(json.dumps(dict(pid=pid,host=host,peer=peer,prior_qdisc=prev,dev=dev,scope="pass-only exact IPv6 TCP443 on fixture-owned WSL path, no queue shaping")))
"""
GUEST_SNAPSHOT=r"""
import json,os,sys,subprocess,time,ipaddress,re
from pathlib import Path as P
pid=int(sys.argv[1]); ns=sys.argv[2]; host=sys.argv[3]; peer=sys.argv[4]
assert os.path.basename(os.readlink(f"/proc/{pid}/exe"))=="wbd-v4-server"
p=P(f"/proc/{pid}/stat").read_text().rsplit(")",1)[1].split()
cpu_seconds=(int(p[11])+int(p[12]))/os.sysconf("SC_CLK_TCK"); t=time.monotonic()
def cmd(prefix,*argv):return subprocess.check_output([*prefix,*argv],text=True,timeout=5)
links={}
for dev,prefix in (("eth0",[]),("l4router0",[]),("wan0",["ip","netns","exec",ns])):
    ip,=json.loads(cmd(prefix,"ip","-s","-j","link","show","dev",dev)); stats=ip.get("stats64") or ip["stats"]
    counters={d+"_"+k:int(stats[d][k]) for d in ("rx","tx") for k in ("bytes","packets","dropped","errors")}
    q=json.loads(cmd(prefix,"tc","-s","-j","qdisc","show","dev",dev))
    filters={"root":json.loads(cmd(prefix,"tc","-s","-j","filter","show","dev",dev))}
    if any(x.get("kind") in ("clsact","ingress") for x in q):filters["ingress"]=json.loads(cmd(prefix,"tc","-s","-j","filter","show","dev",dev,"ingress"))
    if any(x.get("kind")=="clsact" for x in q):filters["egress"]=json.loads(cmd(prefix,"tc","-s","-j","filter","show","dev",dev,"egress"))
    ordinary={"noqueue","mq","pfifo_fast","fq_codel","fq","pfifo","bfifo"}
    # H3303 historical Fixed Normal audit owns read-only pref41803 counters
    # on these ingress edges. Allow exclusively the exact pass-only selector.
    historical=False
    if dev in ("eth0","wan0") and filters.get("ingress") and not filters.get("egress"):
        hist=filters["ingress"]
        fs=[x for x in hist if x.get("kind")=="flower" and x.get("options",{}).get("keys")]
        if len(fs)==1 and all(x.get("kind")=="flower" and x.get("pref")==41803 for x in hist):
            op=fs[0]["options"];k=op["keys"];acts=op.get("actions",[])
            def exact_ip(value,address):
                n=ipaddress.ip_network(str(value),strict=False);return n.num_addresses==1 and n.network_address==ipaddress.ip_address(address)
            historical=(k.get("ip_proto") in ("tcp",6,"6") and exact_ip(k["src_ip"],host) and exact_ip(k["dst_ip"],peer) and str(k.get("src_port"))=="41031" and str(k.get("dst_port"))=="443" and len(acts)==1 and acts[0].get("kind")=="gact" and acts[0].get("control_action",{}).get("type") in ("pass","ok"))
    allowed=ordinary|({"clsact"} if dev=="l4router0" or historical else set())
    clean=all(x.get("kind") in allowed for x in q) and not filters["root"] and (dev=="l4router0" or historical or not any(filters.values()))
    links[dev]=dict(counters=counters,qdisc=q,filters=filters,clean=clean,historical_h3303_pass_only=historical,qdisc_drops=sum(int(x.get("drops",x.get("stats",{}).get("drops",0))) for x in q))
    if dev in ("l4router0","wan0"):
        links[dev]["offload"]=cmd(prefix,"ethtool","-k",dev)
        links[dev]["offload_clean"]=all(re.search(r"(?m)^"+k+r": off\b",links[dev]["offload"]) is not None for k in ("generic-receive-offload","generic-segmentation-offload","tcp-segmentation-offload"))
def wire(side,src,dst,port):
    rows=links["l4router0"]["filters"][side]
    fs=[x for x in rows if x.get("kind")=="flower" and x.get("options",{}).get("keys")]
    assert len(fs)==1 and all(x.get("kind")=="flower" and x.get("pref")==41828 for x in rows),rows
    op=fs[0]["options"];k=op["keys"]
    def same(v,a):
        n=ipaddress.ip_network(str(v),strict=False);return n.num_addresses==1 and n.network_address==ipaddress.ip_address(a)
    assert k["ip_proto"] in ("tcp",6,"6") and same(k["src_ip"],src) and same(k["dst_ip"],dst) and str(k[port])=="443",k
    acts=op["actions"]; assert len(acts)==1 and acts[0]["kind"]=="gact",acts
    act=acts[0]
    assert act.get("control_action",{}).get("type") in ("pass","ok"),act
    stat=act["stats"]
    assert all(x in stat for x in ("bytes","packets","drops")),stat
    return dict(bytes=int(stat["bytes"]),packets=int(stat["packets"]),drops=int(stat["drops"]),selector=k,action=act["control_action"])
import re
outer=dict(up=wire("egress",host,peer,"dst_port"),down=wire("ingress",peer,host,"src_port"))
softnet=[list(map(lambda x:int(x,16),l.split()[:3])) for l in P("/proc/net/softnet_stat").read_text().splitlines()]
cg=[l[3:] for l in P(f"/proc/{pid}/cgroup").read_text().splitlines() if l.startswith("0::")]
cgroup=None
if len(cg)==1:
    cp=P("/sys/fs/cgroup")/cg[0].lstrip("/")
    if (cp/"cpu.max").exists():cgroup=dict(path=cg[0],cpu_max=(cp/"cpu.max").read_text().strip(),stat=(cp/"cpu.stat").read_text())
print(json.dumps(dict(cpu_s=cpu_seconds,t=t,done=time.monotonic(),starttime=p[19],cgroup=cgroup,links=links,outer=outer,softnet=softnet,proc_stat=P("/proc/stat").read_text())))
"""
GUEST_CLEAN=r"""
import subprocess,json,sys
dev="l4router0"
subprocess.check_call(["tc","qdisc","del","dev",dev,"clsact"])
rows=json.loads(subprocess.check_output(["tc","-j","qdisc","show","dev",dev],text=True))
assert all(x.get("kind")!="clsact" for x in rows),rows
"""

class CpuCaps:
    def __init__(self,out,win_pid,wsl_base,server_cmd,topo):
        self.arm=os.environ["H3328_COMPARE_ARM"]
        assert self.arm in ("base","cap")
        self.win_pid=int(win_pid);self.guest_pid=int((out/"linux-server.pid").read_text().strip())
        self.wsl_base=wsl_base;self.ns=topo["namespace"];self.host=topo["host"];self.peer=topo["endpoint"]
        assert re.fullmatch(r"[A-Za-z0-9_.-]+",self.ns)
        self.k=c.WinDLL("kernel32",use_last_error=True);k=self.k
        k.OpenProcess.argtypes=(w.DWORD,w.BOOL,w.DWORD);k.OpenProcess.restype=w.HANDLE
        k.CreateJobObjectW.argtypes=(c.c_void_p,w.LPCWSTR);k.CreateJobObjectW.restype=w.HANDLE
        k.CloseHandle.argtypes=(w.HANDLE,);k.CloseHandle.restype=w.BOOL
        k.AssignProcessToJobObject.argtypes=(w.HANDLE,w.HANDLE);k.AssignProcessToJobObject.restype=w.BOOL
        k.IsProcessInJob.argtypes=(w.HANDLE,w.HANDLE,c.POINTER(w.BOOL));k.IsProcessInJob.restype=w.BOOL
        k.SetInformationJobObject.argtypes=(w.HANDLE,c.c_int,c.c_void_p,w.DWORD);k.SetInformationJobObject.restype=w.BOOL
        k.QueryInformationJobObject.argtypes=(w.HANDLE,c.c_int,c.c_void_p,w.DWORD,c.POINTER(w.DWORD));k.QueryInformationJobObject.restype=w.BOOL
        k.GetActiveProcessorCount.argtypes=(w.WORD,);k.GetActiveProcessorCount.restype=w.DWORD
        k.GetProcessTimes.argtypes=(w.HANDLE,*([c.POINTER(w.FILETIME)]*4));k.GetProcessTimes.restype=w.BOOL
        k.QueryFullProcessImageNameW.argtypes=(w.HANDLE,w.DWORD,w.LPWSTR,c.POINTER(w.DWORD));k.QueryFullProcessImageNameW.restype=w.BOOL
        class Rate(c.Structure):_fields_=[("flags",w.DWORD),("rate",w.DWORD)]
        self.Rate=Rate;self.job=None;self.proc=None;self.guest=None;self.rate=0;self.cal=None
        self.ncpu=int(k.GetActiveProcessorCount(0xffff));assert self.ncpu>0
        self.cell=os.environ["H3328_CELL"]
        if self.arm=="cap":
            cal=json.loads(ROOT.read_text(encoding="utf-8"))
            assert all(cal[k]==v for k,v in (("run",os.environ["GITHUB_RUN_ID"]),("cell",self.cell),("source",os.environ["PRODUCT_SOURCE"]),("ncpu",self.ncpu)))
            self.cal=cal
            wc=max(MIN_CORES,cal["win_core"]*CAL_RATIO)
            self.rate=max(1,min(10000,round(10000*wc/self.ncpu)))
        self.receipt=dict(arm=self.arm,cell=self.cell,win_pid=self.win_pid,guest_pid=self.guest_pid,host_logical_cpu=self.ncpu,
                          win_requested_rate=self.rate,win_expected_cores=self.rate*self.ncpu/10000 if self.rate else None,
                          calibrated_ratio=CAL_RATIO,linux_quota_unchanged=True,scope="only actual WBD user-mode process, not kernel/driver/DPC/WSL",
                          snapshots={})
    def check(self,v):
        if not v:raise c.WinError(c.get_last_error())
    def win_membership(self,job):
        inside=w.BOOL();self.check(self.k.IsProcessInJob(self.proc,job,c.byref(inside)));return bool(inside.value)
    def win_readback(self):
        if not self.job:return None
        got=self.Rate();n=w.DWORD()
        self.check(self.k.QueryInformationJobObject(self.job,15,c.byref(got),c.sizeof(got),c.byref(n)))
        member=self.win_membership(self.job);assert got.flags==5 and got.rate==self.rate and member,(got.flags,got.rate,member)
        return dict(flags=int(got.flags),cpu_rate=int(got.rate),member=member)
    def start(self):
        self.proc=self.k.OpenProcess(0x1101,False,self.win_pid);self.check(self.proc)
        name=c.create_unicode_buffer(32768);n=w.DWORD(len(name));self.check(self.k.QueryFullProcessImageNameW(self.proc,0,name,c.byref(n)))
        binary=Path(name.value).name.lower();assert binary in ("wbd-client.exe","wbd-client-embedded.exe"),binary
        self.receipt["win_binary"]=binary;self.receipt["already_in_parent_job"]=self.win_membership(None)
        if self.rate:
            self.job=self.k.CreateJobObjectW(None,None);self.check(self.job)
            value=self.Rate(5,self.rate)
            self.check(self.k.SetInformationJobObject(self.job,15,c.byref(value),c.sizeof(value)))
            self.check(self.k.AssignProcessToJobObject(self.job,self.proc));self.receipt["win_setup"]=self.win_readback()
        self.guest=json.loads(call([*self.wsl_base,"python3","-c",GUEST_SETUP,str(self.guest_pid),self.host,self.peer,self.ns]))
        self.receipt["guest_classifier_setup"]=self.guest
    def ticks(self):
        a,b,k,u=(w.FILETIME() for _ in range(4));self.check(self.k.GetProcessTimes(self.proc,c.byref(a),c.byref(b),c.byref(k),c.byref(u)))
        def v(x):return (int(x.dwHighDateTime)<<32)|int(x.dwLowDateTime)
        return dict(created=v(a),cpu_s=(v(k)+v(u))/1e7,t=time.monotonic())
    def capture(self,label):
        snap=dict(win=self.ticks(),win_job=self.win_readback())
        snap["guest"]=json.loads(call([*self.wsl_base,"python3","-c",GUEST_SNAPSHOT,str(self.guest_pid),self.ns,self.host,self.peer]))
        # Physical Windows adapter totals are optional host-global context.
        # Actual same-scope WBD denominator is exact TCP443 path counter.
        self.receipt["snapshots"][label]=snap
    def finish(self):
        a,b=[self.receipt["snapshots"][k] for k in ("begin","end")]
        assert a["win"]["created"]==b["win"]["created"] and a["guest"]["starttime"]==b["guest"]["starttime"]
        def delta(x,y,keys):
            d={k:y[k]-x[k] for k in keys};assert min(d.values())>=0,d;return d
        keys=("rx_bytes","tx_bytes","rx_packets","tx_packets","rx_dropped","tx_dropped","rx_errors","tx_errors")
        links={}
        for dev in ("eth0","l4router0","wan0"):
            x,y=a["guest"]["links"][dev],b["guest"]["links"][dev];d=delta(x["counters"],y["counters"],keys)
            d.update(clean_before_after=x["clean"] and y["clean"],qdisc_drops=y["qdisc_drops"]-x["qdisc_drops"],
                     qdisc_before=[qq.get("kind") for qq in x["qdisc"]],qdisc_after=[qq.get("kind") for qq in y["qdisc"]],
                     historical_h3303_pass_only=x["historical_h3303_pass_only"] and y["historical_h3303_pass_only"])
            if d["historical_h3303_pass_only"]:
                d["historical_selector"]=[{"keys":f["options"]["keys"],"action":f["options"]["actions"][0]["control_action"]} for f in y["filters"]["ingress"] if f.get("options",{}).get("keys")]
            if dev in ("l4router0","wan0"):d["offload_clean"]=x["offload_clean"] and y["offload_clean"]
            links[dev]=d
        exact_wire={}
        for side in ("up","down"):
            x,y=a["guest"]["outer"][side],b["guest"]["outer"][side]
            assert x["selector"]==y["selector"] and x["action"]==y["action"]
            exact_wire[side]=dict(delta(x,y,("bytes","packets","drops")),selector=y["selector"],action=y["action"])
        w_cpu=b["win"]["cpu_s"]-a["win"]["cpu_s"];w_span=b["win"]["t"]-a["win"]["t"]
        l_cpu=b["guest"]["cpu_s"]-a["guest"]["cpu_s"];l_span=b["guest"]["t"]-a["guest"]["t"]
        assert min(w_cpu,l_cpu,w_span,l_span)>0
        win_core=w_cpu/w_span;linux_core=l_cpu/l_span
        softnet=[sum(b["guest"]["softnet"][i][k]-a["guest"]["softnet"][i][k] for i in range(len(a["guest"]["softnet"]))) for k in (1,2)]
        flags=[];cap_flags=[]
        if any(not x["clean_before_after"] or x["qdisc_drops"]!=0 or any(x[k] for k in ("rx_dropped","tx_dropped","rx_errors","tx_errors")) for x in links.values()):flags.append("linux_link_or_qdisc")
        if any(not x.get("offload_clean",True) for x in links.values()):flags.append("fixture_offload")
        if softnet[0]:flags.append("guest_global_softnet_drop")
        if softnet[1]:flags.append("guest_global_softnet_time_squeeze")
        if any(x["drops"] or min(x["bytes"],x["packets"])<=0 for x in exact_wire.values()):flags.append("exact_classifier_path_drops_or_empty")
        seconds=int(os.environ["H3310_FORMAL_SECONDS"]);assert seconds==60
        if not (seconds-2<=w_span<=seconds+2 and seconds-2<=l_span<=seconds+2):flags.append("formal_boundary_skew")
        if self.rate:
            exp=self.receipt["win_expected_cores"]
            if win_core>exp*1.15:cap_flags.append("windows_cpu_cap_exceeded")
            if win_core<exp*.80:cap_flags.append("client_below_cap")
            if win_core>=self.cal["win_core"]*.85:cap_flags.append("insufficient_real_cpu_reduction")
        wire_bytes=sum(x["bytes"] for x in exact_wire.values())
        formal=dict(win_cpu_s=w_cpu,win_span_s=w_span,win_core=win_core,linux_cpu_s=l_cpu,linux_span_s=l_span,linux_core=linux_core,
                    linux_links=links,guest_global_softnet_dropped=softnet[0],guest_global_softnet_time_squeeze=softnet[1],exact_outer_wire=exact_wire,
                    peer_path_cpu_s_per_GiB=w_cpu*2**30/wire_bytes if wire_bytes else None,
                    qualified_same_scope_cpu_s_per_GiB=w_cpu*2**30/wire_bytes if wire_bytes and not flags else None,
                    peer_cpu_s_per_GiB=l_cpu*2**30/wire_bytes if wire_bytes else None,
                    scope="exact pass-only TCP443 tc skb byte counters on l4router0, same Layer2/Layer3 kernel accounting both backends; actual path-delivered bytes, not driver TX claim; direct echo excluded; eth0/softnet host-global noncausal",
                    flags=flags,cap_flags=cap_flags,baseline_core=self.cal["win_core"] if self.cal else None)
        self.receipt["formal"]=formal
        if self.arm=="base":
            data=dict(run=os.environ["GITHUB_RUN_ID"],cell=self.cell,source=os.environ["PRODUCT_SOURCE"],ncpu=self.ncpu,win_core=win_core,linux_core=linux_core)
            ROOT.write_text(json.dumps(data,indent=2)+"\n",encoding="utf-8")
        return self.receipt
    def close(self):
        try:
            if self.guest:call([*self.wsl_base,"python3","-c",GUEST_CLEAN])
        finally:
            if self.proc:self.k.CloseHandle(self.proc);self.proc=None
            if self.job:self.k.CloseHandle(self.job);self.job=None
