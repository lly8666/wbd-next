"""Original default CLI, controlled address events, and scoped IPv6 ingress.

Only a GitHub-hosted Linux job creates these five private namespaces. None
has a route into the host or Internet. Outer IP can be v4 or v6, but real
business is always the unchanged IPv4 socket exchange over the original TUN.
"""
from collections import Counter
from contextlib import ExitStack, contextmanager
import hashlib
from ipaddress import ip_address, ip_network
import json
import os
from pathlib import Path
import platform
import re
import socket
import struct
import sys
import tempfile
import time

from m0_dual_tcp_lane_smoke import O, ROOT, ns, run, save, spawn, stop, until
from m0_outer_business import exchange
from m0_outer_listen_linux import NAME as TLS_NAME, keys, private_file


C, U, R, S, T = ("m0-ol-client", "m0-ol-second", "m0-ol-router",
                 "m0-ol-server", "m0-ol-origin")
SPACES = (C, U, R, S, T)
V4_LIVE, V4_LIVE_IP, V4_LIVE_GATE = "m0-ol-retained-v4", "10.248.96.2", "10.248.96.1"
V4 = {C: "10.248.91.2", U: "10.248.94.2", S: "10.248.92.2",
      "rc0": "10.248.91.1", "ru0": "10.248.94.1", "rs0": "10.248.92.1"}
V6 = {C: "fd42:b0d:91::2", U: "fd42:b0d:94::2", S: "fd42:b0d:92::2",
      "rc0": "fd42:b0d:91::1", "ru0": "fd42:b0d:94::1", "rs0": "fd42:b0d:92::1"}
NEW6 = "fd42:b0d:92::3"
VIP6 = "fd42:b0d:95::2"
DNS_NAME = "dual.lifecycle.example.test"
ORIGIN, ORIGIN_PEER = "198.18.77.2", "198.18.77.1"
SUBNET, SERVER_TUN, CLIENT_TUN = "10.66.0.128/25", "wbds0", "wbdc0"
PORT = "443"
START, DRAIN, END = (f"V4_PUBLIC_SERVER_OUTER_LISTENER_{x}" for x in ("READY", "DRAIN", "STOP"))
READY = "V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client"
DUAL_CASES = ("explicit-single", "managed-default")
CASES = ("v4-only", "v6-only", "ipv6-addresses", "ipv6-firewall", "ipv6-nat66", *DUAL_CASES)


def cmd(n, *args):
    return ["ip", "netns", "exec", n, *args]


def state(n, dev="wan0"):
    row, = json.loads(ns(n, "ip", "-j", "addr", "show", "dev", dev))
    return row["addr_info"]


def flag(info, name):
    return bool(info.get(name)) or name in info.get("flags", [])


def address(n, value, dev="wan0"):
    return next((row for row in state(n, dev) if row["local"] == value), None)


def wait_for(predicate, detail, seconds=6):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        result = predicate()
        if result:
            return result
        time.sleep(.05)
    raise RuntimeError(detail)


def dad(n, value, dev="wan0", witness=False):
    ns(n, "ip", "-6", "addr", "add", value + "/64", "dev", dev)
    tentative = address(n, value, dev)
    if witness:
        assert tentative and flag(tentative, "tentative"), (n, dev, tentative)
    def preferred():
        row = address(n, value, dev)
        if row and flag(row, "dadfailed"):
            raise RuntimeError(f"kernel DAD failed on owned {n}/{dev}")
        return row if row and not flag(row, "tentative") and not flag(row, "deprecated") else None
    if not witness:
        return wait_for(preferred, f"DAD not preferred {n}/{dev}")
    return tentative, preferred


