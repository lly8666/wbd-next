"""Count only the fixture's owned IPv4 outer TCP tuple, without payload capture."""
import ipaddress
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
    else:raise ValueError(action)
    print(json.dumps(res))
