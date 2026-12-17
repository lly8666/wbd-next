"""One private non-recursive hostname bootstrap beside the normal4 Android case.

Use from the existing hosted wire/emulator hold, without replacing TLS_NAME,
numeric listener configuration, the authenticated owner, payload or Stop.
"""
from contextlib import contextmanager
from dataclasses import dataclass
import json
from pathlib import Path
import re
import secrets
import subprocess

from m0_android_root_fixture import CLIENT4, SERVER, SERVER4, hosted, ns, wait_for


@dataclass(frozen=True)
class BootstrapDNS:
    hostname: str
    log: Path

    @property
    def client_peer_args(self):
        return ["--peer-ip", self.hostname, "--dns.direct", SERVER4]

    def verify(self, out, selected_network):
        """Call after real business and Stop; never substitutes for either."""
        assert selected_network["network_transport"] == "WIFI", selected_network["network_transport"]
        assert int(selected_network["network_handle"]) > 0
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


@contextmanager
def scoped_bootstrap_dns(out,*,exact_only=False):
    hosted()
    out = Path(out)
    assert out.is_dir()
    # A namespace name alone is not sufficient: insist on the exact existing
    # address/interface and isolated L3 shape before opening UDP/TCP53.
    interfaces = json.loads(ns(SERVER, "ip", "-j", "link", "show"))
    assert {x["ifname"] for x in interfaces} == {"lo", "wan0"}
    link, = json.loads(ns(SERVER, "ip", "-4", "-j", "addr", "show", "dev", "wan0"))
    assert {a["local"] for a in link["addr_info"] if a["family"]=="inet"} == {SERVER4}
    routes = json.loads(ns(SERVER, "ip", "-4", "-j", "route", "show", "table", "main"))
    assert all(r.get("dst") != "default" for r in routes)
    hostname = "wbd-" + secrets.token_hex(6) + ".m0.test"
    receipt = BootstrapDNS(hostname, out/"bootstrap-dns.log")
    # In the combined fixture a distinct DHCP resolver uses the same L2
    # interface. Explicit-address binding prevents capturing that alias.
    bind_if = ["--except-interface=lo"] if exact_only else ["--interface=wan0"]
    with receipt.log.open("w") as log:
        proc = subprocess.Popen(
            ["sudo", "-n", "ip", "netns", "exec", SERVER, "dnsmasq",
             "--conf-file=/dev/null", "--keep-in-foreground", "--user=root", "--group=root",
             *bind_if, "--bind-interfaces", "--listen-address="+SERVER4,
             "--port=53", "--no-resolv", "--no-hosts", "--no-poll",
             "--local=/m0.test/", "--local-ttl=0", "--host-record="+hostname+","+SERVER4,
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
