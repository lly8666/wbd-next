"""H3049 source-locked ordinary-app IPv6 egress privacy fixture (hosted stock only)."""
import argparse
from contextlib import ExitStack, contextmanager, nullcontext
import json
import os
from pathlib import Path
import re
import secrets
import shlex
import signal
import subprocess
import sys
import tempfile
import time
import zipfile

from m0_android_root_bootstrap_dns import scoped_bootstrap_dns
from m0_android_root_business import (
    TRAFFIC_PKG, android_network, app_exchange, instrumentation_fields, qualified_service,
)
from m0_android_root_dns_policy_check import witnessed_stock_root
from m0_android_root_fixture import (
    ORIGIN, adb, build_identity, emulator, guest, hosted, native_products, ns, owned_dhcp, wait_for, wire, witness_links,
)
from m0_android_root_ipv6_privacy_origin import ORIGIN6, PORT
from m0_android_root_ipv6_routed_fixture import (
    LAN_LL, ROUTED_PEER, capture_path, echo_control, mark_command, matches, ndp_witness,
    phase_witness, route_output, routed_wire, selected_routed_prefix,
)
from m0_android_root_managed_dns_check import (
    EXCLUDED_PACKAGE, business_summary, cross_progress, finish, source_locked_owner, traffic_class,
)
from m0_android_root_modes_check import Rejected, check_exchange
from m0_android_root_route_qualification import capture_state, exact_ranges, owned_ranges

ROOT=Path(__file__).resolve().parent
PACKAGE="org.wbdnext.rootclient.h3049"
COMMENT=re.compile(r"wbd_android_ipv6_egress_[0-9a-f]{32}")
BLOCKED={"DENIED","NO_ROUTE","TIMEOUT"}
RESULTS=BLOCKED|{"PASS","OTHER_SOURCE","WRONG_PAYLOAD","OTHER_IO","IO_AFTER_CONNECT"}


@contextmanager
def owned_origin(out):
    ns(ORIGIN,"ip","-6","addr","add",ORIGIN6+"/64","dev","wan0")
    wait_for(lambda: any(ORIGIN6 in row and "tentative" not in row and "dadfailed" not in row
                        for row in ns(ORIGIN,"ip","-6","-o","addr","show","dev","wan0").splitlines()),
             12,"owned distinct IPv6 application origin did not complete DAD")
    path=out/"ipv6-origin-private.log"
    with path.open("w",encoding="utf-8") as log:
        proc=subprocess.Popen(["sudo","-n","ip","netns","exec",ORIGIN,sys.executable,"-B","-u",
            str(ROOT/"m0_android_root_ipv6_privacy_origin.py")],stdout=log,stderr=subprocess.STDOUT)
        try:
            wait_for(lambda:proc.poll() is None and '"LISTENING"' in path.read_text(),8,
                     "owned IPv6 TCP and UDP origin never ready")
            yield path
        finally:
            finish(proc)


@contextmanager
def capture_origin(path):
    # Packet header/counters only, the exact owned address and ports on the
    # isolated origin veth. A lone leaked SYN is not an acceptable negative.
    with path.open("w",encoding="utf-8") as log:
        proc=subprocess.Popen(["sudo","-n","ip","netns","exec",ORIGIN,"tcpdump",
            "-i","wan0","-n","-q","-l","--immediate-mode","-s","96",
            f"ip6 and dst host {ORIGIN6} and ((tcp and dst port {PORT}) or (udp and dst port {PORT}))"],
            stdout=log,stderr=subprocess.STDOUT)
        try:
            wait_for(lambda:proc.poll() is None and "listening on wan0" in path.read_text(),6,
                     "owned IPv6 header capture never ready")
            yield
            time.sleep(.35)
        finally:
            if proc.poll() is None:
                proc.send_signal(signal.SIGINT)
                try:
                    proc.wait(timeout=6)
                except subprocess.TimeoutExpired:
                    finish(proc)


