"""Original default Linux dual-family CLI, simultaneous real IPv4 applications.

Only run in a hosted Actions runner. Two independently routed cold carriers
share one listening process, one server TUN and one protected lease pool.
"""
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack, contextmanager
import hashlib
from ipaddress import ip_address, ip_network
import json
import os
from pathlib import Path
import platform
import re
import secrets
import subprocess
import sys
import tempfile
import time

from m0_dual_tcp_lane_smoke import ROOT, ns, run, spawn, stop, until
from m0_outer_business import exchange
from m0_outer_linux import namespace
from m0_outer_stress import SECONDS, WINDOW_TIMEOUT, impairment, ready, summarize
from m0_outer_wire import capture, inner_mtu
import m0_outer_stress as stress_tool

SERVER, ROUTER, ORIGIN = "wbd-dual-server", "wbd-dual-router", "wbd-dual-origin"
CLIENT = {4: "wbd-dual-v4", 6: "wbd-dual-v6"}
SOURCE = {4: "10.248.81.2", 6: "fd42:b0d:81::2"}
DEST = {4: "10.248.82.2", 6: "fd42:b0d:82::2"}
EDGE = {4: "r4", 6: "r6"}
GW_CLIENT = {4: "10.248.81.1", 6: "fd42:b0d:81::1"}
GW_SERVER = {4: "10.248.82.1", 6: "fd42:b0d:82::1"}
APP = {4: "198.18.77.2", 6: "198.18.77.3"}
APP_GATEWAY = "198.18.77.1"
TUN_ADDRESS, POOL = "10.66.0.1", "10.66.0.128/25"
IFACE, PORT, COLD_PORT = "wan0", "443", "44100"
SNI = "wbd-dual-native.example.test"
DEV_SERVER, DEV_CLIENT = "wbds0", "wbdc0"
FAMILIES = (4, 6)


def save(path, obj):
    path.write_text(json.dumps(obj, indent=2) + "\n")


def address(n, dev, family, ip):
    if family == 6:
        ns(n, "sysctl", "-qw", f"net.ipv6.conf.{dev}.disable_ipv6=0")
    ns(n, "ip", f"-{family}", "addr", "add", f"{ip}/{24 if family == 4 else 64}", "dev", dev,
       *(["nodad"] if family == 6 else []))


def veth(left, right):
    a, da = left
    b, db = right
    ns(a, "ip", "link", "add", da, "type", "veth", "peer", "name", db, "netns", b)
    for n, dev in (left, right):
        ns(n, "ip", "link", "set", dev, "mtu", "1500", "up")
        ns(n, "ethtool", "-K", dev, "gro", "off", "gso", "off", "tso", "off")


