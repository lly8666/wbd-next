"""Opt-in same-stock-Wi-Fi single/group/all application routing qualification.
No product dependency on this module; do not use on a physical or shared device.
"""
from contextlib import contextmanager
import json
from pathlib import Path
import re
import selectors
import socket
import subprocess
import sys
import tempfile

from m0_android_root_business import (
    CLIENT4, ORIGIN, ORIGIN4, SERVER, SERVER4, TCP, TRAFFIC_PKG, TUN, UDP,
    adb, android_network, app_exchange, guest, instrumentation_fields,
    ns, qualified_service, route_snapshot, wait_for,
)
OWNER_PACKAGE="org.wbdnext.rootclient"

BOOKENDS=(9600,9780)
TABLE="19842"
DIRECT_ALIAS="10.248.79.4"
JOURNAL="/data/local/tmp/wbd-next-root/route-journal.json"
MANAGERS=("me.weishu.kernelsu","com.rifsxd.ksunext","com.sukisu.ultra")


def owned_ranges(lines):
    rows=[]
    for line in lines.splitlines():
        pref=re.match(r"^(\d+):",line)
        reserved=pref and BOOKENDS[0]<=int(pref[1])<BOOKENDS[1]
        lookup=re.search(r"\b(?:lookup|table) "+TABLE+r"(?=\s|$)",line)
        if not (reserved or lookup):
            continue
        match=re.search(r"\buidrange (\d+)-(\d+)(?=\s|$)",line)
        assert reserved and lookup and match,f"unexpected reserved policy: {line}"
        rows.append((int(pref[1]),int(match[1]),int(match[2])))
    return sorted(rows)


def exact_ranges(scope,a,b,owner):
    if scope=="single":
        return [(9600,a,a)]
    if scope=="group":
        return [(9600+i,x,x) for i,x in enumerate(sorted((a,b)))]
    assert scope=="all"
    result=[]
    for profile in range(20):
        base=profile*100000
        start=10000
        for n in sorted((owner,b,20000)):
            if start<n:
                result.append((9600+len(result),base+start,base+n-1))
            start=n+1
    return result


def owned_table(lines):
    values=[]
    for line in lines.splitlines():
        fields=line.split()
        if len(fields)<3 or "table" not in fields:
            continue
        t=fields.index("table")
        if t+1<len(fields) and fields[t+1]==TABLE:
            values.append(fields[:t])
    return values


def stock_identity(package):
    result=guest("cmd","package","list","packages","-U",package)
    exact=re.search(r"(?m)^package:"+re.escape(package)+r" uid:(\d+)$",result)
    assert exact and 10000<=int(exact[1])<=19999, result
    return int(exact[1])


def capture_state(out,name):
    rules=guest("ip","-4","-o","rule","show")
    routes=guest("ip","-4","-o","route","show","table","all")
    guard=guest("iptables","-t","filter","-S","OUTPUT")
    journal=guest("sh","-c",f"test -e {JOURNAL} && echo present || echo absent")
    enforce=guest("getenforce")
    assert enforce=="Enforcing",enforce
    state={"rules":rules.splitlines(),"routes":routes.splitlines(),
           "guard":[l for l in guard.splitlines() if "wbd-next-root-rst-" in l],
           "journal":journal,"selinux":enforce}
    (out/f"owned-policy-{name}.json").write_text(json.dumps(state,indent=2)+"\n")
    return state


def observe_negative():
    # This process runs in ORIGIN, which has no external interface or service.
    # No credentials, application packets, or device permissions are inspected.
    with selectors.DefaultSelector() as selector, socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as udp, socket.socket() as tcp:
        udp.bind((ORIGIN4,UDP))
        tcp.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)
        tcp.bind((ORIGIN4,TCP))
        tcp.listen(1)
        for stream,label in ((udp,"UDP"),(tcp,"TCP"),(sys.stdin,"done")):
            selector.register(stream,selectors.EVENT_READ,label)
        print("NEGATIVE_ORIGIN_READY",flush=True)
        events=selector.select(19)
        # Fail if either socket fired, even if the app has also just finished.
        arrivals=[key.data for key,_ in events if key.data!="done"]
        assert not arrivals, f"excluded UID reached tunnel origin via {arrivals}"
        assert events and sys.stdin.readline().strip()=="DONE", "negative origin observation incomplete"
        assert not any(key.data!="done" for key,_ in selector.select(.15)), "late excluded origin packet"
        print(json.dumps({"tcp_arrivals":0,"udp_arrivals":0}),flush=True)


