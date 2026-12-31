#!/usr/bin/env python3
"""Targeted isolated stock Android + original L4 CN IPv4 check (no public probes)."""
import argparse
from contextlib import ExitStack, contextmanager
import hashlib
from ipaddress import IPv4Address, IPv4Network
import json
import os
from pathlib import Path
import re
import secrets
import socket
import subprocess
import sys
import tempfile
import zipfile

from m0_android_root_business import (
    HERE, TEST_MANIFEST, TRAFFIC_CLASS, TRAFFIC_PKG, TUN, app_exchange, build_traffic_apk, data,
    instrumentation_fields, qualified_service, sha, terminate,
)
from m0_android_root_fixture import (
    CLIENT4, SERVER, SERVER4, adb, build_identity, emulator, guest, hosted,
    native_products, ns, owned_dhcp, root_guest, run, wait_for, wire, witness_links,
)
from m0_android_root_route_qualification import capture_state, exact_ranges, owned_ranges, owned_table, stock_identity

OCTETS = (8, 9, 10)
CIDR = IPv4Network("10.248.79.8/31")
LEASE_POOL = IPv4Network("10.66.0.128/25")
UDP, TCP = 45921, 45922
INSTRUMENT = "org.wbdnext.roottraffic.h3362_android_cn_ipv4_traffic"
CN_COMPONENT = TRAFFIC_PKG + "/" + INSTRUMENT
RECEIPT = "h3362-system-cn-ipv4-qualification.json"


def target(octet):
    assert octet in OCTETS
    return {8:"223.5.5.5",9:"114.114.114.114",10:"9.9.9.9"}[octet]


def serve(octet, source, salt, mtu):
    assert run("ip", "netns", "identify", os.getpid()).strip() == SERVER
    assert source == CLIENT4 or IPv4Address(source) in LEASE_POOL
    assert 512 <= mtu <= 1452
    addr = target(octet)
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as udp, socket.socket() as tcp:
        udp.bind((addr, UDP))
        udp.settimeout(18)
        tcp.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        tcp.bind((addr, TCP))
        tcp.listen(1)
        tcp.settimeout(18)
        print("CN_ORIGIN_READY", flush=True)
        up, down = bytearray(), bytearray()
        for i, size in enumerate((47, 512, 987, mtu)):
            p, peer = udp.recvfrom(2048)
            assert peer[0] == source and p == data(size, salt+i), (addr, peer, len(p))
            r = data(size, salt+32+i)
            assert udp.sendto(r, peer) == len(r)
            up.extend(p)
            down.extend(r)
        conn, peer = tcp.accept()
        with conn:
            # The original Linux Rust inner TCP terminates and connects to
            # this local alias; only tunneled UDP retains the Android lease.
            # Android separately asserts its own TCP source is that lease.
            tcp_source = CLIENT4 if source == CLIENT4 else addr
            assert peer[0] == tcp_source, (addr, peer, tcp_source)
            conn.settimeout(10)
            got = bytearray()
            while chunk := conn.recv(32768):
                got.extend(chunk)
                assert len(got) <= 65573
            assert got == data(65573, salt+64)
            reply = data(131101, salt+96)
            conn.sendall(reply)
            conn.shutdown(socket.SHUT_WR)
        print(json.dumps({
            "target": addr, "app_source": source, "udp_origin_source": source,
            "tcp_origin_source": tcp_source, "udp_up": sha(up), "udp_down": sha(down),
            "udp_bytes_each": len(up), "udp_datagrams": 4, "tcp_up": sha(got),
            "tcp_down": sha(reply), "tcp_eof": "true", "tcp_bytes": [len(got), len(reply)],
        }), flush=True)


