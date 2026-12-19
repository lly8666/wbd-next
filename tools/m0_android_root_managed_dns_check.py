"""Hosted stock ordinary-UID managed DNS on two independent owned peers."""
import argparse
from contextlib import ExitStack, contextmanager
import hashlib
import json
import os
from pathlib import Path
import re
import secrets
import subprocess
import sys
import tempfile
import zipfile

from m0_android_root_business import (TRAFFIC_PKG, android_network, instrumentation_fields, qualified_service)
from m0_android_root_connected_dns import ConnectedDNS
from m0_android_root_dual_dns_fixture import BOOTSTRAP_PEER, ROLES
from m0_android_root_fixture import (BRIDGE, CLIENT4, ORIGIN, SERIAL, SERVER, SERVER4, adb, build_identity, emulator,
    guest, host, hosted, native_products, ns, owned_dhcp, root_guest, run, wait_for, wire, witness_links)
from m0_android_root_modes_check import Rejected, check_mode, progress
from m0_android_root_route_qualification import capture_state, exact_ranges, owned_ranges, stock_identity

LOCAL_DNS=ROLES["physical"][0]
TUNNEL_DNS=ROLES["tunnel"][0]
PHYSICAL_NS="wbd-droid-phy-dns"
TUNNEL_SERVER_LINK="198.19.80.1"
TUNNEL_DNS_LINK="198.19.80.2"
EXCLUDED_PACKAGE=TRAFFIC_PKG+".b"
HERE=Path(__file__).resolve().parent
POLICY_MODES=("cn","physical","tunnel")
PATH_LABELS={"physical":"PHYSICAL_WIFI","tunnel":"AUTHENTICATED_TUNNEL"}
NORMAL_PROFILES=("normal4","normal-fixed4","normal-auto4")


def intended_role(policy, kind):
    assert policy in POLICY_MODES
    return policy if policy!="cn" else "physical" if kind.endswith("_CN") or kind=="CN" else "tunnel"


def check(condition):
    if not condition:
        raise AssertionError("fixed managed DNS fixture assertion")


def finish(proc):
    if proc.poll() is None:
        proc.terminate()
        try:
            proc.wait(5)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait(5)


@contextmanager
def managed_wire(*,tunnel_dns=TUNNEL_DNS,physical_extra=None):
    check(tunnel_dns in (TUNNEL_DNS,"198.19.79.54"))
    check(physical_extra in (None,"10.248.79.5"))
    # wire() owns the existing Android WLAN and Linux/ordinary business host.
    # Add a separate physical resolver NS and a distinct routed veth behind
    # the actual Linux L4 endpoint; neither authority is on the server alias.
    with wire("wifi"),ExitStack() as cleanup:
        names={line.split()[0] for line in host("ip","netns","list").splitlines() if line}
        check(PHYSICAL_NS not in names)
        host("ip","netns","add",PHYSICAL_NS)
        cleanup.callback(host,"ip","netns","del",PHYSICAL_NS)
        ns(PHYSICAL_NS,"ip","link","set","lo","up")
        host("ip","link","add","m0mdnsp0","type","veth","peer","name","lan0","netns",PHYSICAL_NS)
        cleanup.callback(host,"ip","link","del","m0mdnsp0")
        host("ip","link","set","m0mdnsp0","master",BRIDGE,"up")
        ns(PHYSICAL_NS,"ip","-4","addr","add",LOCAL_DNS+"/24","dev","lan0")
        if physical_extra is not None:
            ns(PHYSICAL_NS,"ip","-4","addr","add",physical_extra+"/32","dev","lan0")
        ns(PHYSICAL_NS,"ip","link","set","lan0","up")
        host("ip","link","add","m0mdnss0","type","veth","peer","name","m0mdnst0")
        host("ip","link","set","m0mdnss0","netns",SERVER)
        cleanup.callback(ns,SERVER,"ip","link","del","m0mdnss0")
        host("ip","link","set","m0mdnst0","netns",ORIGIN)
        ns(SERVER,"ip","-4","addr","add",TUNNEL_SERVER_LINK+"/30","dev","m0mdnss0")
        ns(ORIGIN,"ip","-4","addr","add",TUNNEL_DNS_LINK+"/30","dev","m0mdnst0")
        ns(SERVER,"ip","link","set","m0mdnss0","up")
        ns(ORIGIN,"ip","link","set","m0mdnst0","up")
        ns(ORIGIN,"ip","-4","addr","add",tunnel_dns+"/32","dev","m0mdnst0")
        ns(SERVER,"ip","-4","route","add",tunnel_dns+"/32","via",TUNNEL_DNS_LINK,"dev","m0mdnss0")
        ns(ORIGIN,"ip","-4","route","add","10.66.0.128/25","via",TUNNEL_SERVER_LINK,"dev","m0mdnst0")
        # Don't admit a fallback RF path from the raw guest across the
        # fixture's own router to the tunneled authority. The product's
        # authenticated TUN or Linux-owned egress does not match this rule.
        row=["FORWARD","-i","wan0","-s",CLIENT4+"/32","-d",tunnel_dns+"/32","-j","REJECT"]
        ns(SERVER,"iptables","-I",*row)
        cleanup.callback(ns,SERVER,"iptables","-D",*row)
        yield


