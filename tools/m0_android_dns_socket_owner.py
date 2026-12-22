"""Stock Android DNS origin A/B: no WBD connection, no rule verdict changes."""
from contextlib import contextmanager
from ipaddress import ip_network
import json
import os
from pathlib import Path
import re
import secrets
import subprocess
import tempfile

import m0_android_root_fixture as f
from m0_android_root_business import TRAFFIC_CLASS, android_network, instrumentation_fields
from m0_android_root_dns_policy_check import witnessed_stock_root


@contextmanager
def own_advertised_dns(out, *, port=53, dual_answers=False, managed_fixture=False, advertise_v4=True):
    lease = (out/"dns-owner-dhcp-leases").resolve()
    log = out/"own-v6-dns.log"
    prefix = str(ip_network(f.SERVER6+"/64", strict=False).network_address)
    with log.open("w") as sink:
        cmd = ["sudo", "-n", "ip", "netns", "exec", f.SERVER, "dnsmasq",
               "--conf-file=/dev/null", "--keep-in-foreground", "--user=root", "--group=root",
               "--interface=wan0", "--bind-interfaces", "--no-resolv", "--no-hosts",
               "--listen-address="+f.SERVER6, "--port="+str(port), "--enable-ra", "--ra-param=wan0,5,60",
               "--dhcp-authoritative", "--dhcp-range="+f.CLIENT4+","+f.CLIENT4+",255.255.255.0,10m",
               "--dhcp-range="+prefix+",ra-only,64,10m", "--dhcp-option=option:router,"+f.SERVER4,
               "--dhcp-option=option:dns-server", "--dhcp-option=option6:dns-server,["+f.SERVER6+"]",
               "--dhcp-leasefile="+str(lease), "--local=/uidpair.m0.test/",
               "--address=/uidpair.m0.test/198.18.0.53", "--log-dhcp", "--log-queries",
               "--log-facility=-"]
        if managed_fixture:
            cmd.extend(["--address=/m0.test/198.18.0.53","--local-ttl=300"])
        if dual_answers:
            # Retain the proven RA/RDNSS topology and also advertise the same DNS server via DHCPv4.
            cmd.append("--listen-address="+f.SERVER4)
            if advertise_v4:
                cmd[cmd.index("--dhcp-option=option:dns-server")]+=","+f.SERVER4
            cmd.append("--address=/uidpair.m0.test/2001:db8:79::53")
        with subprocess.Popen(cmd, stdout=sink, stderr=subprocess.STDOUT) as proc:
            try:
                f.wait_for(lambda: proc.poll() is None and "DHCP, IP range" in log.read_text(),
                           9, "owned DHCP/RA authority did not start")
                yield lease, log
            finally:
                if proc.poll() is None:
                    proc.terminate()
                    try:
                        proc.wait(6)
                    except subprocess.TimeoutExpired:
                        proc.kill()
                        proc.wait(4)


@contextmanager
def owned_wire_log(out, *, include_tcp=False):
    log = out/"owned-v6-udp53.txt"
    with log.open("w") as sink:
        cmd = ["sudo", "-n", "ip", "netns", "exec", f.SERVER, "tcpdump", "-i", "wan0",
               "-l", "-n", "-vv", "-s", "512",
               f"ip6 and dst host {f.SERVER6} and "+("(tcp dst port 53 or udp dst port 53)" if include_tcp else "udp dst port 53")]
        with subprocess.Popen(cmd, stdout=sink, stderr=subprocess.STDOUT) as proc:
            try:
                if not f.wait_for(lambda: "listening on" in log.read_text() or proc.poll() is not None,
                                  8,"owned physical DNS witness did not attach"):
                    raise RuntimeError("wire observe timeout")
                if proc.poll() is not None:
                    raise RuntimeError("owned wire observer exited: "+log.read_text()[-300:])
                yield log
            finally:
                if proc.poll() is None:
                    proc.terminate()
                    try:
                        proc.wait(6)
                    except subprocess.TimeoutExpired:
                        proc.kill()
                        proc.wait(4)


