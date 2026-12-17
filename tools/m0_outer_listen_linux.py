"""Exact Linux server bind and owned Stop on an isolated dual-stack veth."""
from contextlib import ExitStack, contextmanager
import hashlib
from ipaddress import ip_address
import json
import os
from pathlib import Path
import platform
import re
import secrets
import socket
import sys
import tempfile

from m0_dual_tcp_lane_smoke import O, ROOT, ns, run, save, spawn, stop, until


C, S = "wbd-listen-client", "wbd-listen-server"
DEV, PORT = "wan0", "443"
CLIENT = {4: "192.0.2.1", 6: "fd42:b0d:86::1"}
PRIMARY = {4: "192.0.2.2", 6: "fd42:b0d:86::2"}
SECONDARY = {4: "192.0.2.3", 6: "fd42:b0d:86::3"}
NAME = "wbd-listen.example.test"
POOL = "10.66.0.128/25"
READY = "V4_PUBLIC_MIXED_MULTI_SERVER_READY role=server port=443"
SERVER_READY = "V4_PUBLIC_MIXED_NORMAL_READY role=server port=443"
CLIENT_READY = "V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client"
PROBE = """import socket, sys
src, dst, port = sys.argv[1:]
with socket.socket(socket.AF_INET6 if ':' in dst else socket.AF_INET, socket.SOCK_STREAM) as sock:
    sock.bind((src, int(port)))
    sock.settimeout(1.25)
    try:
        sock.connect((dst, 443))
    except TimeoutError:
        print('timeout')
    else:
        print('connected')
"""


def private_file(path, text):
    path.write_text(text + "\n")
    path.chmod(0o600)


def keys(directory):
    password = secrets.token_hex(16)
    private_file(directory/"password", password)
    private_file(directory/"users.json", json.dumps({"bench": password}))
    private_file(directory/"route-key.hex", secrets.token_hex(32))
    run("openssl", "req", "-x509", "-newkey", "rsa:2048", "-sha256", "-days", "1", "-nodes",
        "-keyout", directory/"key.pem", "-out", directory/"cert.pem", "-subj", "/CN="+NAME,
        "-addext", "subjectAltName=DNS:"+NAME)
    (directory/"key.pem").chmod(0o600)
    return password


def addr_add(namespace, address):
    version = ip_address(address).version
    cidr = f"{address}/{24 if version == 4 else 64}"
    ns(namespace, "ip", f"-{version}", "addr", "add", cidr, "dev", DEV,
       *(["nodad"] if version == 6 else []))


def secondaries():
    for address in SECONDARY.values():
        addr_add(S, address)


@contextmanager
def topology():
    existing = {line.split()[0] for line in run("ip", "netns", "list").splitlines() if line}
    assert not existing.intersection((C, S)), existing
    with ExitStack() as cleanup:
        for namespace in (C, S):
            run("ip", "netns", "add", namespace)
            cleanup.callback(run, "ip", "netns", "del", namespace)
            ns(namespace, "ip", "link", "set", "lo", "up")
        ns(S, "ip", "link", "add", DEV, "type", "veth", "peer", "name", DEV, "netns", C)
        for namespace, addresses in ((C, CLIENT), (S, PRIMARY)):
            ns(namespace, "ip", "link", "set", DEV, "mtu", "1500", "up")
            ns(namespace, "sysctl", "-qw", f"net.ipv6.conf.{DEV}.disable_ipv6=0")
            for address in addresses.values():
                addr_add(namespace, address)
        # Both routes terminate on the other isolated namespace, never the host.
        for family, gateway in CLIENT.items():
            ns(S, "ip", f"-{family}", "route", "add", "default", "via", gateway, "dev", DEV)
        ns(S, "sysctl", "-qw", "net.ipv4.ip_forward=0")
        yield


def tool(address):
    return "ip6tables" if ip_address(address).version == 6 else "iptables"


def suppress_rst(namespace, address, peer, server):
    rule = ("OUTPUT", "-o", DEV, "-s", address, "-d", peer, "-p", "tcp",
            "--sport" if server else "--dport", PORT, "--tcp-flags", "RST", "RST", "-j", "DROP")
    ns(namespace, tool(address), "-A", *rule)