def traffic_class(package):
    assert package in (TRAFFIC_PKG,EXCLUDED_PACKAGE)
    return package+"/org.wbdnext.roottraffic.m0_android_root_traffic"


class OwnBootstrap:
    def __init__(self,zone):
        self.zone=zone

    @property
    def client_peer_args(self):
        return ["--peer-ip",f"boot.{self.zone.selected_nonce}.m0.test","--dns.direct",LOCAL_DNS]

    def verify(self,out,net):
        result=self.zone.bootstrap_witness(net)
        check(result["status"]=="PASS")
        return result


class ManagedZone:
    def __init__(self,out,policy,*,with_bootstrap=False):
        assert policy in POLICY_MODES
        self.out=out
        self.policy=policy
        self.excluded=None
        self.selected_nonce=secrets.token_hex(8)
        self.excluded_nonce=secrets.token_hex(8)
        self.logs={r:out/("managed-authority-"+r+".log") for r in ROLES}
        self.rules=None
        self.witness={}
        self.owner_uid=None
        self.bootstrap=OwnBootstrap(self) if with_bootstrap else None

    def route_flags(self,net):
        if self.owner_uid is None:
            return ("--android-route-uid",net["uid"])
        excluded=sorted((self.owner_uid,int(self.excluded["uid"])))
        check(len({*excluded,int(net["uid"])})==3)
        return ("--android-route-all-apps","--android-route-exclude-appids",",".join(map(str,excluded)))

    def app_ranges(self,net):
        if self.owner_uid is None:
            uid=int(net["uid"])
            return [(9600,uid,uid)]
        return exact_ranges("all",int(net["uid"]),int(self.excluded["uid"]),self.owner_uid)

    @contextmanager
    def authorities(self):
        with ExitStack() as owners:
            for role,ns_name in (("physical",PHYSICAL_NS),("tunnel",ORIGIN)):
                log=owners.enter_context(self.logs[role].open("w"))
                bootstrap=["--bootstrap-nonce",self.selected_nonce] if self.bootstrap and role=="physical" else []
                proc=subprocess.Popen(["sudo","-n","ip","netns","exec",ns_name,sys.executable,"-B","-u",
                    str(HERE/"m0_android_root_dual_dns_fixture.py"),"--role",role,
                    "--nonce",self.selected_nonce,"--nonce",self.excluded_nonce,*bootstrap],stdout=log,stderr=subprocess.STDOUT)
                owners.callback(finish,proc)
                wait_for(lambda:proc.poll() is None and '"LISTENING"' in self.logs[role].read_text(),
                         8,"managed test authority not bound")
            yield self

    def prepare(self,private,guest_dir):
        if self.policy!="cn":
            return
        # Test-only exact domain rows, no third-party rules or asset install.
        self.rules=private/"managed-dns-cn.txt"
        self.rules.write_text("".join(f"={kind}.{self.selected_nonce}.m0.test\n" for kind in ("cn","tc-cn","stream-cn")),
                              encoding="ascii")
        adb("push",self.rules,guest_dir+"/managed-dns-cn.txt",timeout=15)
        guest("chmod","600",guest_dir+"/managed-dns-cn.txt")

    def flags(self,guest_dir):
        flags=["--android-app-dns-mode",self.policy,"--android-app-dns-user","0"]
        if self.policy in ("physical","cn"):
            flags+=["--android-app-dns-physical",LOCAL_DNS]
        if self.policy in ("tunnel","cn"):
            flags+=["--android-app-dns-tunnel",TUNNEL_DNS]
        if self.policy=="cn":
            check(self.rules is not None)
            flags+=["--android-app-dns-cn-rules",guest_dir+"/managed-dns-cn.txt"]
        return flags

    def kernel_snapshot(self,out,phase):
        rules=guest("ip","-4","-o","rule","show",timeout=8)
        links=guest("ip","-o","link","show",timeout=8)
        nat=guest("iptables","-w","3","-t","nat","-S","OUTPUT",timeout=8)
        filt=guest("iptables","-w","3","-t","filter","-S","INPUT",timeout=8)
        state={
            "rules":sorted(x.strip() for x in rules.splitlines() if
                re.match(r"^(?:9100|9101|9598):\s",x.strip()) or re.search(r"\blookup\s+(?:19843|19845)\b",x)),
            "links":sorted(x.strip() for x in links.splitlines() if re.search(r"\bwbdmd[0-9a-f]{10}\b",x)),
            "redirects":sorted(x.strip() for x in nat.splitlines() if "wbd-managed-dns-v1" in x),
            "guards":sorted(x.strip() for x in filt.splitlines() if "wbd-managed-dns-v1" in x),
        }
        (out/f"managed-dns-{phase}-kernel-runner-only.json").write_text(json.dumps(state),encoding="utf-8")
        return state

    def before(self,out,net):
        check(net["network_dns_ipv4"]==self.excluded["network_dns_ipv4"]==LOCAL_DNS)
        check(net["network_handle"]==self.excluded["network_handle"] and net["uid"]!=self.excluded["uid"])
        check(all(10000<=int(x["uid"])<20000 for x in (net,self.excluded)))
        self.witness={"selected_network_dhcp_dns":True,"distinct_ordinary_uids":True}
        self.initial_owner=self.kernel_snapshot(out,"before")
        check(not any(self.initial_owner.values()))
        if self.owner_uid is not None:
            self.initial_routes=capture_state(out,"all-scope-before")
            check(not owned_ranges("\n".join(self.initial_routes["rules"])) and self.initial_routes["journal"]=="absent")

    def instrument(self,out,net,role,nonce):
        package=TRAFFIC_PKG if role=="selected" else EXCLUDED_PACKAGE
        report=adb("shell","am","instrument","-w","-r","-e","phase","managed-dns","-e","dns_role",role,
                   "-e","dns_nonce",nonce,"-e","dns_handle",net["network_handle"],
                   "-e","dns_policy",self.policy,traffic_class(package),timeout=70)
        (out/(role+"-managed-dns-app.log")).write_text(report,encoding="utf-8")
        r=instrumentation_fields(report)
        check("INSTRUMENTATION_CODE: -1" in report and r["result"]=="PASS" and r["dns_role"]==role and
              r["uid"]==net["uid"] and r["app_window_focused"]=="true" and
              r["dns_system_answers"]=="true" and r["dns_nxdomain"]=="true" and r["dns_policy"]==self.policy)
        if role=="selected":
            check(r["dns_explicit_udp_tc_tcp"]=="true" and r["dns_selected_wifi_handle"]=="true")
        return True

    def authority_rows(self):
        rows=[]
        for role,path in self.logs.items():
            with path.open("rb") as f:
                data=f.read(256*1024+1)
            check(0<len(data)<=256*1024)
            for line in data.splitlines()[1:]:
                row=json.loads(line)
                check(row["authority"]==role.upper())
                rows.append((role,row))
        return rows

    def bootstrap_witness(self,net):
        rows=[(role,row) for role,row in self.authority_rows() if row["case"]=="BOOTSTRAP"]
        exact=all(role=="physical" and row["fixture_nonce"]==self.selected_nonce and
                  row["fixture_source_ip"]==CLIENT4 for role,row in rows)
        observed=any(row["qtype"]=="A" and row["outcome"]=="A" for _,row in rows)
        check(BOOTSTRAP_PEER==SERVER4)
        good=bool(exact and observed and net.get("network_dns_ipv4")==LOCAL_DNS)
        return {"status":"PASS" if good else "UNVERIFIED","same_selected_wifi_dhcp_resolver":good,
                "private_a_answer_witnessed":bool(exact and observed)}

    def verify_wire(self,lease):
        # Check both peers, both ordinary UID nonces and every exact QNAME.
        rows=self.authority_rows()
        selected_cases={
            kind:(intended_role(self.policy,kind),proto,outcome)
            for kind,proto,outcome in (("CN","UDP","A"),("GLOBAL","UDP","A"),("NXDOMAIN","UDP","NXDOMAIN"),
                ("TCP_CN","TCP","A"),("TCP_GLOBAL","TCP","A"),("STREAM_CN","TCP","A"),("STREAM_GLOBAL","TCP","A"))
        }
        expected={(self.selected_nonce,kind):details for kind,details in selected_cases.items()}
        for kind in ("CN","GLOBAL","NXDOMAIN"):
            expected[(self.excluded_nonce,kind)]=("physical","UDP","NXDOMAIN" if kind=="NXDOMAIN" else "A")
        counts={key:0 for key in expected}
        tc=set()
        seen_tunnel_source=set()
        for role,row in rows:
            if row["case"]=="BOOTSTRAP" and self.bootstrap:
                check(role=="physical" and row["fixture_nonce"]==self.selected_nonce and row["fixture_source_ip"]==CLIENT4)
                continue
            key=row["fixture_nonce"],row["case"]
            check(key in expected and role==expected[key][0])
            source=row["fixture_source_ip"]
            if role=="physical":
                check(source==CLIENT4)
            else:
                check(source in (lease,TUNNEL_SERVER_LINK))
                seen_tunnel_source.add("AUTHENTICATED_LEASE" if source==lease else "LINUX_PEER_EGRESS")
            if row["case"] in ("STREAM_CN","STREAM_GLOBAL"):
                check(row["transport"]=="TCP")
            if row["qtype"]=="A" and row["transport"]==expected[key][1] and row["outcome"]==expected[key][2]:
                counts[key]+=1
            if key[0]==self.selected_nonce and row["case"] in ("TCP_CN","TCP_GLOBAL") and row["transport"]=="UDP" and row["outcome"]=="TC":
                tc.add(row["case"])
        check(all(counts.values()) and tc=={"TCP_CN","TCP_GLOBAL"})
        selected_roles={v[0] for v in selected_cases.values()}
        result={"cross_authority_queries":0,"selected_cn":PATH_LABELS[selected_cases["CN"][0]],
                "selected_global":PATH_LABELS[selected_cases["GLOBAL"][0]],
                "selected_nxdomain":PATH_LABELS[selected_cases["NXDOMAIN"][0]],
                "excluded_uid_all":"PHYSICAL_WIFI","tunnel_origin_sources":sorted(seen_tunnel_source)}
        if self.policy=="cn":
            result["selected_udp_tc_tcp_both_authorities"]=True
        else:
            check(selected_roles=={self.policy})
            result.update(selected_udp_tc_upstream_tcp=True,selected_app_side_tcp=True,
                          selected_unused_authority_queries=0)
        return result

    def active(self,out,net,lease):
        self.witness.update(status="FAIL",stage="OWNED_DNS_CAPTURE_READBACK")
        try:
            active=self.kernel_snapshot(out,"connected")
            route_ranges=self.app_ranges(net)
            current=[(lo,hi) for _,lo,hi in route_ranges if hi<20000]
            expected=[(9100+2*i+p,lo,hi) for i,(lo,hi) in enumerate(current) for p in (0,1)]
            ownership=[]
            for row in active["rules"]:
                match=re.match(r"^(\d+):\s",row)
                if not match or not 9100<=int(match[1])<9598:
                    continue
                scope=re.search(r"\buidrange (\d+)-(\d+)\b",row)
                check(scope and "fwmark" in row and re.search(r"\blookup 19845\b",row))
                ownership.append((int(match[1]),int(scope[1]),int(scope[2])))
            check(sorted(ownership)==expected)
            if self.owner_uid is not None:
                live=capture_state(out,"all-scope-active")
                check(owned_ranges("\n".join(live["rules"]))==route_ranges and live["journal"]=="present")
                self.witness["all_ordinary_app_route_readback"]=True
            tunnel_rules=len([x for x in active["rules"] if x.startswith("9598:")])
            check(tunnel_rules==(0 if self.policy=="physical" else 2))
            check(len(active["links"])==1 and len(active["redirects"])==2 and len(active["guards"])==4)
            self.witness["native_scope_readback"]={"selected_marked_uid_rules":len(ownership),"tunnel_upstream_rules":tunnel_rules,
                "owned_dns_links":1,"udp_tcp53_redirects":2,"listener_guards":4}
            self.witness["stage"]="SELECTED_ORDINARY_SYSTEM_AND_EXPLICIT_DNS"
            self.instrument(out,net,"selected",self.selected_nonce)
            self.witness["selected_ordinary_resolver"]=True
            self.witness["stage"]="EXCLUDED_ORDINARY_UID"
            self.instrument(out,self.excluded,"excluded",self.excluded_nonce)
            self.witness["excluded_ordinary_resolver"]=True
            self.witness["stage"]="TWO_AUTHORITIES_SOURCE_AND_EXCLUSIVITY"
            self.witness["wire"]=self.verify_wire(lease)
            self.witness["stage"]="SAME_RESOLVER_NON53_TCP"
            non53=ConnectedDNS(out/"unused-h3044-dns.log",("normal4",)).non_dns_tcp(
                out,net["uid"],lease,origin_namespace=PHYSICAL_NS,expected_origin="SERVER_EGRESS")
            self.witness["non_dns_tcp"]=non53
            check(non53["status"]=="PASS" and non53["origin_source"]=="SERVER_EGRESS" and
                  non53["source_path"]=="AUTHENTICATED_TUN_LEASE")
            self.witness.update(status="PASS",stage="OWNED_STOP_PENDING")
        except (AssertionError,KeyError,RuntimeError,TimeoutError,ValueError,subprocess.TimeoutExpired):
            pass
        return self.witness

    def after(self,out,native_log):
        # Independently read both owned firewall and route objects after Stop.
        typed=bool(re.search(r"V4_PUBLIC_ANDROID_MANAGED_DNS_READY family=ipv4 mode="+self.policy+r"(?:\s|$)",
                             native_log))
        dns_removed=bool(re.search(r"V4_PUBLIC_ANDROID_MANAGED_DNS_REMOVED(?:\s|$)",native_log))
        uid_removed=bool(re.search(r"V4_PUBLIC_ANDROID_UID_ROUTE_REMOVED(?:\s|$)",native_log))
        try:
            kernel_clean=self.kernel_snapshot(out,"after")==self.initial_owner
            if self.owner_uid is not None:
                all_end=capture_state(out,"all-scope-after")
                all_clean=(not owned_ranges("\n".join(all_end["rules"])) and all_end["journal"]=="absent" and
                           all_end["guard"]==self.initial_routes["guard"])
                self.witness["all_ordinary_app_route_removed"]=all_clean
                kernel_clean=kernel_clean and all_clean
        except (RuntimeError,subprocess.TimeoutExpired):
            kernel_clean=False
        self.witness["native_dns_ready"]=typed
        self.witness["owned_stop"]={"native_managed_dns_removed":dns_removed,"uid_route_removed":uid_removed,
                                    "owned_rules_firewall_and_dummy_gone":kernel_clean}
        if self.witness.get("status")=="PASS":
            clean=typed and dns_removed and uid_removed and kernel_clean
            self.witness["stage"]="COMPLETE" if clean else "OWNED_STOP_UNVERIFIED"
            if not clean:
                self.witness["status"]="FAIL"