def isolated(case, cleanup):
    assert not {line.split()[0] for line in run("ip", "netns", "list").splitlines() if line.split()} & set(SPACES)
    v4 = case == "v4-only"
    for n in SPACES:
        run("ip", "netns", "add", n)
        cleanup.callback(run, "ip", "netns", "del", n)
        ns(n, "ip", "link", "set", "lo", "up")
    for n, a, m, b in ((C, "wan0", R, "rc0"), (U, "wan0", R, "ru0"),
                        (S, "wan0", R, "rs0"), (S, "exit0", T, "app0")):
        ns(n, "ip", "link", "add", a, "type", "veth", "peer", "name", b, "netns", m)
        for owner, dev in ((n, a), (m, b)):
            ns(owner, "sysctl", "-qw", f"net.ipv6.conf.{dev}.disable_ipv6={int(v4 or dev in ('exit0', 'app0'))}")
            ns(owner, "ip", "link", "set", dev, "mtu", "1500", "up")
            ns(owner, "ethtool", "-K", dev, "gro", "off", "gso", "off", "tso", "off")
    ns(S, "ip", "-4", "addr", "add", ORIGIN_PEER+"/24", "dev", "exit0")
    ns(T, "ip", "-4", "addr", "add", ORIGIN+"/24", "dev", "app0")
    ns(S, "sysctl", "-qw", f"net.ipv4.ip_forward={int(case != 'managed-default')}")
    ns(S, "iptables", "-t", "nat", "-A", "POSTROUTING", "-s", "10.66.0.0/24",
       "-o", "exit0", "-m", "comment", "--comment", "m0-lifecycle-origin", "-j", "MASQUERADE")
    nodes = [(n, "wan0", n) for n in (C, U, S) if case != "ipv6-addresses" or n != S]
    nodes += [(R, dev, dev) for dev in ("rc0", "ru0", "rs0")]
    for family in (4, 6) if case in DUAL_CASES else ((4,) if v4 else (6,)):
        ip = V4 if family == 4 else V6
        for n, dev, label in nodes:
            if family == 4:
                ns(n, "ip", "-4", "addr", "add", ip[label]+"/24", "dev", dev)
            else:
                dad(n, ip[label], dev)
        ns(R, "sysctl", "-qw", "net.ipv4.ip_forward=1" if family == 4 else "net.ipv6.conf.all.forwarding=1")
        for n, gateway in ((C, "rc0"), (U, "ru0"), (S, "rs0")):
            # The only default next hop is the isolated router, which has no default.
            ns(n, "ip", f"-{family}", "route", "add", "default", "via", ip[gateway], "dev", "wan0",
               *(["onlink"] if case == "ipv6-addresses" and n == S else []))
        assert not ns(R, "ip", f"-{family}", "route", "show", "default").strip()
        table = "iptables" if family == 4 else "ip6tables"
        for n in (C, U):
            # Client-side fixture only: the default server owns and must restore
            # its own exact per-listener suppression rules.
            ns(n, table, "-A", "OUTPUT", "-o", "wan0", "-p", "tcp", "--dport", PORT,
               "--tcp-flags", "RST", "RST", "-j", "DROP")
    return {n: state(n) for n in (C, U, S)}


def outer_family_inventory(topology, family, empty_server=False):
    for n, rows in topology.items():
        usable = [a for a in rows if a["scope"] == "global"]
        if n == S and empty_server:
            assert not usable, usable
        else:
            assert len(usable) == 1 and usable[0]["family"] == ("inet" if family == 4 else "inet6"), (n, rows)
        assert not ns(n, "ip", "-"+str(10-family), "route", "show", "dev", "wan0").strip()


def log(p):
    return p.fixture_log.read_text(errors="replace")


def event(text, marker, ip):
    family = ip_address(ip).version
    return any(marker in line and f"family={family}" in line and f"local_ip={ip} " in line+" "
               for line in text.splitlines())


def known_marker(text, marker, ip):
    return [
        line for line in text.splitlines()
        if marker in line and event(line, marker, ip)
    ]


def snapshot():
    return {"v4_output": ns(S, "iptables", "-S", "OUTPUT"),
            "v6_output": ns(S, "ip6tables", "-S", "OUTPUT"),
            "v4_nat": ns(S, "iptables", "-t", "nat", "-S", "POSTROUTING")}


def start_server(owners, private, local_ip=None, label="server"):
    bind = ["--local-ip", local_ip] if local_ip else []
    p = spawn(S, O/(label+".log"), "env", "LD_LIBRARY_PATH="+str(ROOT), ROOT/"wbd-v4-server",
              "--raw-interface", "wan0", "--server-name", TLS_NAME,
              "--route-key-hex-file", private/"route-key.hex", "--users-file", private/"users.json",
              "--tls-cert", private/"cert.pem", "--tls-key", private/"key.pem",
              "--tun-name", SERVER_TUN, "--lease-pool", SUBNET, *bind)
    owners.callback(stop, p)
    return p


def start_client(owners, private, namespace, label, peer, port, resolver=None, peer_port=PORT):
    dns = ["--dns.direct", resolver] if resolver else []
    p = spawn(namespace, O/(label+"-client.log"), "env", "LD_LIBRARY_PATH="+str(ROOT), ROOT/"wbd-v4-client",
              "--raw-interface", "wan0", "--server-name", TLS_NAME,
              "--route-key-hex-file", private/"route-key.hex", "--local-port", str(port),
              "--peer-ip", peer, "--peer-port", str(peer_port), *dns, "--tun-name", CLIENT_TUN,
              "--username", "bench", "--password-file", private/"password", "--auto-ip",
              "--installation-id-file", private/(label+".install"),
              "--tls-ca-pem", private/"cert.pem", "--tls-verify-server")
    owners.callback(stop, p)
    return p


def client_ready(client, server, source, peer, port, hostname=False):
    until(client, lambda: READY in log(client))
    family = ip_address(source).version
    assert re.search(r"V4_PUBLIC_UNDERLAY_SELECTED role=client interface=wan0 "
                     + re.escape(f"local_ip={source} peer_ip={peer} peer_port={PORT} hostname={str(hostname).lower()}"),
                     log(client)), client.fixture_log
    until(server, lambda: (f"V4_PUBLIC_MIXED_NORMAL_READY role=server port={PORT} "
                            f"client_ipv{family}={source} client_port={port}") in log(server))


