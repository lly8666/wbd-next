"""Bare Linux clients, original Linux server and a third real IPv4 origin.
Namespace changes are confined to an isolated GitHub-hosted Actions runner.
"""
from contextlib import ExitStack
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

from m0_dual_tcp_lane_smoke import C, R, S, T, N, ROOT, O, make, run, ns, save, spawn, stop, until
from m0_outer_business import exchange
from m0_outer_dns import authority, NAME
from m0_outer_wire import capture, inner_mtu
from m0_outer_padding import read_pad
from m0_outer_qos import request as qos_request, verify as verify_qos


def namespace(name, *args):
    return ["ip", "netns", "exec", name, *args]


def enable_v6():
    for n, dev, ip in ((C, "wan0", "fd42:b0d:81::2"), (R, "rc0", "fd42:b0d:81::1"),
                       (S, "wan0", "fd42:b0d:82::2"), (R, "rs0", "fd42:b0d:82::1")):
        ns(n, "sysctl", "-qw", f"net.ipv6.conf.{dev}.disable_ipv6=0")
        ns(n, "ip", "-6", "addr", "add", ip+"/64", "dev", dev, "nodad")
    ns(R, "sysctl", "-qw", "net.ipv6.conf.all.forwarding=1")
    client, server = "fd42:b0d:81::2", "fd42:b0d:82::2"
    for n, src, peer, via, flag in ((C, client, server, "fd42:b0d:81::1", "--dport"),
                                    (S, server, client, "fd42:b0d:82::1", "--sport")):
        ns(n, "ip", "-6", "route", "add", peer+"/128", "via", via, "dev", "wan0")
        ns(n, "ip6tables", "-A", "OUTPUT", "-o", "wan0", "-s", src, "-d", peer,
           "-p", "tcp", flag, "443", "--tcp-flags", "RST", "RST", "-j", "DROP")
    ns(C, "ping", "-6", "-c", "1", "-W", "3", server)
    return client, server


def tun(namespace, dev, expected):
    link, = json.loads(ns(namespace, "ip", "-j", "addr", "show", "dev", dev))
    addr, = [a for a in link["addr_info"] if a["family"] == "inet"]
    assert link["mtu"] == expected, link
    return {"device": dev, "mtu": link["mtu"], "address": addr["local"]}


def owned_stop(role, proc, mode, mixed=False):
    stop(proc)
    text = proc.fixture_log.read_text(errors="replace")
    starts = re.findall(r"WBD_DUAL_RUST_TCP_OWNER_START generation=(\d+)", text)
    stops = re.findall(r"WBD_DUAL_RUST_TCP_OWNER_STOP generation=(\d+)", text)
    assert proc.returncode == 0 and len(starts) == 1 and stops == starts, (role, proc.returncode, starts, stops)
    assert re.search(r"V4_PUBLIC_SHARED_TUN_STOP generation=\d+[^\n]*reader_joined=1", text), role
    if role == "server":
        assert "V4_PUBLIC_SERVER_MASQUERADE_STOP_DRAINED owned_rule_deleted=1" in text
        marker = ("V4_PUBLIC_GAME_GROUP_STOP_DRAINED reason=server-close remaining_flows=0"
                  if mode.startswith("game") else
                  "V4_PUBLIC_MIXED_NORMAL_STOP_DRAINED reason=server-close remaining_flows=0" if mixed else
                  "V4_PUBLIC_MULTI_NATIVE_STOP_DRAINED reason=server-close remaining=0")
        assert marker in text, marker
    rings = re.findall(r"WBD_M0_ARCH_L4_STOP published=(\d+) completed=(\d+) full=\d+ kicks=\d+ pending=(\d+)", text)
    if "WBD_M0_ARCH_L4 active=1" in text:
        assert rings and all(int(p) and p == c and pending == "0" for p, c, pending in rings), rings
    return {"exit": proc.returncode, "generation": starts[0], "joined_reader": True, "l4_stop": rings}