@contextmanager
def topology():
    spaces = (ROUTER, SERVER, ORIGIN, CLIENT[4], CLIENT[6])
    existing = {line.split()[0] for line in run("ip", "netns", "list").splitlines() if line}
    assert not existing.intersection(spaces), "refuse to reuse a namespace"
    with ExitStack() as cleanup:
        for n in spaces:
            run("ip", "netns", "add", n)
            cleanup.callback(run, "ip", "netns", "del", n)
            ns(n, "ip", "link", "set", "lo", "up")
        ns(ROUTER, "sysctl", "-qw", "net.ipv4.ip_forward=1", "net.ipv6.conf.all.forwarding=1")
        ns(SERVER, "sysctl", "-qw", "net.ipv4.ip_forward=1")
        for n in (*CLIENT.values(), SERVER, ORIGIN):
            for param in ("rmem_max", "wmem_max"):
                ns(n, "sysctl", "-qw", f"net.core.{param}=16777216")
        veth((SERVER, IFACE), (ROUTER, "rs"))
        veth((SERVER, "exit0"), (ORIGIN, "app0"))
        address(SERVER, "exit0", 4, APP_GATEWAY)
        for app in APP.values():
            address(ORIGIN, "app0", 4, app)
        ns(ORIGIN, "ip", "-4", "route", "add", "10.66.0.0/24", "via", APP_GATEWAY)
        # Private origin only. The real product owns its distinct wan0 rule;
        # we neither duplicate it nor claim a non-CI NAT configuration.
        ns(SERVER, "iptables", "-t", "nat", "-A", "POSTROUTING", "-o", "exit0", "-s", "10.66.0.0/24",
           "-d", "198.18.77.0/24", "-m", "comment", "--comment", "wbd-dual-fixture-origin", "-j", "MASQUERADE")
        for f in FAMILIES:
            c = CLIENT[f]
            veth((c, IFACE), (ROUTER, EDGE[f]))
            if f == 4:
                ns(c, "sysctl", "-qw", f"net.ipv6.conf.{IFACE}.disable_ipv6=1")
                ns(ROUTER, "sysctl", "-qw", f"net.ipv6.conf.{EDGE[f]}.disable_ipv6=1")
            for n, dev, ip in ((c, IFACE, SOURCE[f]), (ROUTER, EDGE[f], GW_CLIENT[f]),
                               (SERVER, IFACE, DEST[f]), (ROUTER, "rs", GW_SERVER[f])):
                address(n, dev, f, ip)
            size = "/32" if f == 4 else "/128"
            ns(c, "ip", f"-{f}", "route", "add", DEST[f]+size, "via", GW_CLIENT[f], "dev", IFACE)
            ns(SERVER, "ip", f"-{f}", "route", "add", SOURCE[f]+size, "via", GW_SERVER[f], "dev", IFACE)
            table = "iptables" if f == 4 else "ip6tables"
            # The original CLI client still owns its host-policy boundary.
            # The default server must install/remove its own exact rules.
            ns(c, table, "-A", "OUTPUT", "-o", IFACE, "-s", SOURCE[f], "-d", DEST[f], "-p", "tcp",
               "--dport", PORT, "--tcp-flags", "RST", "RST", "-j", "DROP")
            ns(c, "ping", f"-{f}", "-c", "1", "-W", "3", DEST[f])
        links = {str(f): {
            "client_route": json.loads(ns(CLIENT[f], "ip", "-j", f"-{f}", "route", "get", DEST[f])),
            "server_route": json.loads(ns(SERVER, "ip", "-j", f"-{f}", "route", "get", SOURCE[f])),
        } for f in FAMILIES}
        yield links


def secrets_for(directory):
    def put(name, value):
        f = directory / name
        f.write_text(value + "\n")
        f.chmod(0o600)
    users = {f"bench{f}": secrets.token_hex(16) for f in FAMILIES}
    put("users.json", json.dumps(users))
    put("route-key.hex", secrets.token_hex(32))
    for who, secret in users.items():
        put(who, secret)
    run("openssl", "req", "-x509", "-newkey", "rsa:2048", "-sha256", "-days", "1", "-nodes",
        "-keyout", directory/"key.pem", "-out", directory/"cert.pem",
        "-subj", "/CN="+SNI, "-addext", "subjectAltName=DNS:"+SNI)
    (directory/"key.pem").chmod(0o600)


def tunnel(n, dev):
    link, = json.loads(ns(n, "ip", "-j", "addr", "show", "dev", dev))
    addr, = [a for a in link["addr_info"] if a["family"] == "inet"]
    return {"name": dev, "ip": addr["local"], "prefix": addr["prefixlen"], "mtu": link["mtu"]}


def server_rst(process, installed):
    tag = f"wbd-next-auto-{process.pid}"
    rows = {}
    for f in FAMILIES:
        table, cidr = ("iptables", "/32") if f == 4 else ("ip6tables", "/128")
        output = ns(SERVER, table, "-S", "OUTPUT").splitlines()
        owned = [line for line in output if tag in line]
        if installed:
            line, = owned
            assert all(token in line for token in ("-o "+IFACE, "-s "+DEST[f]+cidr,
                       "-p tcp", "--sport "+PORT, "--tcp-flags RST RST", "-j DROP")), line
            # No fixture rule hides a kernel-domain mismatch.
            assert all("RST" not in r or r == line for r in output), output
            rows[f] = line
        else:
            assert not owned, owned
            rows[f] = "REMOVED"
    return rows