def app(label, n, version, peer_mtu=None):
    out = O/label
    out.mkdir()
    netdev, = json.loads(ns(n, "ip", "-j", "addr", "show", "dev", CLIENT_TUN))
    lease, = [row["local"] for row in netdev["addr_info"] if row["family"] == "inet"]
    expected = 1389 if version == 4 else 1369
    assert ip_address(lease) in ip_network(SUBNET) and netdev["mtu"] == expected, netdev
    ns(n, "ip", "-4", "route", "replace", ORIGIN+"/32", "dev", CLIENT_TUN)
    if peer_mtu is None:
        shared_link, = json.loads(ns(S, "ip", "-j", "link", "show", "dev", SERVER_TUN))
        peer_mtu = shared_link["mtu"]
    results = exchange(out, lambda *a: cmd(T, *a), lambda *a: cmd(n, *a),
                       str, lease, ORIGIN, ORIGIN_PEER, min(expected, peer_mtu))
    return {"lease": lease, "inner_mtu": expected, "traffic": results}


def owners(text):
    start = re.findall(r"WBD_DUAL_RUST_TCP_OWNER_START generation=(\d+)", text)
    stopped = re.findall(r"WBD_DUAL_RUST_TCP_OWNER_STOP generation=(\d+)", text)
    return Counter(start), Counter(stopped)


def exact_stop(p, namespace, dev, server=False):
    stop(p)
    text = log(p)
    start, stopped = owners(text)
    assert p.returncode == 0 and start and start == stopped, (p.fixture_log, p.returncode, start, stopped)
    assert re.search(r"V4_PUBLIC_SHARED_TUN_STOP generation=\d+[^\n]*reader_joined=1", text), p.fixture_log
    if server:
        assert "V4_PUBLIC_SERVER_MASQUERADE_STOP_DRAINED owned_rule_deleted=1" in text
    assert dev not in {x["ifname"] for x in json.loads(ns(namespace, "ip", "-j", "link"))}
    return {"exit": p.returncode, "rust_generations": dict(stopped), "owned_tun_absent": True}


def serve_dns(local, client):
    qname = b"".join(bytes([len(x)]) + x.encode("ascii") for x in DNS_NAME.split(".")) + b"\0"
    end = 12 + len(qname)
    family = socket.AF_INET6 if ":" in local else socket.AF_INET
    with socket.socket(family, socket.SOCK_DGRAM) as sock:
        sock.settimeout(25)
        sock.bind((local, 53))
        print("DUAL_OUTER_DNS_BOUND", flush=True)
        for _ in range(10):
            packet, src = sock.recvfrom(2048)
            assert src[0] == client and packet[4:6] == b"\0\1" and packet[12:end].lower() == qname
            qtype, cls = struct.unpack_from("!HH", packet, end)
            assert qtype in (1, 28) and cls == 1
            chosen = (V4 if qtype == 1 else V6)[S]
            packed = ip_address(chosen).packed
            msg = packet[:2] + struct.pack("!5H", 0x8580, 1, 1, 0, 0) + packet[12:end+4]
            msg += b"\xc0\x0c" + struct.pack("!HHIH", qtype, 1, 30, len(packed)) + packed
            sock.sendto(msg, src)
            print(json.dumps({"transport": ip_address(local).version, "source": src[0],
                              "type": "A" if qtype == 1 else "AAAA", "answer": chosen}), flush=True)


@contextmanager
def dns_authority(family):
    ip = V4 if family == 4 else V6
    p = spawn(R, O/"dns.log", sys.executable, "-u", Path(__file__).resolve(),
              "--authority", ip["rc0"], ip[C])
    try:
        until(p, lambda: "DUAL_OUTER_DNS_BOUND" in log(p))
        yield p
    finally:
        stop(p)


def single(family, private, srv, joined, result):
    ip = V4 if family == 4 else V6
    until(srv, lambda: event(log(srv), START, ip[S]))
    assert not event(log(srv), START, (V6 if family == 4 else V4)[S])
    with dns_authority(family) as dns:
        cli = start_client(joined, private, C, "single", DNS_NAME, 44100, ip["rc0"])
        client_ready(cli, srv, ip[C], ip[S], 44100, hostname=True)
        records = [json.loads(s) for s in log(dns).splitlines() if s.startswith("{")]
        expected = ["A"] if family == 4 else ["A", "AAAA"]
        assert [r["type"] for r in records] == expected and all(r["transport"] == family for r in records), records
        result["dns"] = records
    result["application"] = app("single", C, family)
    result["client_stop"] = exact_stop(cli, C, CLIENT_TUN)


