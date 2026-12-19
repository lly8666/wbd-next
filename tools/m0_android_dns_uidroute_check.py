"""One stock-AVD experiment for IPv6 DNS UID routing. No product defaults change."""
from contextlib import ExitStack, contextmanager
import json
import os
from pathlib import Path
import re
import secrets
import subprocess
import tempfile

import m0_android_root_fixture as f
from m0_android_dns_socket_owner import own_advertised_dns, owned_wire_log, probe
from m0_android_root_business import TRAFFIC_PKG, android_network
from m0_android_root_dns_policy_check import witnessed_stock_root

DEV = "wbd6uidpro"
TABLE = "19845"
DNS = f.SERVER6+"/128"
PORT = "53077"


@contextmanager
def owned_fib_trial(uid, netid):
    created = []
    def install(add, remove):
        f.guest(*add)
        created.append(remove)
    try:
        route = ("-6","route")
        rule = ("-6","rule")
        install(("ip","link","add",DEV,"type","dummy"), ("ip","link","del","dev",DEV))
        f.guest("ip","link","set","dev",DEV,"up")
        route_spec = (DNS,"dev",DEV,"src",f.CLIENT6,"table",TABLE)
        install(("ip",*route,"add",*route_spec), ("ip",*route,"del",*route_spec))
        for proto,pref in (("udp","9100"),("tcp","9101")):
            row = ("OUTPUT","-o",DEV,"-d",DNS,"-p",proto,"-m",proto,"--dport","53",
                   "-j","REDIRECT","--to-ports",PORT)
            chain = ("ip6tables","-w","-t","nat")
            install((*chain,"-I",*row), (*chain,"-D",*row))
            spec = ("pref",pref,"iif","lo","to",DNS,"fwmark",f"0x{netid:x}/0xffff",
                    "uidrange",f"{uid}-{uid}","ipproto",proto,"dport","53","lookup",TABLE)
            install(("ip",*rule,"add",*spec), ("ip",*rule,"del",*spec))
        yield
    finally:
        for removal in reversed(created):
            f.guest(*removal)


def sees_owned_route(uid, netid, proto, port):
    p = f.call(["adb","-s",f.SERIAL,"shell","ip","-6","route","get",f.SERVER6,
                "mark",str(netid),"uid",str(uid),"ipproto",proto,
                "sport","40123","dport",str(port)], check=False)
    if p.returncode:
        assert re.search(r"Network is unreachable|No route to host|Operation not permitted", p.stderr), p.stderr
        return False
    return re.search(r"\bdev "+DEV+r"\b",p.stdout) is not None


def main():
    f.hosted()
    out = Path(os.environ["RUNNER_TEMP"])/"h3077-dns-uidroute"
    out.mkdir()
    receipt = dict(status="FAIL", stage="BOOT", source=os.environ["GITHUB_SHA"],
                   scope="STOCK_API36_OWNED_IPV6_DNS_FIB_PROTOTYPE_NO_WBD_PRODUCT",
                   phone_sim="NOT_RUN", link_local_resolver="NOT_RUN", actual_private_dns_tls="NOT_RUN")
    try:
        with f.wire("wifi"), own_advertised_dns(out) as (dhcp, _), owned_wire_log(out) as wire, f.emulator(out,"wifi",True,api=36):
            f.build_identity(api=36)
            f.guest("wm","dismiss-keyguard")
            with witnessed_stock_root(receipt):
                receipt["stage"] = "SOLE_IPV6_DNS_AND_TWO_ORDINARY_UIDS"
                link = f.witness_links({}, dhcp, require_ipv6=True, medium="wifi")
                with tempfile.TemporaryDirectory() as a, tempfile.TemporaryDirectory() as b:
                    selected=android_network(out,Path(a),link["guest_iface"],"wifi")
                    other=android_network(out,Path(b),link["guest_iface"],"wifi",package=TRAFFIC_PKG+".b")
                    uid=int(selected["uid"])
                    exclude=int(other["uid"])
                    netid=int(selected["network_handle"])>>32
                    assert uid!=exclude and selected["network_handle"]==other["network_handle"]
                    nonce=secrets.token_hex(8)
                    probe("advertised",selected,nonce)
                    receipt["stage"] = "KERNEL_UID_MARK_DPORT_ROUTE"
                    with owned_fib_trial(uid,netid):
                        assert sees_owned_route(uid,netid,"udp",53), "selected app DNS route missing"
                        assert sees_owned_route(uid,netid,"tcp",53), "selected app TCP DNS route missing"
                        assert not sees_owned_route(exclude,netid,"udp",53)
                        assert not sees_owned_route(uid,(netid+1)&0xffff,"udp",53)
                        assert not sees_owned_route(uid,netid,"tcp",853)
                        assert not sees_owned_route(uid,netid,"tcp",443)
                        receipt["route_controls"] = dict(other_uid="NOT_REDIRECTED_LIVE_ROUTE_READBACK",
                            other_netid="NOT_REDIRECTED_LIVE_ROUTE_READBACK_ONLY",
                            tcp_853="NOT_REDIRECTED_PORT_READBACK_ONLY",
                            tcp_443="NOT_REDIRECTED_PORT_READBACK_ONLY")
                        receipt["stage"] = "PLATFORM_ACTUAL_LOOPBACK_DNS"
                        result=probe("relay-platform",selected,nonce)
                        assert result["dns_owner_loopback_a"]=="true"
                        assert f"relay-platform.{nonce}.uidpair.m0.test." not in wire.read_text()
                        receipt["selected_platform_loopback"] = "OWNED_A_ANSWER_NO_PHYSICAL_UDP"
                        receipt["stage"] = "UNSELECTED_APP_ACTUAL_PHYSICAL_DNS"
                        probe("platform",other,nonce,TRAFFIC_PKG+".b/org.wbdnext.roottraffic.m0_android_root_traffic")
                        assert f"platform.{nonce}.uidpair.m0.test." in wire.read_text()
                        receipt["excluded_platform_physical"] = "OWNED_A_ANSWER_ON_PHYSICAL_IPV6"
                    assert not sees_owned_route(uid,netid,"udp",53)
                    assert DEV not in f.guest("ip","-o","link","show")
                    receipt["owned_cleanup"]=True
        receipt.update(status="PASS", stage="COMPLETE")
    except (AssertionError, OSError, IndexError, KeyError, RuntimeError, TimeoutError,
            ValueError, subprocess.TimeoutExpired) as e:
        receipt["failure_category"]=type(e).__name__
        print("DNS_UIDROUTE", receipt["stage"], receipt["failure_category"], str(e)[:360])
    finally:
        Path("h3077-dns-uidroute-prototype.json").write_text(json.dumps(receipt,indent=2)+"\n")
    print("DNS_UIDROUTE",receipt["status"],receipt["stage"])
    return int(receipt["status"]!="PASS")


if __name__=="__main__":
    raise SystemExit(main())
