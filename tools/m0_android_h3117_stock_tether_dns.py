"""Owned Android 16 stock tether DNS: exact signed client, off/on/off/Stop."""
import hashlib
import json
import os
from contextlib import ExitStack, contextmanager
from pathlib import Path
import re
import tempfile
import zipfile

import m0_android_h3096_tether_data as t
import m0_android_root_fixture as f
from m0_android_h3095_tether_check import probe
from m0_android_h3107_ui import ui
from m0_android_root_managed_dns_check import ManagedZone, EXCLUDED_PACKAGE

PACKAGE = "org.wbdnext.rootclient.h3117v6"
SOURCE = "ade3ebc79c41d2a665851ae8af84953f45258060"
APK = Path("candidate/WBD-Root-0.3117-amd64.apk").resolve()
LINUX = Path("linux-peer").resolve()


@contextmanager
def stock_dns(down, net):
    handle = int(net["network_handle"])
    # Only in this pinned AOSP API 36 fixture. The actual reply is verified.
    assert handle & 0xffffffff == 0xcafed00d
    with ExitStack() as cleanup:
        f.guest("ndc", "tether", "start")
        cleanup.callback(f.guest, "ndc", "tether", "stop")
        f.guest("ndc", "tether", "interface", "add", down)
        cleanup.callback(f.guest, "ndc", "tether", "interface", "remove", down)
        f.guest("ip", "-6", "addr", "replace", t.V6+"1/64", "dev", down, "nodad")
        f.guest("ndc", "tether", "dns", "set", str(handle >> 32), f.SERVER6)
        pids = f.guest("pidof", "dnsmasq").split()
        assert len(pids) == 1 and pids[0].isdigit(), "stock tether DNS process not identified"
        status = f.guest("cat", "/proc/"+pids[0]+"/status")
        assert re.search(r"(?m)^Uid:\s+1052\s+1052\s+1052\s+1052$", status), "not stock dns_tether"
        yield


def check_dns(client, name, rr, expected, transport):
    answer = f.ns(client, "dig", "-4", "@"+t.APPD, "+noall", "+comments", "+answer",
                  "+time=4", "+tries=1", "+tcp" if transport == "tcp" else "+notcp",
                  name, rr, timeout=7)
    assert "status: NOERROR" in answer, (name, rr, transport, answer)
    records = [line.split()[-1] for line in answer.splitlines() if line and not line.startswith(";")]
    assert records == ([expected] if expected else []), (name, rr, transport, records)
    if not expected:
        assert "ANSWER: 0," in answer, answer


def normal_dns(client, phase, log):
    for transport in ("udp", "tcp"):
        name = "h3117-"+phase+"-"+transport+".uidpair.m0.test."
        for rr, expected in (("A", "198.18.0.53"), ("AAAA", "2001:db8:79::53")):
            check_dns(client, name, rr, expected, transport)
        assert name.rstrip(".") in log.read_text(), "owned IPv6 authority saw no stock request"
    return "A_AND_AAAA_VIA_GATEWAY_UDP_TCP_AND_IPV6_UPSTREAM"


def managed_dns(client, zone, log):
    name = "global."+zone.selected_nonce+".m0.test."
    for transport in ("udp", "tcp"):
        check_dns(client, name, "A", t.OK_DNS, transport)
        check_dns(client, name, "AAAA", None, transport)
    assert name.rstrip(".") not in log.read_text(), "opted-in DNS reached the physical authority"
    return "TUNNEL_A_ONLY_UDP_TCP"


def setup_candidate(work):
    manifest = json.loads(Path("candidate/source.json").read_text())
    assert manifest["source_sha"] == SOURCE and manifest["go_arch"] == "amd64"
    with zipfile.ZipFile(APK) as z:
        assert z.read("assets/native-amd64/SOURCE").decode().strip() == SOURCE
        for name, entry in (("wbd-v4-client", "wbd-v4-client-amd64"),
                            ("libwbd_engine.so", "libwbd_engine-amd64.so")):
            data = z.read("assets/native-amd64/"+entry)
            assert hashlib.sha256(data).hexdigest() == manifest["sha256"][name]
            (work/name).write_bytes(data)


