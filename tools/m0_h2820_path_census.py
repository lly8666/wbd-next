"""Count only the fixture's owned IPv4 outer TCP tuple, without payload capture."""
import ipaddress
import base64
import os
import json
import re
import sys
import time
import m0_h2228_three_runner_relay as h

def stages(src,dst,port):
    # The no-target iptables rule only increments counters and continues.
    # Do not change accept/drop policy, offload settings, queues or product code.
    prefix=["-p","tcp","-s",src+"/32","-d",dst+"/32","--sport",port,"--dport","443"]
    return [
        ("wsl_eth0_pre",h.root,"PREROUTING",["-i","eth0",*prefix]),
        ("wsl_forward_to_router",h.root,"FORWARD",["-i","eth0","-o","l4router0",*prefix]),
        ("server_wan0_pre",lambda *x,**kw:h.ns(h.NODE,*x,**kw),"PREROUTING",["-i","wan0",*prefix]),
    ]

def tag(stage,port):
    return "WBD_H2820_"+stage+"_"+port

def rule(stage,port,action):
    name,run,chain,match=stage
    return run("iptables","-w","5","-t","mangle",action,chain,*match,
               "-m","comment","--comment",tag(name,port),allow_fail=(action in ("-C","-D")))

def close(st,port):
    out={}
    for stage in reversed(st):
        name=stage[0]
        if rule(stage,port,"-C").returncode==0:
            rule(stage,port,"-D")
        out[name]=rule(stage,port,"-C").returncode!=0
    return out

def open_(st,port):
    for stage in st:
        assert rule(stage,port,"-C").returncode!=0,"counter already exists"
    owned=[]
    try:
        for stage in st:
            rule(stage,port,"-A")
            owned.append(stage)
        return snap(st,port,True)
    except BaseException:
        close(owned,port)
        raise

def count(stage,port):
    name,run,chain,_=stage
    s=run("iptables-save","-c","-t","mangle").stdout
    rows=[line for line in s.splitlines() if line.startswith("[") and ("--comment "+tag(name,port) in line or '--comment "'+tag(name,port)+'"' in line)]
    assert len(rows)==1,(name,len(rows))
    m=re.match(r"^\[(\d+):(\d+)\]",rows[0])
    assert m,name
    return {"packets":int(m[1]),"bytes":int(m[2])}

def snap(st,port,initial=False):
    begin=time.monotonic_ns()
    counters={stage[0]:count(stage,port) for stage in st}
    links={}
    for name,run,dev in (("wsl_eth0",h.root,"eth0"),("router_veth",h.root,"l4router0"),("server_wan0",lambda *x,**kw:h.ns(h.NODE,*x,**kw),"wan0")):
        links[name]=json.loads(run("ip","-s","-j","link","show","dev",dev).stdout)[0].get("stats64")
    qdiscs={}
    for dev in ("l4router0","eth0"):
        for item in json.loads(h.root("tc","-s","-j","qdisc","show","dev",dev).stdout):
            if item["kind"]=="netem" and item.get("handle")=="42:":
                qdiscs[dev]={k:item.get(k) for k in ("packets","bytes","drops","qlen","backlog","handle","options")}
    result={"begin_ns":begin,"end_ns":time.monotonic_ns(),"counters":counters,"link_stats64":links,"qdiscs":qdiscs}
    result["backlog_limit"]=int(h.root("sysctl","-n","net.core.netdev_max_backlog").stdout.strip())
    result["softnet"]=[list(map(lambda x:int(x,16),line.split()[:3])) for line in h.root("cat","/proc/net/softnet_stat").stdout.splitlines()]
    result["veth_driver_stats"]={name:run("ethtool","-S",dev,allow_fail=True).stdout for name,run,dev in (("router_veth",h.root,"l4router0"),("server_wan0",lambda *x,**kw:h.ns(h.NODE,*x,**kw),"wan0"))}
    if initial:
        result["kernel"]=h.root("uname","-r").stdout.strip()
        result["netdev_budget"]={k:h.root("sysctl","-n","net.core."+k,allow_fail=True).stdout.strip() for k in ("netdev_budget","netdev_budget_usecs")}
        result["offloads"]={name:run("ethtool","-k",dev,allow_fail=True).stdout for name,run,dev in (("wsl_eth0",h.root,"eth0"),("router_veth",h.root,"l4router0"),("server_wan0",lambda *x,**kw:h.ns(h.NODE,*x,**kw),"wan0"))}
    return result