def stop_receipt(role, process):
    stop(process)
    txt = process.fixture_log.read_text(errors="replace")
    begins = re.findall(r"WBD_DUAL_RUST_TCP_OWNER_START generation=(\d+)", txt)
    ends = re.findall(r"WBD_DUAL_RUST_TCP_OWNER_STOP generation=(\d+)", txt)
    assert process.returncode == 0 and begins and sorted(begins) == sorted(ends), (role, begins, ends)
    reader = re.findall(r"V4_PUBLIC_SHARED_TUN_STOP generation=(\d+)[^\n]*reader_joined=1", txt)
    assert len(reader) == 1, (role, reader)
    if role == "server":
        assert "V4_PUBLIC_MIXED_NORMAL_STOP_DRAINED reason=server-close remaining_flows=0" in txt
        assert txt.count("V4_PUBLIC_SERVER_MASQUERADE_STOP_DRAINED owned_rule_deleted=1") == 1
    else:
        assert len(begins) == 1, (role, begins)
    afxdp = re.findall(r"WBD_M0_ARCH_L4_STOP published=(\d+) completed=(\d+) full=\d+ kicks=\d+ pending=(\d+)", txt)
    if "WBD_M0_ARCH_L4 active=1" in txt:
        assert afxdp and any(int(p) for p, _, _ in afxdp) and all(p == c and d == "0" for p, c, d in afxdp), (role, afxdp)
    return {"exit": process.returncode, "owners": begins, "reader_joined": reader[0], "afxdp": afxdp}


def sustained(out, scenario, mode, leases):
    """4 actual children and one gate measured on the same hosted kernel."""
    os.environ["WBD_OUTER_STRESS"] = scenario
    directions = {4: "up", 6: "down"}
    gate = out/"dual-pressure-go"
    pending = gate.with_suffix(".pending")
    assert not gate.exists() and not pending.exists()
    script = Path(stress_tool.__file__).resolve()
    actors = {}
    row = {"declared_seconds": SECONDS, "status": "INCOMPLETE", "clients": {}}

    def launch(f, role, token):
        n = ORIGIN if role == "server" else CLIENT[f]
        local, remote = (APP[f], leases[f]) if role == "server" else (leases[f], APP[f])
        p = spawn(n, out/f"v{f}"/f"outer-stress-{role}.log", sys.executable, "-u", script, "endpoint",
                  role, directions[f], local, remote, APP_GATEWAY, gate, token)
        actors[f, role] = p
        return p

    def wait_until(proc, max_wait):
        return proc.wait(timeout=max(1, max_wait-time.monotonic()))

    try:
        nonces = {f: secrets.token_hex(16) for f in FAMILIES}
        listeners = [launch(f, "server", nonces[f]) for f in FAMILIES]
        for p in listeners:
            ready(p, p.fixture_log, "OUTER_STRESS_BOUND")
        for f in FAMILIES:
            launch(f, "client", nonces[f])
        for p in actors.values():
            ready(p, p.fixture_log, "OUTER_STRESS_GATED")
        # Only IPv6 is damaged in the optional weak case. IPv4 goes
        # through the distinct unclassified router service class.
        with impairment(out, namespace(ROUTER), "rs", EDGE[6], SOURCE[6], DEST[6]) as shape:
            row["v6_impairment"] = shape
            target = time.time_ns() + 750_000_000
            pending.write_text(str(target))
            pending.replace(gate)
            limit = time.monotonic() + WINDOW_TIMEOUT
            for p in actors.values():
                wait_until(p, limit)
        assert all(p.returncode == 0 for p in actors.values()), {
            str(k): p.returncode for k, p in actors.items()}
        starts = []
        for f in FAMILIES:
            c, s = (json.loads(actors[f, role].fixture_log.read_text().splitlines()[-1])
                    for role in ("client", "server"))
            assert all(p["gate"]["epoch_ns"] == target and abs(p["gate"]["release_skew_ms"]) <= 500 for p in (c, s))
            starts += [e["tcp"]["window_start_unix"] for e in (c, s)]
            report = {"direction": directions[f], "mode": mode, "carrier": f,
                      "profile": scenario if f == 6 else "clean",
                      "gate": {"client": c["gate"], "origin": s["gate"]}}
            if f == 6:
                report["impairment"] = shape
            summarize(report, c, s)
            assert report["status"] in ("MEASURED", "MEASURED_GENERATOR_LIMITED"), report["status"]
            save(out/f"v{f}"/"outer-stress.json", report)
            row["clients"][str(f)] = report
        row["overlap_s"] = SECONDS - (max(starts)-min(starts))
        assert row["overlap_s"] >= SECONDS-1
        row["status"] = "MEASURED"
    except Exception as exc:
        row["error"] = repr(exc)[-1000:]
        if isinstance(exc, subprocess.CalledProcessError) and exc.stdout:
            row["command_output"] = str(exc.stdout)[-1000:]
    finally:
        for p in actors.values():
            if p.poll() is None:
                p.kill()
                p.wait(timeout=5)
        for p in (pending, gate):
            p.unlink(missing_ok=True)
        save(out/"outer-dual-pressure.json", row)
    return row