def probe_other(address, source_port):
    family = ip_address(address).version
    peer = CLIENT[family]
    ns(C, "ping", f"-{family}", "-c", "1", "-W", "3", address)
    # Count an exact SYN actually arriving at the server and any SYN+ACK sent
    # back to that client port; don't let a kernel RST hide a listener leak.
    table = tool(address)
    syn = ("INPUT", "-i", DEV, "-s", peer, "-d", address, "-p", "tcp",
           "--sport", source_port, "--dport", PORT, "--syn",
           "-m", "comment", "--comment", "wbd-listen-probe", "-j", "ACCEPT")
    synack = ("OUTPUT", "-o", DEV, "-d", peer, "-p", "tcp",
              "--sport", PORT, "--dport", source_port, "--tcp-flags", "SYN,ACK", "SYN,ACK",
              "-m", "comment", "--comment", "wbd-listen-probe", "-j", "ACCEPT")
    with ExitStack() as rules:
        for rule in (syn, synack):
            ns(S, table, "-A", *rule)
            rules.callback(ns, S, table, "-D", *rule)
        result = ns(C, sys.executable, "-c", PROBE, peer, address, source_port).strip()
        counts = []
        for chain in ("INPUT", "OUTPUT"):
            line, = [line for line in ns(S, table, "-xvnL", chain).splitlines() if "wbd-listen-probe" in line]
            counts.append(int(line.split()[0]))
        assert result == "timeout" and counts[0] > 0 and counts[1] == 0, (address, result, counts)
    return {"target": address, "family": family, "icmp_reachable": True,
            "tcp": result, "arrived_syn_packets": counts[0], "outbound_synack_packets": counts[1]}


def server_state():
    return {"ipv4_forward": ns(S, "sysctl", "-n", "net.ipv4.ip_forward").strip(),
            "ipv4_output": ns(S, "iptables", "-S", "OUTPUT"),
            "ipv6_output": ns(S, "ip6tables", "-S", "OUTPUT"),
            "ipv4_nat": ns(S, "iptables", "-t", "nat", "-S", "POSTROUTING")}


def snapshot(path):
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as sock:
        sock.settimeout(3)
        sock.connect(str(path))
        with sock.makefile() as stream:
            return json.load(stream)


def host_port(address):
    return f"[{address}]:{PORT}" if ip_address(address).version == 6 else f"{address}:{PORT}"


def owned_stop(proc):
    assert proc.poll() is None, (proc.returncode, proc.fixture_log)
    stop(proc)
    log = proc.fixture_log.read_text(errors="replace")
    starts = re.findall(r"WBD_DUAL_RUST_TCP_OWNER_START generation=(\d+)", log)
    stops = re.findall(r"WBD_DUAL_RUST_TCP_OWNER_STOP generation=(\d+)", log)
    assert proc.returncode == 0 and len(starts) == 1 and stops == starts, (proc.returncode, starts, stops, proc.fixture_log)
    assert re.search(r"V4_PUBLIC_SHARED_TUN_STOP generation=\d+[^\n]*reader_joined=1", log), proc.fixture_log
    return {"exit": 0, "generation": stops[0], "tun_reader_joined": True}