def business_summary(item):
    app=item["tcp_udp"]["android"]
    peer=item["tcp_udp"]["origin"]
    check(item["carriers"]["android"]=="raw" and item["carriers"]["linux"]=="l4")
    check(app["socket_path"]=="default-unbound" and app["tcp_source"]==app["udp_source"]==item["android_lease"])
    check(peer["tcp_bytes"]==[65573,131101] and app["tcp_eof"]==peer["tcp_eof"]=="true")
    check(app["udp_datagrams"]==peer["udp_datagrams"]=="4" and
          all(app[k]==peer[k] and re.fullmatch(r"[0-9a-f]{64}",app[k])
              for k in ("tcp_up","tcp_down","udp_up","udp_down")))
    check(item["stop"]["owned_tuns_removed"] is True and item["stop"]["android"]["joined_reader"] is True and
          item["stop"]["linux"]["joined_reader"] is True)
    return {"tcp_bytes":[65573,131101],"udp_datagrams":4,"hash_eof":True,"owned_stop":True,"server_l4":True}


def source_locked_owner(path,source,native,expected_package=None):
    accepted=("org.wbdnext.rootclient.modes","org.wbdnext.rootclient.h3045")
    if expected_package is not None:
        check(expected_package in (*accepted,"org.wbdnext.rootclient.h3047","org.wbdnext.rootclient.h3048",
                                   "org.wbdnext.rootclient.h3049","org.wbdnext.rootclient.h3050","org.wbdnext.rootclient.h3051","org.wbdnext.rootclient.h3052","org.wbdnext.rootclient.h3053","org.wbdnext.rootclient.h3075qual","org.wbdnext.rootclient.h3080qual","org.wbdnext.rootclient.h3082qual","org.wbdnext.rootclient.h3083qual","org.wbdnext.rootclient.h3084qual"))
        accepted=(expected_package,)
    sdk=Path(os.environ["ANDROID_HOME"])
    bt=sdk/"build-tools/35.0.0"
    run(bt/"apksigner","verify",path,timeout=25)
    package=re.search(r"(?m)^package: name='([^'\r\n]+)' ",
                      run(bt/"aapt2","dump","badging",path,timeout=25))
    check(package is not None and package[1] in accepted)
    with zipfile.ZipFile(path) as z:
        prefix="assets/native-amd64/"
        check(z.getinfo(prefix+"SOURCE").file_size<=128)
        check(z.read(prefix+"SOURCE").decode("ascii").strip()==source)
        for name,embedded in (("wbd-v4-client","wbd-v4-client-amd64"),("libwbd_engine.so","libwbd_engine-amd64.so")):
            item=z.getinfo(prefix+embedded)
            check(0<item.file_size<=128*1024*1024)
            with z.open(item) as data:
                check(hashlib.file_digest(data,"sha256").hexdigest()==native["android"][name])
    # Install only for its real ordinary AppID, never launch or request root.
    adb("install","-r",path,timeout=65)
    return stock_identity(package[1])


