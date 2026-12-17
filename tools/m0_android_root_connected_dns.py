"""Bounded authoritative DNS for Android ordinary-app, not Go bootstrap."""
from contextlib import ExitStack, contextmanager
import json
from pathlib import Path
import re
import secrets
import socket
import subprocess
import sys

from m0_android_root_fixture import CLIENT4, ORIGIN4, SERVER, SERVER4, adb, guest, hosted, ns, wait_for

# Deliberately not the protected peer: the product has an exact peer throw
# route which would hide differences between ordinary DNS and bootstrap.
ADDRESS = "10.248.79.4"
NON_DNS_PORT = 45915
PHASES = ("before", "connected", "after")
ORIGIN_SOURCE = "SERVER_LOCAL_ALIAS"


def source_class(value, lease):
    return {CLIENT4:"PHYSICAL_WIFI", SERVER4:"SERVER_EGRESS", ADDRESS:"SERVER_LOCAL_ALIAS",
            lease:"AUTHENTICATED_TUN_LEASE"}.get(value,"UNVERIFIED")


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

    def non_dns_tcp(self,out,uid,lease,*,origin_namespace=SERVER,expected_origin=ORIGIN_SOURCE):
        from m0_android_root_business import TRAFFIC_CLASS, instrumentation_fields
        assert expected_origin in (ORIGIN_SOURCE,"SERVER_EGRESS")
        result={"status":"FAIL","source_path":"UNVERIFIED","origin_source":"UNVERIFIED","stage":"ORIGIN_BIND"}
        app_log=out/"dns-alias-app-non-dns-tcp.log"
        origin_log=out/"dns-alias-origin-non-dns-tcp.log"
        salt=secrets.randbelow(192)
        with origin_log.open("w") as log:
            proc=subprocess.Popen(["sudo","-n","ip","netns","exec",origin_namespace,sys.executable,"-u",
                                  str(Path(__file__).resolve()),lease,str(salt),expected_origin],
                                  stdout=log,stderr=subprocess.STDOUT)
            try:
                wait_for(lambda:"OWNED_DNS_ALIAS_TCP_LISTENING" in origin_log.read_text(),
                         8,"owned DNS alias non-DNS TCP did not bind")
                result["stage"]="APP_START"
                trace=adb("shell","am","instrument","-w","-r","-e","phase","non-dns-tcp",
                          "-e","lease",lease,"-e","salt",str(salt),TRAFFIC_CLASS,timeout=23)
                app_log.write_text(trace)
                app=instrumentation_fields(trace)
                source=source_class(app.get("tcp_source"),lease)
                if source in ("PHYSICAL_WIFI","AUTHENTICATED_TUN_LEASE"):
                    result["source_path"]=source
                result["stage"]="APP_FOREGROUND" if app.get("error_stage")=="non-dns-tcp-foreground" else "APP_EXCHANGE"
                if app.get("result")!="PASS":
                    return result
                result["stage"]="ORIGIN_EXCHANGE"
                if proc.wait(timeout=8)!=0:
                    return result
                peer=json.loads(origin_log.read_text().splitlines()[-1])
                result["origin_source"]=peer["source"]
                result["stage"]="CROSSCHECK"
                assert "INSTRUMENTATION_CODE: -1" in trace and app["uid"]==uid and app["app_window_focused"]=="true"
                assert app["socket_path"]=="default-unbound" and app["tcp_source"]==lease
                assert peer["source"]==expected_origin
                assert all(app[k]==peer[k] for k in ("tcp_up","tcp_down","tcp_eof"))
                assert app["tcp_eof"]=="true" and peer["tcp_bytes"]==[773,1021]
                return dict(result,status="PASS",stage="COMPLETE",tcp_bytes=[773,1021],hash_and_eof=True)
            except (AssertionError,RuntimeError,TimeoutError,subprocess.TimeoutExpired,ValueError,KeyError):
                return result
            finally:
                if proc.poll() is None:
                    proc.terminate()
                    try:
                        proc.wait(4)
                    except subprocess.TimeoutExpired:
                        proc.kill()
                        proc.wait(4)

    def rule_snapshot(self,out,phase):
        try:
            rules=guest("ip","-4","-o","rule","show",timeout=6)
            (out/f"system-dns-{phase}-owned-rules.log").write_text(rules)
            # Android's ip may omit protocol/port attributes. Restrict
            # snapshots to the exact product-owned preference + resolver and
            # the single-UID terminal NOP, but corroborate via native netlink.
            return tuple(sorted(line.strip() for line in rules.splitlines()
                if (re.match(r"^9599:\s",line) and re.search(r"\bto\s+"+re.escape(ADDRESS)+r"(?:/32)?(?:\s|$)",line))
                or re.match(r"^9601:.*\bnop\b",line)))
        except (RuntimeError,subprocess.TimeoutExpired):
            return None

    def rule_lifecycle(self,phases,logs):
        before,live,after=(phases.get(k) for k in PHASES)
        applied=bool(re.search(r"V4_PUBLIC_ANDROID_LOCAL_DNS_ROUTE_APPLIED family=ipv4 resolvers=1 uid_ranges=1 udp_rules=1 tcp_rules=1 kernel_readback=1(?:\s|$)",logs))
        removed=bool(re.search(r"V4_PUBLIC_ANDROID_LOCAL_DNS_ROUTE_REMOVED(?:\s|$)",logs))
        if any(x is None for x in (before,live,after)):
            return {"kernel_apply_readback":applied,"kernel_stop_readback":removed,
                    "active_owned_dns_rule":False,"owned_dns_rule_removed":False}
        active=(len(live)>len(before) and any(line.startswith("9599:") for line in live))
        return {"kernel_apply_readback":applied,"kernel_stop_readback":removed,
                "active_owned_dns_rule":active,"owned_dns_rule_removed":active and after==before}

def non_dns_origin(lease,salt,expected_origin=ORIGIN_SOURCE):
    from m0_android_root_business import data, sha
    with socket.socket() as listener:
        listener.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)
        listener.bind((ADDRESS,NON_DNS_PORT))
        listener.listen(1)
        listener.settimeout(12)
        print("OWNED_DNS_ALIAS_TCP_LISTENING",flush=True)
        conn,peer=listener.accept()
        with conn:
            # Native TCP terminates the inner connection on the server,
            # and its unbound Linux egress to this local socket uses the
            # alias itself as peer, not the Android lease or physical source.
            source=source_class(peer[0],lease)
            assert source==expected_origin,"same-address TCP took a direct or unknown path"
            conn.settimeout(7)
            incoming=bytearray()
            while chunk:=conn.recv(1024):
                incoming.extend(chunk)
                assert len(incoming)<=773
            assert incoming==data(773,salt)
            answer=data(1021,salt+1)
            conn.sendall(answer)
            conn.shutdown(socket.SHUT_WR)
    print(json.dumps({"source":source,"tcp_up":sha(incoming),"tcp_down":sha(answer),
                      "tcp_eof":"true","tcp_bytes":[773,1021]}),flush=True)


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


if __name__=="__main__":
    lease,salt,*witness=sys.argv[1:]
    assert re.fullmatch(r"10\.66\.0\.[0-9]{3}",lease)
    expected_origin=witness[0] if witness else ORIGIN_SOURCE
    assert len(witness)<=1 and expected_origin in (ORIGIN_SOURCE,"SERVER_EGRESS")
    non_dns_origin(lease,int(salt),expected_origin)