def keep_ipv4(private, srv, joined):
    # Add a private fourth WAN leg only after the original pending-state
    # assertion. IPv6's first DAD still starts with no IPv6 listener.
    run("ip", "netns", "add", V4_LIVE)
    joined.callback(run, "ip", "netns", "del", V4_LIVE)
    ns(V4_LIVE, "ip", "link", "set", "lo", "up")
    ns(V4_LIVE, "ip", "link", "add", "wan0", "type", "veth", "peer", "name", "rv0", "netns", R)
    for n, dev, ip in ((V4_LIVE, "wan0", V4_LIVE_IP), (R, "rv0", V4_LIVE_GATE),
                       (R, "rs0", V4["rs0"]), (S, "wan0", V4[S])):
        if dev in ("rv0", "wan0") and n != S:
            ns(n, "sysctl", "-qw", f"net.ipv6.conf.{dev}.disable_ipv6=1")
            ns(n, "ip", "link", "set", dev, "mtu", "1500", "up")
        ns(n, "ip", "-4", "addr", "add", ip+"/24", "dev", dev)
    ns(R, "sysctl", "-qw", "net.ipv4.ip_forward=1")
    ns(V4_LIVE, "ip", "-4", "route", "add", V4[S]+"/32", "via", V4_LIVE_GATE, "dev", "wan0")
    ns(S, "ip", "-4", "route", "add", V4_LIVE_IP+"/32", "via", V4["rs0"], "dev", "wan0")
    ns(V4_LIVE, "iptables", "-A", "OUTPUT", "-o", "wan0", "-s", V4_LIVE_IP, "-d", V4[S],
       "-p", "tcp", "--dport", PORT, "--tcp-flags", "RST", "RST", "-j", "DROP")
    ns(V4_LIVE, "ping", "-4", "-c", "1", "-W", "3", V4[S])
    until(srv, lambda: event(log(srv), START, V4[S]))
    client = start_client(joined, private, V4_LIVE, "retained-v4", V4[S], 44103)
    client_ready(client, srv, V4_LIVE_IP, V4[S], 44103)
    return client


def addresses(private, srv, joined, result):
    assert not any(row["scope"] == "global" for row in state(S))
    time.sleep(.75)
    assert srv.poll() is None and START not in log(srv), ("not a pending same process", log(srv)[-1500:])
    result["initial"] = {"outer_listener": "pending", "server_pid": srv.pid, "addresses": state(S)}
    ipv4 = keep_ipv4(private, srv, joined)
    ipv4_start, ipv4_stop = owners(log(srv))
    ipv4_live = ipv4_start - ipv4_stop
    assert ipv4_live.total() == 1
    ipv4_client_owners = owners(log(ipv4))
    assert ipv4_client_owners[0].total() == 1 and not ipv4_client_owners[1]
    server_link, = json.loads(ns(S, "ip", "-j", "link", "show", "dev", SERVER_TUN))
    peer_mtu = server_link["mtu"]
    assert peer_mtu == 1369
    result["retained_ipv4"] = {"pid": ipv4.pid, "before_dad": app("v4-before-dad", V4_LIVE, 4, peer_mtu),
                               "native_owner": dict(ipv4_live), "server_os_mtu": peer_mtu}
    ns(S, "sysctl", "-qw", "net.ipv6.conf.wan0.dad_transmits=2")
    first = V6[S]
    result["dad"] = []
    for label, ip in (("old", first), ("new", NEW6)):
        tentative, preferred = dad(S, ip, witness=True)
        def verified_preferred():
            row = preferred()
            if row is None and event(log(srv), START, ip):
                # Re-read if the event and DAD completion crossed this poll.
                still = address(S, ip)
                assert not still or not flag(still, "tentative"), f"address published while tentative: {ip}"
            return row
        observed = wait_for(verified_preferred, "DAD did not become preferred: "+ip)
        result["dad"].append({"tentative": tentative, "preferred": observed})
        if label == "old":
            until(srv, lambda: event(log(srv), START, ip))
            old = start_client(joined, private, C, "old", ip, 44100)
            client_ready(old, srv, V6[C], ip, 44100)
            result["old_preferred"] = app("old-preferred", C, 6)
            old_start, old_stop = owners(log(srv))
            assert (old_start - old_stop).total() == 2, (old_start, old_stop)
            old_live = old_start - old_stop - ipv4_live
            assert old_live.total() == 1 and not (old_live & ipv4_live)
    ns(S, "ip", "-6", "addr", "change", first+"/64", "dev", "wan0",
       "preferred_lft", "0", "valid_lft", "forever")
    result["old_deprecated"] = wait_for(
        lambda: x if (x := address(S, first)) and (flag(x, "deprecated") or x["preferred_life_time"] == 0) else None,
        "prior address did not become deprecated")
    until(srv, lambda: event(log(srv), DRAIN, first) and event(log(srv), START, NEW6))
    assert old.poll() is None and not event(log(srv), END, first)
    result["old_session_during_drain"] = app("old-draining", C, 6)
    result["no_new_session_on_deprecated"] = deprecated_probe(private, srv, joined, first)
    stable = start_client(joined, private, U, "new", NEW6, 44101)
    client_ready(stable, srv, V6[U], NEW6, 44101)
    result["new_preferred"] = app("new-preferred", U, 6)
    before_start, before_stop = owners(log(srv))
    assert (before_start - before_stop).total() == 3 and old_live + ipv4_live <= before_start - before_stop
    ns(S, "ip", "-6", "addr", "del", first+"/64", "dev", "wan0")
    until(srv, lambda: event(log(srv), END, first) and
          "V4_PUBLIC_MIXED_NORMAL_STOP_DRAINED reason=outer-local-address-retired remaining_flows=2" in log(srv))
    after_start, after_stop = owners(log(srv))
    assert after_start == before_start and after_stop == before_stop + old_live, (
        "only the removed address's native owner may stop", old_live, before_stop, after_stop)
    assert address(S, first) is None and not event(log(srv), END, NEW6) and stable.poll() is None
    result["old_removed"] = {"old_stop": known_marker(log(srv), END, first),
                             "retired_native_owner": dict(old_live),
                             "other_listener_continues": True, "addresses": state(S), "server_pid": srv.pid}
    result["unchanged_new_session"] = app("still-current", U, 6)
    result["retained_ipv4"]["after_old_ipv6_removed"] = app("v4-after-removal", V4_LIVE, 4, peer_mtu)
    ipv4_state = result["retained_ipv4"]
    assert ipv4_state["before_dad"]["lease"] == ipv4_state["after_old_ipv6_removed"]["lease"]
    assert ipv4.poll() is None and not event(log(srv), END, V4[S]) and owners(log(ipv4)) == ipv4_client_owners
    result["old_client_stop"] = exact_stop(old, C, CLIENT_TUN)
    replacement = start_client(joined, private, C, "replacement", NEW6, 44102)
    client_ready(replacement, srv, V6[C], NEW6, 44102)
    result["new_client_after_removal"] = app("after-removal", C, 6)
    result["client_stop"] = {"stable": exact_stop(stable, U, CLIENT_TUN),
                             "replacement": exact_stop(replacement, C, CLIENT_TUN),
                             "retained_ipv4": exact_stop(ipv4, V4_LIVE, CLIENT_TUN)}


