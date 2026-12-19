"""Source-locked stock Android DNS-policy audit against only owned addresses."""
import argparse
import base64
from contextlib import ExitStack, contextmanager
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import zipfile

from m0_android_root_business import TRAFFIC_PKG, android_network, instrumentation_fields, qualified_service
from m0_android_root_connected_dns import ConnectedDNS
from m0_android_root_dns_policy_fixture import (
    CUSTOM_PHYSICAL, CUSTOM_TUNNEL, HTTP_BODY, LOCAL_DNS, ROLES,
)
from m0_android_root_fixture import (
    CLIENT4, ORIGIN, SERVER, SERVER4, adb, build_identity, emulator, guest, hosted,
    native_products, owned_dhcp, wait_for, wait_for_owned_adbd, witness_links,
)
from m0_android_root_managed_dns_check import (
    EXCLUDED_PACKAGE, PHYSICAL_NS, TUNNEL_SERVER_LINK, ManagedZone, check,
    cross_progress, finish, managed_wire, source_locked_owner, traffic_class,
)
from m0_android_root_modes_check import Rejected, check_mode
from m0_android_root_owned_https import HTTPS_NAMES, make_certificates, owned_certificates
from m0_android_root_route_qualification import capture_state, owned_ranges
from m0_android_root_dns_mark_witness import probe as mark_probe
from m0_android_root_dns_v6 import readback as ipv6_readback

ROOT=Path(__file__).resolve().parent


# Use only the stock AOSP test guest already matched by this private fixture.
@contextmanager
def witnessed_stock_root(receipt):
    before=guest("getenforce")
    check(before=="Enforcing")
    check(guest("id","-u")=="2000")
    state=receipt.setdefault("stock_adb",{})

    def issue(command):
        try:
            adb(command,timeout=25)
        except subprocess.TimeoutExpired:
            # ADB can disconnect after the guest accepted the requested
            # stock adbd restart. The independently observed UID is decisive.
            state[command+"_request"]="WAITING_AFTER_TIMEOUT"
        except RuntimeError as exc:
            if not re.search(r"(device offline|device not found|closed|connection reset)",str(exc),re.I):
                state[command+"_request"]="FAILED"
                raise
            state[command+"_request"]="WAITING_AFTER_TRANSPORT_RESTART"
        else:
            state[command+"_request"]="ACKNOWLEDGED"

    def confirm(uid,key):
        try:
            wait_for_owned_adbd(uid,before)
        except TimeoutError:
            state[key]="TIMEOUT"
            raise
        except AssertionError:
            state[key]="SELINUX_CHANGED"
            raise
        state[key]="PASS"

    try:
        issue("root")
        confirm("0","uid0_and_enforcing")
        yield before
    finally:
        # Re-attest the ordinary UID even when the first request was
        # interrupted rather than assuming it had no effect.
        issue("unroot")
        confirm("2000","uid2000_and_enforcing")

