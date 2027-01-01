#!/usr/bin/env python3
"""One real Linux server, two authenticated Linux clients, a private test LAN."""
import http.client
import http.server
import ipaddress
import json
import os
from pathlib import Path
import re
import secrets
import socket
import subprocess
import sys
import tempfile
import threading
import time

SITE = "peer-fixture.example.test"
TCP, UDP = 18080, 18081
GW, FIXED = "10.67.0.1", "10.67.0.42"
SCRIPT = Path(__file__).resolve()
READY = "V4_ORIGINAL_GO_CLIENT_NATIVE_READY"
LEASE = re.compile(r"V4_PUBLIC_LEASE_APPLIED role=client .*?os_readback=(10\.(?:66|67)\.[0-9]+\.[0-9]+)/32")
SIGNALS = ("READY", "LEASE_APPLIED", "RESET_NO_FLOW", "STOP", "SYNACK", "TLS_RESULT",
           "V4_PUBLIC_RECORD_CIPHER", "V4_PUBLIC_FEC2_READBACK", "V4_PUBLIC_NATIVE_STOP_DRAINED")


def endpoint(address, name):
    class Handler(http.server.BaseHTTPRequestHandler):
        def do_GET(self):
            if self.path != "/peer":
                self.send_error(404)
                return
            body = ("peer-fixture:" + name).encode()
            print(f"HTTP_DELIVERED {name} src={self.client_address[0]}", flush=True)
            self.send_response(200)
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

        def log_message(self, *args):
            pass

    def echo(udp):
        while True:
            data, peer = udp.recvfrom(256)
            if data.startswith(b"fixture:"):
                print(f"UDP_DELIVERED {name} src={peer[0]}", flush=True)
                udp.sendto(b"echo:" + data, peer)

    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as udp, \
            http.server.ThreadingHTTPServer((address, TCP), Handler) as server:
        udp.bind((address, UDP))
        threading.Thread(target=echo, args=(udp,), daemon=True).start()
        print("READY_APP", flush=True)
        server.serve_forever()


def app_probe(src, dst, name):
    results = {}
    connection = http.client.HTTPConnection(dst, TCP, timeout=3, source_address=(src, 0))
    try:
        connection.request("GET", "/peer")
        response = connection.getresponse()
        results["http"] = ("PASS" if response.status == 200 and
                           response.read() == ("peer-fixture:" + name).encode() else "BAD_RESPONSE")
    except OSError as e:
        results["http"] = type(e).__name__
    finally:
        connection.close()
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as udp:
        udp.bind((src, 0))
        udp.settimeout(2)
        token = b"fixture:" + secrets.token_hex(10).encode()
        try:
            udp.sendto(token, (dst, UDP))
            received, peer = udp.recvfrom(256)
            results["udp"] = "PASS" if (received, peer) == (b"echo:" + token, (dst, UDP)) else "BAD_RESPONSE"
        except OSError as e:
            results["udp"] = type(e).__name__
    p = subprocess.run(["ping", "-4", "-n", "-I", src, "-c", "2", "-W", "1", dst],
                       capture_output=True, text=True, timeout=5)
    results["icmp"] = "PASS" if p.returncode == 0 else "NO_REPLY"
    return results