def cross_progress(case,profile):
    try:
        safe=progress(case.parent,profile)
    except (Rejected,OSError,UnicodeError):
        safe={"native_fixture_phase":"UNVERIFIED"}
    phase_files={"android":"android-root-client.log","linux":"linux-server.log"}
    proven={}
    for side,name in phase_files.items():
        log=case/name
        if not log.is_file() or log.stat().st_size>2*1024*1024:
            continue
        text=log.read_text(encoding="utf-8",errors="replace")
        if side=="android":
            matches=re.findall(r"V4_PUBLIC_FEC2_READBACK role=client mode=(fixed|auto) requested=(\d+) applied=(\d+) profile=([0-6]) pending=(true|false)",text)
            mtu=re.findall(r"V4_PUBLIC_MTU_PREPARE role=client mtu_budget_version=3 outer_config=(\d{3,4})\b",text)
            if mtu and 576<=int(mtu[-1])<=1500:
                safe["observed_outer_mtu"]=int(mtu[-1])
            if matches:
                mode,want,got,profile_read,pending=matches[-1]
                proven[side]={"mode":mode,"requested":int(want),"applied":int(got),
                              "profile":int(profile_read),"pending":pending=="true"}
            rx=re.findall(r"V4_PUBLIC_FEC2_RX_PROOF role=client source_seen=\d+ source_accepted=(\d+) parity_seen=\d+ parity_accepted=(\d+) systematic_candidate=\d+ recovered_candidate=\d+ systematic_tun=(\d+) recovered_tun=(\d+) tun_failed=(\d+)",text)
            if rx:
                proven["android_rx"]=dict(zip(("source_accepted","parity_accepted","systematic_tun",
                                               "recovered_tun","tun_failed"),map(int,rx[-1])))
        else:
            matches=re.findall(r"V4_PUBLIC_MIXED_NORMAL_FEC_EFFECTIVE mode=(fixed|auto) profile=([0-6]) requested=(\d+) applied=(\d+)",text)
            if matches:
                mode,profile_read,want,got=matches[-1]
                proven[side]={"mode":mode,"requested":int(want),"applied":int(got),"profile":int(profile_read)}
    if proven:
        safe["observed_native_fec"]=proven
    raw=case/"android-ordinary-app.log"
    if not raw.is_file() or raw.stat().st_size>128*1024:
        safe["numeric_app_progress"]="NOT_OBSERVED"
        return safe
    app=instrumentation_fields(raw.read_text(encoding="utf-8",errors="replace"))
    stages=("fixture-input","foreground","foreground-after","udp-open","udp-connect","tcp-open","tcp-connect",
            "tcp-send","tcp-recv-eof",*(f"udp-{op}-{i}" for op in ("send","recv") for i in range(4)))
    last=app.get("error_stage")
    safe["numeric_app_progress"]="COMPLETE" if app.get("result")=="PASS" else last if last in stages else "UNVERIFIED"
    if re.fullmatch(r"[1-4]",app.get("udp_echoes_completed","")):
        safe["ordinary_ipv4_udp_echoes_completed"]=int(app["udp_echoes_completed"])
    safe["ordinary_ipv4_tcp_eof_observed"]=app.get("tcp_eof")=="true"
    return safe