def session(out, keydir, mode, version, row):
    client, server = enable_v6() if version == 6 else ("10.248.81.2", "10.248.82.2")
    row["underlay"] = {name: json.loads(ns(n, "ip", "-j", f"-{version}", "route", "get", peer))
                        for name, n, peer in (("client", C, server), ("server", S, client))}
    game = mode.startswith("game")
    lanes = int(mode[4]) if game else 1
    default_server = os.environ.get("WBD_OUTER_DEFAULT_SERVER") == "true"
    if default_server:
        assert mode == "normal" and version == 6
    selected = mode[:5] if game else {"fixed": "fec-fixed", "auto": "fec-auto"}.get(mode, mode)
    flags = ["--mode", selected]
    if game:
        flags += ["--game-fec", "fixed6" if mode.endswith("-fec") else "off"]
    elif mode == "fixed":
        flags += ["--fec-profile", "6"]
    stress = os.environ.get("WBD_OUTER_STRESS")
    qos_workload = os.environ.get("WBD_OUTER_QOS_WORKLOAD")
    outer = 1280 if mode == "fixed" and not stress and not qos_workload else 1460
    if outer != 1460:
        flags += ["--outer-mtu", str(outer)]
    expected = inner_mtu(mode, version, outer)
    pad = os.environ.get("WBD_OUTER_PADDING_MODE") or None
    if pad is not None:
        assert pad in ("off", "flows", "tls")
        row["padding_requested"] = pad
    row.update(configured_outer=outer, expected_inner=expected, lanes=lanes)
    ident = "wbd-native.example.test"
    password = secrets.token_hex(16)
    for name, value in (("password", password), ("users.json", json.dumps({"bench": password})),
                        ("route-key.hex", secrets.token_hex(32))):
        f = keydir / name
        f.write_text(value+"\n")
        f.chmod(0o600)
    run("openssl", "req", "-x509", "-newkey", "rsa:2048", "-sha256", "-days", "1", "-nodes",
        "-keyout", keydir/"key.pem", "-out", keydir/"cert.pem", "-subj", "/CN="+ident,
        "-addext", "subjectAltName=DNS:"+ident)
    (keydir/"key.pem").chmod(0o600)
    common = ["--raw-interface", "wan0", "--server-name", ident, "--route-key-hex-file", keydir/"route-key.hex"]
    row["server_mode_argument"] = None if default_server else selected
    qos, qos_flags = qos_request()
    qos_pair = qos_workload in ("1", "starvation")
    if qos_pair:
        assert qos is not None and version == 6 and not stress and not default_server
        assert mode in (("normal", "fixed") if qos_workload == "starvation" else ("normal","fixed","game2","game2-fec","game4","game4-fec"))
    if qos is not None:
        row["qos_requested"] = qos
    cmd = ["env", "LD_LIBRARY_PATH="+str(ROOT)]
    with ExitStack() as owners:
        target = server
        dns = []
        if mode == "auto":
            resolver = "fd42:b0d:81::1"
            owners.enter_context(authority(out, namespace(R), resolver, client, server))
            target, dns = NAME, ["--dns.direct", resolver]
        row["peer_argument"] = target
        srv = spawn(S, out/"server.log", *cmd, ROOT/"wbd-v4-server", *common, *([] if default_server else flags),
                    "--local-ip", server, "--local-port", "443", "--tun-name", "wbds0",
                    "--tun-ipv4", "10.66.0.1/24", "--lease-pool", "10.66.0.128/25",
                    "--users-file", keydir/"users.json", "--tls-cert", keydir/"cert.pem", "--tls-key", keydir/"key.pem")
        owners.callback(stop, srv)
        listening = ("V4_PUBLIC_MIXED_MULTI_SERVER_READY" if default_server else
                     "V4_PUBLIC_GAME_MULTI_SERVER_READY" if game else "V4_PUBLIC_MULTI_SERVER_READY")
        until(srv, lambda: listening in srv.fixture_log.read_text())
        wire_capture = owners.enter_context(ExitStack())
        wire_capture.enter_context(capture(out, namespace(R), "rc0", client, server, lanes, outer))
        local = [] if dns else ["--local-ip", client]
        if pad is not None:
            local += ["--startup-padding", pad]
        cli = spawn(C, out/"client.log", *cmd, ROOT/"wbd-v4-client", *common, *flags, *local,
                    "--local-port", "44100", "--peer-ip", target, "--peer-port", "443", *dns,
                    "--tun-name", "wbdc0", "--username", "bench", "--password-file", keydir/"password", "--auto-ip",
                    "--installation-id-file", keydir/"install", "--tls-ca-pem", keydir/"cert.pem", "--tls-verify-server",
                    *qos_flags)
        owners.callback(stop, cli)
        ready = "V4_ORIGINAL_GO_GAME_NATIVE_READY role=client" if game else "V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client"
        until(cli, lambda: ready in cli.fixture_log.read_text())
        ready = (f"V4_ORIGINAL_GO_GAME_NATIVE_READY role=server lanes={lanes} original_tls=1 rust_m4=1"
                 if game else "V4_PUBLIC_MIXED_NORMAL_READY role=server" if default_server else "V4_PUBLIC_MULTI_SESSION_READY role=server")
        until(srv, lambda: ready in srv.fixture_log.read_text())
        row["tuns"] = {"client": tun(C, "wbdc0", expected), "server": tun(S, "wbds0", expected)}
        lease = row["tuns"]["client"]["address"]
        assert ip_address(lease) in ip_network("10.66.0.128/25") and row["tuns"]["server"]["address"] == "10.66.0.1"
        for p in (cli, srv):
            owner = re.findall(r"WBD_DUAL_RUST_TCP_OWNER_START [^\n]*?\bmtu=(\d+)", p.fixture_log.read_text())
            assert owner == [str(expected)], owner
        ns(C, "ip", "route", "replace", "198.18.77.2/32", "dev", "wbdc0")
        row["app"] = exchange(out, lambda *a: namespace(T, *a), lambda *a: namespace(C, *a),
                              str, lease, "198.18.77.2", "198.18.77.1", expected)
        if stress:
            # Only the brief functional window yields a private capture.
            wire_capture.close()
            from m0_outer_stress import run_case, impairment
            if os.environ.get("WBD_H3087_CONTROL")=="1":
                assert os.environ["GITHUB_REF"]=="refs/heads/experiment/m0-win-android-integration-h3085"
                assert mode=="fixed" and version==4 and os.environ["WBD_PRODUCT_SOURCE"]=="0dcc8b0b4e0957bff367bed831cd64d398d15d7a"
                from m0_h3087_direction_control import measure as directional
                taps=[("server_outer",lambda *a:namespace(S,*a),"wan0","ip and tcp and host 10.248.82.2 and port 443"),
                      ("server_origin",lambda *a:namespace(T,*a),"app0","ip and tcp and port 46069")]
                row["stress"]=directional(out,lambda *a:namespace(T,*a),lambda *a:namespace(C,*a),
                    str,lease,"198.18.77.2",lambda:impairment(out,namespace(R),"rs0","rc0",client,server),taps=taps)
            elif os.environ.get("WBD_H3087_TRACE")=="1":
                assert os.environ["GITHUB_REF"]=="refs/heads/experiment/m0-win-android-integration-h3085"
                assert mode=="fixed" and version==4 and os.environ["WBD_PRODUCT_SOURCE"]=="0dcc8b0b4e0957bff367bed831cd64d398d15d7a"
                from m0_h3086_speedtest import measure
                taps=[("linux_server_outer_headers",lambda *a:namespace(S,*a),"wan0",
                         "ip and tcp and host 10.248.82.2 and port 443"),
                      ("linux_peer_application_headers",lambda *a:namespace(T,*a),"app0",
                         "ip and tcp and port 46049")]
                row["stress"]=measure(out,[],lambda *a:namespace(T,*a),str,"198.18.77.2",
                    lambda:impairment(out,namespace(R),"rs0","rc0",client,server),
                    client_cmd=lambda *a:namespace(C,*a),taps=taps)
            elif os.environ.get("WBD_H3058_BROWSER_UPLOAD")=="1":
                assert os.environ["GITHUB_REF"]=="refs/heads/experiment/m0-browser-upload-h3058"
                from m0_h3058_browser_upload import linux_resource_sample, measure
                def browser_resources():
                    host=linux_resource_sample(cli.pid,srv.pid)
                    host["processes"]=dict(zip(("client","server"),host["processes"],strict=True))
                    return {"linux_host":host}
                row["stress"]=measure(out,lambda *a:namespace(T,*a),lambda *a:namespace(C,*a),
                    str,lease,"198.18.77.2",lambda:impairment(out,namespace(R),"rs0","rc0",client,server),"chromium",
                    sample_resources=browser_resources)
            else:
                row["stress"] = run_case(out, lambda *a: namespace(T,*a), lambda *a: namespace(C,*a),
                    str, lease, "198.18.77.2", "198.18.77.1", mode,
                    lambda: impairment(out, namespace(R), "rs0", "rc0", client, server))
        if qos_pair:
            wire_capture.close()
            from m0_linux_live_qos import cpu_sample, run_apps
            load = {"ranks": [qos["priority"]], "origin_qdisc": json.loads(ns(T, "tc", "-s", "-j",
                                                                             "qdisc", "show", "dev", "app0"))}
            row["qos_workload"] = load
            rootq, = [q for q in load["origin_qdisc"] if q.get("root")]
            assert rootq["kind"] == "fq" and not rootq.get("options", {}).get("maxrate", 0), rootq
            if qos_workload == "starvation":
                from m0_linux_qos_flow_starvation import run_apps as run_starvation
                run_starvation(out, lease, load)
            else:
                run_apps(out, "original", [lease], lambda: [cpu_sample(p) for p in (srv, cli)], load,
                         profile="scheduler", clients=((C, "198.18.77.2"),), origin=T, server_space=S)
        row["stop"] = {"client": owned_stop("client", cli, mode), "server": owned_stop("server", srv, mode, default_server)}
        if qos is not None:
            row["qos"] = verify_qos(qos, mode, lease, client, cli, srv, row["stop"])
        if pad is not None:
            row["padding_copied"] = {role: read_pad(p.fixture_log, role, pad, mode)
                for role, p in (("client", cli), ("server", srv))}
        for n, dev in ((C, "wbdc0"), (S, "wbds0")):
            assert not any(link["ifname"] == dev for link in json.loads(ns(n, "ip", "-j", "link")))
        if mode.endswith("-fec"):
            assert f"V4_PUBLIC_GAME_FEC_APPLIED role=server lanes={lanes} mode=fixed profile=6" in srv.fixture_log.read_text()
        if mode == "fixed":
            assert "V4_PUBLIC_MULTI_NATIVE_FEC_EFFECTIVE role=server mode=fixed profile=6 requested=1 applied=1 pending=false" in srv.fixture_log.read_text()


