"""Same hosted runner: scoped WSL forwarding path outside the Linux L4 endpoint."""
import json,sys,time
import m0_h2228_three_runner_relay as h

VETH="l4router0"
WAN="wan0"
GW="10.248.82.1"
PEER="10.248.82.2"
QDEVS=(VETH,"eth0")  # Windows -> Linux, Linux -> Windows
LIMIT=262144
OUTER_PORT="443"
_owned=False
_forwarding=None

def configure(host,*,layout_only=False):
    global _owned,_forwarding
    if not layout_only:_forwarding=h.root("sysctl","-n","net.ipv4.conf.eth0.forwarding").stdout.strip()
    h.root("ip","netns","add",h.NODE);_owned=True
    h.root("ip","link","add",VETH,"type","veth","peer","name",WAN,"netns",h.NODE)
    h.root("ip","addr","add",GW+"/30","dev",VETH)
    h.root("ip","link","set",VETH,"up")
    def run(*a):return h.ns(h.NODE,*a).stdout
    run("ip","link","set","lo","up")
    run("ip","addr","add",PEER+"/30","dev",WAN)
    run("ip","link","set",WAN,"up")
    run("ip","route","add",host+"/32","via",GW,"dev",WAN)
    if layout_only:return
    run("iptables","-A","OUTPUT","-o",WAN,"-p","tcp","--sport",OUTER_PORT,"--tcp-flags","RST","RST","-j","DROP")
    for dev in QDEVS:h.root("sysctl","-qw","net.ipv4.conf."+dev+".forwarding=1")
    run("ping","-c","1","-W","2",GW)
    nh=json.loads(run("ip","-j","neigh","show","to",GW,"dev",WAN))[0]
    inside=json.loads(run("ip","-j","route","get",host))[0]
    toward_server,toward_win=[json.loads(h.root("ip","-j","route","get",dst).stdout)[0] for dst in (PEER,host)]
    assert nh["lladdr"] and inside["gateway"]==GW and inside["dev"]==WAN
    assert toward_server["dev"]==VETH and toward_win["dev"]=="eth0"
    return {"host":host,"endpoint":PEER,"server_gateway":nh,"server_route":inside,
            "router_to_server":toward_server,"router_to_windows":toward_win,"previous_eth0_forwarding":_forwarding}

def snapshot(devices=QDEVS):
    rows={}
    for dev in devices:
        q=json.loads(h.root("tc","-s","-j","qdisc","show","dev",dev).stdout)
        for item in q:
            if item["kind"]=="netem" and item["handle"]=="42:":
                item["dev"]=dev;rows[dev]=item
    return {"wall_unix":time.time(),"qdiscs":rows}

def shape(host,loss_free=False,loss=20.,*,keep_jitter=False,devices=QDEVS):
    delay=("delay","200ms","20ms","50%","distribution","paretonormal")
    impairment=(delay if keep_jitter else ("delay","200ms")) if loss_free else (*delay,"loss","gemodel",str(h.ge_params(loss)["transition_good_bad_pct"])+"%","25%","90%","0.1%")
    for dev,src,dst,port in ((VETH,host,PEER,"dport"),("eth0",PEER,host,"sport")):
        if dev not in devices:continue
        h.root("tc","qdisc","replace","dev",dev,"root","handle","41:","prio","bands","2","priomap",*["0"]*16)
        h.root("tc","qdisc","add","dev",dev,"parent","41:2","handle","42:","netem",
               *impairment,"limit",str(LIMIT))
        h.root("tc","filter","add","dev",dev,"parent","41:","protocol","ip","prio","5","u32",
               "match","ip","src",src+"/32","match","ip","dst",dst+"/32","match","ip","protocol","6","0xff",
               "match","ip",port,OUTER_PORT,"0xffff","flowid","41:2")
    row=snapshot(devices)
    row["filters"]={dev:h.root("tc","-s","filter","show","dev",dev,"parent","41:").stdout for dev in devices}
    for dev in devices:
        options=row["qdiscs"][dev]["options"]
        if loss_free:
            delay=options["delay"]
            expected={"delay":.2,"jitter":.02,"correlation":.5} if keep_jitter else {"delay":.2}
            assert options["limit"]==LIMIT and all(delay.get(k)==v for k,v in expected.items()) and (keep_jitter or delay.get("jitter",0)==0) and not any(k.startswith("loss") for k in options),(dev,options)
        else:
            ge=options["loss-gemodel"]
            assert options["limit"]==LIMIT and options["delay"]=={"delay":.2,"jitter":.02,"correlation":.5},(dev,options)
            target=loss/100
            assert all(abs(ge[k]-v)<.000001 for k,v in {"p":.25*(target-.001)/(.9-target),"r":.25,"1-h":.9,"1-k":.001}.items()),(dev,ge)
        assert "flowid 41:2" in row["filters"][dev],(dev,row["filters"][dev])
    return row

def clear(devices=QDEVS):
    for dev in devices:
        qs=json.loads(h.root("tc","-j","qdisc","show","dev",dev,allow_fail=True).stdout or "[]")
        if any(q["handle"]=="41:" and q["kind"]=="prio" for q in qs):
            h.root("tc","qdisc","del","dev",dev,"root","handle","41:")

def teardown(*,devices=QDEVS):
    if not _owned:return
    clear(devices)
    h.root("ip","netns","del",h.NODE)
    if _forwarding is not None:h.root("sysctl","-qw","net.ipv4.conf.eth0.forwarding="+_forwarding)

if __name__=="__main__":
    action=sys.argv[1]
    if action=="shape":print(json.dumps(shape(sys.argv[2])))
    elif action=="shape-ge0":print(json.dumps(shape(sys.argv[2],loss_free=True)))
    elif action=="shape-ge0-long":print(json.dumps(shape(sys.argv[2],loss_free=True,keep_jitter=True)))
    elif action=="shape-ge5":print(json.dumps(shape(sys.argv[2],loss=5.)))
    elif action=="shape-ge10":print(json.dumps(shape(sys.argv[2],loss=10.)))
    elif action=="snapshot":print(json.dumps(snapshot()))
    elif action=="clear":clear()
    elif action=="hold":
        try:
            owner=dict(configure(sys.argv[2]),namespace=h.NODE,server_interface=WAN)
            print("WBD_ROUTED_GAME2_TOPOLOGY "+json.dumps(owner),flush=True)
            sys.stdin.buffer.read(1)
        finally:
            teardown()
        print("WBD_ROUTED_GAME2_OWNER_REMOVED",flush=True)
    else:raise ValueError(action)
