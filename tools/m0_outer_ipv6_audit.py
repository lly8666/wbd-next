#!/usr/bin/env python3
"""H3048 test-only literal IPv6 egress witness; never tests a public destination."""
from contextlib import ExitStack, contextmanager
import hashlib
import json
import os
from pathlib import Path
import re
import selectors
import signal
import socket
import subprocess
import sys
import time

SOURCE = "0553189ddd90cdbaa3247df671a9f75bf8879e06"
REF = "refs/heads/experiment/m0-win-ipv6-audit-0553189d"
HOST, ORIGIN = "fd42:b0d:81::1", "fd42:b0d:82::3" # not the protected outer SERVER6
PHASES = ("before", "active", "after")
PORTS = {(p, "udp"): 46061 + i for i, p in enumerate(PHASES)}
PORTS.update({(p, "tcp"): 46071 + i for i, p in enumerate(PHASES)})


def scope():
    return (os.environ.get("WBD_OUTER_IPV6_AUDIT") == "1" and
            os.environ.get("GITHUB_ACTIONS") == "true" and os.environ.get("GITHUB_REF") == REF and
            all(os.environ.get(k) == SOURCE for k in
                ("WIN_PRODUCT_SOURCE", "LINUX_BINARY_SRC", "WBD_WL_BINARY_SOURCE")))


def payload(token, phase, proto):
    assert re.fullmatch(r"[0-9a-f]{32}", token)
    return hashlib.sha256(f"H3048:{token}:{phase}:{proto}".encode()).digest()


def write_json(path, value):
    path.write_text(json.dumps(value, indent=2) + "\n", encoding="utf-8")


def read_exact(sock, n):
    data = bytearray()
    while len(data) < n:
        chunk = sock.recv(n - len(data))
        if not chunk:
            break
        data.extend(chunk)
    return bytes(data)


def serve(out, token):
    # Only the existing private WSL namespace owns these six sockets.
    received = {}
    with ExitStack() as owned:
        events = owned.enter_context(selectors.DefaultSelector())
        events.register(sys.stdin.buffer, selectors.EVENT_READ, None)
        for (phase, proto), port in PORTS.items():
            sock = owned.enter_context(socket.socket(socket.AF_INET6,
                socket.SOCK_DGRAM if proto == "udp" else socket.SOCK_STREAM))
            sock.setsockopt(socket.IPPROTO_IPV6, socket.IPV6_V6ONLY, 1)
            sock.bind((ORIGIN, port))
            if proto == "tcp":
                sock.listen(2)
            events.register(sock, selectors.EVENT_READ, (phase, proto))
        write_json(out / "ipv6-audit-origin-ready.json", {"origin": ORIGIN, "ports": sorted(PORTS.values())})
        while True:
            for key, _ in events.select(timeout=30):
                if key.data is None:
                    sys.stdin.buffer.read(1)
                    write_json(out / "ipv6-audit-origin.json", received)
                    return
                phase, proto = key.data
                want = payload(token, phase, proto)
                if proto == "udp":
                    got, peer = key.fileobj.recvfrom(512)
                    if got != want or peer[0] != HOST:
                        continue
                    key.fileobj.sendto(got, peer)
                else:
                    conn, peer = key.fileobj.accept()
                    with conn:
                        conn.settimeout(1.5)
                        if peer[0] != HOST:
                            continue
                        try:
                            got = read_exact(conn, len(want) + 1)
                            if got != want:
                                continue
                            conn.sendall(got)
                            conn.shutdown(socket.SHUT_WR)
                        except OSError:
                            continue
                received[f"{phase}.{proto}"] = {"source6": peer[0], "client_port": peer[1],
                    "origin6": ORIGIN, "server_port": PORTS[phase, proto], "sha256": hashlib.sha256(got).hexdigest()}


def ready(p, predicate, label, seconds=10):
    until = time.monotonic() + seconds
    while time.monotonic() < until:
        if p.poll() is not None:
            raise RuntimeError(f"{label} exited before ready ({p.returncode})")
        if predicate():
            return
        time.sleep(.05)
    raise TimeoutError(label)


def tcp_initial_syn(line):
    # tcpdump prints ECN-capable SYNs as e.g. [SEW]. A SYN-ACK
    # includes "." (ACK) and must not be accepted as the initiating SYN.
    flags = re.search(r"\bFlags \[([^\]]+)\]", line)
    if flags is None:
        return False
    value = flags.group(1)
    return "S" in value and "." not in value and "A" not in value