def main(mode, version):
    assert os.environ.get("GITHUB_ACTIONS") == "true" and os.environ.get("RUNNER_ENVIRONMENT") == "github-hosted"
    assert mode in ("normal", "fixed", "auto", "game2", "game2-fec", "game4", "game4-fec")
    assert version == 6 or (version == 4 and (mode == "normal" or mode == "fixed" and os.environ.get("WBD_OUTER_STRESS") == "ge20"))
    manifest = json.loads((ROOT/"manifest.json").read_text())
    product = os.environ.get("WBD_PRODUCT_SOURCE", os.environ["GITHUB_SHA"])
    assert manifest["source_sha"] == product and manifest["architecture"] == platform.machine()
    for name in ("wbd-v4-client", "wbd-v4-server", "libwbd_engine.so"):
        assert hashlib.sha256((ROOT/name).read_bytes()).hexdigest() == manifest["sha256"][name]
    row = {"status": "INCOMPLETE", "source": product, "harness": os.environ["GITHUB_SHA"], "run": os.environ["GITHUB_RUN_ID"],
           "family": version, "mode": mode, "architecture": platform.machine(), "sha256": manifest["sha256"]}
    assert not any(line.split()[0] in N for line in run("ip", "netns", "list").splitlines())
    try:
        make()
        if os.environ.get("WBD_OUTER_QOS_WORKLOAD") in ("1", "starvation") or (os.environ.get("WBD_H3087_TRACE")=="1" or os.environ.get("WBD_H3087_CONTROL")=="1"):
            # This fresh fixture owns the 50 Mbps root from make(). On
            # Linux a same-kind replacement can retain its old maxrate.
            ns(T, "tc", "qdisc", "del", "dev", "app0", "root")
            ns(T, "tc", "qdisc", "add", "dev", "app0", "root", "fq")
        elif os.environ.get("WBD_OUTER_STRESS"):
            ns(T, "tc", "qdisc", "replace", "dev", "app0", "root", "fq")
        with tempfile.TemporaryDirectory() as private:
            session(O, Path(private), mode, version, row)
        row["wire"] = json.loads((O/"outer-wire.json").read_text())
        if os.environ.get("WBD_OUTER_STRESS"):
            assert row["stress"]["status"] in ("MEASURED", "MEASURED_GENERATOR_LIMITED"), row["stress"]["status"]
        row["status"] = "PASS"
    except Exception as exc:
        row["error"] = str(exc)[-900:]
        raise
    finally:
        for n in reversed(N):
            subprocess.run(["ip", "netns", "del", n], check=False)
        save(O/"result.json", row)
        print("NATIVE_OUTER_LINUX " + json.dumps(row), flush=True)


if __name__ == "__main__":
    main(sys.argv[1], int(sys.argv[2]))
