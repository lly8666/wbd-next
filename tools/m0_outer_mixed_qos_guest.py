"""Opt-in Linux peer for the existing hosted Normal IPv6 Windows smoke."""
from contextlib import ExitStack
import json
import os
from pathlib import Path
import re
import sys
import tempfile

from m0_dual_tcp_lane_smoke import ns, run, spawn, stop, until
from m0_dual_outer_lifecycle import exact_stop
from m0_outer_business import exchange

SERVER, NODE = "h228node", "m0-qos-linux-peer"
PEER, GW = "fd42:b0d:83::2", "fd42:b0d:83::1"
ENDPOINT, SERVER_GW, WIN = "fd42:b0d:82::2", "fd42:b0d:82::1", "fd42:b0d:81::1"
LEASE, PORT, DEV = "10.66.0.3", "44245", "wan0"


def main(out, bundle, route, password, priority):
    assert os.environ["GITHUB_ACTIONS"] == "true"
    assert os.environ["GITHUB_REF"] == "refs/heads/experiment/m0-dual-rust-tcp"
    assert priority in ("high", "low")
    out, bundle = Path(out), Path(bundle)
    trace = out/"server.log"
    win_rank = 2 if priority == "low" else 1
    linux_rank = 1 if priority == "low" else 2
    own = out/"outer-mixed-qos"
    own.mkdir()
    rootdev = "m0qospeer0"
    with ExitStack() as cleanup:
        private = Path(cleanup.enter_context(tempfile.TemporaryDirectory(prefix='m0-qos-peer-')))
        run("ip", "netns", "add", NODE)
        cleanup.callback(run, "ip", "netns", "del", NODE)
        run("ip", "link", "add", rootdev, "type", "veth", "peer", "name", DEV, "netns", NODE)
        run("sysctl", "-qw", f"net.ipv6.conf.{rootdev}.disable_ipv6=0")
        run("ip", "link", "set", rootdev, "up")
        run("ip", "-6", "addr", "add", GW+"/64", "dev", rootdev, "nodad")
        ns(NODE, "ip", "link", "set", "lo", "up")
        ns(NODE, "sysctl", "-qw", f"net.ipv6.conf.{DEV}.disable_ipv6=0")
        ns(NODE, "ip", "link", "set", DEV, "up")
        ns(NODE, "ip", "-6", "addr", "add", PEER+"/64", "dev", DEV, "nodad")
        ns(NODE, "ip", "-6", "route", "add", ENDPOINT+"/128", "via", GW, "dev", DEV)
        backwards = (PEER+"/128", "via", SERVER_GW, "dev", DEV)
        ns(SERVER, "ip", "-6", "route", "add", *backwards)
        cleanup.callback(ns, SERVER, "ip", "-6", "route", "del", *backwards)
        rst = ("OUTPUT", "-o", DEV, "-s", ENDPOINT, "-d", PEER, "-p", "tcp",
               "--sport", "443", "--tcp-flags", "RST", "RST", "-j", "DROP")
        ns(SERVER, "ip6tables", "-A", *rst)
        cleanup.callback(ns, SERVER, "ip6tables", "-D", *rst)
        ns(NODE, "ip6tables", "-A", "OUTPUT", "-o", DEV, "-s", PEER, "-d", ENDPOINT,
           "-p", "tcp", "--dport", "443", "--tcp-flags", "RST", "RST", "-j", "DROP")
        ns(NODE, "ping", "-6", "-c", "1", "-W", "3", ENDPOINT)
        client = spawn(NODE, own/"client.log", "env", "LD_LIBRARY_PATH="+str(bundle),
                       bundle/"wbd-v4-client", "--raw-interface", DEV, "--local-ip", PEER,
                       "--peer-ip", ENDPOINT, "--local-port", PORT, "--peer-port", "443",
                       "--client-priority", priority, "--packet-scheduler", "flow-fair",
                       "--server-name", "wbd-v4.example.test", "--route-key-hex-file", route,
                       "--username", "wbd-ci-mixed-linux", "--password-file", password, "--auto-ip",
                       "--installation-id-file", private/"installation", "--tun-name", "wbdqos0",
                       "--tls-ca-pem", out/"cert.pem", "--tls-verify-server")
        cleanup.callback(stop, client)
        until(client, lambda: "V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client" in client.fixture_log.read_text())
        peers = ((WIN, "10.66.0.2", win_rank), (PEER, LEASE, linux_rank))
        def server_ready():
            text = trace.read_text(errors="replace")
            return ("V4_PUBLIC_MULTI_SESSION_READY role=server one_port=443 active_detached_flows=2" in text
                    and all(re.search(re.escape(f"V4_PUBLIC_CLIENT_QOS_AUTHENTICATED role=server lease={lease}/32 client_ip={address}")
                                       + rf" client_port=\d+ priority={rank} scheduler=[01] carrier=normal", text)
                            for address, lease, rank in peers)
                    and "WBD_DUAL_RUST_TCP_OWNER_STOP" not in text)
        until(client, server_ready)
        link, = json.loads(ns(NODE, "ip", "-j", "addr", "show", "dev", "wbdqos0"))
        assert link["mtu"] == 1369 and any(a["local"] == LEASE for a in link["addr_info"])
        ns(NODE, "ip", "-4", "route", "add", "10.66.0.1/32", "dev", "wbdqos0")
        def prefix(node):
            return lambda *a: ["ip", "netns", "exec", node, *a]
        apps = exchange(own, prefix(SERVER), prefix(NODE), str, LEASE, "10.66.0.1", LEASE, link["mtu"])
        stopped = exact_stop(client, NODE, "wbdqos0")
    (own/"result.json").write_text(json.dumps({"status": "PASS", "windows_tls_lease": "10.66.0.2",
       "linux_tls_lease": LEASE, "windows_rank": win_rank, "linux_rank": linux_rank,
       "concurrent_native_owners": 2, "linux_app": apps, "linux_stop": stopped}, indent=2)+"\n")


if __name__ == "__main__":
    main(*sys.argv[1:])