def session(out, directory, scenario, row):
    mode = "fixed" if scenario == "ge20" else "normal"
    limits = {f: inner_mtu(mode, f) for f in FAMILIES}
    flags = ["--mode", "fec-fixed", "--fec-profile", "6"] if mode == "fixed" else []
    common = ["--raw-interface", IFACE, "--server-name", SNI, "--route-key-hex-file", directory/"route-key.hex"]
    ld = ["env", "LD_LIBRARY_PATH="+str(ROOT)]
    cpu = os.environ.get("WBD_DUAL_EXPECT_CPU", "")
    assert cpu in ("", "split", "single")
    server_cpu = ["taskset", "--cpu-list", str(min(os.sched_getaffinity(0)))] if cpu == "single" else []
    secrets_for(directory)
    with ExitStack() as owners:
        server = spawn(SERVER, out/"server.log", *server_cpu, *ld, ROOT/"wbd-v4-server", *common,
                       "--local-port", PORT, "--tun-name", DEV_SERVER, "--tun-ipv4", TUN_ADDRESS+"/24",
                       "--lease-pool", POOL, "--users-file", directory/"users.json", "--tls-cert",
                       directory/"cert.pem", "--tls-key", directory/"key.pem")
        owners.callback(stop, server)
        until(server, lambda: "V4_PUBLIC_MIXED_MULTI_SERVER_READY role=server port="+PORT in server.fixture_log.read_text())
        bind = {f: f"V4_PUBLIC_SERVER_OUTER_LISTENER_READY family={f} interface={IFACE} local_ip={DEST[f]} port={PORT}" for f in FAMILIES}
        until(server, lambda: all(tag in server.fixture_log.read_text() for tag in bind.values()))
        initial = tunnel(SERVER, DEV_SERVER)
        row["server_rst_before"] = server_rst(server, True)
        original_mask = sorted(os.sched_getaffinity(server.pid)) if cpu else None
        row["default_bind_receipts"] = [l for l in server.fixture_log.read_text().splitlines()
                                        if any(tag in l for tag in bind.values())]
        capture_owners = owners.enter_context(ExitStack())
        clients = {}
        parts = {f: out/f"v{f}" for f in FAMILIES}
        for f in FAMILIES:
            parts[f].mkdir()
            capture_owners.enter_context(capture(parts[f], namespace(ROUTER), EDGE[f], SOURCE[f], DEST[f], 1))
        for f in FAMILIES:
            p = spawn(CLIENT[f], parts[f]/"client.log", *ld, ROOT/"wbd-v4-client", *common, *flags,
                      "--local-ip", SOURCE[f], "--local-port", COLD_PORT, "--peer-ip", DEST[f], "--peer-port", PORT,
                      "--tun-name", DEV_CLIENT, "--username", f"bench{f}", "--password-file", directory/f"bench{f}",
                      "--auto-ip", "--installation-id-file", directory/f"install{f}",
                      "--tls-ca-pem", directory/"cert.pem", "--tls-verify-server")
            clients[f] = p
            owners.callback(stop, p)
        for p in clients.values():
            until(p, lambda p=p: "V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client" in p.fixture_log.read_text())
        prefix = "V4_PUBLIC_MIXED_NORMAL_READY role=server port="+PORT
        live = {f: prefix+f" client_ipv{f}={SOURCE[f]} client_port={COLD_PORT}" for f in FAMILIES}
        until(server, lambda: all(tag in server.fixture_log.read_text() for tag in live.values()))
        receipts = [l for l in server.fixture_log.read_text().splitlines() if any(tag in l for tag in live.values())]
        assert len(receipts) == 2 and any("active_normal=2" in l for l in receipts), receipts
        assert all("protected_TLS=1 Rust_M4=1" in l for l in receipts), receipts
        if mode == "fixed":
            assert server.fixture_log.read_text().count("V4_PUBLIC_PER_CLIENT_NORMAL_FEC_READY mode=fixed profile=6") == 2
        per_family = {f: tunnel(CLIENT[f], DEV_CLIENT) for f in FAMILIES}
        actual = tunnel(SERVER, DEV_SERVER)
        row.update(server_argv_omits_local_and_mode=True, protected_admissions=receipts, clients=per_family,
                   server_tun={"cold": initial, "after_two_admissions": actual},
                   kernel_masquerade_before_stop=ns(SERVER,"iptables","-t","nat","-S","POSTROUTING"))
        assert actual["ip"] == initial["ip"] == TUN_ADDRESS and actual["prefix"] == 24
        # The unmodified default mixed server plans its one OS link at
        # startup from the Normal IPv6 ceiling. Individual Fixed6 sessions
        # may have a narrower authenticated budget without reconfiguring it.
        assert initial["mtu"] == actual["mtu"] == inner_mtu("normal", 6), (initial, actual, limits)
        assert all(limits[6] <= d["mtu"] <= limits[f] and d["prefix"] == 32 for f, d in per_family.items()), per_family
        assert row["kernel_masquerade_before_stop"].count("wbd-v4-") == 1, row["kernel_masquerade_before_stop"]
        leases = {f: d["ip"] for f, d in per_family.items()}
        assert len(set(leases.values())) == 2 and all(ip_address(d) in ip_network(POOL) for d in leases.values()), leases
        for f in FAMILIES:
            ns(CLIENT[f], "ip", "route", "replace", APP[f]+"/32", "dev", DEV_CLIENT)

        def short(f):
            return exchange(parts[f], lambda *a: namespace(ORIGIN,*a),
                            lambda *a: namespace(CLIENT[f],*a), str, leases[f], APP[f], APP_GATEWAY,
                            min(actual["mtu"], per_family[f]["mtu"]))

        with ThreadPoolExecutor(max_workers=2) as pool:
            row["applications"] = dict(zip(FAMILIES, pool.map(short, FAMILIES)))
        assert row["applications"][4]["client"]["tcp"]["tx"] != row["applications"][6]["client"]["tcp"]["tx"]
        capture_owners.close()
        row["wire"] = {f: json.loads((parts[f]/"outer-wire.json").read_text()) for f in FAMILIES}
        if cpu:
            from m0_dual_outer_cpu_audit import verify_live, verify_stopped
            row["cpu_placement"] = verify_live(server, leases.values(), original_mask, cpu)
        if scenario != "smoke":
            row["pressure"] = sustained(out, scenario, mode, leases)
        row["owned_stop"] = {"ipv4": stop_receipt("ipv4", clients[4])}
        # A still-active v6 lease must survive exact retirement of its peer.
        after = out/"v6-after-v4-stop"
        after.mkdir()
        row["survivor"] = exchange(after, lambda *a: namespace(ORIGIN,*a), lambda *a: namespace(CLIENT[6],*a),
                                  str, leases[6], APP[6], APP_GATEWAY, min(actual["mtu"], per_family[6]["mtu"]))
        assert clients[6].poll() is None and server.poll() is None
        row["owned_stop"]["ipv6"] = stop_receipt("ipv6", clients[6])
        row["owned_stop"]["server"] = stop_receipt("server", server)
        row["server_rst_after"] = server_rst(server, False)
        row["default_listener_stop"] = [l for l in server.fixture_log.read_text().splitlines()
                                        if "V4_PUBLIC_SERVER_OUTER_LISTENER_STOP " in l]
        assert len(row["default_listener_stop"]) == 2 and all(
            any(f"family={f} " in l and f"local_ip={DEST[f]} " in l and "result=PASS" in l
                for l in row["default_listener_stop"]) for f in FAMILIES), row["default_listener_stop"]
        if cpu:
            verify_stopped(server, row["cpu_placement"])
        row["kernel_masquerade_after_stop"] = ns(SERVER, "iptables", "-t", "nat", "-S", "POSTROUTING")
        assert "wbd-v4-" not in row["kernel_masquerade_after_stop"]
        assert "wbd-dual-fixture-origin" in row["kernel_masquerade_after_stop"]
        for n, name in ((SERVER, DEV_SERVER), (CLIENT[4], DEV_CLIENT), (CLIENT[6], DEV_CLIENT)):
            assert not any(l["ifname"] == name for l in json.loads(ns(n, "ip", "-j", "link"))), (n, name)
        if scenario != "smoke":
            assert row["pressure"]["status"] == "MEASURED", row["pressure"].get("error")
        row["status"] = "PASS"