def wire_counts(path):
    data=path.read_text(encoding="utf-8")
    assert "0 packets dropped by kernel" in data
    packets=[line for line in data.splitlines() if re.search(r"\bIP6\s",line)]
    tcp=sum(bool(re.search(r": tcp\b",line,re.I)) for line in packets)
    udp=sum(bool(re.search(r": UDP\b",line)) for line in packets)
    kernel=re.search(r"(?m)^(\d+) packets? received by filter\s*$",data)
    assert tcp+udp==len(packets) and kernel and int(kernel[1])>=len(packets),"incomplete IPv6 packet counters"
    return {"tcp_to_origin":tcp,"udp_to_origin":udp,"kernel_filter_receipts":int(kernel[1]),
            "kernel_capture_drops":0}


def origin_rows(path):
    assert 0<path.stat().st_size<=128*1024
    return [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines()[1:]]


def guard_rows():
    output=guest("ip6tables","-w","2","-t","filter","-S","OUTPUT")
    rows=[shlex.split(line) for line in output.splitlines() if line.startswith("-A OUTPUT ")]
    return rows,[row for row in rows if any(COMMENT.fullmatch(token) for token in row)]


def exact_guard_ranges(all_rules,owned):
    assert len(owned)>0 and all_rules[:len(owned)]==owned,"IPv6 guard not first in OUTPUT"
    result=[]
    for row in owned:
        assert "-j" in row and row[row.index("-j")+1]=="REJECT"
        assert "--reject-with" in row and row[row.index("--reject-with")+1]=="icmp6-adm-prohibited"
        assert "-o" in row and row[row.index("-o")-1:row.index("-o")+2]==["!","-o","lo"]
        assert "--uid-owner" in row and "-p" not in row and "-s" not in row
        assert row.count("-d")==1 and row[row.index("-d")-1:row.index("-d")+2]==["!","-d","::1/128"]
        span=row[row.index("--uid-owner")+1].split("-")
        assert 1<=len(span)<=2 and all(value.isdecimal() for value in span)
        result.append((int(span[0]),int(span[-1])))
    return sorted(result)