def main():
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--android-native",required=True,type=Path)
    cli.add_argument("--linux-native",required=True,type=Path)
    cli.add_argument("--policy",action="append",choices=POLICY_MODES,
                     help="defaults to cn; repeat physical and tunnel to reuse one stock AVD")
    cli.add_argument("--fec-profile",choices=NORMAL_PROFILES,
                     help="one fresh Normal mode with tunnel DNS, IPv4 Wi-Fi bootstrap and numeric ordinary traffic")
    cli.add_argument("--android-api",type=int,choices=(35,36),default=35)
    cli.add_argument("--owner-apk",type=Path,help="exact native APK only to obtain its excluded ordinary AppID")
    cli.add_argument("--h3045-replay-inputs",type=Path,help="exact frozen product twin ls-tree receipts")
    cli.add_argument("--out",required=True,type=Path,help="runner-private diagnostics")
    cli.add_argument("--receipt",required=True,type=Path,help="only this typed file is safe to upload")
    opts=cli.parse_args()
    policies=opts.policy or ["cn"]
    if len(policies)>1 and (len(policies)!=2 or set(policies)!={"physical","tunnel"}):
        cli.error("only physical and tunnel can be paired in one stock AVD")
    if opts.fec_profile and policies!=["tunnel"]:
        cli.error("the Normal differential requires --policy tunnel")
    if not opts.fec_profile and (opts.owner_apk or opts.h3045_replay_inputs or opts.android_api!=35):
        cli.error("owner APK, frozen replay and API selector are scoped to --fec-profile")
    hosted()
    if opts.fec_profile:
        check(os.environ.get("WBD_ANDROID_FIXTURE_FOREGROUND")=="1")
    harness=os.environ["GITHUB_SHA"]
    source=os.environ.get("WBD_ANDROID_ARTIFACT_SOURCE",harness)
    check(all(re.fullmatch(r"[0-9a-f]{40}",x) for x in (source,harness)))
    if opts.h3045_replay_inputs is None:
        check(source==harness)
    check(opts.out.resolve()!=opts.receipt.resolve() and not opts.receipt.exists())
    opts.out.mkdir(exist_ok=True,parents=True)
    paired=len(policies)==2
    zones=[ManagedZone((opts.out/policy) if paired else opts.out,policy,with_bootstrap=bool(opts.fec_profile))
           for policy in policies]
    for zone in zones:
        zone.out.mkdir(exist_ok=True)
    receipt={"schema":"M0_ANDROID_MANAGED_DNS_POLICIES_V1" if paired else "M0_ANDROID_MANAGED_DNS_CROSS_AUTHORITY_V1",
             "source":source,"scope":"STOCK_API35_X64_WIFI_SELECTED_ORDINARY_UID_AND_UNMANAGED_UID",
             "app_root_connect":"NOT_RUN","physical_phone":"NOT_RUN","status":"FAIL"}
    if opts.fec_profile:
        receipt.update(schema="M0_ANDROID_MANAGED_DNS_FEC_V1",harness_sha=harness,profile=opts.fec_profile,
                       scope=f"STOCK_API{opts.android_api}_X64_WIFI_ROOT_CLI_AND_INDEPENDENT_ORDINARY_APPS",
                       planned_uid_scope="ALL_ORDINARY_APPS" if opts.owner_apk else "SINGLE_ORDINARY_UID",
                       apk_root_manager_connect="NOT_RUN")
    if paired:
        receipt.update(policies=policies,scenes={})
    else:
        receipt["mode"]=policies[0]
    stage="NATIVE_PROVENANCE"
    zone=zones[0]
    arm_result=receipt
    profile=opts.fec_profile or "normal4"
    case=None
    selected=None
    try:
        android,linux=opts.android_native.resolve(),opts.linux_native.resolve()
        native=native_products(android,linux,source,h3045_replay_inputs=opts.h3045_replay_inputs)
        if opts.fec_profile:
            receipt["native_sha256"]=native
        stage="SEPARATE_OWNED_WIRE"
        with managed_wire(),ExitStack() as owned,ExitStack() as authorities:
            stage="TWO_OWNED_AUTHORITIES"
            authorities.enter_context(zone.authorities())
            stage="OWNED_DHCP"
            lease_file=owned.enter_context(owned_dhcp(opts.out,dns=LOCAL_DNS))
            stage="OFFICIAL_STOCK_AVD"
            owned.enter_context(emulator(opts.out,medium="wifi",classic_wifi=True,api=opts.android_api))
            ident=build_identity(api=opts.android_api)
            check(ident["ro.build.version.sdk"]==str(opts.android_api) and ident["ro.product.cpu.abi"]=="x86_64")
            check(guest("id","-u")=="2000" and guest("getenforce")=="Enforcing")
            owner_uid=None
            if opts.fec_profile:
                receipt["observed_android_api"]=opts.android_api
                try:
                    page=guest("getconf","PAGE_SIZE",timeout=8)
                except (RuntimeError,subprocess.TimeoutExpired):
                    page=""
                receipt["page_size_bytes"]=int(page) if page in ("4096","16384","65536") else None
            if opts.owner_apk:
                stage="SIGNED_OWNER_APPID_ONLY"
                owner_uid=source_locked_owner(opts.owner_apk.resolve(strict=True),source,native)
                receipt["signed_owner_appid_readback"]=True
            stage="STOCK_ADB_ROOT"
            with root_guest() as enforce:
                check(enforce=="Enforcing")
                stage="OWNED_WIFI_LINK"
                tap=witness_links({},lease_file,require_ipv6=False,medium="wifi")
                stage="TWO_REAL_ORDINARY_UIDS"
                primary_dir=opts.out/"selected"
                other_dir=opts.out/"excluded"
                primary_dir.mkdir()
                other_dir.mkdir()
                with tempfile.TemporaryDirectory() as td:
                    primary=Path(td)/"a"
                    secondary=Path(td)/"b"
                    primary.mkdir()
                    secondary.mkdir()
                    selected=android_network(primary_dir,primary,tap["guest_iface"],"wifi")
                    excluded=android_network(other_dir,secondary,tap["guest_iface"],"wifi",EXCLUDED_PACKAGE)
                for i,zone in enumerate(zones):
                    if paired:
                        arm_result={"mode":zone.policy,"status":"FAIL"}
                        receipt["scenes"][zone.policy]=arm_result
                    if i:
                        stage="TWO_OWNED_AUTHORITIES"
                        authorities.enter_context(zone.authorities())
                    zone.excluded=excluded
                    zone.owner_uid=owner_uid
                    stage="ACTUAL_PROTECTED_CLIENT_AND_APPLICATIONS"
                    case=zone.out/profile
                    case.mkdir()
                    item=qualified_service(case,linux,android/"wbd-v4-client",android/"libwbd_engine.so",
                        tap["guest_iface"],profile,selected,outer_mtu=1350,managed_dns=zone,bootstrap=zone.bootstrap)
                    if opts.fec_profile:
                        witness=cross_progress(case,profile)
                        arm_result["trial"]=witness
                        check_mode(item,profile,witness)
                        check(witness["business"]["udp_bytes_each"]==47+512+987+witness["inner_mtu"]-28)
                        witness["business"]["udp_payload_sizes"]=[47,512,987,witness["inner_mtu"]-28]
                    arm_result["business"]=business_summary(item)
                    arm_result["managed_dns"]=zone.witness
                    if paired:
                        arm_result["status"]=zone.witness["status"]
                    # Don't start a fresh service if the previous service
                    # cannot independently prove removal of its DNS ownership.
                    if i+1<len(zones):
                        stage="BETWEEN_POLICY_OWNED_STOP"
                        check(all(zone.witness["owned_stop"].values()))
                    authorities.close()
            check(guest("id","-u")=="2000" and guest("getenforce")=="Enforcing")
        receipt["adb_uid_after"]=2000
        if paired:
            receipt["one_stock_avd"]=True
        stage="MANAGED_DNS_AND_STOP_RECEIPT"
        check(all(z.witness["status"]=="PASS" and z.witness["stage"]=="COMPLETE" for z in zones))
        receipt["status"]="PASS"
        stage="COMPLETE"
    except (AssertionError,KeyError,RuntimeError,TimeoutError,ValueError,Rejected,OSError,zipfile.BadZipFile,
            subprocess.TimeoutExpired) as err:
        # Write detailed exception only to the private runner directory.
        (opts.out/"managed-runner-only-failure.log").write_text(repr(err),encoding="utf-8")
    finally:
        if opts.fec_profile and case is not None and case.is_dir():
            if "trial" not in arm_result:
                arm_result["trial"]=cross_progress(case,profile)
            if selected is not None:
                try:
                    arm_result["bootstrap"]=zone.bootstrap_witness(selected)
                except (OSError,ValueError,KeyError,AssertionError):
                    arm_result["bootstrap"]={"status":"UNVERIFIED"}
        if zone.witness:
            arm_result["managed_dns"]=zone.witness
        receipt["stage"]=stage
        opts.receipt.write_text(json.dumps(receipt,indent=2)+"\n",encoding="utf-8")
    print("M0_ANDROID_MANAGED_DNS",receipt["status"],stage)
    return 0 if receipt["status"]=="PASS" else 1


if __name__=="__main__":
    raise SystemExit(main())
