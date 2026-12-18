"""Witness ordinary IPv6 app egress with the current Linux IPv4-inner client.

One hosted IPv6-only outer case; the ordinary IPv6 app origin is on its own
isolated router leg, not the authenticated WBD peer or the IPv4 TUN origin.
PASS means the observation completed, not that IPv6 was protected.
"""
from contextlib import ExitStack
import hashlib
import json
import os
from pathlib import Path
import platform
import secrets
import socket
import sys
import tempfile

from m0_dual_outer_lifecycle import (
    C, O, ROOT, S, SPACES, U, V6, CLIENT_TUN, DNS_NAME, ORIGIN, SERVER_TUN,
    START, app, client_ready, counters, dns_authority, event, exact_stop, isolated,
    keys, log, ns, outer_family_inventory, run, save, snapshot, spawn, start_client,
    start_server, stop, until,
)
from m0_outer_business import receipt, tcp_exchange

PRODUCT = "0553189ddd90cdbaa3247df671a9f75bf8879e06"
APP_PORT = 45915
BOUND = "M0_IPV6_ORDINARY_APP_BOUND"


def endpoint(role, local, remote, token_hex):
    origin = role == "origin"
    token = bytes.fromhex(token_hex)
    up = hashlib.shake_256(token + b"udp-request").digest(73)
    down = hashlib.shake_256(token + b"udp-reply").digest(91)
    with socket.socket(socket.AF_INET6, socket.SOCK_DGRAM) as udp, \
         socket.socket(socket.AF_INET6, socket.SOCK_STREAM) as tcp:
        for sock in (tcp, udp):
            sock.setsockopt(socket.IPPROTO_IPV6, socket.IPV6_V6ONLY, 1)
            sock.settimeout(12)
        if origin:
            tcp.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
            for sock in (tcp, udp):
                sock.bind((local, APP_PORT))
            tcp.listen(1)
            print(BOUND, flush=True)
            data, udp_peer = udp.recvfrom(256)
            assert data == up and udp_peer[0] == remote, udp_peer
            sent = udp.sendto(down, udp_peer)
            assert sent == len(down)
            conn, tcp_peer = tcp.accept()
            with conn:
                assert tcp_peer[0] == remote, tcp_peer
                stream = tcp_exchange(conn, True, token)
        else:
            # The ordinary client does not bind a device or a source address.
            udp.connect((remote, APP_PORT))
            assert udp.getsockname()[0] == local
            sent = udp.send(up)
            assert sent == len(up)
            data = udp.recv(256)
            assert data == down
            udp_peer = udp.getpeername()
            tcp.connect((remote, APP_PORT))
            assert tcp.getsockname()[0] == local
            tcp_peer = tcp.getpeername()
            assert tcp_peer[:2] == udp_peer[:2] == (remote, APP_PORT)
            stream = tcp_exchange(tcp, False, token)
        print(json.dumps({"tcp": {"peer": tcp_peer, **stream},
                          "udp": {"peer": udp_peer, "tx": receipt(down if origin else up),
                                  "rx": receipt(up if origin else down)}}), flush=True)


def policy(namespace):
    return json.loads(ns(namespace, "ip", "-6", "-j", "rule", "show"))


def outbound(phase):
    route, = json.loads(ns(C, "ip", "-6", "-j", "route", "get", V6[U]))
    assert route["dev"] == "wan0" and route["prefsrc"] == V6[C], route
    before = {proto: counters("m0-app-v6-" + proto, "OUTPUT", namespace=C)
              for proto in ("tcp", "udp")}
    with ExitStack() as workers:
        token = secrets.token_hex(16)
        for role, here, there in (("origin", U, C), ("client", C, U)):
            worker = spawn(here, O/f"{phase}-{role}.log", sys.executable, "-u",
                           Path(__file__).resolve(), "--endpoint", role, V6[here], V6[there], token)
            workers.callback(stop, worker)
            if role == "origin":
                origin = worker
                until(origin, lambda: BOUND in log(origin))
        assert worker.wait(timeout=30) == origin.wait(timeout=5) == 0
        client_rx, origin_rx = (json.loads(log(p).splitlines()[-1]) for p in (worker, origin))
    for proto in ("tcp", "udp"):
        c, u = client_rx[proto], origin_rx[proto]
        assert c["tx"] == u["rx"] and u["tx"] == c["rx"] and u["peer"][0] == V6[C]
    assert client_rx["tcp"]["eof"] and origin_rx["tcp"]["eof"]
    egress = {}
    for proto in before:
        after = counters("m0-app-v6-" + proto, "OUTPUT", namespace=C)
        packets, octets = [a - b for a, b in zip(after, before[proto])]
        assert packets > 0 and octets > 0, (phase, proto, packets, octets)
        egress[proto] = {"packets": packets, "bytes": octets}
    return {"route": route, "wan0": egress, "client": client_rx, "origin": origin_rx}