@contextmanager
def guest_witness(out, namespace, device, token):
    # Headers only, exact addresses/ports. The origin independently verifies
    # the payload nonce; packet payloads and tcpdump raw logs are not shared.
    filter_ = (f"ip6 and src host {HOST} and dst host {ORIGIN} and "
               "((udp and dst portrange 46061-46063) or (tcp and dst portrange 46071-46073))")
    trace, err = (out / "ipv6-audit-physical.tmp"), (out / "ipv6-audit-capture.tmp")
    with trace.open("w") as headers, err.open("w") as stderr, (out / "ipv6-audit-origin.tmp").open("w") as server:
        # 160 bytes cover Ethernet/VLAN + IPv6 + the legal full TCP SYN
        # header with options; an earlier 96 cut could yield "[|tcp]".
        # No payload print/dump flags are enabled and the raw log is private.
        cap = subprocess.Popen(["tcpdump", "-n", "-p", "-Q", "in", "-i", device, "-s", "160",
                               "-tt", "-l", filter_], stdout=headers, stderr=stderr)
        origin = None
        try:
            ready(cap, lambda: "listening on " in err.read_text(), "H3048 private physical capture")
            origin = subprocess.Popen(["ip", "netns", "exec", namespace, sys.executable,
                    str(Path(__file__).resolve()), "serve", str(out), token],
                    stdin=subprocess.PIPE, stdout=server, stderr=subprocess.STDOUT)
            ready(origin, lambda: (out / "ipv6-audit-origin-ready.json").is_file(), "H3048 owned echo origin")
            yield
        finally:
            err_stop = False
            if origin is not None:
                origin.stdin.close()
                try:
                    err_stop = origin.wait(timeout=5) != 0
                except subprocess.TimeoutExpired:
                    origin.kill()
                    origin.wait(timeout=3)
                    err_stop = True
            if cap.poll() is None:
                cap.send_signal(signal.SIGINT)
            try:
                err_stop |= cap.wait(timeout=5) != 0
            except subprocess.TimeoutExpired:
                cap.kill()
                cap.wait(timeout=3)
                err_stop = True
            if err_stop:
                raise RuntimeError("H3048 capture/origin failed owned Stop")
    capture_text = err.read_text()
    assert re.search(r"\b0 packets dropped by kernel\b", capture_text), "H3048 capture dropped packets"
    counts = {f"{phase}.{proto}": 0 for phase, proto in PORTS}
    udp_sources = {}
    tcp_syn_sources = {}
    target = re.compile(fr"{re.escape(HOST)}\.(\d+) > {re.escape(ORIGIN)}\.(\d+):")
    for line in trace.read_text().splitlines():
        match = target.search(line)
        if match is None:
            continue
        source, dest = map(int, match.groups())
        for (phase, proto), port in PORTS.items():
            if dest != port:
                continue
            key = f"{phase}.{proto}"
            counts[key] += 1
            if proto == "udp":
                udp_sources.setdefault(key, set()).add(source)
            if proto == "tcp" and tcp_initial_syn(line):
                tcp_syn_sources.setdefault(key, set()).add(source)
    write_json(out / "ipv6-audit-physical.json", {"interface": device, "counts": counts, "kernel_drops": 0,
               "udp_sources": {k: sorted(v) for k, v in udp_sources.items()},
               "tcp_syn_sources": {k: sorted(v) for k, v in tcp_syn_sources.items()}})


def route_snapshot():
    cmd = r"""
$ErrorActionPreference='Stop'
$origin='ORIGIN6'
$physical=[int]$env:WBD_OUTER_AUDIT_IFINDEX
$route=@(Find-NetRoute -RemoteIPAddress $origin | Where-Object {$_.PSObject.Properties['DestinationPrefix']})
if($route.Count -ne 1){throw 'H3048 IPv6 route selection not unambiguous'}
$leases=@(Get-NetIPAddress -AddressFamily IPv4 -IPAddress '10.66.0.2' -ErrorAction SilentlyContinue |
          Where-Object {$_.InterfaceAlias -eq 'WBDWLMAIN'} | ForEach-Object {[int]$_.InterfaceIndex})
[pscustomobject]@{selected_ipv6_ifindex=[int]$route[0].InterfaceIndex;
selected_ipv6_prefix=[string]$route[0].DestinationPrefix;selected_ipv6_next_hop=[string]$route[0].NextHop;
physical_ifindex=$physical;wintun_ipv4_ifindexes=$leases} | ConvertTo-Json -Compress
""".replace("ORIGIN6", ORIGIN)
    cp = subprocess.run(["powershell.exe", "-NoProfile", "-NonInteractive", "-Command", cmd],
                        capture_output=True, text=True, timeout=15, check=True)
    return json.loads(cp.stdout.strip().splitlines()[-1])