def add_rule(cleanup, table, chain, tag, match, target, namespace=R, family=6):
    tool = "iptables" if family == 4 else "ip6tables"
    spec = [*match, "-m", "comment", "--comment", tag, "-j", *target]
    ns(namespace, tool, "-t", table, "-A", chain, *spec)
    cleanup.callback(ns, namespace, tool, "-t", table, "-D", chain, *spec)


def counters(tag, chain, table="filter", namespace=R, family=6):
    tool = "iptables" if family == 4 else "ip6tables"
    row, = [line for line in ns(namespace, tool, "-t", table, "-xvnL", chain).splitlines()
            if f"/* {tag} */" in line]
    packets, size, *_ = row.split()
    return int(packets), int(size)


def deprecated_probe(private, srv, joined, peer):
    # The existing address remains routed and responds to ordinary ICMPv6.
    # Only fresh original TCP admission on that address is meant to close.
    ns(U, "ping", "-6", "-c", "1", "-W", "3", peer)
    tag, port = "m0-deprecated", "44210"
    with ExitStack() as rules:
        add_rule(rules, "filter", "FORWARD", tag+"-syn",
                 ["-i","ru0","-o","rs0","-s",V6[U],"-d",peer,"-p","tcp",
                  "--sport",port,"--dport",PORT,"--syn"], ["ACCEPT"])
        add_rule(rules, "filter", "FORWARD", tag+"-synack",
                 ["-i","rs0","-o","ru0","-s",peer,"-d",V6[U],"-p","tcp",
                  "--sport",PORT,"--dport",port,"--tcp-flags","SYN,ACK","SYN,ACK"], ["ACCEPT"])
        p = start_client(joined, private, U, "deprecated", peer, int(port))
        wait_for(lambda: counters(tag+"-syn","FORWARD")[0] > 0, "no fresh SYN reached deprecated route", 8)
        # Observe for a full original initial SYN retry, with a reachable peer.
        time.sleep(1.25)
        stop(p)
        syn = counters(tag+"-syn","FORWARD")[0]
        synack = counters(tag+"-synack","FORWARD")[0]
        assert syn > 0 and synack == 0 and READY not in log(p) and not owners(log(p))[0]
        assert CLIENT_TUN not in {x["ifname"] for x in json.loads(ns(U, "ip", "-j", "link"))}
    return {"path_reachable": True, "original_attempts": syn, "synacks": synack, "business_ready": False}