def assert_excluded(out,uid,component):
    out.mkdir()
    log=out/"origin-negative.log"
    with log.open("w") as f:
        process=subprocess.Popen(["sudo","-n","ip","netns","exec",ORIGIN,sys.executable,"-u",
                                 str(Path(__file__).resolve()),"observe-negative"],
                                 stdin=subprocess.PIPE,stdout=f,stderr=subprocess.STDOUT,text=True)
        try:
            wait_for(lambda:"NEGATIVE_ORIGIN_READY" in log.read_text(),6,"negative origin unavailable")
            trace=adb("shell","am","instrument","-w","-r","-e","phase","scope-excluded",
                      "-e","foreground","true",component,timeout=16)
            (out/"android-excluded.log").write_text(trace)
            seen=instrumentation_fields(trace)
            if process.poll() is None:
                process.stdin.write("DONE\n")
                process.stdin.flush()
            assert process.wait(timeout=5)==0,log.read_text()
            assert "INSTRUMENTATION_CODE: -1" in trace and seen.get("result")=="PASS",trace
            assert seen.get("uid")==str(uid) and seen.get("socket_path")=="default-unbound",seen
            assert seen.get("udp_outcome") and seen.get("tcp_outcome"),seen
            assert seen.get("app_foreground_requested")=="true" and seen.get("app_importance")=="100",seen
            assert seen.get("app_window_focused")==seen.get("app_window_focused_after")=="true",seen
            return {"ordinary_android_uid":uid,"android":seen,
                    "origin":json.loads(log.read_text().splitlines()[-1])}
        finally:
            if process.poll() is None:
                process.terminate()
                process.wait(timeout=5)


class RouteCase:
    def __init__(self,scope,nets,owner):
        self.scope=scope
        self.nets=nets
        self.a,self.b=(int(n["uid"]) for n in nets)
        self.owner=owner
        self.ranges=exact_ranges(scope,self.a,self.b,owner)
        self.component=(TRAFFIC_PKG+"/org.wbdnext.roottraffic.m0_android_root_traffic",
                        TRAFFIC_PKG+".b/org.wbdnext.roottraffic.m0_android_root_traffic")
        if scope=="single":
            args=["--android-route-uid",str(self.a)]
        elif scope=="group":
            args=["--android-route-uids",",".join(map(str,sorted((self.a,self.b))))]
        else:
            assert scope=="all"
            args=["--android-route-all-apps","--android-route-exclude-appids",
                  ",".join(map(str,sorted((owner,self.b))))]
        self.flags=[*args,"--android-direct-cidrs",DIRECT_ALIAS+"/32"]

    def before(self,out):
        self.pre=capture_state(out,"before")
        assert not owned_ranges("\n".join(self.pre["rules"]))
        assert not owned_table("\n".join(self.pre["routes"]))
        assert self.pre["journal"]=="absent"

    def exchange(self,out,lease,mtu):
        live=capture_state(out,"owner-live")
        assert owned_ranges("\n".join(live["rules"]))==self.ranges, live["rules"]
        table=owned_table("\n".join(live["routes"]))
        assert len(table)==3 and [r[:3] for r in table].count(["default","dev",TUN])==1,table
        thrown={r[1].removesuffix("/32") for r in table if r[0]=="throw"}
        assert thrown=={SERVER4,DIRECT_ALIAS},table
        assert live["journal"]=="present"
        for label,net in zip(("a","b"),self.nets):
            route_snapshot(out,f"owner-{label}",net["uid"],TABLE)
        evidence={}
        for index,net in enumerate(self.nets):
            label="a" if index==0 else "b"
            # A separate reachable on-link address uses the actual stock Wi-Fi
            # source, while ordinary origin access uses the authenticated TUN.
            direct=out/f"{label}-direct"
            direct.mkdir()
            evidence[label]={"wifi":app_exchange(direct,CLIENT4,1228,net,direct=True,
                                                  alias=True,traffic_class=self.component[index],foreground=True)}
            endpoint=out/f"{label}-origin"
            if index==1 and self.scope!="group":
                evidence[label]["origin"]=assert_excluded(endpoint,self.b,self.component[index])
            else:
                endpoint.mkdir()
                evidence[label]["origin"]=app_exchange(endpoint,lease,mtu,net,
                                                         traffic_class=self.component[index],foreground=True)
        return {"mode":self.scope,"ordinary_apps":evidence,"owned_rule_count":len(self.ranges),
                "all_app_root_manager_gui":"NOT_RUN","uses_default_unbound_sockets":True}

    def after(self,out):
        end=capture_state(out,"after-stop")
        assert not owned_ranges("\n".join(end["rules"]))
        assert not owned_table("\n".join(end["routes"]))
        assert end["journal"]=="absent" and end["guard"]==self.pre["guard"],end
        assert not re.search(r"(?m)^\d+: "+TUN+r"(?:[:@]|\b)",guest("ip","-o","link","show"))