class PrivacyCase:
    def __init__(self,nets,owner,path,receipt,live_route=None,scope="all"):
        self.a,self.b=nets
        self.live_route=live_route
        a,b=int(self.a["uid"]),int(self.b["uid"])
        assert 10000<=a<20000 and 10000<=b<20000 and len({a,b,owner})==3
        assert self.a["network_handle"]==self.b["network_handle"]
        assert self.a["network_transport"]==self.b["network_transport"]=="WIFI"
        self.ranges=exact_ranges(scope,a,b,owner)
        self.flags=["--android-route-all-apps","--android-route-exclude-appids",f"{min(owner,b)},{max(owner,b)}"]
        if scope=="single":
            self.flags=["--android-route-uid",str(a)]
        self.endpoint=path
        self.receipt=receipt

    def probe(self,out,name,network,*,excluded=False,allow=True):
        token=secrets.token_hex(8)
        appid=EXCLUDED_PACKAGE if excluded else TRAFFIC_PKG
        capture=out/f"{name}-private-headers.log"
        with capture_origin(capture):
            trace=adb("shell","am","instrument","-w","-r","-e","phase","ipv6-privacy",
                      "-e","privacy_nonce",token,traffic_class(appid),timeout=22)
            (out/f"{name}-private-app.log").write_text(trace,encoding="utf-8")
            app=instrumentation_fields(trace)
            if allow and app.get("ipv6_privacy_tcp")==app.get("ipv6_privacy_udp")=="PASS":
                wait_for(lambda:sum(row.get("token")==token for row in origin_rows(self.endpoint))>=2,
                         2,"owned IPv6 origin did not verify both business payloads")
        rows=[row for row in origin_rows(self.endpoint) if row.get("token")==token]
        packets=wire_counts(capture)
        got={p:app.get(f"ipv6_privacy_{p}") for p in ("tcp","udp")}
        ready=(app.get("uid")==network["uid"] and app.get("app_window_focused")=="true" and
               app.get("app_window_focused_after")=="true" and app.get("app_importance")=="100" and
               app.get("ipv6_privacy_socket")=="default-unbound-ipv6-literal" and
               app.get("result")=="PASS" and "INSTRUMENTATION_CODE: -1" in trace)
        typed={k:v if v in RESULTS else "UNVERIFIED" for k,v in got.items()}
        evidence={"app":typed,"actual_ordinary_uid_and_default_unbound_socket":ready,"wire":packets,
                  "exact_origin_payloads":len(rows)}
        self.receipt["ipv6_literal"][name]=evidence
        evidence["route_probe"]=app.get("ipv6_route_probe")
        if self.receipt.get("require_app_family"):
            assert evidence["route_probe"]==("OK" if allow else "UNREACHABLE"),"early UID lookup"
        assert ready,"ordinary IPv6 literal probe did not complete"
        if allow:
            assert got=={"tcp":"PASS","udp":"PASS"}
            assert len(rows)==2 and {r["protocol"] for r in rows}=={"TCP","UDP"}
            assert all(r["status"]=="PASS" and r["exact_stock_wlan_source"] for r in rows)
            assert packets["tcp_to_origin"]>0 and packets["udp_to_origin"]>0
        else:
            assert set(got.values())<=BLOCKED and not rows
            assert packets["tcp_to_origin"]==packets["udp_to_origin"]==packets["kernel_filter_receipts"]==0,(
                "selected ordinary App leaked IPv6 on the wire")

    def before(self,out):
        assert not guard_rows()[1]
        self.pre=capture_state(out,"ipv6-privacy-before")
        assert not owned_ranges("\n".join(self.pre["rules"])) and self.pre["journal"]=="absent"
        try:
            self.probe(out,"selected_before",self.a)
        except AssertionError:
            if self.receipt["ipv6_literal"].get("selected_before",{}).get("actual_ordinary_uid_and_default_unbound_socket") is not False:
                raise
            self.receipt["ipv6_literal"]["unfocused_initial_control"]=self.receipt["ipv6_literal"].pop("selected_before")
            self.probe(out,"selected_before",self.a)

    def exchange(self,out,lease,mtu):
        if self.live_route:
            self.live_route("ACTIVE")
        live=capture_state(out,"ipv6-privacy-active")
        assert live["journal"]=="present" and owned_ranges("\n".join(live["rules"]))==self.ranges
        all_rules,owned=guard_rows()
        self.receipt["live_guard"]={"installed_uid_ranges":len(owned),"expected_uid_ranges":len(self.ranges)}
        # Publish business and each independent probe even if a later check fails.
        v4=app_exchange(out,lease,mtu,self.a,foreground=True)
        self.receipt["protected_ipv4_before_ipv6_probe"]=check_exchange(v4,lease,"business")
        try:
            authorized=exact_guard_ranges(all_rules,owned)==sorted((lo,hi) for _,lo,hi in self.ranges)
        except (AssertionError,ValueError):
            authorized=False
        self.receipt["live_guard"]["exact_scoped_output_head_reject"]=authorized
        error=None
        for name,net,excluded,allow in (("selected_active",self.a,False,False),
                                       ("excluded_active",self.b,True,True)):
            try:
                self.probe(out,name,net,excluded=excluded,allow=allow)
            except (AssertionError,RuntimeError,TimeoutError,OSError,subprocess.TimeoutExpired) as exc:
                if error is None:
                    error=exc
        if error is not None:
            raise error
        assert authorized,"IPv6 guard admitted or denied a wrong UID range"
        return v4

    def after(self,out):
        end=capture_state(out,"ipv6-privacy-after")
        clean=not guard_rows()[1] and not owned_ranges("\n".join(end["rules"])) and \
            end["journal"]=="absent" and end["guard"]==self.pre["guard"]
        self.receipt["kernel_after_stop_clean"]=clean
        self.probe(out,"selected_after_stop",self.a)
        assert clean,"owned UID routes or IPv6 guard remained after Stop"