# Linux receive packet steering is a guest-fixture intervention only.
RPS_SCRIPT = r'''
import json,pathlib,sys
dev,action,arg=sys.argv[1:]
root=pathlib.Path("/sys/class/net")/dev
paths=sorted(root.glob("queues/rx-*/rps_cpus"))
if not paths:raise RuntimeError("RPS_UNAVAILABLE "+dev)
def read():
    return {str(p.parent.name):p.read_text().strip() for p in paths}
if action=="write":
    masks=json.loads(arg)
    assert set(masks)==set(read()),(dev,list(masks),list(read()))
    for p in paths:p.write_text(masks[p.parent.name]+"\n")
print(json.dumps(read()))
'''
def rps_read():
    out={}
    for name,run,dev in (("eth0",h.root,"eth0"),("wan0",lambda *x,**kw:h.ns(h.NODE,*x,**kw),"wan0")):
        out[name]=json.loads(run("python3","-c",RPS_SCRIPT,dev,"read","{}").stdout)
    return out

def rps_write(config):
    for name,run,dev in (("eth0",h.root,"eth0"),("wan0",lambda *x,**kw:h.ns(h.NODE,*x,**kw),"wan0")):
        masks=config[name]
        run("python3","-c",RPS_SCRIPT,dev,"write",json.dumps(masks))
    observed=rps_read()
    def normalize(x):
        return {dev:{k:int(v.replace(",",""),16) for k,v in q.items()} for dev,q in x.items()}
    assert normalize(observed)==normalize(config),(observed,config)
    return observed

def rps_trial(split):
    original=rps_read()
    cpus=sorted(os.sched_getaffinity(0))
    assert len(cpus)>=2 and max(cpus)<32,cpus
    a,b=cpus[0],cpus[len(cpus)//2]
    target={"eth0":{q:format(1<<a,"x") for q in original["eth0"]},
            "wan0":{q:format(1<<(b if split else a),"x") for q in original["wan0"]}}
    try:
        actual=rps_write(target)
    except BaseException:
        rps_write(original)
        raise
    return {"original":original,"target":target,"readback":actual,
            "eth_cpu":a,"wan_cpu":b if split else a,"available_cpus":cpus,
            "restore_token":base64.urlsafe_b64encode(json.dumps(original).encode()).decode().rstrip("=")}


if __name__=="__main__":
    action,src,dst,port=sys.argv[1:]
    assert ipaddress.ip_address(src).is_private and dst=="10.248.82.2" and 41031<=int(port)<=41160
    st=stages(src,dst,port)
    if action=="open":res=open_(st,port)
    elif action=="snap":res=snap(st,port)
    elif action=="close":res=close(st,port)
    elif action.startswith("backlog-"):
        value=int(action.split("-",1)[1]);assert 1<=value<=1048576
        h.root("sysctl","-w","net.core.netdev_max_backlog="+str(value))
        res={"actual":int(h.root("sysctl","-n","net.core.netdev_max_backlog").stdout.strip())}
    elif action=="rps-same":res=rps_trial(False)
    elif action=="rps-split":res=rps_trial(True)
    elif action=="rps-read":res=rps_read()
    elif action.startswith("rps-restore-"):
        token=action.removeprefix("rps-restore-");res=rps_write(json.loads(base64.urlsafe_b64decode(token+"="*((-len(token))%4))))
    else:raise ValueError(action)
    print(json.dumps(res))
