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
import time

import m0_android_root_fixture as f
from m0_android_root_business import TRAFFIC_CLASS, android_network, instrumentation_fields
from m0_android_root_dns_policy_check import witnessed_stock_root


@contextmanager
def own_advertised_dns(out):
    lease = (out/"dns-owner-dhcp-leases").resolve()
    log = out/"own-v6-dns.log"
    prefix = str(ip_network(f.SERVER6+"/64", strict=False).network_address)
    with log.open("w") as sink:
        cmd = ["sudo", "-n", "ip", "netns", "exec", f.SERVER, "dnsmasq",
               "--conf-file=/dev/null", "--keep-in-foreground", "--user=root", "--group=root",
               "--interface=wan0", "--bind-interfaces", "--no-resolv", "--no-hosts",
               "--listen-address="+f.SERVER6, "--enable-ra", "--ra-param=wan0,5,60",
               "--dhcp-authoritative", "--dhcp-range="+f.CLIENT4+","+f.CLIENT4+",255.255.255.0,10m",
               "--dhcp-range="+prefix+",ra-only,64,10m", "--dhcp-option=option:router,"+f.SERVER4,
               "--dhcp-option=option:dns-server", "--dhcp-option=option6:dns-server,["+f.SERVER6+"]",
               "--dhcp-leasefile="+str(lease), "--local=/uidpair.m0.test/",
               "--address=/uidpair.m0.test/198.18.0.53", "--log-dhcp", "--log-queries",
               "--log-facility=-"]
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
def passive_output_counters(uid, netid):
    # Only exact owned endpoint IPv6 UDP/53, excluding loopback, as production.
    # Neither of the first two counters has a target. The last returns to the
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
        assert len(counts) == 3 and counts[0] <= counts[1] <= counts[2]
        return counts
    hooked = False
    firewall("-N", chain)
    try:
        firewall("-A", chain, *mark, "-m", "owner", "--uid-owner", str(uid))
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


def probe(kind, net, nonce):
    trace = f.adb("shell", "am", "instrument", "-w", "-r",
                  "-e", "phase", "dns-socket-owner", "-e", "dns_owner_kind", kind,
                  "-e", "dns_owner_nonce", nonce, "-e", "dns_handle", net["network_handle"],
                  "-e", "iface", net["network_ifname"], TRAFFIC_CLASS, timeout=35)
    fields = instrumentation_fields(trace)
    assert fields.get("result") == "PASS" and "INSTRUMENTATION_CODE: -1" in trace, (
        fields.get("stage"), fields.get("dns_owner_link"), fields.get("failure"))
    assert fields["uid"] == net["uid"] and fields["dns_owner_network"] == net["network_handle"]
    assert fields["dns_owner_sole_advertised_ipv6"] == "true" and fields["dns_owner_arm"] == kind
    return fields


def trial(kind, net, nonce, log, snapshot):
    nonce_name = f"{kind}.{nonce}.uidpair.m0.test"
    line = re.compile(r"\bquery\[(A|AAAA)\] "+re.escape(nonce_name)+r" from ([^\s]+)")
    before = snapshot()
    time.sleep(1)
    assert before == snapshot(), "owned DNS counter window not quiet before probe"
    fields = probe(kind, net, nonce)
    assert fields["dns_owner_owned_a_answer"] == "true"
    wires = [m.groups() for m in line.finditer(log.read_text())]
    assert any(q == "A" and ":" in source for q, source in wires), "owned DNS did not see A over IPv6"
    after = snapshot()
    exact, marked, total = [a-b for a, b in zip(after, before)]
    assert total == len(wires) and total > 0, ("counter window mismatch", total, len(wires))
    return dict(protocol="UDP/53", wire_owned_ipv6_queries=len(wires),
                same_netid=marked, same_netid_app_uid=exact, same_uid_instrumentation=True)


def main():
    f.hosted()
    out = Path(os.environ["RUNNER_TEMP"])/"h3076-dns-socket-owner"
    out.mkdir()
    receipt = dict(status="FAIL", stage="BOOT", harness=os.environ["GITHUB_SHA"],
                   scope="ONE_STOCK_API36_WIFI_NETWORK_PLAIN_ADVERTISED_IPV6_DNS",
                   production_tunnel="NOT_RUN", phone_sim="NOT_RUN")
    try:
        with f.wire("wifi"), own_advertised_dns(out) as (dhcp, log), f.emulator(out,"wifi",True,api=36):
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
                        raw = receipt["app_udp53"] = trial("raw", net, nonce, log, counters)
                        assert raw["same_netid"] == raw["same_netid_app_uid"] == raw["wire_owned_ipv6_queries"]
                        receipt["stage"] = "PLATFORM_RESOLVER"
                        platform = receipt["platform_resolver"] = trial("platform", net, nonce, log, counters)
                        if platform["same_netid"] < platform["wire_owned_ipv6_queries"]:
                            diff = "PLATFORM_MARK_DIFFERS"
                        elif not platform["same_netid_app_uid"]:
                            diff = "PLATFORM_UID_PREDICATE_MISSES"
                        elif platform["same_netid_app_uid"] == platform["wire_owned_ipv6_queries"]:
                            diff = "BOTH_MATCH_APP_UID_AND_NETID"
                        else:
                            diff = "PLATFORM_MIXED_UID_PREDICATE"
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