@contextmanager
def passive_output_counters(uid, netid):
    # Only exact owned endpoint IPv6 UDP/53, excluding loopback, as production.
    # None of the first three counters has a target. The last returns to the
    # original rule list. This does not redirect, accept or drop any packet.
    chain = "WBD_DNS_UIDPAIR"
    mark = ("-m", "mark", "--mark", f"0x{netid:x}/0xffff")
    hook = ("-d", f.SERVER6+"/128", "!", "-o", "lo", "-p", "udp",
            "-m", "udp", "--dport", "53", "-j", chain)
    def firewall(*args):
        return f.guest("ip6tables", "-w", "-t", "mangle", *args)
    def snapshot():
        table = firewall("-L", chain, "-x", "-v", "-n")
        counts = [int(match[1]) for line in table.splitlines()
                  if (match := re.match(r"^\s*(\d+)\s+\d+\s+", line))]
        assert len(counts) == 4 and counts == sorted(counts)
        return counts
    hooked = False
    firewall("-N", chain)
    try:
        owner = (*mark, "-m", "owner", "--uid-owner", str(uid))
        firewall("-A", chain, "-p", "udp", "-m", "udp", "--sport", "40053", *owner)
        firewall("-A", chain, *owner)
        firewall("-A", chain, *mark)
        firewall("-A", chain, "-j", "RETURN")
        firewall("-I", "OUTPUT", "1", *hook)
        hooked = True
        yield snapshot
    finally:
        if hooked:
            firewall("-D", "OUTPUT", *hook)
        firewall("-F", chain)
        firewall("-X", chain)


def probe(kind, net, nonce, traffic_class=TRAFFIC_CLASS):
    trace = f.adb("shell", "am", "instrument", "-w", "-r",
                  "-e", "phase", "dns-socket-owner", "-e", "dns_owner_kind", kind,
                  "-e", "dns_owner_nonce", nonce, "-e", "dns_handle", net["network_handle"],
                  "-e", "iface", net["network_ifname"], traffic_class, timeout=35)
    fields = instrumentation_fields(trace)
    assert fields.get("result") == "PASS" and "INSTRUMENTATION_CODE: -1" in trace, (
        fields.get("stage"), fields.get("dns_owner_link"), fields.get("failure"))
    assert fields["uid"] == net["uid"] and fields["dns_owner_network"] == net["network_handle"]
    assert fields["dns_owner_sole_advertised_ipv6"] == "true" and fields["dns_owner_arm"] == kind
    return fields


def trial(kind, net, nonce, authority, wire, snapshot):
    name = re.escape(f"{kind}.{nonce}.uidpair.m0.test")
    question = re.compile(r"\b(?:A|AAAA)\?\s+"+name+r"\.")
    answered = re.compile(r"\bquery\[A\] "+name+r" from ([^\s]+)")
    before = snapshot()
    fields = probe(kind, net, nonce)
    assert fields["dns_owner_owned_a_answer"] == "true"
    f.wait_for(lambda: question.search(wire.read_text()) is not None, 5,
               "owned UDP53 wire did not see nonce query")
    wire_owned = len(question.findall(wire.read_text()))
    assert any(":" in m for m in answered.findall(authority.read_text())), "owned IPv6 authority did not answer A"
    raw_port, exact, marked, total = [a-b for a, b in zip(snapshot(), before)]
    assert 0 < wire_owned <= total and 0 <= raw_port <= exact <= marked <= total
    other = total - wire_owned
    # The other packets may be Android link-validation or other resolver
    # traffic. Bound the tagged nonce subset instead of assuming they
    # belong to the comparison. A zero app-UID count is decisive.
    return dict(wire_owned_ipv6_udp53_queries=wire_owned, aggregate_udp53_to_resolver=total,
                other_udp53_to_resolver=other, exact_uid_raw_port=raw_port,
                nonce_same_netid_min=max(0, marked-other), nonce_same_netid_max=min(wire_owned, marked),
                nonce_same_netid_app_uid_min=max(0, exact-other),
                nonce_same_netid_app_uid_max=min(wire_owned, exact),
                same_uid_instrumentation=True)