def case(directory, password, entry, selection, row):
    automatic = selection == "default"
    managed = entry == "managed"
    address = PRIMARY[4] if automatic else SECONDARY[int(selection[-1])]
    family = ip_address(address).version
    candidates = [*PRIMARY.values(), *SECONDARY.values()]
    config = directory/"server.json"
    control = directory/"clients.sock"
    tag = f"{entry}-{selection}"
    row.update(entry=entry, configured_address=None if automatic else address,
               expected_listener=host_port(address), status="INCOMPLETE")
    cmd = ["env", "-u", "NOTIFY_SOCKET", "TMPDIR="+str(directory), "LD_LIBRARY_PATH="+str(ROOT)]
    common = ["--raw-interface", DEV, "--server-name", NAME,
              "--route-key-hex-file", directory/"route-key.hex"]
    srv_args = [*common, "--users-file", directory/"users.json", "--tun-name", "wbds0",
                "--lease-pool", POOL, "--tls-cert", directory/"cert.pem", "--tls-key", directory/"key.pem"]
    if not automatic:
        srv_args += ["--local-ip", address]
    if managed:
        settings = {"server-name": NAME, "route-key-hex-file": str(directory/"route-key.hex"),
                    "tls-cert": str(directory/"cert.pem"), "tls-key": str(directory/"key.pem"),
                    "users": [{"username": "bench", "password": password}], "tun-name": "wbds0", "lease-pool": POOL}
        if not automatic:
            settings["listen"] = host_port(address)
        # No raw-interface override: use the default-family route or locate
        # the actual device holding the explicit address.
        private_file(config, json.dumps(settings))
        srv_args = ["--manage", "serve", "--config", config, "--socket", control]

    with topology(), ExitStack() as processes:
        if not automatic:
            secondaries()
        for candidate in candidates:
            candidate_family = ip_address(candidate).version
            if not managed or candidate != address:
                suppress_rst(S, candidate, CLIENT[candidate_family], server=True)
        suppress_rst(C, CLIENT[family], address, server=False)
        before = server_state()
        server = spawn(S, O/(tag+"-server.log"), *cmd, ROOT/"wbd-v4-server", *srv_args)
        processes.callback(stop, server)
        until(server, lambda: READY in server.fixture_log.read_text())
        if automatic:
            marker = f"V4_PUBLIC_SERVER_UNDERLAY_BIND interface={DEV} local_ip={address} mode=auto_interface_ipv4 port={PORT}"
            assert marker in server.fixture_log.read_text(), server.fixture_log
            # Startup had one IPv4 and an already reachable IPv6. A later
            # secondary IPv4 must not turn the address alias into a wildcard.
            secondaries()
        while_live = server_state()
        assert "-j MASQUERADE" in while_live["ipv4_nat"] and while_live["ipv4_nat"] != before["ipv4_nat"]
        if managed:
            ns(S, tool(address), "-C", "OUTPUT", "-o", DEV, "-s", address, "-p", "tcp",
               "--sport", PORT, "--tcp-flags", "RST", "RST",
               "-m", "comment", "--comment", "wbd-next-managed", "-j", "DROP")
            managed_rules = [while_live[key].count("wbd-next-managed") for key in ("ipv4_output", "ipv6_output")]
            assert managed_rules == ([1, 0] if family == 4 else [0, 1]), managed_rules
            assert before["ipv4_forward"] == "0" and while_live["ipv4_forward"] == "1"
            status = snapshot(control)
            assert status["state"] == "ready" and status["listen"] == host_port(address), status
            row["managed_listener"] = status["listen"]
        else:
            assert while_live["ipv4_forward"] == before["ipv4_forward"]
            assert while_live["ipv4_output"] == before["ipv4_output"]
            assert while_live["ipv6_output"] == before["ipv6_output"]
        row["negative"] = []
        for i, candidate in enumerate(candidates):
            if candidate != address:
                row["negative"].append(probe_other(candidate, str(45200+i)))

        client = spawn(C, O/(tag+"-client.log"), *cmd, ROOT/"wbd-v4-client", *common,
                       "--local-ip", CLIENT[family], "--local-port", "44100",
                       "--peer-ip", address, "--peer-port", PORT, "--tun-name", "wbdc0",
                       "--username", "bench", "--password-file", directory/"password", "--auto-ip",
                       "--installation-id-file", directory/(tag+".install"), "--tls-ca-pem", directory/"cert.pem",
                       "--tls-verify-server")
        processes.callback(stop, client)
        until(client, lambda: CLIENT_READY in client.fixture_log.read_text())
        server_proof = f"{SERVER_READY} client_ipv{family}={CLIENT[family]} client_port=44100"
        until(server, lambda: server_proof in server.fixture_log.read_text())
        row["authenticated_endpoint"] = {"client": CLIENT[family], "server": address,
                                         "port": PORT, "tls_verified": True, "rust_m4": True}
        row["stop"] = {"client": owned_stop(client), "server": owned_stop(server)}
        server_log = server.fixture_log.read_text()
        assert "V4_PUBLIC_MIXED_NORMAL_STOP_DRAINED reason=server-close remaining_flows=0" in server_log
        assert "V4_PUBLIC_SERVER_MASQUERADE_STOP_DRAINED owned_rule_deleted=1" in server_log
        for namespace, tun in ((C, "wbdc0"), (S, "wbds0")):
            assert tun not in {link["ifname"] for link in json.loads(ns(namespace, "ip", "-j", "link"))}
        assert server_state() == before, tag
        if managed:
            assert not control.exists() and not list(directory.glob("wbd-next-roster-*")), tag
        row["stop"]["resources_restored"] = True
        row["status"] = "PASS"


def main():
    assert os.environ.get("GITHUB_ACTIONS") == "true" and os.environ.get("RUNNER_ENVIRONMENT") == "github-hosted"
    product = os.environ["WBD_PRODUCT_SOURCE"]
    manifest = json.loads((ROOT/"manifest.json").read_text())
    assert manifest["source_sha"] == product and manifest["architecture"] == platform.machine()
    for name in ("wbd-v4-client", "wbd-v4-server", "libwbd_engine.so"):
        assert hashlib.sha256((ROOT/name).read_bytes()).hexdigest() == manifest["sha256"][name], name
    summary = {"status": "INCOMPLETE", "source": product, "harness_source": os.environ["GITHUB_SHA"],
               "run": os.environ["GITHUB_RUN_ID"], "architecture": platform.machine(),
               "sha256": manifest["sha256"], "cases": []}
    try:
        with tempfile.TemporaryDirectory() as temp:
            directory = Path(temp)
            password = keys(directory)
            for entry in ("cli", "managed"):
                for selection in ("default", "explicit4", "explicit6"):
                    row = {}
                    summary["cases"].append(row)
                    case(directory, password, entry, selection, row)
        summary["status"] = "PASS"
    except Exception as exc:
        summary["error"] = str(exc)[-900:]
        raise
    finally:
        save(O/"result.json", summary)
        print("NATIVE_OUTER_LISTEN_LINUX " + json.dumps(summary), flush=True)


if __name__ == "__main__":
    main()