class AuditZone(ManagedZone):
    def __init__(self,out,policy,require_retry,https=False,ipv6=False,mark=False,empty_aaaa=False):
        super().__init__(out,"physical" if policy=="system" else policy,with_bootstrap=True)
        self.policy=policy
        self.require_retry=require_retry and policy in ("tunnel","cn")
        self.logs={role:out/f"authority-{role}.log" for role in (*ROLES,"http")}
        self.https=https
        self.ipv6=ipv6
        self.mark=mark
        self.empty_aaaa=empty_aaaa
        if https:
            self.logs["https"]=out/"owned-https-origin.log"
        self.apps={}

    @contextmanager
    def authorities(self):
        with ExitStack() as owners:
            for role,path in self.logs.items():
                if role=="https":
                    certs=owners.enter_context(owned_certificates())
                    self.ca=base64.b64encode(make_certificates(certs,self.selected_nonce)).decode("ascii")
                    tool=["m0_android_root_owned_https.py","--certs",str(certs)]
                else:
                    tool=["m0_android_root_dns_policy_fixture.py","--role",role]
                    if role!="http":
                        tool+=["--nonce",self.excluded_nonce]
                log=owners.enter_context(path.open("w",encoding="utf-8"))
                proc=subprocess.Popen(["sudo","-n","ip","netns","exec",
                    PHYSICAL_NS if role in ("platform","physical") else ORIGIN,sys.executable,"-B","-u",
                    str(ROOT/tool[0]),*tool[1:],"--nonce",self.selected_nonce],
                    stdout=log,stderr=subprocess.STDOUT)
                owners.callback(finish,proc)
                wait_for(lambda:proc.poll() is None and '"LISTENING"' in path.read_text(),
                         8,"owned DNS/HTTP endpoint did not bind")
            yield self

    def prepare(self,private,guest_dir):
        if self.policy=="cn":
            self.rules=private/"audit-cold-rules.txt"
            self.rules.write_text(f"=cn-a.{self.selected_nonce}.m0.test\n",encoding="ascii")
            adb("push",self.rules,guest_dir+"/managed-dns-cn.txt",timeout=15)
            guest("chmod","600",guest_dir+"/managed-dns-cn.txt")

    def flags(self,guest_dir):
        if self.policy=="system":
            # Same Java contract: no managed redirect or chosen upstream,
            # narrowly preserve only the actual on-link DHCP resolver.
            return ["--android-app-dns-mode","system","--android-system-local-dns",LOCAL_DNS]
        flags=["--android-app-dns-mode",self.policy,"--android-app-dns-user","0"]
        if self.policy in ("physical","cn"):
            flags+=["--android-app-dns-physical",CUSTOM_PHYSICAL]
        if self.policy in ("tunnel","cn"):
            flags+=["--android-app-dns-tunnel",CUSTOM_TUNNEL]
        if self.policy=="cn":
            check(self.rules is not None)
            flags+=["--android-app-dns-cn-rules",guest_dir+"/managed-dns-cn.txt"]
        return flags

    def before(self,out,net):
        super().before(out,net)
        if self.policy=="system":
            self.before_system=self.system_rules(self.initial_routes["rules"])
            check(not self.before_system)

    @staticmethod
    def system_rules(rows):
        return sorted(row.strip() for row in rows if re.match(r"^9599:\s",row.strip()) and
                      re.search(r"\bto\s+"+re.escape(LOCAL_DNS)+r"(?:/32)?(?:\s|$)",row))

    def active(self,out,net,lease):
        self.lease=lease
        if self.policy!="system":
            return super().active(out,net,lease)
        self.witness.update(status="FAIL",stage="SYSTEM_FOLLOW_READBACK")
        try:
            check(self.kernel_snapshot(out,"system-live")==self.initial_owner)
            state=capture_state(out,"system-all-scope-live")
            plan=self.app_ranges(net)
            end=9600+len(plan)
            nop=lambda row:bool(re.match(rf"^{end}:.*\bnop\b",row.strip()))
            cleaned=[row for row in state["rules"] if not nop(row)]
            check(owned_ranges("\n".join(cleaned))==plan and state["journal"]=="present")
            physical=self.system_rules(state["rules"])
            check(len(physical)==2*len(plan) and all("fwmark" in x and "goto" in x for x in physical))
            self.witness.update(no_managed_redirect=True,system_only_marked_onlink_dns_rules=len(physical),
                                all_ordinary_app_route_readback=True,stage="SYSTEM_FOLLOW_REAL_DNS_HTTP")
            self.instrument(out,net,"selected",self.selected_nonce)
            self.instrument(out,self.excluded,"excluded",self.excluded_nonce)
            self.witness["wire"]=self.verify_wire(lease)
            self.witness["stage"]="SAME_RESOLVER_NON53_TCP"
            non53=ConnectedDNS(out/"unused-system-dns-audit.log",("normal4",)).non_dns_tcp(
                out,net["uid"],lease,origin_namespace=PHYSICAL_NS,expected_origin="SERVER_EGRESS")
            self.witness["non_dns_tcp"]=non53
            check(non53["status"]=="PASS" and non53["source_path"]=="AUTHENTICATED_TUN_LEASE")
            self.witness.update(status="PASS",stage="OWNED_STOP_PENDING")
        except (AssertionError,KeyError,RuntimeError,TimeoutError,ValueError,subprocess.TimeoutExpired):
            pass
        return self.witness

    def after(self,out,native_log):
        if self.policy!="system":
            super().after(out,native_log)
            return
        expected=self.witness.get("system_only_marked_onlink_dns_rules",0)//2
        applied=bool(expected and re.search(
            rf"V4_PUBLIC_ANDROID_LOCAL_DNS_ROUTE_APPLIED family=ipv4 resolvers=1 uid_ranges={expected} "
            rf"udp_rules={expected} tcp_rules={expected} kernel_readback=1(?:\s|$)",native_log))
        removed="V4_PUBLIC_ANDROID_LOCAL_DNS_ROUTE_REMOVED" in native_log
        uid_removed="V4_PUBLIC_ANDROID_UID_ROUTE_REMOVED" in native_log
        check_no_managed="V4_PUBLIC_ANDROID_MANAGED_DNS_READY" not in native_log
        try:
            end=capture_state(out,"system-all-scope-after")
            clean=(self.kernel_snapshot(out,"system-after")==self.initial_owner and
                   self.system_rules(end["rules"])==self.before_system and
                   end["journal"]=="absent" and not owned_ranges("\n".join(end["rules"])) and
                   end["guard"]==self.initial_routes["guard"])
        except (AssertionError,RuntimeError,subprocess.TimeoutExpired):
            clean=False
        self.witness["native_system_dns_readback"]=applied
        self.witness["owned_stop"]={"native_system_dns_exception_removed":removed,
            "uid_route_removed":uid_removed,"all_owned_rules_clean":clean,"no_managed_dns_owner":check_no_managed}
        if self.witness.get("status")=="PASS":
            good=applied and all(self.witness["owned_stop"].values())
            self.witness.update(status="PASS" if good else "FAIL",stage="COMPLETE" if good else "OWNED_STOP_UNVERIFIED")

    @contextmanager
    def ipv6_endpoint(self,enabled,nonce):
        if not enabled:
            yield lambda:"NOT_RUN"
            return
        path=self.out/"owned-ipv6-origin-private.log"
        with path.open("w",encoding="utf-8") as log:
            proc=subprocess.Popen(["sudo","-n","ip","netns","exec",SERVER,sys.executable,"-B","-u",
                str(ROOT/"m0_android_root_dns_v6.py"),"--nonce",nonce,"--wait-seconds","38"],
                stdout=log,stderr=subprocess.STDOUT)
            try:
                wait_for(lambda:proc.poll() is None and '"LISTENING"' in path.read_text(),
                         8,"owned IPv6 endpoint did not bind")
                def result():
                    try:
                        proc.wait(42)
                    except subprocess.TimeoutExpired:
                        return "UNVERIFIED"
                    return json.loads(path.read_text().splitlines()[-1]).get("ipv6_witness","UNVERIFIED")
                yield result
            finally:
                finish(proc)

    def instrument(self,out,net,role,nonce):
        tls_args=["-e","owned_https_ca_der",self.ca] if self.https and role=="selected" else []
        ipv6=self.ipv6 and role=="selected"
        v6_args=["-e","owned_ipv6_probe","1"] if ipv6 else []
        if self.empty_aaaa:
            v6_args+=["-e","managed_empty_aaaa","1"]
        if self.mark and role=="selected":
            self.witness["kernel_dns_route_mark"]=mark_probe(net,self.excluded)
        with self.ipv6_endpoint(ipv6,nonce) as v6_endpoint:
            trace=adb("shell","am","instrument","-w","-r","-e","phase","audited-dns",
                "-e","dns_role",role,"-e","dns_nonce",nonce,"-e","dns_policy",self.policy,
                "-e","dns_handle",net["network_handle"],"-e","dns_lease",self.lease,*tls_args,*v6_args,
                traffic_class(TRAFFIC_PKG if role=="selected" else EXCLUDED_PACKAGE),timeout=90)
            if ipv6:
                self.ipv6_input=(instrumentation_fields(trace),v6_endpoint())
        (out/f"dns-audit-{role}-runner-only.log").write_text(trace,encoding="utf-8")
        raw=instrumentation_fields(trace)
        stages=("platform-a","typed-aaaa-cname","negative-rcode","explicit-tcp","http-fetch","edns4096-tc-tcp",
                "large-udp","no-tc-no-app-retry","COMPLETE")
        status={"stage":raw.get("dns_audit_stage") if raw.get("dns_audit_stage") in stages else "UNVERIFIED",
                "ordinary_platform_a":raw.get("dns_audit_platform_a")=="true",
                "ordinary_http_hash_eof":raw.get("dns_audit_http")=="true",
                "explicit_app_tcp":raw.get("dns_audit_explicit_tcp")=="true",
                "negative_rcodes_exact":raw.get("dns_audit_negative_rcodes")=="3,5,2"}
        for key,field,allowed in (
                ("large_udp_app","dns_audit_large_app",("APP_TC_TCP_FULL","UDP_FULL","SERVFAIL","TIMEOUT")),
                ("no_tc_app","dns_audit_no_tc_app",("A","SERVFAIL","TIMEOUT"))):
            if raw.get(field) in allowed:
                status[key]=raw[field]
        for key,field,lo,hi in (
                ("tc_tcp_app_bytes","dns_audit_tc_tcp_bytes",4097,16384),
                ("large_udp_app_bytes","dns_audit_large_udp_bytes",1501,4096)):
            value=raw.get(field,"")
            if re.fullmatch(r"\d{4,5}",value) and lo<=int(value)<=hi:
                status[key]=int(value)
        if raw.get("dns_audit_aaaa") in ("UPSTREAM_ANSWER","EXCLUDED_UPSTREAM_ANSWER","NOERROR_NODATA_UDP_AND_TCP"):
            status["aaaa_policy"]=raw["dns_audit_aaaa"]
        self.apps[role]=status
        self.witness["ordinary_apps"]=self.apps
        if tls_args:
            allowed=("TRUSTED_HTTPS_HASH_EOF","CERTIFICATE_REJECTED","RESET","PEER_EOF","TIMEOUT",
                     "UNEXPECTED_TLS_SUCCESS","OTHER_IO")
            self.witness["owned_https"]={
                "status":"UNVERIFIED",
                "app_stage":raw.get("owned_https_stage") if raw.get("owned_https_stage")
                    in ("valid","wrong","reset","COMPLETE") else "UNVERIFIED",
                "app":{tag:{
                    "dns_exact_a":raw.get(f"owned_https_{tag}_dns")=="EXACT_A",
                    "authenticated_route":raw.get(f"owned_https_{tag}_route")=="AUTHENTICATED_TUN_LEASE",
                    "outcome":raw.get(f"owned_https_{tag}") if raw.get(f"owned_https_{tag}") in allowed else "UNVERIFIED"
                } for tag in ("valid","wrong","reset")}}
        check(raw.get("uid")==net["uid"] and raw.get("app_window_focused")=="true" and
              raw.get("result")=="PASS" and "INSTRUMENTATION_CODE: -1" in trace)
        check(status["ordinary_platform_a"])
        if role=="selected":
            check(status["stage"]=="COMPLETE" and status["ordinary_http_hash_eof"] and
                  status["explicit_app_tcp"] and status["negative_rcodes_exact"] and status.get("tc_tcp_app_bytes"))
        return True

    def rows(self,role):
        with self.logs[role].open("rb") as f:
            data=f.read(256*1024+1)
        check(0<len(data)<=256*1024)
        first,*rest=data.splitlines()
        check(json.loads(first)["status"]=="LISTENING")
        return [json.loads(x) for x in rest]

    def bootstrap_witness(self,net):
        boot=[(role,row) for role in ROLES for row in self.rows(role) if row["case"]=="boot"]
        good=(bool(boot) and all(role=="platform" and row["nonce"]==self.selected_nonce and
                row["fixture_source"]==CLIENT4 for role,row in boot) and
                any(row["outcome"]=="A" and row["qtype"]==1 for _,row in boot) and
                net.get("network_dns_ipv4")==LOCAL_DNS)
        return {"status":"PASS" if good else "UNVERIFIED","same_selected_wifi_dhcp_resolver":good,
                "independent_physical_bootstrap":good}

    def intended_role(self,label):
        if self.policy=="system":
            return "platform"
        if self.policy=="physical" or self.policy=="cn" and label=="cn-a":
            return "physical"
        return "tunnel"

    def verify_wire(self,lease):
        selected={}
        excluded_a=0
        excluded_aaaa=0
        cross=0
        source_classes=set()
        for role in ROLES:
            for row in self.rows(role):
                check(row["role"]==role)
                tag,nonce,ip=row["case"],row["nonce"],row["fixture_source"]
                if nonce==self.selected_nonce and tag=="boot":
                    check(role=="platform" and ip==CLIENT4)
                    continue
                if nonce==self.excluded_nonce:
                    check(tag=="a" or self.empty_aaaa and tag=="aaaa")
                    if role!="platform" or ip!=CLIENT4:
                        cross+=1
                    if row["qtype"]==1 and row["outcome"]=="A":
                        excluded_a+=1
                    if row["qtype"]==28 and row["outcome"]=="AAAA":
                        excluded_aaaa+=1
                    continue
                check(nonce==self.selected_nonce)
                if role!=self.intended_role(tag) or (role=="tunnel" and ip not in (lease,TUNNEL_SERVER_LINK)) or (
                        role!="tunnel" and ip!=CLIENT4):
                    cross+=1
                    continue
                source_classes.add(("AUTHENTICATED_LEASE" if ip==lease else "LINUX_PEER_EGRESS")
                                   if role=="tunnel" else "PHYSICAL_WIFI")
                selected.setdefault(tag,[]).append(row)
        self.witness["wrong_authority_or_source"]=cross
        check(cross==0 and excluded_a>0)
        rows=(("a",1,"A",0),("alias",1,"CNAME_A",0),("missing",1,"RCODE",3),("refused",1,"RCODE",5),
              ("servfail",1,"RCODE",2),("stream",1,"A",0),("fetch",1,"A",0))
        if self.empty_aaaa:
            actual_aaaa=sum(r["qtype"]==28 for group in selected.values() for r in group)
            check(actual_aaaa==0 and excluded_aaaa>0)
            check(self.apps["selected"]["aaaa_policy"]=="NOERROR_NODATA_UDP_AND_TCP" and
                  self.apps["excluded"]["aaaa_policy"]=="EXCLUDED_UPSTREAM_ANSWER")
            self.witness["managed_aaaa"]={"status":"PASS","selected_app":"NOERROR_NODATA_UDP_TCP",
                "selected_queries_at_authority":actual_aaaa,"excluded_app_kept_aaaa":True}
        else:
            rows+=(("aaaa",28,"AAAA",0),)
        for tag,kind,outcome,rcode in rows:
            check(any(r["qtype"]==kind and r["outcome"]==outcome and r["rcode"]==rcode and
                      r["transport"]==("TCP" if tag=="stream" else "UDP") for r in selected.get(tag,())))
        # Each negative was sent by the App exactly once over UDP; preserve
        # the authoritative RCODE without hidden retry even to the right peer.
        negative_tcp=sum(r["transport"]=="TCP" for label in ("missing","refused","servfail")
                         for r in selected.get(label,()))
        self.witness["negative_same_authority_tcp_queries"]=negative_tcp
        check(negative_tcp==0)
        if self.policy=="cn":
            check(all(any(r["outcome"]=="A" and r["qtype"]==1 for r in selected.get(tag,()))
                      for tag in ("cn-a","global-a")))
        tc=selected.get("tc-large",())
        tc_udp=sum(r["transport"]=="UDP" and r["outcome"]=="TC" for r in tc)
        tc_full=sum(r["transport"]=="TCP" and r["outcome"]=="LARGE" and r["dns_bytes"]>4096 for r in tc)
        # A managed relay retries upstream TC, then the App retries the
        # local bounded TC; System follows the native Wi-Fi on-link path.
        check(tc_udp>=1 and tc_full>=(1 if self.policy=="system" else 2))
        http=self.rows("http")
        check(len(http)==1 and http[0]=={"status":"FETCHED","nonce":self.selected_nonce,"fixture_source":SERVER4,
              "body_bytes":len(HTTP_BODY),"body_sha256":hashlib.sha256(HTTP_BODY).hexdigest()})
        no_tc=selected.get("no-tc",())
        silent=sum(r["transport"]=="UDP" and r["outcome"]=="NO_UDP_REPLY" for r in no_tc)
        recovered=sum(r["transport"]=="TCP" and r["outcome"]=="A" for r in no_tc)
        check(silent>=1)
        app_no_tc=self.apps["selected"].get("no_tc_app")
        complete_no_tc=recovered>0 and app_no_tc=="A"
        # Preserve baseline red/green separation: matching endpoint data is a
        # stricter gate for the corrected product, never invented on A1.
        self.witness["no_tc_fallback"]={"ordinary_app_did_not_retry":True,"upstream_udp_no_reply":silent,
            "same_selected_upstream_tcp_answer":recovered,"app_outcome":app_no_tc,
            "status":"PASS" if complete_no_tc else "NO_SUCCESSFUL_FALLBACK"}
        big=selected.get("large-udp",())
        upstream_udp_edns=sorted({r["edns"] or 0 for r in (*tc,*big,*no_tc) if r["transport"]=="UDP"})
        self.witness["upstream_edns"]={"app_advertised_bytes":4096,"udp_sizes_seen":upstream_udp_edns}
        if self.require_retry:
            check(complete_no_tc and upstream_udp_edns and all(512<=x<=1232 for x in upstream_udp_edns))
        else:
            check(complete_no_tc or recovered==0 and app_no_tc in ("SERVFAIL","TIMEOUT"))
        sizes=[r["dns_bytes"] for r in big if r["transport"]=="UDP" and r["outcome"]=="LARGE"]
        check(any(r["transport"]=="UDP" for r in big))
        if self.apps["selected"].get("large_udp_app")=="UDP_FULL":
            check(sizes or any(r["transport"]=="TCP" and r["outcome"]=="LARGE" for r in big))
        if self.https:
            self.verify_https(selected)
        if self.ipv6:
            raw,endpoint=self.ipv6_input
            if self.empty_aaaa:
                got_empty=(raw.get("dns_audit_v6_app")=="PLATFORM_AAAA_UNAVAILABLE" and endpoint=="NO_CONNECTION")
                self.witness["ipv6_business"]={"status":"NO_ADDRESS_FROM_MANAGED_DNS" if got_empty else "UNVERIFIED",
                    "plain_app_has_aaaa":False if got_empty else None,
                    "literal_or_cached_ipv6_barrier":"NOT_PROVIDED"}
                check(got_empty)
            else:
                self.witness["ipv6_business"]=ipv6_readback(raw,endpoint,
                    dns_wire_aaaa=any(row["qtype"]==28 and row["outcome"]=="AAAA" for row in selected.get("v6",())),
                    v4_authenticated=self.apps["selected"]["ordinary_http_hash_eof"])
                check(self.witness["ipv6_business"]["status"] in ("DIRECT_WLAN_IPV6","UNAVAILABLE"))
        full_dns={"selected_scope":self.policy,"source_classes":sorted(source_classes),
            "explicit_custom_tunnel_observed":self.policy in ("tunnel","cn"),
            "explicit_custom_physical_observed":self.policy in ("physical","cn"),
            "excluded_uid_platform_dns":True,"wrong_authority_or_source":0,"a_aaaa_cname":not self.empty_aaaa,"a_and_cname":True,
            "negative_same_authority_tcp_queries":0,
            "negative_rcodes":[3,5,2],"ordinary_hostname_http_hash_eof":True,"http_bytes":len(HTTP_BODY),
            "app_advertised_edns":4096,"observed_upstream_udp_edns":upstream_udp_edns,
            "observed_upstream_tcp_edns":sorted({r["edns"] or 0 for r in (*tc,*big,*no_tc) if r["transport"]=="TCP"}),
            "tc_upstream_udp":tc_udp,"full_tcp_answers_to_selected_upstream":tc_full,
            "large_udp_reply_bytes":sorted(set(sizes)),
            "large_udp_app":self.apps["selected"].get("large_udp_app")}
        return full_dns

    def verify_https(self,selected):
        safe=self.witness["owned_https"]
        app=safe["app"]
        expected={
            "tls-valid":"TLS_HTTP_FETCHED",
            "tls-wrong":"TLS_PEER_REFUSED",
            "tls-reset":"ABORTIVE_CLOSE_AFTER_CLIENT_HELLO",
        }
        origin=self.rows("https")
        safe["origin_witness"]={tag:sum(row["case"]==tag and row["status"]==status and
                                      row["fixture_source"]==SERVER4 for row in origin)
                                for tag,status in expected.items()}
        check(len(origin)==3 and all(count==1 for count in safe["origin_witness"].values()))
        valid=next(row for row in origin if row["case"]=="tls-valid")
        check(valid["body_bytes"]==len(HTTP_BODY) and
              valid["body_sha256"]==hashlib.sha256(HTTP_BODY).hexdigest())
        auth=all(any(row["outcome"]=="A" and row["qtype"]==1 for row in selected.get(tag,()))
                 for tag in HTTPS_NAMES)
        safe.update(origin="LINUX_PEER_EGRESS",owned_origin_valid_hostname_and_body=True,
                    same_listener_wrong_hostname_rejected=app["wrong"]["outcome"]=="CERTIFICATE_REJECTED",
                    owned_origin_reset_after_client_hello=True,real_selected_dns_upstream_for_all_three=auth)
        check(auth and safe["app_stage"]=="COMPLETE" and all(x["dns_exact_a"] and x["authenticated_route"]
              for x in app.values()))
        check(app["valid"]["outcome"]=="TRUSTED_HTTPS_HASH_EOF" and app["wrong"]["outcome"]=="CERTIFICATE_REJECTED")
        # Some forwarding paths expose the owned origin's RST as peer EOF.
        # Those are separate observations; never report App RESET for EOF.
        check(app["reset"]["outcome"] in ("RESET","PEER_EOF"))
        safe.update(status="PASS",single_ephemeral_ca_app_context=True,
                    stock_https_hostname_verification=True,https_body_bytes=len(HTTP_BODY))


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--android-native",required=True,type=Path)
    p.add_argument("--linux-native",required=True,type=Path)
    p.add_argument("--uid-scope",choices=("all","single"),default="all")
    p.add_argument("--owner-apk",type=Path,required=True)
    p.add_argument("--expected-owner-package",choices=("org.wbdnext.rootclient.h3045","org.wbdnext.rootclient.h3047",
                   "org.wbdnext.rootclient.h3048","org.wbdnext.rootclient.h3049","org.wbdnext.rootclient.h3050","org.wbdnext.rootclient.h3051","org.wbdnext.rootclient.h3053","org.wbdnext.rootclient.h3075qual","org.wbdnext.rootclient.h3080qual"),required=True)
    pins=p.add_mutually_exclusive_group()
    pins.add_argument("--h3045-replay-inputs",type=Path,help="exact A1 frozen-product replay")
    pins.add_argument("--replay-inputs",type=Path,help="twin verified git ls-tree snapshots for the exact expected native source")
    p.add_argument("--expected-source",help="full exact native product SHA if also pinned by the caller")
    p.add_argument("--policy",choices=("tunnel","physical","cn","system"),default="tunnel")
    p.add_argument("--profile",required=True,action="append",choices=("normal4","normal-fixed4","normal-auto4","normal6-default"))
    p.add_argument("--fixed-profile",type=int,choices=(1,6),default=6)
    p.add_argument("--android-api",type=int,choices=(35,36),default=36)
    p.add_argument("--require-same-endpoint-tcp",action="store_true")
    p.add_argument("--owned-ipv6",action="store_true")
    p.add_argument("--route-mark-witness",action="store_true")
    p.add_argument("--expect-empty-aaaa",action="store_true")
    p.add_argument("--wifi-reconnect-control",action="store_true",help="same AVD: start, same-link restart, then Wi-Fi reassociation")
    p.add_argument("--owned-https",action="store_true",help="also qualify private HTTPS and post-connect reset")
    p.add_argument("--out",required=True,type=Path,help="private runner files; never upload")
    p.add_argument("--receipt",required=True,type=Path,help="only typed fixed-field receipt to publish")
    opts=p.parse_args()
    if len(opts.profile)!=len(set(opts.profile)):
        p.error("one clean boot may cover each profile only once")
    if opts.require_same_endpoint_tcp and opts.policy not in ("tunnel","cn"):
        p.error("no-TC fallback and the EDNS clamp are gates for the tunnel egress")
    if opts.policy=="system" and opts.expect_empty_aaaa:
        p.error("system mode does not have managed app DNS")
    if opts.wifi_reconnect_control and (len(opts.profile)!=1 or opts.profile[0]=="normal6-default" or not opts.owned_https):
        p.error("reconnect control requires one IPv4 profile and --owned-https")
    planned=[(name,name) for name in opts.profile]
    if opts.wifi_reconnect_control:
        planned=[(label,opts.profile[0]) for label in ("first","same_link_restart","after_wifi_reassociation")]
    hosted()
    check(os.environ.get("WBD_ANDROID_FIXTURE_FOREGROUND")=="1")
    harness=os.environ["GITHUB_SHA"]
    source=os.environ.get("WBD_ANDROID_ARTIFACT_SOURCE",os.environ.get("EXPECTED_SOURCE",harness))
    check(all(re.fullmatch(r"[0-9a-f]{40}",x) for x in (source,harness)))
    check(opts.expected_source is None or opts.expected_source==source)
    check(opts.h3045_replay_inputs is not None or opts.replay_inputs is not None or source==harness)
    if opts.replay_inputs is not None:
        check(opts.expected_source==source)
    check(not opts.receipt.exists() and opts.out.resolve()!=opts.receipt.resolve())
    opts.out.mkdir(parents=True,exist_ok=True)
    result={"schema":"M0_ANDROID_DNS_POLICY_AUDIT_V1","status":"FAIL","source":source,"harness":harness,
            "policy":opts.policy,"profiles":opts.profile,"android_api":opts.android_api,
            "ordinary_scope":"SINGLE_SELECTED_UID_WITH_UNSELECTED_UID" if opts.uid_scope=="single" else "ALL_ORDINARY_APPS_WITH_REAL_EXCLUDED_UID","physical_device":"NOT_RUN",
            "app_gui_and_root_manager":"NOT_RUN","trials":{}}
    stage="IMMUTABLE_NATIVE_INPUTS"
    active=None
    try:
        android=opts.android_native.resolve(strict=True)
        linux=opts.linux_native.resolve(strict=True)
        hashes=native_products(android,linux,source,h3045_replay_inputs=opts.h3045_replay_inputs,
                               replay_inputs=opts.replay_inputs)
        with managed_wire(tunnel_dns=CUSTOM_TUNNEL,physical_extra=CUSTOM_PHYSICAL),ExitStack() as owned,ExitStack() as authorities:
            zones=[]
            for label,_profile in planned:
                path=opts.out/label
                path.mkdir()
                zones.append(AuditZone(path,opts.policy,opts.require_same_endpoint_tcp,opts.owned_https,opts.owned_ipv6,opts.route_mark_witness,opts.expect_empty_aaaa))
            stage="THREE_LOCAL_DNS_ENDPOINTS_AND_HTTP"
            authorities.enter_context(zones[0].authorities())
            lease_file=owned.enter_context(owned_dhcp(opts.out,dns=LOCAL_DNS))
            stage="STOCK_AVD"
            owned.enter_context(emulator(opts.out,medium="wifi",classic_wifi=True,api=opts.android_api))
            identity=build_identity(api=opts.android_api)
            check(identity["ro.build.version.sdk"]==str(opts.android_api))
            check(guest("id","-u")=="2000" and guest("getenforce")=="Enforcing")
            stage="SIGNED_OWNER_APPID_ONLY"
            owner=source_locked_owner(opts.owner_apk.resolve(strict=True),source,hashes,opts.expected_owner_package)
            result["signed_exact_owner_appid"]=True
            stage="STOCK_ADB_ROOT"
            with witnessed_stock_root(result) as enforce:
                check(enforce=="Enforcing")
                stage="OWNED_WIFI_DHCP"
                tap=witness_links({},lease_file,require_ipv6="normal6-default" in opts.profile,medium="wifi")
                stage="TWO_ORDINARY_UIDS_SAME_ANDROID_NETWORK"
                with tempfile.TemporaryDirectory() as td:
                    nets=[]
                    for label,package in (("selected",TRAFFIC_PKG),("excluded",EXCLUDED_PACKAGE)):
                        app=opts.out/label
                        app.mkdir()
                        pdir=Path(td)/label
                        pdir.mkdir()
                        nets.append(android_network(app,pdir,tap["guest_iface"],"wifi",package))
                initial_uids=[net["uid"] for net in nets]
                initial_handles=[net["network_handle"] for net in nets]
                for i,((label,profile),zone) in enumerate(zip(planned,zones)):
                    if opts.wifi_reconnect_control and i==2:
                        stage="STOCK_WIFI_REASSOCIATION"
                        iface=tap["guest_iface"]
                        def on_link():
                            return CLIENT4+"/24" in guest("ip","-4","-o","addr","show","dev",iface)
                        guest("svc","wifi","disable")
                        try:
                            wait_for(lambda:not on_link(),30,"owned AVD Wi-Fi did not lose the IPv4 assignment")
                        finally:
                            guest("svc","wifi","enable")
                        wait_for(on_link,60,"owned AVD Wi-Fi did not regain its IPv4 assignment")
                        with tempfile.TemporaryDirectory() as temp:
                            nets=[]
                            for name,package in (("selected",TRAFFIC_PKG),("excluded",EXCLUDED_PACKAGE)):
                                app=opts.out/("reassociated-"+name)
                                app.mkdir()
                                build=Path(temp)/name
                                build.mkdir()
                                nets.append(android_network(app,build,iface,"wifi",package))
                        result["wifi_reassociation"]={
                            "lost_then_regained_owned_wifi_ipv4":True,
                            "same_app_uids": [net["uid"] for net in nets]==initial_uids,
                            "new_network_handle":nets[0]["network_handle"]!=initial_handles[0],
                            "cellular":"NOT_RUN",
                        }
                        check(result["wifi_reassociation"]["same_app_uids"])
                    if i:
                        stage="THREE_LOCAL_DNS_ENDPOINTS_AND_HTTP"
                        authorities.enter_context(zone.authorities())
                    zone.excluded=nets[1]
                    zone.owner_uid=owner if opts.uid_scope=="all" else None
                    case=zone.out/profile
                    case.mkdir()
                    strength=opts.fixed_profile if profile=="normal-fixed4" else None
                    arm={"status":"FAIL","configured_fixed_profile":strength}
                    result["trials"][label]=arm
                    active=(arm,zone,case,profile,nets[0])
                    stage="PROTECTED_NATIVE_NUMERIC_AND_DNS_HTTP"
                    ipv6_literal = profile=="normal6-default"
                    item=qualified_service(case,linux,android/"wbd-v4-client",android/"libwbd_engine.so",
                        tap["guest_iface"],profile,nets[0],outer_mtu=1350,managed_dns=zone,
                        bootstrap=None if ipv6_literal else zone.bootstrap,unpinned_ipv6_literal=ipv6_literal,
                        fixed_profile=strength)
                    arm["actual_outer_family"]=item["family"]
                    witness=cross_progress(case,profile)
                    arm["numeric_native"]=witness
                    check_mode(item,profile,witness,fixed_profile=strength)
                    arm["bootstrap"]={"status":"NOT_REQUESTED_IPV6_LITERAL"} if ipv6_literal else zone.bootstrap_witness(nets[0])
                    arm["dns"]=zone.witness
                    check((ipv6_literal or arm["bootstrap"]["status"]=="PASS") and zone.witness["stage"]=="COMPLETE" and
                          all(zone.witness["owned_stop"].values()))
                    arm["status"]="PASS"
                    authorities.close()
                stage="ADB_ROOT_RETURN"
            check(guest("id","-u")=="2000" and guest("getenforce")=="Enforcing")
        result["one_stock_guest_for_planned_profiles"]=True
        result["adb_uid_after"]=2000
        result["status"]="PASS"
        stage="COMPLETE"
    except (AssertionError,KeyError,RuntimeError,TimeoutError,ValueError,Rejected,OSError,zipfile.BadZipFile,
            subprocess.TimeoutExpired) as exc:
        (opts.out/"policy-audit-runner-only-failure.log").write_text(repr(exc),encoding="utf-8")
    finally:
        if active is not None:
            arm,zone,case,profile,net=active
            if "numeric_native" not in arm:
                arm["numeric_native"]=cross_progress(case,profile)
            if zone.witness:
                arm["dns"]=zone.witness
            if "bootstrap" not in arm and profile!="normal6-default":
                try:
                    arm["bootstrap"]=zone.bootstrap_witness(net)
                except (AssertionError,KeyError,ValueError,OSError):
                    arm["bootstrap"]={"status":"UNVERIFIED"}
        result["stage"]=stage
        opts.receipt.write_text(json.dumps(result,indent=2)+"\n",encoding="utf-8")
    print("M0_ANDROID_DNS_POLICY_AUDIT",result["status"],stage,opts.policy)
    return 0 if result["status"]=="PASS" else 1


if __name__=="__main__":
    raise SystemExit(main())
