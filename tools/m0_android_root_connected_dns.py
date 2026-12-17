"""Bounded authoritative DNS for Android ordinary-app, not Go bootstrap."""
from contextlib import ExitStack, contextmanager
import json
from pathlib import Path
import re
import secrets
import subprocess

from m0_android_root_fixture import CLIENT4, ORIGIN4, SERVER, SERVER4, adb, hosted, ns, wait_for

# Deliberately not the protected peer: the product has an exact peer throw
# route which would hide differences between ordinary DNS and bootstrap.
ADDRESS = "10.248.79.4"
PHASES = ("before", "connected", "after")


class ConnectedDNS:
    address = ADDRESS

    def __init__(self, log, profiles):
        self.log=log
        assert profiles and len(profiles)==len(set(profiles)) and set(profiles)<={"normal4","normal-fixed4"}
        self.names={(profile,k):("yes-"+secrets.token_hex(8)+".m0.test","no-"+secrets.token_hex(8)+".m0.test")
                    for profile in profiles for k in PHASES}

    def exchange(self, out, profile, phase, uid, *, lease=None):
        from m0_android_root_business import TRAFFIC_CLASS, TRAFFIC_PKG, instrumentation_fields
        assert phase in PHASES and (lease is not None)==(phase=="connected")
        yes,no=self.names[profile,phase]
        result={"status":"FAIL","system_resolver_unbound":False,"answer_matches":False,
                "authoritative_nxdomain":False,"query_path":"UNVERIFIED"}
        try:
            trace=adb("shell","am","instrument","-w","-r","-e","phase","system-dns",
                      "-e","dns_yes",yes+".","-e","dns_no",no+".",TRAFFIC_CLASS,timeout=28)
            (out/f"system-dns-{phase}.log").write_text(trace)
        except (RuntimeError,subprocess.TimeoutExpired):
            # Owned ordinary fixture package only. Do not change resolver or
            # device policy to make a DNS smoke pass.
            try:
                adb("shell","am","force-stop",TRAFFIC_PKG,timeout=6)
            except (RuntimeError,subprocess.TimeoutExpired):
                pass
            result["reason"]="ORDINARY_APP_DNS_INSTRUMENTATION_TIMEOUT_OR_EXIT"
            return result
        app=instrumentation_fields(trace)
        result["system_resolver_unbound"]=app.get("socket_path")=="android-system-resolver-unbound"
        result["answer_matches"]=app.get("dns_answer")==ORIGIN4
        result["authoritative_nxdomain"]=app.get("dns_negative")=="UnknownHostException"
        seen=self.log.read_text(errors="replace")
        if (app.get("uid")!=uid or app.get("app_importance")!="100" or app.get("app_window_focused")!="true" or
                "INSTRUMENTATION_CODE: -1" not in trace or app.get("result")!="PASS"):
            result["reason"]="ORDINARY_APP_DNS_NOT_PASSED"
            return result
        path=verify_log(seen,yes,no,lease)
        if path is None:
            result["reason"]="OWNED_DNS_WIRE_UNVERIFIED"
            return result
        result["query_path"]=path
        if all(result[k] for k in ("system_resolver_unbound","answer_matches","authoritative_nxdomain")):
            result["status"]="PASS"
        return result


def verify_log(seen,yes,no,lease):
    def query(name):
        return set(re.findall(r"\bquery\[A(?:AAA)?\]\s+"+re.escape(name)+r"\s+from\s+(\d+\.\d+\.\d+\.\d+)(?:\s|$)",seen))
    positive,negative=query(yes),query(no)
    if len(positive)!=1 or positive!=negative:
        return None
    source,=positive
    if not re.search(r"\bconfig\s+"+re.escape(yes)+r"\s+is\s+"+re.escape(ORIGIN4)+r"(?:\s|$)",seen):
        return None
    if not re.search(r"\bconfig\s+"+re.escape(no)+r"\s+is\s+NXDOMAIN(?:\s|$)",seen):
        return None
    if source==CLIENT4:
        return "PHYSICAL_WIFI"
    if lease is not None and source==lease:
        return "AUTHENTICATED_TUN_LEASE"
    # An unexpected spoofed address or SNAT path doesn't prove either.
    return None


@contextmanager
def connected_system_dns(out,profiles):
    hosted()
    links=json.loads(ns(SERVER,"ip","-j","link","show"))
    assert {x["ifname"] for x in links}=={"wan0","lo"}
    (wan,)=json.loads(ns(SERVER,"ip","-4","-j","addr","show","dev","wan0"))
    assert {a["local"] for a in wan["addr_info"]}=={SERVER4}
    routes=json.loads(ns(SERVER,"ip","-4","-j","route","show","table","main"))
    assert all(r.get("dst")!="default" for r in routes)
    answers=ConnectedDNS(Path(out)/"system-dns-authority.log",profiles)
    with ExitStack() as owners:
        ns(SERVER,"ip","-4","addr","add",ADDRESS+"/32","dev","wan0")
        owners.callback(ns,SERVER,"ip","-4","addr","del",ADDRESS+"/32","dev","wan0")
        log=owners.enter_context(answers.log.open("w"))
        proc=subprocess.Popen(["sudo","-n","ip","netns","exec",SERVER,"dnsmasq",
            "--conf-file=/dev/null","--keep-in-foreground","--user=root","--group=root",
            "--bind-interfaces","--listen-address="+ADDRESS,"--except-interface=lo","--port=53",
            "--no-resolv","--no-hosts","--no-poll","--local=/m0.test/","--local-ttl=0",
            "--log-queries=extra","--log-facility=-",
            *("--host-record="+p[0]+","+ORIGIN4 for p in answers.names.values())],stdout=log,stderr=subprocess.STDOUT)
        try:
            wait_for(lambda:proc.poll() is None and "started, version" in answers.log.read_text(),
                     8,"owned authoritative Android DNS server did not start")
            yield answers
        finally:
            if proc.poll() is None:
                proc.terminate()
                try:
                    proc.wait(5)
                except subprocess.TimeoutExpired:
                    proc.kill()
                    proc.wait(5)