def denied(check, private, srv, joined, n, peer, label, port, peer_port=PORT):
    start_count, _ = owners(log(srv))
    assert check()[0] == 0
    route = json.loads(ns(n, "ip", "-j", "-6", "route", "get", peer))
    p = start_client(joined, private, n, label, peer, port, peer_port=peer_port)
    wait_for(lambda: check()[0] > 0, "exact owned firewall rule did not see the original attempt", 8)
    stop(p)
    # Not a credentials failure or a fabricated auth result: the firewall
    # saw and denied the original flow before any native owner could start.
    client_text = log(p)
    assert READY not in client_text and not owners(client_text)[0], p.fixture_log
    assert owners(log(srv))[0] == start_count, srv.fixture_log
    assert CLIENT_TUN not in {x["ifname"] for x in json.loads(ns(n, "ip", "-j", "link"))}
    return {"source": V6[n], "destination": peer, "port": int(peer_port), "route": route,
            "denied_packets": check()[0], "authenticated": False}


def firewall(private, srv, joined, result, nat):
    endpoint = V6[S]
    peer = VIP6 if nat else endpoint
    until(srv, lambda: event(log(srv), START, endpoint))
    marker = "m0-outer-lifecycle"
    filter_before = ns(R, "ip6tables", "-S")
    if nat:
        # A single fixture-local external ingress address, never assigned to
        # the product host. Linux conntrack supplies the reverse DNAT mapping.
        ns(R, "ip", "-6", "addr", "add", VIP6+"/128", "dev", "rc0")
        wait_for(lambda: (x := address(R, VIP6, "rc0")) and not flag(x, "tentative"),
                 "test-owned IPv6 ingress address not preferred")
    with ExitStack() as rules:
        assert "-P FORWARD ACCEPT" in filter_before.splitlines()
        ns(R, "ip6tables", "-P", "FORWARD", "DROP")
        rules.callback(ns, R, "ip6tables", "-P", "FORWARD", "ACCEPT")
        if nat:
            add_rule(rules, "nat", "PREROUTING", marker+"-translate",
                     ["-i","rc0","-s",V6[C],"-d",peer,"-p","tcp","--dport",PORT],
                     ["DNAT","--to-destination",f"[{endpoint}]:{PORT}"])
        # A single permitted original tuple class, and the matching return
        # direction. The ct original destination stays the external address
        # on both legs when NAT66 is used; direct private ingress is denied.
        for device, destination, origin, direction, port_opt, states in (
                ("rc0", endpoint, V6[C], "ORIGINAL", "--dport", "NEW,ESTABLISHED"),
                ("rs0", V6[C], endpoint, "REPLY", "--sport", "ESTABLISHED")):
            add_rule(rules, "filter", "FORWARD", marker+"-"+direction.lower(),
                     ["-i",device,"-s",origin,"-d",destination,"-p","tcp",port_opt,PORT,
                      "-m","conntrack","--ctstate",states,"--ctdir",direction,
                      "--ctorigdst",peer,"--ctorigdstport",PORT], ["ACCEPT"])
        # Negative client has a real route and the correct test credentials,
        # but is absent from the owned allow/translation rules.
        block_chain = "INPUT" if nat else "FORWARD"
        add_rule(rules, "filter", block_chain, marker+"-deny-source",
                 ["-i","ru0","-s",V6[U],"-d",peer,"-p","tcp","--dport",PORT], ["DROP"])
        result["unauthorized_source"] = denied(
            lambda: counters(marker+"-deny-source",block_chain), private, srv, joined,
            U, peer, "unauthorized-source", 44200)
        if nat:
            add_rule(rules, "filter", "INPUT", marker+"-deny-other-port",
                     ["-i","rc0","-s",V6[C],"-d",peer,"-p","tcp","--dport","444"], ["DROP"])
            result["unforwarded_port"] = denied(
                lambda: counters(marker+"-deny-other-port","INPUT"), private, srv, joined,
                C, peer, "not-forwarded-port", 44201, "444")
            add_rule(rules, "filter", "FORWARD", marker+"-deny-direct-inside",
                     ["-i","rc0","-s",V6[C],"-d",endpoint,"-p","tcp","--dport",PORT,
                      "-m","conntrack","--ctdir","ORIGINAL","--ctorigdst",endpoint], ["DROP"])
            result["not_direct_path"] = denied(
                lambda: counters(marker+"-deny-direct-inside","FORWARD"), private, srv, joined,
                C, endpoint, "not-direct-inside", 44202)
        positive = start_client(joined, private, C, "authorized", peer, 44100)
        client_ready(positive, srv, V6[C], peer, 44100)
        result["application"] = app("authorized", C, 6)
        original = counters(marker+"-original","FORWARD")
        reverse = counters(marker+"-reply","FORWARD")
        assert min(original + reverse) > 0, (original, reverse)
        result["forwarding"] = {"client_target": peer, "server_listener": endpoint,
                                "original_packets": original[0], "reverse_packets": reverse[0],
                                "conntrack_same_original_destination": peer}
        if nat:
            translated, size = counters(marker+"-translate","PREROUTING","nat")
            assert translated > 0 and size > 0
            result["forwarding"]["authorized_dnat_conntracks"] = translated
            result["nptv6"] = "NOT_RUN"
        result["client_stop"] = exact_stop(positive, C, CLIENT_TUN)
    assert ns(R, "ip6tables", "-S") == filter_before, "fixture IPv6 filter did not restore"