def main(scenario):
    assert scenario in ("smoke", "clean", "ge20")
    assert os.environ.get("GITHUB_ACTIONS") == "true" and os.environ.get("RUNNER_ENVIRONMENT") == "github-hosted"
    product = os.environ.get("WBD_PRODUCT_SOURCE", os.environ["GITHUB_SHA"])
    manifest = json.loads((ROOT/"manifest.json").read_text())
    assert manifest["source_sha"] == product and manifest["architecture"] == platform.machine(), manifest
    for name in ("wbd-v4-client", "wbd-v4-server", "libwbd_engine.so"):
        assert hashlib.sha256((ROOT/name).read_bytes()).hexdigest() == manifest["sha256"][name], name
    out = Path(os.environ.get("WBD_DUAL_NATIVE_OUT", "outer-result")).resolve()
    out.mkdir(parents=True, exist_ok=True)
    row = {"source": product, "harness": os.environ["GITHUB_SHA"], "run": os.environ["GITHUB_RUN_ID"],
           "architecture": platform.machine(), "scenario": scenario, "status": "INCOMPLETE",
           "same_runner_only": True, "product_sha256": manifest["sha256"]}
    try:
        with topology() as routes, tempfile.TemporaryDirectory() as secret_root:
            row["underlay"] = routes
            session(out, Path(secret_root), scenario, row)
    except Exception as exc:
        row["status"] = "FAIL"
        row["error"] = repr(exc)[-1000:]
        if isinstance(exc, subprocess.CalledProcessError) and exc.stdout:
            row["command_output"] = str(exc.stdout)[-1000:]
        raise
    finally:
        save(out/"dual-result.json", row)
        print("NATIVE_DUAL_OUTER " + json.dumps({k: v for k, v in row.items() if k != "pressure"}), flush=True)


if __name__ == "__main__":
    main(sys.argv[1])