def traffic_apk(tmp):
    sdk = Path(os.environ["ANDROID_HOME"])
    bt, android = sdk/"build-tools/35.0.0", sdk/"platforms/android-35/android.jar"
    man, classes, dex = (tmp/x for x in ("AndroidManifest.xml", "classes", "dex"))
    classes.mkdir()
    dex.mkdir()
    manifest = TEST_MANIFEST.replace('android:name=".m0_android_root_traffic"',
        'android:name="org.wbdnext.roottraffic.m0_android_root_traffic"')
    man.write_text(manifest.replace("</manifest>",
        f'<instrumentation android:name="{INSTRUMENT}" android:targetPackage="{TRAFFIC_PKG}"/>\n</manifest>'))
    run("javac", "--release", "8", "-cp", android, "-d", classes,
        HERE/"m0_android_root_traffic.java", HERE/"H3246Mixed.java", HERE/"m0_android_root_dns_audit.java", HERE/"m0_android_root_owned_https.java", HERE/"m0_android_root_dns_v6.java", HERE/"m0_android_root_ipv6_privacy.java", HERE/"h3362_android_cn_ipv4_traffic.java", timeout=45)
    run(bt/"d8", "--min-api", "26", "--lib", android, "--output", dex,
        *classes.rglob("*.class"), timeout=50)
    raw, aligned, apk, key = (tmp/x for x in ("raw.apk", "aligned.apk", "app.apk", "ci.jks"))
    run(bt/"aapt2", "link", "-I", android, "--manifest", man, "-o", raw)
    with zipfile.ZipFile(raw, "a", compression=zipfile.ZIP_DEFLATED) as archive:
        for d in dex.glob("classes*.dex"):
            archive.write(d, d.name)
    run(bt/"zipalign", "-f", "4", raw, aligned)
    run("keytool", "-genkeypair", "-alias", "fixture", "-keystore", key, "-storetype", "JKS",
        "-storepass", "android", "-keypass", "android", "-dname", "CN=Isolated Android CI",
        "-keyalg", "RSA", "-keysize", "2048", "-validity", "2", "-noprompt", timeout=40)
    run(bt/"apksigner", "sign", "--ks", key, "--ks-key-alias", "fixture",
        "--ks-pass", "pass:android", "--key-pass", "pass:android", "--out", apk, aligned)
    run(bt/"apksigner", "verify", apk)
    return apk


def ordinary_network(out, dev):
    with tempfile.TemporaryDirectory() as tmp:
        adb("install", traffic_apk(Path(tmp)), timeout=65)
    text = adb("shell", "am", "instrument", "-w", "-r", "-e", "phase", "network",
               "-e", "iface", dev, "-e", "ipv4", CLIENT4, "-e", "transport", "WIFI",
               TRAFFIC_CLASS, timeout=25)
    (out/"ordinary-network.log").write_text(text)
    found = instrumentation_fields(text)
    assert "INSTRUMENTATION_CODE: -1" in text and found.get("result") == "PASS", text
    assert found["uid"] == str(stock_identity(TRAFFIC_PKG))
    assert found["network_ifname"] == dev and found["network_ipv4"] == CLIENT4
    assert found["network_transport"] == "WIFI" and int(found["network_handle"]) > 0
    return found


def exchange(out, net, octet, source, mtu):
    out.mkdir()
    salt = secrets.randbelow(192)
    origin_log = out/"origin.log"
    with origin_log.open("w") as log:
        p = subprocess.Popen(["sudo", "-n", "ip", "netns", "exec", SERVER, sys.executable,
            "-u", str(Path(__file__).resolve()), "--serve", str(octet), source, str(salt), str(mtu)],
            stdout=log, stderr=subprocess.STDOUT)
        try:
            wait_for(lambda: "CN_ORIGIN_READY" in origin_log.read_text(), 7, "private CN origin unavailable")
            text = adb("shell", "am", "instrument", "-w", "-r",
                "-e", "target_octet", str(octet), "-e", "source_ipv4", source,
                "-e", "udp_mtu", str(mtu), "-e", "salt", str(salt), CN_COMPONENT, timeout=35)
            (out/"ordinary-app.log").write_text(text)
            got = instrumentation_fields(text)
            assert "INSTRUMENTATION_CODE: -1" in text and got.get("result") == "PASS", text
            assert got["uid"] == net["uid"] and got["foreground"] == "true", got
            assert got["target"] == target(octet) and got["socket_path"] == "default-unbound", got
            assert got["udp_source"] == got["tcp_source"] == source, got
            assert p.wait(timeout=8) == 0, origin_log.read_text()
        finally:
            terminate(p)
    receipt = json.loads(origin_log.read_text().splitlines()[-1])
    for n in ("udp_up", "udp_down", "udp_bytes_each", "tcp_up", "tcp_down", "tcp_eof"):
        assert str(receipt[n]) == got[n], (got, receipt)
    assert receipt["udp_datagrams"] == 4 and receipt["tcp_bytes"] == [65573, 131101]
    return {**receipt, "uid": int(got["uid"]), "path": "PHYSICAL_WIFI" if source == CLIENT4 else "AUTHENTICATED_TUN_LEASE"}