def explicit_single(private, result):
    # Same dual-stack interface and port, two sequential explicit CLI binds.
    for family, ip, other in ((4, V4, V6), (6, V6, V4)):
        tag = f"explicit{family}"
        negative_port, positive_port = 44390+family, 44400+family
        before = snapshot()
        row = {"local_ip": ip[S], "unselected_ip": other[S]}
        result[tag] = row
        with ExitStack() as arm:
            # Explicit CLI retains the existing separate scoped RST setup.
            add_rule(arm, "filter", "OUTPUT", tag+"-rst",
                     ["-o","wan0","-s",ip[S],"-d",ip[C],"-p","tcp","--sport",PORT,
                      "--tcp-flags","RST","RST"], ["DROP"], S, family)
            with_explicit_rst = snapshot()
            server = start_server(arm, private, ip[S], tag+"-server")
            until(server, lambda: "V4_PUBLIC_MIXED_MULTI_SERVER_READY role=server port="+PORT+" " in log(server))

            # The other IP is reachable on the real dual-stack interface.
            # Confirm an original client SYN arrives at that endpoint, not
            # merely that it got no response from an unavailable network.
            opposite = 10-family
            ns(U, "ping", f"-{opposite}", "-c", "1", "-W", "3", other[S])
            with ExitStack() as witnesses:
                sport = str(negative_port)
                add_rule(witnesses, "filter", "INPUT", tag+"-syn",
                         ["-i","wan0","-s",other[U],"-d",other[S],"-p","tcp",
                          "--sport",sport,"--dport",PORT,"--syn"], ["ACCEPT"], S, opposite)
                add_rule(witnesses, "filter", "OUTPUT", tag+"-synack",
                         ["-o","wan0","-s",other[S],"-d",other[U],"-p","tcp",
                          "--sport",PORT,"--dport",sport,"--tcp-flags","SYN,ACK","SYN,ACK"],
                         ["ACCEPT"], S, opposite)
                denied_client = start_client(witnesses, private, U, tag+"-opposite", other[S], negative_port)
                wait_for(lambda: counters(tag+"-syn", "INPUT", namespace=S, family=opposite)[0],
                         "no original SYN reached opposite-family address", 8)
                time.sleep(1.25)
                stop(denied_client)
                syn, _ = counters(tag+"-syn", "INPUT", namespace=S, family=opposite)
                synack, _ = counters(tag+"-synack", "OUTPUT", namespace=S, family=opposite)
                assert syn > 0 and synack == 0 and READY not in log(denied_client) and not owners(log(denied_client))[0]
                assert not owners(log(server))[0] and not event(log(server), START, other[S])
                assert CLIENT_TUN not in {x["ifname"] for x in json.loads(ns(U, "ip", "-j", "link"))}
                row["opposite"] = {"family": opposite, "icmp_reachable": True, "arrived_syn_packets": syn,
                                   "outbound_synack_packets": synack, "authenticated": False}

            client = start_client(arm, private, C, tag, ip[S], positive_port)
            client_ready(client, server, ip[C], ip[S], positive_port)
            row["application"] = app(tag, C, family)
            row["tls_verified"] = True
            row["stop"] = {"client": exact_stop(client, C, CLIENT_TUN),
                           "server": exact_stop(server, S, SERVER_TUN, server=True)}
            assert snapshot() == with_explicit_rst, "server changed namespace rules beyond owned Stop"
        assert snapshot() == before, "fixture did not restore explicit scoped RST rule"