@contextmanager
def owned_direct_alias():
    addresses=ns(SERVER,"ip","-4","-o","addr","show","dev","wan0")
    assert DIRECT_ALIAS not in addresses
    ns(SERVER,"ip","-4","addr","add",DIRECT_ALIAS+"/32","dev","wan0")
    try:
        yield
    finally:
        ns(SERVER,"ip","-4","addr","del",DIRECT_ALIAS+"/32","dev","wan0")


def qualify_routes(out,linux,android,device,primary_net):
    assert primary_net["network_transport"]=="WIFI" and device==primary_net["network_ifname"]
    assert guest("id","-u")=="0" and guest("getenforce")=="Enforcing"
    b=out/"second-ordinary-app"
    b.mkdir()
    with tempfile.TemporaryDirectory() as tmp:
        secondary=android_network(b,Path(tmp),device,"wifi",TRAFFIC_PKG+".b")
    actual=(stock_identity(TRAFFIC_PKG),stock_identity(TRAFFIC_PKG+".b"))
    assert tuple(int(x["uid"]) for x in (primary_net,secondary))==actual
    assert primary_net["network_handle"]==secondary["network_handle"]
    owner=stock_identity(OWNER_PACKAGE)
    assert len({*actual,owner})==3
    result={"ordinary_uids":actual,"owner_appid":owner,
            "recognized_managers_present":[p for p in MANAGERS if f"package:{p}" in guest("cmd","package","list","packages",p).splitlines()],
            "root_manager_gui":"NOT_RUN","owner_runtime":"NOT_RUN","modes":{}}
    with owned_direct_alias():
        for scope in ("single","group","all"):
            case=out/f"route-{scope}"
            case.mkdir()
            route=RouteCase(scope,(primary_net,secondary),owner)
            route.before(case)
            failure=None
            try:
                result["modes"][scope]=qualified_service(case,linux,android/"wbd-v4-client",
                    android/"libwbd_engine.so",device,"normal4",primary_net,route_case=route)
            except Exception as err:
                failure=err
            finally:
                # Capture on early startup/validation failure too, after the
                # existing service owner ExitStack has performed real Stop.
                try:
                    route.after(case)
                except Exception as err:
                    (case/"owned-cleanup-error.log").write_text(repr(err)+"\n")
                    if failure is None:
                        failure=err
                if failure is not None:
                    completed=result["modes"].get(scope)
                    result["modes"][scope]={"error":repr(failure),"business_before_cleanup":completed}
                (out/"route-qualification.json").write_text(json.dumps(result,indent=2)+"\n")
            if failure is not None:
                raise failure
    return result


if __name__=="__main__":
    assert sys.argv[1:]==["observe-negative"]
    observe_negative()