class CountryCase:
    def __init__(self, net, guest_file, prefixes, owner=None):
        self.net, self.prefixes, self.owner = net, prefixes, owner
        if owner is None:
            self.flags = ["--android-route-uid", net["uid"]]
        else:
            self.flags = ["--android-route-all-apps","--android-route-exclude-appids",",".join(map(str,sorted(owner))),"--android-root-system-tun"]
        if guest_file:
            self.flags += ["--android-cn-ipv4-file", guest_file]

    def before(self, out):
        self.pre = capture_state(out, "before")
        assert not owned_ranges("\n".join(self.pre["rules"])) and not owned_table("\n".join(self.pre["routes"]))
        assert self.pre["journal"] == "absent"
        self.system_rows(False)

    def system_rows(self, active):
        r4=guest("ip","-4","rule","show")
        r6=guest("ip","-6","rule","show")
        a=[r for r in r4.splitlines() if r.startswith("21990:")]
        b=[r for r in r6.splitlines() if r.startswith(("21990:","21991:"))]
        assert len(a)==int(active) and len(b)==2*int(active),(a,b)
        if active:
            assert "lookup 19842" in a[0] and "fwmark 0x0/0x30000" in a[0]
            assert any("2000::/3" in r and "unreachable" in r for r in b)
            assert any("fc00::/7" in r and "unreachable" in r for r in b)
        return {"ipv4":a,"ipv6":b}
    def system_route(self, dest, explicit=False):
        assert int(guest("id","-u"))<10000
        mark=(int(self.net["network_handle"])>>32)|(0x30000 if explicit else 0)
        return guest("ip","-4","route","get",dest,"mark",hex(mark),"uid","0")
    def exchange(self, out, lease, mtu):
        live = capture_state(out, "live")
        # System-default owner is intentionally NOT a UID-range owner.
        # Filter its distinct 21990 table rule before the UID helper.
        assert not owned_ranges("\n".join(r for r in live["rules"] if not r.startswith("21990:")))
        table = owned_table("\n".join(live["routes"]))
        assert [r[:3] for r in table if r[0] == "default"] == [["default", "dev", TUN]], table[:5]
        expected = {str(IPv4Network(x)) for x in self.prefixes} | {SERVER4+"/32"}
        actual = {str(IPv4Network(r[1])) for r in table if r[0] == "throw"}
        assert len(table) == len(expected)+1 and actual == expected, (len(table), len(expected))
        assert live["journal"] == "present"
        system_rules=self.system_rows(True)
        system_routes={}
        for octet in OCTETS:
            dst=target(octet)
            default=self.system_route(dst)
            explicit=self.system_route(dst,True)
            dev=self.net["network_ifname"]
            assert ("dev "+(dev if octet in (8,9) else TUN)+" ") in (default+" "),default
            assert ("dev "+dev+" ") in (explicit+" "),explicit
            system_routes[dst]={"ordinary_uid0_default_fwmark":default,"explicit_physical_fwmark":explicit}
        (out/"system-fib-live.json").write_text(json.dumps({"rules":system_rules,"routes":system_routes},indent=2))
        log = (out/"android-root-client.log").read_text()
        marker = f"V4_PUBLIC_ANDROID_CN_IPV4_DIRECT_APPLIED family=ipv4 direct_prefixes={len(expected)-1} kernel_readback=1"
        if self.prefixes:
            assert marker in log, "actual native country-IPv4 readback missing"
        else:
            assert "V4_PUBLIC_ANDROID_CN_IPV4_DIRECT_APPLIED" not in log, log[-800:]
        business={}
        for octet in OCTETS:
            direct=any(IPv4Address(target(octet)) in IPv4Network(x) for x in self.prefixes)
            assert direct==(octet in (8,9)),(target(octet),direct)
            business[str(octet)]=exchange(out/f"target-{octet}",self.net,octet,CLIENT4 if direct else lease,min(1228,mtu))
        return {"ordinary_business": business, "system_default_fib":system_routes,"system_rules":system_rules,"owned_country_routes": len(expected)-1,
                "exact_kernel_country_routes": True, "applied_marker": bool(self.prefixes)}

    def after(self, out):
        stop = capture_state(out, "after")
        assert not owned_ranges("\n".join(stop["rules"])) and not owned_table("\n".join(stop["routes"]))
        assert stop["journal"] == "absent" and stop["guard"] == self.pre["guard"]
        assert stop["rules"] == self.pre["rules"], "unrelated app policy changed"
        self.system_rows(False)
        for octet in OCTETS:
            route=self.system_route(target(octet))
            assert ("dev "+self.net["network_ifname"]+" ") in (route+" "),route
        log = (out/"android-root-client.log").read_text(errors="replace") if (out/"android-root-client.log").exists() else ""
        if "V4_PUBLIC_ANDROID_CN_IPV4_DIRECT_APPLIED" in log:
            assert "V4_PUBLIC_ANDROID_CN_IPV4_DIRECT_REMOVED" in log


