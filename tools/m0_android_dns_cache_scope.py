"""Same NetID / same name cache ownership experiment for two ordinary test UIDs."""
from contextlib import contextmanager
import json
import os
from pathlib import Path
import re
import secrets
import socket
import struct
import subprocess
import sys
import tempfile

import m0_android_root_fixture as f
OLD, NEW = "198.18.0.53", "198.18.0.54"
TTL = 120


def authority():
    seen = set()
    with socket.socket(socket.AF_INET6, socket.SOCK_DGRAM) as server:
        server.bind((f.SERVER6,53))
        print("LISTENING",flush=True)
        while True:
            packet,peer=server.recvfrom(2048)
            if len(packet)<17 or packet[4:6]!=b"\x00\x01":
                continue
            at=12
            labels=[]
            while at<len(packet) and 0<packet[at]<=63 and at+packet[at]<len(packet):
                width=packet[at]; at+=1
                labels.append(packet[at:at+width].decode("ascii","replace"))
                at+=width
            if at+5>len(packet) or packet[at]!=0:
                continue
            end=at+5
            kind=int.from_bytes(packet[at+1:at+3],"big")
            owned_name=".".join(labels).lower()
            owned=bool(re.fullmatch(r"cache\.[0-9a-f]{16}\.uidpair\.m0\.test",owned_name))
            a=owned and kind==1
            header=struct.pack("!HHHHH",0x8180 if owned else 0x8183,1,int(a),0,0)
            answer=b""
            if a:
                ip=NEW if owned_name in seen else OLD
                answer=struct.pack("!HHHIH",0xc00c,1,1,TTL,4)+socket.inet_aton(ip)
                seen.add(owned_name)
                print("OWNED_A",owned_name,ip,flush=True)
            server.sendto(packet[:2]+header+packet[12:end]+answer,peer)


@contextmanager
def changing_authority(out):
    path=out/"dns-authority.log"
    # A real IPv6 bind must wait for the isolated authority address to
    # finish DAD. The DHCP/RA daemon can start while that address is tentative.
    def preferred_v6():
        rows=f.ns(f.SERVER,"ip","-6","-o","addr","show","dev","wan0")
        return any(f.SERVER6+"/64" in row and "tentative" not in row and "dadfailed" not in row
                   for row in rows.splitlines())
    f.wait_for(preferred_v6,8,"owned authority IPv6 DAD did not finish")
    with path.open("w") as log:
        args=["sudo","-n","ip","netns","exec",f.SERVER,"/usr/bin/python3",
              str(Path(__file__).resolve()),"--owned-authority"]
        with subprocess.Popen(args,stdout=log,stderr=subprocess.STDOUT) as proc:
            try:
                def listening():
                    text=path.read_text(errors="replace")
                    if proc.poll() is not None:
                        raise RuntimeError("owned authority exited: "+text.splitlines()[-1][:140] if text.strip()
                                           else "owned authority exited without a startup receipt")
                    return "LISTENING" in text
                f.wait_for(listening,8,"isolated changing UDP DNS authority never listened")
                yield path
            finally:
                if proc.poll() is None:
                    proc.terminate()
                    try:
                        proc.wait(6)
                    except subprocess.TimeoutExpired:
                        proc.kill()
                        proc.wait(4)


def direction(first, second, first_class, second_class, authority_log, wire):
    from m0_android_dns_socket_owner import probe
    nonce=secrets.token_hex(8)
    name="cache."+nonce+".uidpair.m0.test"
    def answers():
        return re.findall(r"(?m)^OWNED_A "+re.escape(name)+r" (\d+\.\d+\.\d+\.\d+)$",
                          authority_log.read_text())
    def wire_a():
        return len(re.findall(r"\bA\?\s+"+re.escape(name)+r"\.",wire.read_text()))
    seed=probe("cache-platform",first,nonce,first_class)
    assert seed["dns_cache_answer"]==OLD and answers()==[OLD]
    raw=probe("cache-wire",second,nonce,second_class)
    assert raw["dns_owner_owned_a_answer"]=="true" and answers()==[OLD,NEW]
    f.wait_for(lambda:wire_a()>=2,5,"fresh raw UDP witness absent")
    before=wire_a()
    cached=probe("cache-platform",second,nonce,second_class)
    assert seed["dns_cache_pid"]!=cached["dns_cache_pid"]
    answer=cached["dns_cache_answer"]
    after=wire_a()
    truth=answers()
    if answer==OLD and truth==[OLD,NEW] and after==before:
        result="SHARED_CACHED_OLD_ANSWER_WITHOUT_A_QUERY"
    elif answer==NEW and truth==[OLD,NEW,NEW] and after>before:
        result="SECOND_APP_ISSUED_FRESH_A_QUERY"
    else:
        result="AMBIGUOUS"
    return dict(first_platform_answer="old",second_raw_udp_answer="new",
                second_platform_answer="old" if answer==OLD else "new",retained_ttl_seconds=TTL,
                first_and_second_distinct_uid_and_process=True,
                authoritative_a_queries_before_second=2,authoritative_a_queries_final=len(truth),
                owned_wire_a_before_second=before,owned_wire_a_final=after,result=result)


