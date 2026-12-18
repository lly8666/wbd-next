"""Query-only kernel witness for owned Android stock DNS route marks."""
import re
import shlex
import subprocess

from m0_android_root_business import TUN
from m0_android_root_dns_policy_fixture import LOCAL_DNS
from m0_android_root_fixture import SERIAL, call


def _status(stdout, stderr, code):
    if code:
        if re.search(r"Network is unreachable|No route to host", stderr, re.I):
            return "NO_ROUTE"
        return "QUERY_UNAVAILABLE"
    dev=re.search(r"\bdev ([a-zA-Z0-9_]+)\b",stdout)
    if dev is None:
        return "QUERY_UNAVAILABLE"
    if re.fullmatch(r"wbdmd[0-9a-f]{10}",dev[1]):
        return "MANAGED_DNS_RELAY"
    if dev[1]==TUN:
        return "AUTHENTICATED_TUN_ROUTE"
    if re.fullmatch(r"wlan[0-9]+",dev[1]):
        return "PHYSICAL_WIFI_ROUTE"
    return "OTHER_ROUTE"


def probe(selected, excluded):
    """Never send traffic or set a mark; evaluate actual test-guest RPDB."""
    handle=int(selected["network_handle"])
    netid=(handle>>32)&0xffff
    uid=int(selected["uid"])
    other=int(excluded["uid"])
    assert netid and netid<65535 and 10000<=uid<20000 and 10000<=other<20000 and uid!=other
    assert (selected["network_transport"]==excluded["network_transport"]=="WIFI" and
            selected["network_handle"]==excluded["network_handle"] and
            selected["network_dns_ipv4"]==excluded["network_dns_ipv4"]==LOCAL_DNS)
    queries=(
        ("selected_uid_selected_mark_udp53",uid,netid,"udp",53),
        ("selected_uid_selected_mark_tcp53",uid,netid,"tcp",53),
        ("selected_uid_upper_mark_bits_udp53",uid,netid|(1<<16),"udp",53),
        ("selected_uid_unmarked_udp53",uid,0,"udp",53),
        ("selected_uid_different_mark_udp53",uid,netid+1,"udp",53),
        ("excluded_uid_selected_mark_udp53",other,netid,"udp",53),
        ("selected_uid_selected_mark_tcp443",uid,netid,"tcp",443),
    )
    observed={}
    for label,actor,mark,proto,port in queries:
        command=shlex.join(("ip","-4","route","get",LOCAL_DNS,"mark",hex(mark),
                            "uid",str(actor),"ipproto",proto,"dport",str(port)))
        try:
            p=call(("adb","-s",SERIAL,"shell",command),check=False,timeout=8)
            observed[label]=_status(p.stdout,p.stderr,p.returncode)
        except (OSError,subprocess.TimeoutExpired):
            observed[label]="QUERY_UNAVAILABLE"
    expect=(all(observed[key]=="MANAGED_DNS_RELAY" for key,*_ in queries[:3]) and
            all(observed[key] not in ("MANAGED_DNS_RELAY","QUERY_UNAVAILABLE") for key,*_ in queries[3:]))
    return {"status":"PASS" if expect else "INCONCLUSIVE","queries":observed,
            "actual_browser_socket_mark":"NOT_OBSERVED","packets_sent_by_this_probe":False}