def execute(opts):
    hosted()
    assert os.environ.get("WBD_ANDROID_FIXTURE_FOREGROUND")=="1"
    harness=os.environ["GITHUB_SHA"]
    source=os.environ["WBD_ANDROID_ARTIFACT_SOURCE"]
    assert source==opts.expected_source and all(re.fullmatch(r"[0-9a-f]{40}",s) for s in (source,harness))
    profile="normal6-default" if opts.outer==6 else "normal4"
    if opts.fixed6:
        profile="normal-fixed"+str(opts.outer)
    opts.out.mkdir(parents=True,exist_ok=False)
    report={"uid_scope":opts.uid_scope,"schema":"M0_ANDROID_IPV6_EGRESS_PRIVACY_V1","source":source,"harness":harness,
            "status":"FAIL","android_api":36,"outer_requested":opts.outer,"ipv6_literal":{},
            "scope":"ALL_ORDINARY_APPS_ONE_EXCLUDED","physical_phone_and_root_manager":"NOT_RUN"}
    report["require_app_family"]=opts.expected_owner_package in ("org.wbdnext.rootclient.h3080qual","org.wbdnext.rootclient.h3082qual","org.wbdnext.rootclient.h3083qual","org.wbdnext.rootclient.h3084qual")
    if opts.uid_scope=="single":
        report["scope"]="SINGLE_SELECTED_APP"
    stage="EXACT_PRODUCT_INPUTS"
    case=None
    try:
        android=opts.android_native.resolve(strict=True)
        linux=opts.linux_native.resolve(strict=True)
        hashes=native_products(android,linux,source,replay_inputs=opts.replay_inputs)
        with wire("wifi"),ExitStack() as hold:
            stage="OWNED_WIRE_BOOTSTRAP_DHCP"
            if opts.routed_ipv6_probe:
                hold.enter_context(routed_wire())
            # Enter the existing AAAA fixture before the Linux native runtime
            # attaches its TUN; the fixture refuses any external routes.
            boot=hold.enter_context(scoped_bootstrap_dns(opts.out,family=6) if opts.outer==6 and not opts.ipv6_literal else nullcontext())
            leases=hold.enter_context(owned_dhcp(opts.out))
            endpoint=hold.enter_context(owned_origin(opts.out))
            stage="OWNED_STOCK_AOSP_API36"
            hold.enter_context(emulator(opts.out,medium="wifi",classic_wifi=True,api=36))
            identity=build_identity(api=36)
            assert identity["ro.build.version.sdk"]=="36" and guest("getenforce")=="Enforcing"
            stage="SAME_SOURCE_SIGNED_OWNER_PACKAGE"
            owner=source_locked_owner(opts.owner_apk.resolve(strict=True),source,hashes,opts.expected_owner_package)
            report["signed_source_locked_owner"]=True
            stage="OFFICIAL_STOCK_USERDEBUG_TRANSITION"
            with witnessed_stock_root(report),ExitStack() as guest_owned:
                stage="OWNED_IPV6_DAD_AND_NDP"
                tap=witness_links({},leases,require_ipv6=True,medium="wifi")
                assert tap["ipv6_ndp"]
                stage="TWO_DISTINCT_ORDINARY_APP_UIDS"
                nets=[]
                with tempfile.TemporaryDirectory() as td:
                    for kind,pkg in (("selected",TRAFFIC_PKG),("excluded",EXCLUDED_PACKAGE)):
                        p=opts.out/kind
                        p.mkdir()
                        temp=Path(td)/kind
                        temp.mkdir()
                        nets.append(android_network(p,temp,tap["guest_iface"],"wifi",pkg))
                case=opts.out/profile
                case.mkdir()
                path=None
                read_route=None
                if opts.routed_ipv6_probe:
                    stage="OWNED_ROUTER_ACTUAL_NETWORK_MARK_AND_NDP"
                    path=report.setdefault("routed_ipv6",{"readbacks":{},"outer_headers":{},"product_exit":{}})
                    device=tap["guest_iface"]
                    helper="/data/local/tmp/m0-h3052-owned-route-"+secrets.token_hex(5)
                    guest_owned.callback(guest,"rm","-f",helper)
                    adb("push",opts.routed_ipv6_probe.resolve(strict=True),helper,timeout=20)
                    guest("chmod","700",helper)
                    handle=nets[0]["network_handle"]
                    mark=mark_command(helper,handle)
                    path["official_bionic_socket_mark_nonzero"]=True
                    unmarked=route_output(ROUTED_PEER)
                    path["unmarked_precondition"]=unmarked["kind"]
                    guest_owned.enter_context(selected_routed_prefix(device,mark,path))
                    def read_route(moment):
                        actual=route_output(ROUTED_PEER,mark)
                        selected=matches(actual,device,LAN_LL)
                        path["readbacks"][moment]={"actual_wlan_source_and_gateway":selected,
                                                  "link_local_next_hop":selected}
                        assert selected,"actual selected Bionic mark no longer used the owned IPv6 next hop"
                    read_route("BEFORE")
                    path["actual_bidirectional_udp_over_gateway"]=echo_control(helper,handle,ROUTED_PEER,mark,case)
                    path["ndp"]=ndp_witness(device,tap["guest_mac"],True)
                    assert all(path["ndp"].values()),"routed fixture is not proved on both NDP sides"
                privacy=PrivacyCase(nets,owner,endpoint,report,live_route=read_route,scope=opts.uid_scope)
                stage="SELECTED_PRECONNECT_IPV6_TCP_AND_UDP"
                privacy.before(case)
                stage="NATIVE_PROTECTED_IPV4_AND_SCOPED_IPV6_PRIVACY"
                try:
                    observe=capture_path(case,ROUTED_PEER,True,path["outer_headers"]) if path is not None else nullcontext()
                    with observe:
                        item=qualified_service(case,linux,android/"wbd-v4-client",android/"libwbd_engine.so",
                            tap["guest_iface"],profile,nets[0],route_case=privacy,bootstrap=boot,
                            outer_mtu=1350 if opts.fixed6 else None, fixed_profile=6 if opts.fixed6 else None,
                            unpinned_ipv6_literal=opts.ipv6_literal,fixture_routed_ipv6=path is not None,
                            fixture_exit=path["product_exit"] if path is not None else None)
                    assert item["family"]==opts.outer
                    report["protected_ipv4_business"]=business_summary(item)
                    report["native_outer_family"]=item["family"]
                    if opts.outer==6 and not opts.ipv6_literal:
                        b=item["bootstrap_dns"]
                        assert b["resolver_family"]==b["outer_peer_family"]=="IPv6"
                        assert b["exact_guest_resolver_source"] and b["exact_aaaa_server_answer"]
                        report["outer_ipv6_bootstrap"]={"exact_owned_aaaa":True,"queries_and_answers_observed":True,
                            "unforced_family_selected":b["pinned_client_ip"] is False}
                    elif opts.outer==6:
                        assert item["bootstrap_dns"] is None
                        report["outer_ipv6_literal"]=True
                finally:
                    if path is not None:
                        path["native_phase"]=phase_witness(case)
                    privacy.after(case)
                if path is not None:
                    stage="ROUTED_PROTECTED_TRANSPORT_AND_STOP"
                    read_route("AFTER_STOP")
                    marks=path["native_phase"]["markers"]
                    assert marks["android_marked_route_verified"] and marks["raw_ready"] and marks["tls_verified"]
                    assert path["product_exit"]["client_exit_code"]==path["product_exit"]["server_exit_code"]==0
                    assert set(path["outer_headers"])=={"router_lan","router_wan"} and all(
                        head["syn"]>0 and head["syn_ack"]>0 and head["kernel_drops"]==0
                        for head in path["outer_headers"].values()),"outer TCP did not have independent routed header evidence"
                stage="PRODUCT_GUARD_LIFECYCLE"
                log=(case/"android-root-client.log").read_text(encoding="utf-8")
                if report["require_app_family"]:
                    report["family_ready"]="V4_PUBLIC_ANDROID_APP_FAMILY_READY" in log
                    assert report["family_ready"] and "V4_PUBLIC_ANDROID_APP_FAMILY_FALLBACK" not in log
                ready=bool(re.search(r"(?m)^.*V4_PUBLIC_ANDROID_IPV6_EGRESS_GUARD_READY scope="+("single" if opts.uid_scope=="single" else "all_apps")+r" kernel_readback=1(?:\s|$)",log))
                removed=bool(re.search(r"(?m)^.*V4_PUBLIC_ANDROID_IPV6_EGRESS_GUARD_REMOVED kernel_readback=1(?:\s|$)",log))
                report["native_guard_lifecycle"]={"ready":ready,"removed":removed}
                if opts.require_native_startup_stages:
                    names=("GO_ENTRY","GO_ARGS_ACCEPTED","GO_INTERFACE_FOUND","GO_MARKED_ROUTE_VERIFIED",
                           "GO_MTU_READY","GO_TUN_OPEN_ATTEMPTED","GO_TUN_OPENED")
                    markers=[re.search(r"(?m)^.*V4_PUBLIC_ANDROID_"+name+r" role=client(?:\s|$)",log)
                             for name in names]
                    ordered=all(markers) and all(a.start()<b.start() for a,b in zip(markers,markers[1:]))
                    report["native_startup_receipt"]={
                        "known_fixed_stages":{name:bool(marker) for name,marker in zip(names,markers)},
                        "ordered":bool(ordered),
                        "pre_tun_failure_emitted": "V4_PUBLIC_ANDROID_PRE_TUN_FAILED role=client" in log}
                    assert ordered and not report["native_startup_receipt"]["pre_tun_failure_emitted"]
                if opts.require_ipv6_ethernet_guard and opts.outer==6:
                    v6_ethernet="V4_PUBLIC_ANDROID_COLD_IPV6_LINK role=client class=ETHERNET" in log
                    v6_ready="V4_PUBLIC_ANDROID_COLD_IPV6_OPEN_READY role=client" in log
                    report["ipv6_ethernet_cold"]={"ethernet_framing":v6_ethernet,"endpoint_opened":v6_ready}
                    assert v6_ethernet and v6_ready
                assert ready and removed
            assert guest("id","-u")=="2000" and guest("getenforce")=="Enforcing"
        report["adb_uid_after"]=2000
        report["status"]="PASS"
        stage="COMPLETE"
    except (AssertionError,KeyError,RuntimeError,TimeoutError,ValueError,OSError,zipfile.BadZipFile,
            subprocess.TimeoutExpired,Rejected) as exc:
        report["failure_class"]=type(exc).__name__
        report["failure_line"]=exc.__traceback__.tb_lineno
        (opts.out/"ipv6-privacy-runner-only-failure.log").write_text(repr(exc),encoding="utf-8")
    finally:
        if case is not None:
            report["native_progress"]=cross_progress(case,profile)
        report["stage"]=stage
        opts.receipt.write_text(json.dumps(report,indent=2)+"\n",encoding="utf-8")
    print("M0_ANDROID_IPV6_EGRESS_PRIVACY",report["status"],stage)
    return 0 if report["status"]=="PASS" else 1