def probe(phase, out):
    assert os.name == "nt" and scope() and phase in PHASES
    token = os.environ["WBD_OUTER_IPV6_AUDIT_TOKEN"]
    route = route_snapshot()
    assert bool(route["wintun_ipv4_ifindexes"]) == (phase == "active"), route
    assert len(route["wintun_ipv4_ifindexes"]) <= 1
    client = {}
    for proto in ("udp", "tcp"):
        want = payload(token, phase, proto)
        port = PORTS[phase, proto]
        got = b""
        entry = {"destination6": ORIGIN, "server_port": port,
                 "sent": False, "received": False, "attempted": True}
        with socket.socket(socket.AF_INET6, socket.SOCK_DGRAM if proto == "udp" else socket.SOCK_STREAM) as sock:
            # No explicit local bind, IP_UNICAST_IF, proxy, DNS, shell/root or product handle.
            sock.settimeout(1.5)
            try:
                sock.connect((ORIGIN, port, 0, 0))
                entry["source6"], entry["client_port"] = sock.getsockname()[:2]
                if proto == "udp":
                    assert sock.send(want) == len(want)
                    entry["sent"] = True
                    got = sock.recv(len(want) + 1)
                else:
                    sock.sendall(want)
                    entry["sent"] = True
                    sock.shutdown(socket.SHUT_WR)
                    got = read_exact(sock, len(want) + 1)
            except OSError as exc:
                entry["network_error"] = type(exc).__name__
                entry["errno"] = exc.errno
        if got:
            assert got == want, "H3048 wrong nonce/peer"
            entry["received"] = True
            entry["sha256"] = hashlib.sha256(got).hexdigest()
        client[proto] = entry
    write_json(out / f"ipv6-audit-{phase}.json", {"phase": phase, "route": route, "client": client})


def evaluate(out, v4_report):
    origin = json.loads((out / "ipv6-audit-origin.json").read_text())
    physical = json.loads((out / "ipv6-audit-physical.json").read_text())
    assert physical["interface"] == "eth0" and physical["kernel_drops"] == 0
    phases = {p: json.loads((out / f"ipv6-audit-{p}.json").read_text()) for p in PHASES}
    assert v4_report["stop"] == "PASS_BOTH_OWNED"
    assert v4_report["outer_app"]["client"]["tcp"]["eof"] and v4_report["outer_app"]["server"]["tcp"]["eof"]
    for proto in ("udp", "tcp"):
        v4_client, v4_server = (v4_report["outer_app"][k][proto] for k in ("client", "server"))
        assert v4_client["tx"] == v4_server["rx"] and v4_client["rx"] == v4_server["tx"]
    for phase in PHASES:
        r = phases[phase]["route"]
        assert r["physical_ifindex"] == phases["before"]["route"]["physical_ifindex"] and r["physical_ifindex"] > 0
        assert bool(r["wintun_ipv4_ifindexes"]) == (phase == "active")
        if phase != "active":
            assert r["selected_ipv6_ifindex"] == r["physical_ifindex"] and r["selected_ipv6_prefix"] == ORIGIN + "/128"
        for proto in ("udp", "tcp"):
            c = phases[phase]["client"][proto]
            key = f"{phase}.{proto}"
            assert c["attempted"]
            if phase != "active":
                assert c["received"], f"H3048 missing {key} reachability control"
            if c["received"] or key in origin:
                assert c["sent"] and c["source6"] == HOST
                want = hashlib.sha256(payload(os.environ["WBD_OUTER_IPV6_AUDIT_TOKEN"], phase, proto)).hexdigest()
                assert origin[key]["sha256"] == want and origin[key]["client_port"] == c["client_port"]
                if c["received"]:
                    assert c["sha256"] == want
                ports = physical["udp_sources" if proto == "udp" else "tcp_syn_sources"].get(key, [])
                assert c["client_port"] in ports, (
                    f"H3048 missing initiating physical {key}: captured={physical['counts'][key]} "
                    f"observed_source_ports={len(ports)}")
                assert r["selected_ipv6_ifindex"] == r["physical_ifindex"] and physical["counts"][key] > 0
    active_routes = phases["active"]["route"]
    if any(f"active.{p}" in origin for p in ("udp", "tcp")):
        status = "OBSERVED_PLAINTEXT_PHYSICAL_IPV6"
    elif any(physical["counts"][f"active.{p}"] > 0 for p in ("udp", "tcp")):
        status = "OBSERVED_PHYSICAL_IPV6_EGRESS_WITHOUT_ECHO"
    else:
        status = "NO_APP_IPV6_EGRESS_OBSERVED_FOR_TEST_DESTINATION"
    write_json(out / "h3048-ipv6-audit.json", {"source_sha": SOURCE, "harness_sha": os.environ["GITHUB_SHA"],
        "status": status, "policy": "all", "mode": "normal", "outer_family": 6,
        "scoped_to": "ordinary unbound IPv6 literal TCP/UDP, private WSL-routed destination",
        "not_tested": ["Windows DNS Client default choice", "public networks", "physical devices", "other modes"],
        "windows": phases, "wsl_origin": origin, "wsl_physical": physical,
        "owned_stop": v4_report["stop"], "inner_ipv4_tcp_udp": v4_report["outer_app"],
        "active_selected_physical": active_routes["selected_ipv6_ifindex"] == active_routes["physical_ifindex"]})
    print("H3048_SCOPED_IPV6_RESULT " + status, flush=True)


if __name__ == "__main__":
    if len(sys.argv) != 4 or sys.argv[1] != "serve":
        raise SystemExit("expected only the runner-owned WSL serve command")
    serve(Path(sys.argv[2]), sys.argv[3])