def main():
    assert run("git", "rev-parse", "HEAD").strip() == os.environ["GITHUB_SHA"]
    manifest = json.loads((ROOT/"manifest.json").read_text())
    assert manifest["architecture"] == platform.machine() == "x86_64"
    assert manifest["source_sha"] == os.environ["WBD_PRODUCT_SOURCE"] == PRODUCT
    for name in ("wbd-v4-client", "wbd-v4-server", "libwbd_engine.so"):
        assert hashlib.sha256((ROOT/name).read_bytes()).hexdigest() == manifest["sha256"][name], name

    result = {"status": "INCOMPLETE", "source": PRODUCT, "harness": os.environ["GITHUB_SHA"],
              "run": os.environ["GITHUB_RUN_ID"], "sha256": manifest["sha256"], "phases": {}}
    try:
        with ExitStack() as cleanup:
            outer_family_inventory(isolated("v6-only", cleanup), 6)
            before = snapshot()
            client_filter = ns(C, "ip6tables", "-S")
            baseline = {n: policy(n) for n in (C, U)}
            with ExitStack() as counters_owned:
                for proto in ("tcp", "udp"):
                    # No verdict: count only the exact application tuple on the fixture's own WAN.
                    rule = ["OUTPUT", "-o", "wan0", "-s", V6[C], "-d", V6[U], "-p", proto,
                            "--dport", str(APP_PORT), "-m", "comment", "--comment", "m0-app-v6-" + proto]
                    ns(C, "ip6tables", "-A", *rule)
                    counters_owned.callback(ns, C, "ip6tables", "-D", *rule)

                result["phases"]["before"] = outbound("before")
                private = Path(cleanup.enter_context(tempfile.TemporaryDirectory()))
                keys(private)
                srv = start_server(cleanup, private)
                until(srv, lambda: event(log(srv), START, V6[S]))
                with dns_authority(6) as dns:
                    cli = start_client(cleanup, private, C, "original-v6", DNS_NAME, 44100, V6["rc0"])
                    client_ready(cli, srv, V6[C], V6[S], 44100, hostname=True)
                    answers = [json.loads(line) for line in log(dns).splitlines() if line.startswith("{")]
                    assert [row["type"] for row in answers] == ["A", "AAAA"]
                    assert all(row["transport"] == 6 and row["source"] == V6[C] for row in answers)
                    result["physical_bootstrap"] = answers
                result["authenticated_ipv6_outer"] = {"source": V6[C], "peer": V6[S], "tls_verified": True}

                result["protected_ipv4"] = app("protected-ipv4", C, 6)
                inner, = json.loads(ns(C, "ip", "-4", "-j", "route", "get", ORIGIN))
                assert inner["dev"] == CLIENT_TUN and inner["prefsrc"] == result["protected_ipv4"]["lease"], inner
                result["protected_ipv4"]["route"] = inner
                tun_v6 = json.loads(ns(C, "ip", "-6", "-j", "addr", "show", "dev", CLIENT_TUN))
                tun_routes = json.loads(ns(C, "ip", "-6", "-j", "route", "show", "table", "all", "dev", CLIENT_TUN))
                assert all(not row["addr_info"] for row in tun_v6) and not tun_routes, (tun_v6, tun_routes)
                assert {n: policy(n) for n in (C, U)} == baseline
                result["owned_tun_ipv6"] = {"addresses": [], "routes": tun_routes}
                result["phases"]["connected"] = outbound("connected")
                assert cli.poll() is None and srv.poll() is None

                result["client_stop"] = exact_stop(cli, C, CLIENT_TUN)
                assert not ns(C, "ip", "-4", "route", "show", ORIGIN + "/32").strip()
                result["server_stop"] = exact_stop(srv, S, SERVER_TUN, server=True)
                result["phases"]["after_stop"] = outbound("after-stop")
                assert {n: policy(n) for n in (C, U)} == baseline and snapshot() == before
            assert ns(C, "ip6tables", "-S") == client_filter
        assert not {row.split()[0] for row in run("ip", "netns", "list").splitlines() if row.split()} & set(SPACES)
        result.update(status="PASS", ipv6_application_protection="DIRECT_EGRESS_CONFIRMED",
                      owned_namespaces_removed=True)
    except Exception as exc:
        result["error"] = str(exc)[-900:]
        raise
    finally:
        save(O/"result.json", result)
        print("M0_LINUX_IPV6_APP_EGRESS " + json.dumps(result), flush=True)


if __name__ == "__main__":
    if (os.environ.get("GITHUB_ACTIONS"), os.environ.get("RUNNER_ENVIRONMENT"), os.environ.get("GITHUB_REF")) != (
        "true", "github-hosted", "refs/heads/experiment/m0-linux-ipv6-audit-0553189d"
    ):
        raise SystemExit("requires the registered GitHub-hosted experimental job")
    if len(sys.argv) == 6 and sys.argv[1] == "--endpoint":
        endpoint(*sys.argv[2:])
    elif len(sys.argv) == 1:
        main()
    else:
        raise SystemExit("usage: m0_linux_ipv6_egress.py")