def main(report):
    assert os.environ.get("GITHUB_ACTIONS") == "true"
    assert os.environ.get("RUNNER_ENVIRONMENT") == "github-hosted"
    assert os.environ.get("GITHUB_REF") == "refs/heads/fix/android-ipv6-tether-isolation"
    assert os.environ["GITHUB_SHA"] == f.run("git", "rev-parse", "HEAD").strip()
    with tempfile.TemporaryDirectory(prefix="wbd-owned-h3117-") as td:
        work = Path(td)
        setup_candidate(work)
        private = work/"keys"
        private.mkdir(mode=0o700)
        t.keys(private)
        report["stage"] = "STOCK_ANDROID_WIFI_LINK"
        with t.managed_wire(), t.own_advertised_dns(work, dual_answers=True) as (dhcp, authority), \
                f.emulator(work, "wifi", True, api=36):
            assert f.build_identity(api=36)["ro.build.version.sdk"] == "36"
            assert "Success" in f.adb("install", "-r", APK, timeout=65)
            f.guest("wm", "dismiss-keyguard")
            report["ui"] = ui(PACKAGE)
            with t.using_fixture_adbd() as enforce, ExitStack() as live:
                assert enforce == "Enforcing"
                f.guest("settings", "put", "global", "private_dns_mode", "off")
                link = f.witness_links({}, dhcp, require_ipv6=True, medium="wifi")
                left, right = work/"left", work/"right"
                left.mkdir()
                right.mkdir()
                net = t.android_network(work, left, link["guest_iface"], "wifi")
                excepted = t.android_network(work, right, link["guest_iface"], "wifi", EXCLUDED_PACKAGE)
                uid = f.guest("stat", "-c", "%u", "/data/user/0/"+PACKAGE)
                assert uid.isdecimal() and len({uid, net["uid"], excepted["uid"]}) == 3
                exclusions = ",".join(map(str, sorted((int(uid), int(excepted["uid"])))))
                appdir = "/data/user/0/"+PACKAGE+"/files"
                f.guest("mkdir", "-p", appdir)
                f.guest("chown", uid+":"+uid, appdir)
                snapfile = appdir+"/wbd-tether-"+"76"*16+".state"
                guest = "/data/local/tmp/h3117-owned"
                f.guest("mkdir", "-m", "700", guest)
                live.callback(f.guest, "rm", "-rf", guest)
                for name in ("wbd-v4-client", "libwbd_engine.so", "route-key.hex", "cert.pem", "password"):
                    f.adb("push", work/name if (work/name).is_file() else private/name, guest+"/"+name, timeout=40)
                    f.guest("chmod", "700" if name == "wbd-v4-client" else "600", guest+"/"+name)
                f.adb("push", Path(os.environ["RUNNER_TEMP"])/"h3096-android-wire", guest+"/testwire", timeout=35)
                f.guest("chmod", "700", guest+"/testwire")
                t.install_typed_roster_probe(guest)
                f.ns(f.SERVER, "ip", "-6", "addr", "add", t.OUTER6+"/64", "dev", "wan0", "nodad")
                with t.downstream_guest(guest, work) as (down, index, clients), \
                        t.physical_forward(down, link["guest_iface"], True), stock_dns(down, net):
                    client, local6 = t.add_client(clients, 0, require_v6=False)
                    direct6 = local6 and t.ping(client, t.OUTER6, required=None)
                    report["downstream_ipv6_fixture"] = "POSITIVE" if direct6 else "NO_AVD_DOWNSTREAM_IPV6_BASELINE"
                    report["stage"] = "BASELINE_STOCK_DNS_AND_IPV6"
                    report["before"] = normal_dns(client, "before", authority)
                    if direct6:
                        assert t.ping(client, t.OUTER6)
                    t.typed_roster(guest, down, "Wi-Fi", True)
                    t.snap(snapfile, uid, down, index, False, 16, 2)
                    zone = ManagedZone(work, "tunnel")
                    with zone.authorities(), t.carrier_reset(6), ExitStack() as conn:
                        server_log = work/"server.log"
                        srv = t.start(conn, ["sudo", "-n", "ip", "netns", "exec", f.SERVER, "env",
                            "LD_LIBRARY_PATH="+str(LINUX), str(LINUX/"wbd-v4-server"),
                            "--raw-interface", "wan0", "--local-ip", t.OUTER6, "--local-port", "53",
                            "--tun-name", t.SERVER_TUN, "--tun-ipv4", t.TARGET+"/24",
                            "--lease-pool", "10.66.0.128/25", "--route-key-hex-file", str(private/"route-key.hex"),
                            "--users-file", str(private/"users.json"), "--tls-cert", str(private/"cert.pem"),
                            "--tls-key", str(private/"key.pem"), "--server-name", t.TLS_NAME,
                            "--mode", "shared"], server_log)
                        t.ready(srv, server_log, "V4_PUBLIC_MIXED_MULTI_SERVER_READY")
                        report["stage"] = "PHONE_ORIGINATED_OUTER_IPV6"
                        with t.owner(work, guest, net, zone, snapfile, 44915, exclusions, False,
                                     True, fixed6=True, test_roster=True) as detail:
                            assert "V4_PUBLIC_ACTUAL_PEER_SYNACK_MSS" in detail.read_text()
                            report["outer"] = "SELECTED_NETWORK_IPV6_AUTHENTICATED_READY_FIXED6"
                            report["stage"] = "UNMANAGED_STOCK_DNS_AND_APP_GUARD"
                            f.wait_for(lambda: "V4_PUBLIC_ANDROID_TETHER_AUTO_OFF" in detail.read_text(),
                                       10, "no opt-out receipt")
                            if direct6:
                                assert t.ping(client, t.OUTER6)
                            report["unmanaged"] = normal_dns(client, "unmanaged", authority)
                            probe(net, "global", zone.selected_nonce, t.OK_DNS, explicit=True)
                            report["ordinary_phone_dns"] = "WBD_TUNNEL_A_ONLY_WITH_REAL_APP_UID"
                            report["stage"] = "MANAGED_WIFI_AND_IPV6_BOUNDARY"
                            t.snap(snapfile, uid, down, index, True, 16, 2)
                            t.scope_ready(detail)
                            report["managed"] = managed_dns(client, zone, authority)
                            if direct6:
                                assert not t.ping(client, t.OUTER6, required=False)
                                report["managed_ipv6"] = "EXTERNAL_ICMPV6_BLOCKED_SAME_ENDPOINT"
                            else:
                                report["managed_ipv6"] = "NOT_RUN_WITHOUT_POSITIVE_AVD_BASELINE"
                            report["stage"] = "LIVE_RELEASE_AND_STOP"
                            offset = len(detail.read_text())
                            t.snap(snapfile, uid, down, index, False, 16, 2)
                            f.wait_for(lambda: "V4_PUBLIC_ANDROID_TETHER_AUTO_OFF" in detail.read_text()[offset:],
                                       14, "tether scope not withdrawn")
                            if direct6:
                                assert t.ping(client, t.OUTER6)
                            report["live_release"] = normal_dns(client, "release", authority)
                    if direct6:
                        assert t.ping(client, t.OUTER6)
                    report["stop"] = normal_dns(client, "stop", authority)
                    for family in ("-4", "-6"):
                        assert not re.search(r"(?m)^(838[2-9]|839[0-6]):", f.guest("ip", family, "rule", "show"))
    report.update(stage="COMPLETE", status="PASS")


if __name__ == "__main__":
    report = dict(status="FAIL", product=SOURCE, physical_hardware=False, android_api=36)
    try:
        main(report)
    except Exception as exc:
        report["error"] = repr(exc)[-2000:]
        raise
    finally:
        print("H3117_WITNESS", json.dumps(report, ensure_ascii=False), flush=True)
        Path("h3117-device.json").write_text(json.dumps(report, indent=2)+"\n")