def apk_apnic(apk, expected_sha, expected_count, source):
    bt = Path(os.environ["ANDROID_HOME"])/"build-tools/35.0.0"
    run(bt/"apksigner", "verify", apk, timeout=30)
    with zipfile.ZipFile(apk) as archive:
        paths = [p for p in archive.namelist() if p in (
            "assets/native-arm64/wbd-cn-ipv4.txt", "assets/native-amd64/wbd-cn-ipv4.txt")]
        name, = paths
        p = name.rsplit("/", 1)[0]
        assert archive.getinfo(name).file_size <= 256 << 10
        assert archive.getinfo(p+"/cn-ipv4-provenance.json").file_size <= 16384
        raw = archive.read(name)
        provenance = json.loads(archive.read(p+"/cn-ipv4-provenance.json"))
        assert isinstance(provenance, dict) and provenance
        assert archive.read(p+"/SOURCE").decode().strip() == source
    digest = hashlib.sha256(raw).hexdigest()
    assert digest == expected_sha
    rows = [str(IPv4Network(r)) for r in raw.decode("ascii").split()]
    assert len(rows) == len(set(rows)) == expected_count
    assert all(x != "0.0.0.0/0" for x in rows)
    return raw, rows, {"path": name, "sha256": digest, "prefixes": len(rows), "apk_sha256": sha(apk.read_bytes())}


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--android", type=Path, required=True)
    cli.add_argument("--linux", type=Path, required=True)
    cli.add_argument("--out", type=Path, required=True)
    cli.add_argument("--apk", type=Path)
    cli.add_argument("--apnic-sha256")
    cli.add_argument("--apnic-prefixes", type=int, default=5500)
    cli.add_argument("--h3045-replay-inputs", type=Path,
                     help="compare the actual immutable H3045 product checkout before using old artifacts")
    args = cli.parse_args()
    hosted()  # No attached or local device session can enter this fixture.
    # Stock emulator clock may lag host TLS notBefore by one second.
    # Wait on the fixture-only generated certificate; production validation unchanged.
    import time
    import m0_android_root_business as _business
    _keys=_business.keys
    def keys_with_clock_settle(*args,**kwargs):
        result=_keys(*args,**kwargs)
        time.sleep(4)
        return result
    _business.keys=keys_with_clock_settle
    assert bool(args.apk) == bool(args.apnic_sha256)
    if args.apnic_sha256:
        assert re.fullmatch(r"[0-9a-f]{64}", args.apnic_sha256) and 1 <= args.apnic_prefixes <= 8192
    out, android, linux = args.out.resolve(), args.android.resolve(), args.linux.resolve()
    out.mkdir(parents=True, exist_ok=True)
    harness = os.environ["GITHUB_SHA"]
    source = os.environ.get("WBD_ANDROID_ARTIFACT_SOURCE",harness)
    assert re.fullmatch(r"[0-9a-f]{40}",source)
    state = {"source_sha": source, "harness_sha": harness, "fixture_stage": "NATIVE_PROVENANCE",
             "status": "INCOMPLETE", "scenes": {}, "public_ip_probes": 0,
             "physical_phone": "NOT_RUN", "apk_gui": "NOT_RUN"}
    try:
        state["native_sha256"] = native_products(android, linux, source,
                                                  replay_inputs=args.h3045_replay_inputs)
        state["fixture_stage"] = "APK_APNIC_PROVENANCE"
        apnic = apk_apnic(args.apk, args.apnic_sha256, args.apnic_prefixes, source) if args.apk else None
        assert apnic,"exact signed full APNIC asset mandatory"
        assert all(any(IPv4Address(target(o)) in IPv4Network(x) for x in apnic[1])==(o in (8,9)) for o in OCTETS)
        state["apk_apnic"] = apnic[2]
        state["fixture_stage"] = "OWNED_WIFI_AND_STOCK_ADB"
        with ExitStack() as stack, tempfile.TemporaryDirectory() as tmp:
            stack.enter_context(wire("wifi"))
            for octet in OCTETS:
                addr = target(octet)+"/32"
                ns(SERVER, "ip", "-4", "address", "add", addr, "dev", "wan0")
                stack.callback(ns, SERVER, "ip", "-4", "address", "del", addr, "dev", "wan0")
            dhcp = stack.enter_context(owned_dhcp(out))
            stack.enter_context(emulator(out, "wifi", True,api=36))
            state["stock_system"] = build_identity(api=36)
            stack.enter_context(root_guest())
            link = witness_links({}, dhcp=dhcp, require_ipv6=False, medium="wifi")
            assert link["ipv4_arp"] and not link["host_fixture_nat"]
            net = ordinary_network(out, link["guest_iface"])
            adb("install",args.apk,timeout=80)
            bt=Path(os.environ["ANDROID_HOME"])/"build-tools/35.0.0"
            badging=run(bt/"aapt2","dump","badging",args.apk)
            package=re.search(r"package: name='([^']+)'",badging)[1]
            assert package.startswith("org.wbdnext.rootclient"),package
            owner=stock_identity(package)
            with tempfile.TemporaryDirectory() as excluded_tmp:
                adb("install",build_traffic_apk(Path(excluded_tmp),package=TRAFFIC_PKG+".b"),timeout=80)
            excluded=stock_identity(TRAFFIC_PKG+".b")
            assert len({owner,excluded,int(net["uid"])})==3
            owner=(owner,excluded)
            p = "/data/local/tmp/wbd-h3045-cn-"+secrets.token_hex(5)
            guest("mkdir", "-m", "700", p)
            stack.callback(guest, "rm", "-rf", p)
            assets=[("apk-cn-system-root",apnic[0],apnic[1],owner)]
            state["fixture_stage"] = "ACTUAL_COUNTRY_ROUTE_AND_STOP"
            for name, raw, prefixes, scope_owner in assets:
                case = out/name
                case.mkdir()
                remote = None
                if raw is not None:
                    local = Path(tmp)/(name+".txt")
                    local.write_bytes(raw)
                    remote = p+"/"+local.name
                    adb("push", local, remote)
                    guest("chmod", "600", remote)
                route = CountryCase(net, remote, prefixes, scope_owner)
                route.before(case)
                try:
                    business = qualified_service(case, linux, android/"wbd-v4-client", android/"libwbd_engine.so",
                        link["guest_iface"], "normal4", net, route_case=route, outer_mtu=1350)
                    assert business["carriers"] == {"android": "raw", "linux": "l4"}, business["carriers"]
                    assert business["stop"]["owned_tuns_removed"]
                    state["scenes"][name] = business
                finally:
                    route.after(case)
                state["scenes"][name]["ordinary_wifi_after_stop"] = exchange(
                    case/"post-stop-wifi", net, OCTETS[0], CLIENT4, 1228)
            state["fixture_stage"] = "OWNED_FIXTURE_CLEANUP"
        state["status"] = "PASS"
        state["fixture_stage"] = "COMPLETE"
    finally:
        (out/RECEIPT).write_text(json.dumps(state, indent=2) + "\n")


if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "--serve":
        _, _, o, source, salt, mtu = sys.argv
        serve(int(o), source, int(salt), int(mtu))
    else:
        main()
