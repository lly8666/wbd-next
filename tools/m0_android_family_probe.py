"""Stock guest only. Compare a socket route decision to the Android Network view."""
import json, os, secrets, tempfile
from pathlib import Path
from contextlib import contextmanager
import m0_android_root_fixture as f
from m0_android_dns_socket_owner import own_advertised_dns
from m0_android_root_business import TRAFFIC_PKG, android_network, instrumentation_fields
from m0_android_root_dns_policy_check import witnessed_stock_root
from m0_android_root_managed_dns_check import traffic_class


def observe(net, package):
    nonce = secrets.token_hex(8)
    trace = f.adb("shell","am","instrument","-w","-r","-e","phase","family-route",
                  "-e","nonce",nonce,"-e","dns_handle",net["network_handle"],traffic_class(package),timeout=35)
    a = instrumentation_fields(trace)
    assert a.get("result")=="PASS" and a.get("uid")==net["uid"], (a.get("stage"),a.get("failure"))
    result = {k:a[k] for k in ("link6","is_default","route4","route6","order_default","order_bound")}
    print("FAMILY_VIEW",result,flush=True)
    return result


@contextmanager
def routed_guest(iface):
    # The stock lab has only an on-link ULA. Give the isolated emulator
    # a route for global-unicast source selection as on a dual-stack phone.
    # No gateway or external forwarding exists. UDP connect sends no data.
    route=("2000::/3","dev",iface,"src",f.CLIENT6,"table","19846")
    lookup=("pref","9085","iif","lo","to","2000::/3","lookup","19846")
    assert "9085:" not in f.guest("ip","-6","rule","show")
    f.guest("ip","-6","route","add",*route)
    try:
        f.guest("ip","-6","rule","add",*lookup)
        try:
            yield
        finally:
            f.guest("ip","-6","rule","del",*lookup)
    finally:
        f.guest("ip","-6","route","del",*route)


def main():
    f.hosted()
    out=Path(os.environ["RUNNER_TEMP"])/"family-control"
    out.mkdir()
    r=dict(source=os.environ["GITHUB_SHA"],scope="API36_PRIVATE_WIFI_DUAL_DNS_DUAL_ANSWERS",product="NOT_RUN")
    try:
        with f.wire("wifi"),own_advertised_dns(out,dual_answers=True) as (lease,log),f.emulator(out,"wifi",True,api=36):
            f.build_identity(api=36)
            f.guest("wm","dismiss-keyguard")
            with witnessed_stock_root(r):
                pre={}
                try:
                    link=f.witness_links(pre,lease,require_ipv6=True,medium="wifi")
                finally:
                    print("FAMILY_NDP",pre.get("bidirectional_neighbor_mac"),flush=True)
                with routed_guest(link["guest_iface"]), tempfile.TemporaryDirectory() as a,tempfile.TemporaryDirectory() as b:
                    one=android_network(out,Path(a),link["guest_iface"],"wifi")
                    two=android_network(out,Path(b),link["guest_iface"],"wifi",package=TRAFFIC_PKG+".b")
                    uid=int(one["uid"])
                    assert 10000<=uid<20000 and uid!=int(two["uid"]) and one["network_handle"]==two["network_handle"]
                    r["before"]=observe(one,TRAFFIC_PKG)
                    assert r["before"]["route6"]=="OK" and r["before"]["link6"]=="true"
                    # Reference for the current late OUTPUT-only behaviour.
                    tag = "wbd-h3079-"+secrets.token_hex(6)
                    guard=("OUTPUT","!","-d","::1/128","!","-o","lo","-m","owner","--uid-owner",str(uid),
                           "-m","comment","--comment",tag,"-j","REJECT","--reject-with","icmp6-adm-prohibited")
                    f.guest("ip6tables","-w","-I",*guard)
                    try:
                        r["late_only"]=observe(one,TRAFFIC_PKG)
                    finally:
                        f.guest("ip6tables","-w","-D",*guard)
                    spec=("pref","9082","iif","lo","uidrange",f"{uid}-{uid}","unreachable")
                    baseline=f.guest("ip","-6","rule","show")
                    assert "9082:" not in baseline
                    f.guest("ip","-6","rule","add",*spec)
                    try:
                        r["selected"]=observe(one,TRAFFIC_PKG)
                        r["excluded"]=observe(two,TRAFFIC_PKG+".b")
                    finally:
                        f.guest("ip","-6","rule","del",*spec)
                    r["clean"]="9082:" not in f.guest("ip","-6","rule","show")
                    r["restored"]=observe(one,TRAFFIC_PKG)
                    assert r["clean"] and r["restored"]["route6"]==r["excluded"]["route6"]=="OK"
                    assert r["selected"]["route4"]=="OK" and r["selected"]["route6"]=="ENETUNREACH"
                    assert "4" in r["selected"]["order_bound"]
                    r["dns_dual_control"]=all("6" in r[key]["order_default"] and "4" in r[key]["order_default"]
                        for key in ("before","excluded","restored"))
                    print("FAMILY_DNS_CONTROL",r["dns_dual_control"],flush=True)
                    assert r["dns_dual_control"], "need a real dual-answer baseline"
                    r["result"]="CONTROL_PASS"
    finally:
        Path("android-family-control.json").write_text(json.dumps(r,indent=2)+"\n")


if __name__=="__main__":
    main()
