"""Private non-recursive explicit hostname bootstrap for stock Android Wi-Fi.

Use from the existing hosted wire/emulator hold, without replacing TLS_NAME,
numeric listener configuration, the authenticated owner, payload or Stop.
"""
from contextlib import contextmanager
from dataclasses import dataclass
from ipaddress import ip_address
import json
from pathlib import Path
import re
import secrets
import subprocess

from m0_android_root_fixture import CLIENT4, CLIENT6, SERVER, SERVER4, SERVER6, hosted, ns, wait_for


@dataclass(frozen=True)
class BootstrapDNS:
    hostname: str
    log: Path
    family: int = 4

    @property
    def resolver(self):
        return SERVER6 if self.family == 6 else SERVER4

    @property
    def client_peer_args(self):
        return ["--peer-ip", self.hostname, "--dns.direct", self.resolver]

    def verify(self, out, selected_network):
        """Call after real business and Stop; never substitutes for either."""
        assert selected_network["network_transport"] == "WIFI", selected_network["network_transport"]
        assert int(selected_network["network_handle"]) > 0
        if self.family == 6:
            return self.verify_ipv6(out, selected_network)
        # No other arm knows this random name, and only the two endpoints are
        # present on the owned L2 topology. Do not accept a generic DNS log.
        name = re.escape(self.hostname)
        seen = self.log.read_text(errors="replace")
        q = re.compile(rf"\bquery\[A\]\s+{name}\s+from\s+{re.escape(CLIENT4)}(?:\s|$)")
        a = re.compile(rf"\bconfig\s+{name}\s+is\s+{re.escape(SERVER4)}(?:\s|$)")
        queries = q.findall(seen)
        answers = a.findall(seen)
        assert queries and answers, ("no exact guest A request/private A response", self.log)
        result = {
            "scope": "owned WLAN/TAP; original Go explicit bootstrap only",
            "name": self.hostname,
            "resolver_ipv4": SERVER4,
            "guest_query_ipv4": CLIENT4,
            "answer_ipv4": SERVER4,
            "a_requests_observed": len(queries),
            "a_responses_observed": len(answers),
            "android_network_handle": int(selected_network["network_handle"]),
            "gui_platform_default_dns": "NOT_RUN",
        }
        (Path(out)/"bootstrap-dns.json").write_text(json.dumps(result, indent=2)+"\n")
        return result

    def verify_ipv6(self, out, selected_network):
        # No pinned local family: this matches explicit GUI Wi-Fi argv.
        # Prove DNS transport was IPv6 and the returned record identifies
        # precisely the independently observed native IPv6 server peer.
        name = re.escape(self.hostname)
        seen = self.log.read_text(errors="replace")
        def matches(pattern, expected):
            return sum(ip_address(value) == ip_address(expected)
                       for value in re.findall(pattern, seen))
        a_requests = matches(rf"\bquery\[A\]\s+{name}\s+from\s+([0-9a-fA-F:]+)(?:\s|$)", CLIENT6)
        aaaa_requests = matches(rf"\bquery\[AAAA\]\s+{name}\s+from\s+([0-9a-fA-F:]+)(?:\s|$)", CLIENT6)
        aaaa_answers = matches(rf"\bconfig\s+{name}\s+is\s+([0-9a-fA-F:]+)(?:\s|$)", SERVER6)
        assert a_requests and aaaa_requests and aaaa_answers, "exact IPv6 resolver A/AAAA/answer trace missing"
        result = {
            "scope": "owned WLAN/TAP; original Go explicit bootstrap only",
            "resolver_family": "IPv6", "outer_peer_family": "IPv6",
            "exact_guest_resolver_source": True, "exact_aaaa_server_answer": True,
            "a_requests_observed": a_requests, "aaaa_requests_observed": aaaa_requests,
            "aaaa_responses_observed": aaaa_answers, "pinned_client_ip": False,
            "android_network_handle_verified": int(selected_network["network_handle"]) > 0,
            "gui_platform_default_dns": "NOT_RUN",
        }
        (Path(out)/"bootstrap-dns.json").write_text(json.dumps(result, indent=2)+"\n")
        return result


@contextmanager
def scoped_bootstrap_dns(out,*,exact_only=False,family=4):
    hosted()
    assert family in (4, 6)
    out = Path(out)
    assert out.is_dir()
    # A namespace name alone is not sufficient: insist on the exact existing
    # address/interface and isolated L3 shape before opening UDP/TCP53.
    interfaces = json.loads(ns(SERVER, "ip", "-j", "link", "show"))
    assert {x["ifname"] for x in interfaces} == {"lo", "wan0"}
    link, = json.loads(ns(SERVER, "ip", f"-{family}", "-j", "addr", "show", "dev", "wan0"))
    if family == 4:
        assert {a["local"] for a in link["addr_info"] if a["family"]=="inet"} == {SERVER4}
    else:
        assert {ip_address(a["local"]) for a in link["addr_info"] if
                a["family"]=="inet6" and a.get("scope")=="global"} == {ip_address(SERVER6)}
    routes = json.loads(ns(SERVER, "ip", f"-{family}", "-j", "route", "show", "table", "main"))
    assert all(r.get("dst") != "default" for r in routes)
    hostname = "wbd-" + secrets.token_hex(6) + ".m0.test"
    receipt = BootstrapDNS(hostname, out/"bootstrap-dns.log", family)
    # In the combined fixture a distinct DHCP resolver uses the same L2
    # interface. Explicit-address binding prevents capturing that alias.
    bind_if = ["--except-interface=lo"] if exact_only or family==6 else ["--interface=wan0"]
    with receipt.log.open("w") as log:
        proc = subprocess.Popen(
            ["sudo", "-n", "ip", "netns", "exec", SERVER, "dnsmasq",
             "--conf-file=/dev/null", "--keep-in-foreground", "--user=root", "--group=root",
             *bind_if, "--bind-interfaces", "--listen-address="+receipt.resolver,
             "--port=53", "--no-resolv", "--no-hosts", "--no-poll",
             "--local=/m0.test/", "--local-ttl=0", "--host-record="+hostname+","+receipt.resolver,
             "--log-queries=extra", "--log-facility=-"],
            stdout=log, stderr=subprocess.STDOUT,
        )
        try:
            wait_for(lambda: proc.poll() is None and "started, version" in receipt.log.read_text(),
                     8, "isolated authoritative bootstrap DNS did not start")
            yield receipt
        finally:
            if proc.poll() is None:
                proc.terminate()
                try:
                    proc.wait(5)
                except subprocess.TimeoutExpired:
                    proc.kill()
                    proc.wait(5)
