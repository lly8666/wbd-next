"""Only owned host interfaces; ordinary link impairment and header-only captures."""
import json,subprocess,signal,time
from contextlib import contextmanager,ExitStack
from pathlib import Path
from m0_android_root_fixture import host,wait_for,BRIDGE,TAP,SERVER4,CLIENT4
PEER_VETH="m0droids0"
def owned_ports():
    ports={x["ifname"] for x in json.loads(host("ip","-j","link","show","master",BRIDGE))}
    assert {TAP,PEER_VETH}.issubset(ports),ports
def qdisc(dev):
    return host("tc","qdisc","show","dev",dev)
@contextmanager
def outer_weak_arm(out,delay_ms=100,random_loss_pct=2.0):
    """Same runner, after actual READY, isolated outer pair only. No guest changes."""
    owned_ports();assert 0<=delay_ms<=1000 and 0<=random_loss_pct<=20
    arms=((TAP,SERVER4,CLIENT4,"src_port"),(PEER_VETH,CLIENT4,SERVER4,"dst_port"))
    stats={"scope":"owned fixture IPv4 outer peer port only","delay_ms_each_direction":delay_ms,"random_loss_percent_each_direction":random_loss_pct,"before":{},"during":{},"after":{}}
    out=Path(out);out.mkdir(exist_ok=True,parents=True)
    try:
        with ExitStack() as stack:
            for dev,src,dst,port_kind in arms:
                old=qdisc(dev);stats["before"][dev]=old
                # The bridge/TAP/veth are exclusively created by H3440. Refuse
                # an unexpected existing qdisc instead of overwriting another owner.
                assert len(old.splitlines())==1 and ("qdisc noqueue 0:" in old or "qdisc fq_codel 0:" in old),old
                host("tc","qdisc","replace","dev",dev,"root","handle","1:","prio","bands","3","priomap",*("0",)*16)
                stack.callback(host,"tc","qdisc","del","dev",dev,"root")
                host("tc","qdisc","add","dev",dev,"parent","1:3","handle","30:","netem","delay",f"{delay_ms}ms","loss","random",f"{random_loss_pct}%")
                host("tc","filter","add","dev",dev,"protocol","ip","parent","1:","prio","1","flower","skip_hw","ip_proto","tcp","src_ip",src,"dst_ip",dst,port_kind,"443","classid","1:3")
                stats["during"][dev]={"qdisc":qdisc(dev),"filter":host("tc","filter","show","dev",dev,"parent","1:")}
                assert "netem" in stats["during"][dev]["qdisc"] and f"delay {delay_ms}ms" in stats["during"][dev]["qdisc"] and f"loss {random_loss_pct:g}%" in stats["during"][dev]["qdisc"],stats["during"][dev]
                assert src in stats["during"][dev]["filter"] and dst in stats["during"][dev]["filter"] and "443" in stats["during"][dev]["filter"],stats["during"][dev]
            try:yield stats
            finally:
                for dev,*_ in arms:
                    stats["during"][dev]["qdisc_stats"]=host("tc","-s","qdisc","show","dev",dev)
                    stats["during"][dev]["filter_stats"]=host("tc","-s","filter","show","dev",dev,"parent","1:")
    finally:
        for dev,*_ in arms:
            stats["after"][dev]=qdisc(dev);assert "netem" not in stats["after"][dev] and "prio 1:" not in stats["after"][dev],stats
        (out/"weak-arm.json").write_text(json.dumps(stats,indent=2)+"\n")
@contextmanager
def outer_headers(out,tag="outer"):
    owned_ports();out=Path(out);out.mkdir(exist_ok=True,parents=True)
    # 54 bytes = minimum Ethernet/IPv4/TCP header. Never collect protected record payload.
    filt=f"ip and tcp and ((src host {CLIENT4} and dst host {SERVER4} and dst port 443) or (src host {SERVER4} and src port 443 and dst host {CLIENT4}))"
    with (out/(tag+".pcap")).open("wb") as pcap,(out/(tag+".log")).open("w") as log:
        with subprocess.Popen(["sudo","-n","tcpdump","-i",TAP,"-n","--immediate-mode","-U","-s","54","-w","-",filt],stdout=pcap,stderr=log) as proc:
            try:
                wait_for(lambda:proc.poll() is None and "listening on" in (out/(tag+".log")).read_text(),8,"owned outer header capture did not attach")
                yield
            finally:
                if proc.poll() is None:
                    # Allow already delivered short-business frames to reach tcpdump;
                    # -U flushes output, immediate-mode removes kernel buffering.
                    time.sleep(.1);proc.send_signal(signal.SIGINT);proc.wait(timeout=8)