if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--android-native",type=Path,required=True)
    p.add_argument("--linux-native",type=Path,required=True)
    p.add_argument("--uid-scope",choices=("all","single"),default="all")
    p.add_argument("--owner-apk",type=Path,required=True)
    p.add_argument("--expected-source",required=True)
    p.add_argument("--replay-inputs",type=Path,required=True)
    p.add_argument("--fixed6",action="store_true")
    p.add_argument("--outer",type=int,choices=(4,6),required=True)
    p.add_argument("--ipv6-literal",action="store_true")
    p.add_argument("--require-native-startup-stages",action="store_true")
    p.add_argument("--require-ipv6-ethernet-guard",action="store_true")
    p.add_argument("--routed-ipv6-probe",type=Path,help="official NDK-built fixture mark and owned UDP control")
    p.add_argument("--expected-owner-package",choices=(PACKAGE,"org.wbdnext.rootclient.h3050","org.wbdnext.rootclient.h3051","org.wbdnext.rootclient.h3052","org.wbdnext.rootclient.h3053","org.wbdnext.rootclient.h3075qual","org.wbdnext.rootclient.h3080qual","org.wbdnext.rootclient.h3082qual","org.wbdnext.rootclient.h3083qual","org.wbdnext.rootclient.h3084qual"),default=PACKAGE)
    p.add_argument("--out",type=Path,required=True)
    p.add_argument("--receipt",type=Path,required=True)
    opts=p.parse_args()
    if opts.ipv6_literal and opts.outer!=6:
        p.error("--ipv6-literal requires --outer=6")
    if opts.routed_ipv6_probe and not opts.ipv6_literal:
        p.error("--routed-ipv6-probe requires --outer=6 --ipv6-literal")
    raise SystemExit(execute(opts))