def runner(bin_dir, evidence, sha):
    evidence.mkdir(parents=True, exist_ok=True)
    case_mode = os.environ.get("H3411_MODE", "normal")
    case_cipher = os.environ.get("H3411_CIPHER", "")
    if case_mode not in ("normal", "fec-fixed", "fec-auto"):
        raise SystemExit("H3411_MODE must be normal, fec-fixed or fec-auto")
    if case_cipher not in ("", "chacha20-poly1305", "aes-128-gcm", "aes-256-gcm", "xor-obfs"):
        raise SystemExit("H3411_CIPHER unsupported")
    result = {"product_source": sha, "tests": {}, "phase": "setup", "peer_tcp_opt_in_flags_used": False,
              "h3411_mode": case_mode, "h3411_cipher": case_cipher or None}
    tag = secrets.token_hex(3)
    space = {name: "wp-" + name + "-" + tag for name in ("hub", "s", "a", "b")}
    tun = {"s": "wpeer0", "a": "wpeer1", "b": "wpeer2"}
    under = {"s": "10.25.0.1", "a": "10.25.0.2", "b": "10.25.0.3"}
    ports = {"s": 443, "a": 41031, "b": 42031}
    created, root_links, processes, captures = [], [], {}, {}
    work = tempfile.TemporaryDirectory(prefix="wbd-peer-")
    tmp = Path(work.name)
    env = dict(os.environ, LD_LIBRARY_PATH=str(bin_dir))

    def call(*command, at=None, timeout=8, check=True):
        prefix = ["ip", "netns", "exec", space[at]] if at else []
        return subprocess.run(prefix + [str(p) for p in command], check=check,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
                              env=env, timeout=timeout)

    def start(key, at, *command):
        path = tmp / (key + ".log")
        with path.open("w") as log:
            processes[key] = subprocess.Popen(
                ["ip", "netns", "exec", space[at]] + [str(p) for p in command],
                stdout=log, stderr=subprocess.STDOUT, env=env, start_new_session=True)

    def logged(key):
        return (tmp / (key + ".log")).read_text(errors="replace")

    def wait_for(key, predicate, seconds=30):
        deadline = time.monotonic() + seconds
        while time.monotonic() < deadline:
            if predicate(logged(key)):
                return
            if processes[key].poll() is not None:
                raise RuntimeError(f"{key} exited before expected readiness, rc={processes[key].returncode}")
            time.sleep(0.12)
        raise RuntimeError(f"{key} readiness timed out")

    def stop(key):
        process = processes[key]
        if process.poll() is None:
            process.terminate()
        try:
            return process.wait(timeout=8)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()
            return "FORCED_STOP"

    def write_private(path, data):
        path.write_text(data, encoding="utf-8")
        path.chmod(0o600)

    try:
        for name, namespace in space.items():
            call("ip", "netns", "add", namespace)
            created.append(name)
            call("ip", "link", "set", "lo", "up", at=name)
        call("ip", "link", "add", "br-lab", "type", "bridge", at="hub")
        call("ip", "link", "set", "br-lab", "up", at="hub")
        for name, ip in under.items():
            link, peer = "h" + name + tag, "p" + name + tag
            call("ip", "link", "add", link, "type", "veth", "peer", "name", peer)
            root_links.append(link)
            call("ip", "link", "set", link, "netns", space["hub"])
            root_links.remove(link)
            root_links.append(peer)
            call("ip", "link", "set", peer, "netns", space[name])
            root_links.remove(peer)
            call("ip", "link", "set", link, "master", "br-lab", at="hub")
            call("ip", "link", "set", link, "up", at="hub")
            call("ip", "link", "set", peer, "name", "uplink", at=name)
            call("ip", "-4", "addr", "add", ip + "/24", "dev", "uplink", at=name)
            call("ip", "link", "set", "uplink", "up", at=name)
            # Keep the historical custom endpoint fixture confined to its
            # own underlay socket. Inner TUN rules and input policies are untouched.
            call("iptables", "-A", "OUTPUT", "-o", "uplink", "-s", ip, "-p", "tcp",
                 "--sport", ports[name], "--tcp-flags", "RST", "RST", "-j", "DROP", at=name)
            if call("ip", "-4", "route", "show", "default", at=name).stdout.strip():
                raise RuntimeError("fixture must not have an outside default route")
        call("sysctl", "-qw", "net.ipv4.ip_forward=1", at="s")
        result["server_forwarding"] = call("sysctl", "-n", "net.ipv4.ip_forward", at="s").stdout.strip()
        credentials = {user: secrets.token_hex(16) for user in ("alice", "bob")}
        write_private(tmp / "users.json", json.dumps(credentials))
        for user, value in credentials.items():
            write_private(tmp / (user + ".pw"), value)
        call("openssl", "req", "-x509", "-newkey", "rsa:2048", "-sha256", "-days", "1",
             "-nodes", "-keyout", tmp / "tls.key", "-out", tmp / "tls.crt",
             "-subj", "/CN=" + SITE, "-addext", "subjectAltName=DNS:" + SITE)
        (tmp / "tls.key").chmod(0o600)
        server, client, route_key = bin_dir / "wbd-v4-server", bin_dir / "wbd-v4-client", tmp / "route.hex"
        call(server, "--init-route-key-file", route_key, at="s")
        result["phase"] = "both_sessions_ready"
        start("server", "s", server, "--raw-interface", "uplink", "--local-ip", under["s"],
              "--local-port", ports["s"], "--tun-name", tun["s"], "--tun-ipv4", GW + "/15",
              "--lease-pool", "10.66.0.0/16", "--users-file", tmp / "users.json",
              "--server-name", SITE, "--route-key-hex-file", route_key,
              "--tls-cert", tmp / "tls.crt", "--tls-key", tmp / "tls.key",
              "--mode", case_mode, "--full-cone=false",
              *(["--fec-profile", "1"] if case_mode == "fec-fixed" else []))
        wait_for("server", lambda t: "V4_PUBLIC_MULTI_SERVER_READY role=server" in t)
        addresses = {"s": GW}
        for name, user in (("a", "alice"), ("b", "bob")):
            start(name, name, client, "--raw-interface", "uplink", "--local-ip", under[name],
                  "--local-port", ports[name], "--peer-ip", under["s"], "--peer-port", ports["s"],
                  "--tun-name", tun[name], "--server-name", SITE, "--route-key-hex-file", route_key,
                  "--tls-ca-pem", tmp / "tls.crt", "--tls-verify-server",
                  "--username", user, "--password-file", tmp / (user + ".pw"),
                  "--mode", case_mode, "--auto-ip", "--installation-id-file", tmp / (name + ".install"),
                  *(["--fec-profile", "1"] if case_mode == "fec-fixed" else []),
                  *(["--record-cipher", case_cipher] if case_cipher else []),
                  *(["--request-lease4", FIXED] if name == "b" else []))
            wait_for(name, lambda t: READY in t and bool(LEASE.search(t)))
            addresses[name] = LEASE.search(logged(name)).group(1)
            os_rows = json.loads(call("ip", "-j", "-4", "addr", "show", "dev", tun[name], at=name).stdout)
            if not any(x["local"] == addresses[name] and x["prefixlen"] == 32
                       for x in os_rows[0]["addr_info"]):
                raise RuntimeError(f"{name} lease missing from kernel TUN")
        wait_for("server", lambda t: bool(re.search(
            r"V4_PUBLIC_MULTI_SESSION_READY role=server .*active_detached_flows=2\b", t)))
        if ipaddress.ip_address(addresses["a"]) not in ipaddress.ip_network("10.66.0.0/16") \
                or addresses["b"] != FIXED or any(processes[p].poll() is not None for p in ("a", "b", "server")):
            raise RuntimeError("two simultaneously ready sessions with the expected leases required")
        result.update(leases=addresses, phase="peer_traffic", tls_server_verified=True)
        print("BOTH_READY " + json.dumps(addresses), flush=True)

        # Only these explicitly authorized inner peers are routed through
        # each client TUN by the lab. External or physical routes are unchanged.
        for name, other in (("a", "b"), ("b", "a")):
            for target in (addresses[other], GW):
                call("ip", "-4", "route", "replace", target + "/32", "dev", tun[name], at=name)
        result["a_peer_route"] = call("ip", "-4", "-o", "route", "get", addresses["b"], at="a").stdout.strip()
        result["b_peer_route"] = call("ip", "-4", "-o", "route", "get", addresses["a"], at="b").stdout.strip()
        result["server_a_to_b_route"] = call("ip", "-4", "-o", "route", "get", addresses["b"], "from",
                                              addresses["a"], "iif", tun["s"], at="s", check=False).stdout.strip()
        for name in ("a", "b", "s"):
            start("app-" + name, name, sys.executable, "-u", SCRIPT, "listen", addresses[name], name)
            wait_for("app-" + name, lambda t: "READY_APP" in t, 8)
        for mark, name, direction in (("server-in", "s", "in"), ("server-out", "s", "out"),
                                      ("a-tun", "a", "inout"), ("b-tun", "b", "inout")):
            start(mark, name, "tcpdump", "-p", "-n", "-l", "-s", "96", "-Q", direction,
                  "-i", tun[name], f"ip and (icmp or (tcp port {TCP}) or (udp port {UDP}))")
            wait_for(mark, lambda t: "listening on " in t, 8)
            captures[mark] = True
        for origin, dest in (("a", "s"), ("b", "s"), ("a", "b"), ("b", "a"), ("s", "a"), ("s", "b")):
            route = origin + "_to_" + dest
            rows = call(sys.executable, "-u", SCRIPT, "probe", addresses[origin], addresses[dest], dest,
                        at=origin, timeout=13)
            result["tests"][route] = json.loads(rows.stdout)
            print(route + " " + json.dumps(result["tests"][route]), flush=True)
        cipher_verified = None
        if case_cipher:
            cipher_id, suite = {"chacha20-poly1305": (1, "chacha20-poly1305"),
                                "aes-128-gcm": (2, "aes-128-gcm"),
                                "aes-256-gcm": (3, "aes-256-gcm"),
                                "xor-obfs": (4, "xor-obfs")}[case_cipher]
            receipt_line = lambda role: (
                f"V4_PUBLIC_RECORD_CIPHER role={role} cipher={cipher_id} "
                f"suite={suite} authenticated_TLS=1")
            deadline = time.monotonic() + 15
            while time.monotonic() < deadline:
                logs = {k: logged(k) for k in ("a", "b", "server")}
                if all(receipt_line("client") in logs[k] for k in ("a", "b")) and \
                   logs["server"].count(receipt_line("server")) >= 2:
                    break
                if any(processes[k].poll() is not None for k in ("a", "b", "server")):
                    raise RuntimeError("session exited before authenticated cipher receipt")
                time.sleep(0.2)
            else:
                logs = {k: logged(k) for k in ("a", "b", "server")}
                raise RuntimeError("authenticated record cipher receipt missing: "
                    + receipt_line("client")
                    + " client_a=" + str(receipt_line("client") in logs["a"])
                    + " client_b=" + str(receipt_line("client") in logs["b"])
                    + " server_count=" + str(logs["server"].count(receipt_line("server"))))
            fec = {}
            if case_mode in ("fec-fixed", "fec-auto"):
                expected_mode = case_mode.split("-", 1)[1]
                server_ready = re.compile(
                    rf"V4_PUBLIC_PER_CLIENT_NORMAL_FEC_READY mode={expected_mode} "
                    rf"profile=[0-9]+ cipher={cipher_id} authenticated_TLS=1 original_Rust_M4=1")
                deadline = time.monotonic() + 10
                while time.monotonic() < deadline:
                    if len(server_ready.findall(logged("server"))) >= 2:
                        break
                    if any(processes[k].poll() is not None for k in ("a", "b", "server")):
                        raise RuntimeError("session exited before authenticated per-client FEC ready")
                    time.sleep(0.2)
                else:
                    raise RuntimeError("authenticated per-client FEC ready missing: " + expected_mode)
                # Client applied readback is emitted on owned Stop; verified after Stop below.
                fec = {"mode": expected_mode, "server_authenticated_ready": True,
                       "client_applied": "PENDING_STOP"}
            cipher_verified = True
            result["h3411_record_cipher"] = {"mode": case_mode, "cipher": case_cipher,
                                             "record_cipher_verified": True, "fec_readback": fec}
        result["http_peer_addresses_preserved"] = all(
            f"HTTP_DELIVERED {dest} src={addresses[origin]}" in logged("app-" + dest)
            for origin,dest in (("a","b"),("b","a")))
        result["guard_before_stop"] = any(
            "wbd-next-peer-" in row
            for row in call("iptables","-S","FORWARD",at="s").stdout.splitlines())
        result["sessions_still_ready"] = all(processes[p].poll() is None for p in ("a", "b", "server"))
        result["phase"] = "complete"
        baseline = all(result["tests"][r]["udp"] == "PASS" for r in ("a_to_s", "b_to_s"))
        result["result"] = ("PEER_PASS" if baseline and result["sessions_still_ready"] and
                            result["http_peer_addresses_preserved"] and result["guard_before_stop"] and
                            (cipher_verified is True if case_cipher else True) and
                            all(v == "PASS" for row in ("a_to_b", "b_to_a")
                                for v in result["tests"][row].values()) else
                            "BASELINE_FAILED" if not baseline or not result["sessions_still_ready"]
                            else "PEER_NOT_FULLY_REACHABLE")
    except (OSError, RuntimeError, ValueError, KeyError, IndexError, subprocess.SubprocessError) as error:
        result["result"] = "INCOMPLETE"
        result["error"] = str(error)[:400]
        for key in ("a", "b", "server"):
            if key in processes:
                rows = [line for line in logged(key).splitlines()
                        if any(mark in line for mark in ("V4_", "error", "ERROR", "FAIL", "READY", "reject"))]
                print(f"H3411_FAILURE_LOG {key} tail=" + " | ".join(rows[-20:]), flush=True)
        if isinstance(error, subprocess.CalledProcessError):
            result["stderr"] = (error.stderr or "")[-600:]
    finally:
        # End metadata observers first, then endpoints and the WBD clients,
        # then server; never touch anything outside the owned namespaces.
        for key in reversed(processes):
            if key not in ("a", "b", "server"):
                stop(key)
        result["owned_stop"] = {key: stop(key) for key in ("a", "b", "server") if key in processes}
        if case_cipher and case_mode in ("fec-fixed", "fec-auto") and result.get("h3411_record_cipher"):
            expected_mode = case_mode.split("-", 1)[1]
            cipher_id = {"chacha20-poly1305": 1, "aes-128-gcm": 2,
                         "aes-256-gcm": 3, "xor-obfs": 4}[case_cipher]
            client_readback = re.compile(
                rf"V4_PUBLIC_FEC2_READBACK role=client mode={expected_mode} "
                rf"requested=[0-9]+ applied=[1-9][0-9]* profile=[0-9]+ pending=false")
            server_ready = re.compile(
                rf"V4_PUBLIC_PER_CLIENT_NORMAL_FEC_READY mode={expected_mode} "
                rf"profile=[0-9]+ cipher={cipher_id} authenticated_TLS=1 original_Rust_M4=1")
            client_ok = all(client_readback.search(logged(k)) for k in ("a", "b"))
            server_ok = len(server_ready.findall(logged("server"))) >= 2
            result["h3411_record_cipher"]["fec_readback"] = {
                "mode": expected_mode, "client_applied": client_ok,
                "server_authenticated_ready": server_ok}
            if not (client_ok and server_ok) and result.get("result") == "PEER_PASS":
                result["result"] = "INCOMPLETE"
                result["error"] = "authenticated FEC2 applied readback missing: " + expected_mode
        if "s" in created:
            fw=call("iptables","-S","FORWARD",at="s",check=False)
            result["guard_removed"] = fw.returncode == 0 and "wbd-next-peer-" not in fw.stdout
        result["tun_removed"] = {
            nm: call("ip", "link", "show", "dev", tun[nm], at=nm, check=False).returncode != 0
            for nm in ("s", "a", "b") if nm in created}
        logs = {}
        for key in (*captures, "server", "a", "b", "app-a", "app-b", "app-s"):
            if key in processes:
                rows = logged(key).splitlines()
                if key in captures:
                    logs[key] = [line for line in rows if " IP " in line][:180]
                elif key.startswith("app-"):
                    logs[key] = rows[:32]
                else:
                    logs[key] = [line for line in rows if any(mark in line for mark in SIGNALS)][-72:]
        result["stage_and_packets"] = logs
        for link in root_links:
            call("ip", "link", "del", link, check=False)
        result["namespace_cleanup"] = {
            nm: call("ip", "netns", "del", space[nm], check=False).returncode == 0
            for nm in reversed(created)}
        work.cleanup()
        if result.get("result") == "PEER_PASS" and (
                any(v != 0 for v in result["owned_stop"].values()) or
                not all(result["tun_removed"].values()) or
                not all(result["namespace_cleanup"].values()) or not result.get("guard_removed")):
            result["result"] = "CLEANUP_INCOMPLETE"
        receipt = evidence / "receipt.json"
        receipt.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
        receipt.chmod(0o644)
        print("PEER_RESULT " + json.dumps({k:v for k,v in result.items() if k != "stage_and_packets"}), flush=True)
    return 0 if result.get("result") == "PEER_PASS" else 1


if __name__ == "__main__":
    if sys.argv[1] == "listen":
        endpoint(*sys.argv[2:])
    elif sys.argv[1] == "probe":
        print(json.dumps(app_probe(*sys.argv[2:])))
    else:
        if os.geteuid() != 0 or os.environ.get("GITHUB_ACTIONS") != "true":
            # The CI uses sudo with the GitHub Actions marker forwarded to the
            # harness explicitly. Do not run this on an arbitrary Linux host.
            raise SystemExit("requires a GitHub Actions isolation job")
        os.umask(0o077)
        raise SystemExit(runner(Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve(), sys.argv[3]))