def managed_default(private, password, result):
    config, control = private/"server.json", private/"clients.sock"
    # Only the real foreground management entry. No default paths,
    # service installation, systemd or machine-level notifications.
    private_file(config, json.dumps({
        "raw-interface": "wan0", "server-name": TLS_NAME, "tun-name": SERVER_TUN, "lease-pool": SUBNET,
        "route-key-hex-file": str(private/"route-key.hex"),
        "tls-cert": str(private/"cert.pem"), "tls-key": str(private/"key.pem"),
        "users": [{"username": "bench", "password": password}],
    }))
    command = ["env", "-u", "NOTIFY_SOCKET", "TMPDIR="+str(private), "LD_LIBRARY_PATH="+str(ROOT),
               ROOT/"wbd-v4-server", "--manage"]
    def ip_forward():
        return ns(S, "sysctl", "-n", "net.ipv4.ip_forward").strip()

    assert ip_forward() == "0"
    with ExitStack() as arm:
        server = spawn(S, O/"managed-server.log", *command, "serve", "--config", config, "--socket", control)
        arm.callback(stop, server)
        until(server, lambda: control.is_socket() and all(event(log(server), START, d) for d in (V4[S], V6[S])))
        assert ip_forward() == "1"
        families = [(4, V4, C, 44404), (6, V6, U, 44406)]
        clients = [start_client(arm, private, n, f"managed-v{family}", ip[S], port)
                   for family, ip, n, port in families]
        for client, (_, ip, n, port) in zip(clients, families):
            client_ready(client, server, ip[n], ip[S], port)

        managed = json.loads(ns(S, *command, "clients", "--json", "--socket", control))
        endpoints = [f"{V4[S]}:{PORT}", f"[{V6[S]}]:{PORT}"]
        assert managed["state"] == "ready" and managed["listen"] == endpoints[0]
        assert managed["listen_endpoints"] == endpoints and managed["config_revision"] == hashlib.sha256(config.read_bytes()).hexdigest()
        assert sorted(row["remote_ip"] for row in managed["clients"]) == sorted([V4[C], V6[U]])
        result["managed_readback"] = managed
        result["application"] = {str(family): app(f"managed-v{family}", n, family)
                                 for family, _, n, _ in families}
        assert len({row["lease"] for row in result["application"].values()}) == 2
        result["client_stop"] = {str(family): exact_stop(client, n, CLIENT_TUN)
                                 for client, (family, _, n, _) in zip(clients, families)}
        result["server_stop"] = exact_stop(server, S, SERVER_TUN, server=True)
        result["listener_events"] = [line for line in log(server).splitlines() if START in line or END in line]
        assert all(any("result=PASS" in line for line in known_marker(log(server), END, d)) for d in (V4[S], V6[S]))
        assert not control.exists() and not list(private.glob("wbd-next-roster-*"))
        assert ip_forward() == "0"
        result["managed_cleanup"] = {"socket_removed": True, "roster_removed": True, "ipv4_forward_restored": True}


def main(case):
    assert case in CASES, case
    product = os.environ["WBD_PRODUCT_SOURCE"]
    assert run("git", "rev-parse", "HEAD").strip() == os.environ["GITHUB_SHA"]
    manifest = json.loads((ROOT/"manifest.json").read_text())
    assert manifest["architecture"] == platform.machine() and manifest["source_sha"] == product
    for name in ("wbd-v4-client", "wbd-v4-server", "libwbd_engine.so"):
        assert hashlib.sha256((ROOT/name).read_bytes()).hexdigest() == manifest["sha256"][name], name
    result = {"status": "INCOMPLETE", "case": case, "source": product, "harness": os.environ["GITHUB_SHA"],
              "run": os.environ["GITHUB_RUN_ID"], "architecture": platform.machine(),
              "sha256": manifest["sha256"], "server_default_bind": case != "explicit-single", "server_default_mode": True}
    family = 4 if case == "v4-only" else 6
    try:
        with ExitStack() as lifecycle:
            observed = isolated(case, lifecycle)
            result["wan_before"] = observed
            if case in DUAL_CASES:
                for rows in observed.values():
                    assert {item["family"] for item in rows if item["scope"] == "global"} == {"inet", "inet6"}
            else:
                outer_family_inventory(observed, family, case == "ipv6-addresses")
            before = snapshot()
            private = Path(lifecycle.enter_context(tempfile.TemporaryDirectory()))
            password = keys(private)
            if case == "explicit-single":
                explicit_single(private, result)
            elif case == "managed-default":
                managed_default(private, password, result)
            else:
                srv = start_server(lifecycle, private)
                actions = {
                    "v4-only": lambda: single(4, private, srv, lifecycle, result),
                    "v6-only": lambda: single(6, private, srv, lifecycle, result),
                    "ipv6-addresses": lambda: addresses(private, srv, lifecycle, result),
                    "ipv6-firewall": lambda: firewall(private, srv, lifecycle, result, nat=False),
                    "ipv6-nat66": lambda: firewall(private, srv, lifecycle, result, nat=True),
                }
                actions[case]()
                result["server_stop"] = exact_stop(srv, S, SERVER_TUN, server=True)
                result["listener_events"] = [line for line in log(srv).splitlines()
                                             if any(k in line for k in (START, DRAIN, END))]
            assert snapshot() == before, "namespace rules not restored"
        result["netns_removed"] = not bool({x.split()[0] for x in run("ip", "netns", "list").splitlines() if x.split()} & {*SPACES, V4_LIVE})
        assert result["netns_removed"]
        result["status"] = "PASS"
    except Exception as exc:
        result["error"] = str(exc)[-900:]
        raise
    finally:
        save(O/"result.json", result)
        print("M0_DUAL_OUTER_LIFECYCLE "+json.dumps(result), flush=True)


if __name__ == "__main__":
    assert os.environ.get("GITHUB_ACTIONS") == "true" and os.environ.get("RUNNER_ENVIRONMENT") == "github-hosted"
    assert os.environ.get("GITHUB_REF") == "refs/heads/experiment/m0-dual-rust-tcp"
    if sys.argv[1] == "--authority":
        serve_dns(*sys.argv[2:])
    else:
        assert len(sys.argv) == 2
        main(sys.argv[1])