def main():
    from m0_android_dns_socket_owner import own_advertised_dns, owned_wire_log
    from m0_android_root_business import TRAFFIC_PKG, android_network
    from m0_android_root_dns_policy_check import witnessed_stock_root
    first_class=TRAFFIC_PKG+"/org.wbdnext.roottraffic.m0_android_root_traffic"
    second_class=TRAFFIC_PKG+".b/org.wbdnext.roottraffic.m0_android_root_traffic"
    f.hosted()
    out=Path(os.environ["RUNNER_TEMP"])/"h3077-dns-cache-scope"
    out.mkdir()
    receipt=dict(status="FAIL",stage="BOOT",harness=os.environ["GITHUB_SHA"],
                 scope="OWNED_SINGLE_STOCK_AOSP36_WIFI_DNS_NETID_TWO_ORDINARY_UIDS",
                 changed_product=False,phone_sim="NOT_RUN")
    try:
        with f.wire("wifi"), own_advertised_dns(out,port=0) as (dhcp,_), changing_authority(out) as log,                 owned_wire_log(out) as wire, f.emulator(out,"wifi",True,api=36):
            f.build_identity(api=36)
            f.guest("wm","dismiss-keyguard")
            with witnessed_stock_root(receipt):
                receipt["stage"]="TWO_UIDS_ONE_ADVERTISED_IPV6_DNS"
                link=f.witness_links({},dhcp,require_ipv6=True,medium="wifi")
                with tempfile.TemporaryDirectory() as a,tempfile.TemporaryDirectory() as b:
                    first=android_network(out,Path(a),link["guest_iface"],"wifi")
                    second=android_network(out,Path(b),link["guest_iface"],"wifi",package=TRAFFIC_PKG+".b")
                    assert first["uid"]!=second["uid"] and first["network_handle"]==second["network_handle"]
                    receipt["same_wifi_handle"]=True
                    receipt["stage"]="FIRST_APP_TO_SECOND"
                    receipt["first_to_second"]=direction(first,second,first_class,second_class,log,wire)
                    receipt["stage"]="SECOND_APP_TO_FIRST"
                    receipt["second_to_first"]=direction(second,first,second_class,first_class,log,wire)
        results=[receipt[k]["result"] for k in ["first_to_second","second_to_first"]]
        if all(v=="SHARED_CACHED_OLD_ANSWER_WITHOUT_A_QUERY" for v in results):
            receipt["observed"]="BIDIRECTIONAL_SHARED_NETID_CACHE"
        elif all(v=="SECOND_APP_ISSUED_FRESH_A_QUERY" for v in results):
            receipt["observed"]="BIDIRECTIONAL_FRESH_QUERY"
        else:
            receipt["observed"]="INCONCLUSIVE_OR_ASYMMETRIC"
        receipt.update(status="PASS",stage="COMPLETE")
    except (AssertionError,KeyError,OSError,RuntimeError,TimeoutError,ValueError,subprocess.TimeoutExpired) as e:
        receipt["failure_category"]=type(e).__name__
        print("DNS_CACHE_SCOPE",receipt["stage"],receipt["failure_category"],str(e)[:300])
    finally:
        Path("h3077-dns-cache-scope.json").write_text(json.dumps(receipt,indent=2)+"\n")
    print("DNS_CACHE_SCOPE",receipt["status"],receipt.get("observed","UNOBSERVED"))
    return int(receipt["status"]!="PASS")


if __name__=="__main__":
    if sys.argv[1:]==["--owned-authority"]:
        authority()
    else:
        raise SystemExit(main())