def main():
    f.hosted()
    out = Path(os.environ["RUNNER_TEMP"])/"h3076-dns-socket-owner"
    out.mkdir()
    receipt = dict(status="FAIL", stage="BOOT", harness=os.environ["GITHUB_SHA"],
                   scope="ONE_STOCK_API36_WIFI_NETWORK_PLAIN_ADVERTISED_IPV6_DNS",
                   production_tunnel="NOT_RUN", phone_sim="NOT_RUN")
    try:
        with f.wire("wifi"), own_advertised_dns(out) as (dhcp, log), owned_wire_log(out) as wire, f.emulator(out,"wifi",True,api=36):
            f.build_identity(api=36)
            f.guest("wm","dismiss-keyguard")
            with witnessed_stock_root(receipt):
                receipt["stage"] = "ACTUAL_WIFI_ADVERTISED_IPV6_DNS"
                link = f.witness_links({}, dhcp, require_ipv6=True, medium="wifi")
                with tempfile.TemporaryDirectory() as directory:
                    net = android_network(out, Path(directory), link["guest_iface"], "wifi")
                    assert not net.get("network_dns_ipv4")
                    handle = int(net["network_handle"])
                    assert (handle & 0xffffffff) == 0xcafed00d and 0 < (handle >> 32) < 65536
                    nonce = secrets.token_hex(8)
                    probe("advertised", net, nonce)
                    receipt["sole_advertised_plain_ipv6_resolver"]=True
                    with passive_output_counters(int(net["uid"]), handle>>32) as counters:
                        receipt["stage"] = "APP_OWNED_UDP53"
                        raw = receipt["app_udp53"] = trial("raw", net, nonce, log, wire, counters)
                        assert raw["exact_uid_raw_port"] == raw["wire_owned_ipv6_udp53_queries"] == 1
                        receipt["stage"] = "PLATFORM_RESOLVER"
                        platform = receipt["platform_resolver"] = trial("platform", net, nonce, log, wire, counters)
                        owned = platform["wire_owned_ipv6_udp53_queries"]
                        if platform["nonce_same_netid_max"] < owned:
                            diff = "SOME_PLATFORM_PACKETS_USE_OTHER_MARK"
                        elif platform["nonce_same_netid_min"] == owned and not platform["nonce_same_netid_app_uid_max"]:
                            diff = "PLATFORM_UID_PREDICATE_MISSES"
                        elif platform["nonce_same_netid_app_uid_min"] == owned:
                            diff = "BOTH_MATCH_APP_UID_AND_NETID"
                        else:
                            diff = "AMBIGUOUS_BACKGROUND_OR_UID"
                        receipt["observed_difference"] = diff
            assert f.guest("id", "-u") == "2000" and f.guest("getenforce") == "Enforcing"
        receipt.update(status="PASS", stage="COMPLETE")
    except (AssertionError, IndexError, KeyError, OSError, RuntimeError, TimeoutError,
            ValueError, subprocess.TimeoutExpired) as e:
        receipt["failure_category"] = type(e).__name__
        print("DNS_UIDPAIR", receipt["stage"], receipt["failure_category"], str(e)[:280])
    finally:
        Path("h3076-dns-socket-owner.json").write_text(json.dumps(receipt, indent=2)+"\n")
    print("DNS_UIDPAIR", receipt["status"], receipt.get("observed_difference", "UNOBSERVED"))
    return int(receipt["status"] != "PASS")


if __name__ == "__main__":
    raise SystemExit(main())
