"""Signed Android entry and product VPN service with own authenticated endpoint.

On stock AOSP, an ordinary APK cannot request a root grant from test adbd.
The consent is the APK's real UI. The later native owner is started by the
existing owned-fixture CLI: this does not qualify a phone's Root Manager.
"""
import hashlib
from ipaddress import ip_address, ip_network
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
import zipfile

import m0_android_root_fixture as f
from m0_android_root_business import LEASES, android_network, qualified_service
from m0_android_root_dns_policy_check import witnessed_stock_root
from m0_android_root_managed_dns_check import managed_wire
from m0_android_vpnfd_business import SystemVPNCase, product_status

PACKAGE = "org.wbdnext.rootclient.h3076qual"
APP = PACKAGE + "/org.wbdnext.rootclient.RootClientActivity"
VPN = PACKAGE + "/org.wbdnext.rootclient.RootDeviceVpnService"
ROLES = ("M0_ALL_APPS", "M0_SCOPE_SELECTED_APPS", "M0_SCOPE_DEVICE_VPN")


def read_scope(role):
    f.click_tab("应用")
    for name in ROLES:
        node = f.find_view(name, scroll=True)
        assert node.get("class") == "android.widget.RadioButton"
        assert (node.get("checked") == "true") == (name == role)


def choose_scope(role):
    f.click_tab("应用")
    f.click(f.find_view(role, scroll=True))
    read_scope(role)


def dialog(button):
    return next((n for n in f.window().iter("node")
                 if n.get("package") == "com.android.vpndialogs"
                 and n.get("resource-id") == "android:id/" + button), None)


def await_consent(button):
    f.click_tab("连接")
    f.click(f.find_view("M0_CONNECT", scroll=True))
    f.wait_for(lambda: dialog(button) is not None, 18, "real Android VPN consent button unavailable")
    f.click(dialog(button))
    f.wait_for(lambda: any(n.get("content-desc") == "M0_CONNECT" for n in f.app_nodes(f.window())),
               16, "WBD did not regain its screen")


def no_owner_service():
    return "ServiceRecord" not in f.guest("dumpsys", "activity", "services", PACKAGE)


class ProductVpn(SystemVPNCase):
    def launch(self, out, client):
        self.receipt["phase"] = "NATIVE_VPN_PEER_LISTEN"
        def listening():
            if client.poll() is not None:
                raise RuntimeError("native owner exited before VPN handoff")
            return "WBD_ANDROID_SYSTEM_VPN_PEER_READY" in (out/"android-root-client.log").read_text()
        f.wait_for(listening, 20, "native VPN peer not listening")
        self.receipt["phase"] = "SIGNED_PRODUCT_VPNSERVICE"
        # Standard service start on the owned root AOSP guest, using the app
        # UID/session pairing. The service itself still requires OS consent.
        reply = f.guest("am", "start-foreground-service", "-n", VPN,
                        "--es", "device_vpn_session", self.session)
        assert "Error" not in reply

    def tun_name(self, _out):
        self.receipt["phase"] = "READ_BACK_OS_OWNED_TUN"
        assert "RootDeviceVpnService" in f.guest("dumpsys", "activity", "services", PACKAGE)
        interfaces = [dev for dev, ip in re.findall(
            r"^[0-9]+:\s+(\S+)\s+inet\s+(\d+(?:[.]\d+){3})/32",
            f.guest("ip", "-4", "-o", "addr", "show"), re.M) if ip_address(ip) in ip_network(LEASES)]
        tun, = interfaces
        assert re.fullmatch(r"tun[0-9]+", tun)
        return tun

    def stop(self):
        f.guest("am", "force-stop", PACKAGE)


def main():
    f.hosted()
    f.PACKAGE, f.ACTIVITY = PACKAGE, APP
    android = Path(os.environ["ANDROID_NATIVE_PATH"]).resolve(strict=True)
    linux = Path(os.environ["LINUX_NATIVE_PATH"]).resolve(strict=True)
    output = Path(os.environ["RUNNER_TEMP"]) / "h3076-owned"
    output.mkdir()
    apk = android / "wbd-root-debug.apk"
    digest = hashlib.sha256(apk.read_bytes()).hexdigest()
    receipt = dict(status="FAIL", stage="SOURCE_LOCK", source=os.environ["GITHUB_SHA"],
                   apk_sha256=digest, scope="STOCK_AOSP36_SIGNED_ENTRY_AND_PRODUCT_VPN_SERVICE",
                   root_manager_app_launch="NOT_RUN", physical="NOT_RUN")
    out = output / "tcp-udp"
    out.mkdir()
    try:
        with zipfile.ZipFile(apk) as z:
            prefix = "assets/native-amd64/"
            assert z.read(prefix+"SOURCE").decode().strip() == receipt["source"]
            for member, native in (("wbd-v4-client-amd64", "wbd-v4-client"),
                                   ("libwbd_engine-amd64.so", "libwbd_engine.so")):
                assert z.read(prefix+member) == (android/native).read_bytes()
        with managed_wire(), f.owned_dhcp(output) as dhcp, f.emulator(output, "wifi", True, api=36):
            f.build_identity(api=36)
            assert f.guest("id", "-u") == "2000" and f.guest("getenforce") == "Enforcing"
            f.adb("install", apk, timeout=55)
            f.guest("wm", "dismiss-keyguard")
            receipt["stage"] = "SIGNED_APP_SCOPE_CHOICES"
            assert VPN in f.guest("cmd", "package", "query-services", "--brief",
                                  "-a", "android.net.VpnService", "-p", PACKAGE)
            f.launch_menu()
            # Check the same UI connecting two UID modes without requesting
            # OS VPN permission. Empty peer makes both stop before Root.
            for index, role in enumerate(ROLES[:2]):
                if index == 0:
                    read_scope(role)
                else:
                    choose_scope(role)
                f.click_tab("连接")
                f.click(f.find_view("M0_CONNECT", scroll=True))
                f.wait_for(lambda: any("连接未开始" in n.get("text", "") for n in f.app_nodes(f.window())),
                           12, "Root mode did not return its normal validation")
                assert dialog("button1") is None and no_owner_service()
            choose_scope(ROLES[2])
            receipt["exclusive_scopes_and_root_no_vpn_consent"] = True
            receipt["stage"] = "SYSTEM_SCOPE_SAVE_AND_REOPEN"
            settings = f.ui_profile_roundtrip()
            assert settings["saved"] and settings["reopened"]
            read_scope(ROLES[2])
            receipt["scope_saved_and_reopened"] = True
            # Reset only the disposable guest's test package, then exercise
            # denial and grant without presenting an invalid fixture server.
            assert f.guest("pm", "clear", PACKAGE).strip() == "Success"
            f.launch_menu()
            choose_scope(ROLES[2])
            f.click_tab("服务器")
            f.click(f.find_view("M0_TLS_VERIFY", scroll=True))
            receipt["stage"] = "REAL_VPN_CONSENT_DENY"
            await_consent("button2")
            assert no_owner_service()
            receipt["real_dialog_denied_without_owner"] = True
            receipt["stage"] = "REAL_VPN_CONSENT_ACCEPT"
            await_consent("button1")
            assert no_owner_service(), "blank profile must not launch the root owner"
            receipt["real_dialog_accepted"] = True
            uid = int(re.search(r"\buid:(\d+)\b", f.guest("pm", "list", "packages", "-U", PACKAGE))[1])
            with witnessed_stock_root(receipt):
                receipt["stage"] = "AUTHENTICATED_OWNED_TCP_UDP"
                link = f.witness_links({}, dhcp, require_ipv6=False, medium="wifi")
                with tempfile.TemporaryDirectory() as tmp:
                    network = android_network(output, Path(tmp), link["guest_iface"], "wifi")
                    vpn = ProductVpn(uid, network, receipt)
                    business = qualified_service(out, linux, android/"wbd-v4-client", android/"libwbd_engine.so",
                                                 link["guest_iface"], "normal4", network, route_case=vpn,
                                                 outer_mtu=1350, fixture_exit={})
                    assert business["family"] == 4 and business["stop"]["owned_tuns_removed"]
                    receipt["kernel_and_tunnel"] = {
                        "ordinary_ipv4_tcp_udp": business["tcp_udp"], "owned_tuns_removed": True,
                        "route_owner": "SIGNED_WBD_ROOT_DEVICE_VPN_SERVICE",
                        "native_launcher": "EXACT_SOURCE_STOCK_GUEST_TEST_CLI",
                    }
            assert f.guest("id", "-u") == "2000" and f.guest("getenforce") == "Enforcing"
        receipt.update(status="PASS", stage="COMPLETE")
    except (AssertionError, KeyError, OSError, RuntimeError, ValueError, subprocess.TimeoutExpired) as exc:
        receipt["failure_category"] = type(exc).__name__
        (output/"runner-only-error.txt").write_text(repr(exc))
        if (out/"android-root-client.log").exists():
            log = (out/"android-root-client.log").read_text(errors="replace")
            receipt["first_native_failure"] = product_status(log)
            receipt["private_peer_ready"] = "WBD_ANDROID_SYSTEM_VPN_PEER_READY" in log
            receipt["native_ready"] = "V4_ORIGINAL_GO_CLIENT_NATIVE_READY" in log
        print("H3076", receipt["stage"], receipt.get("phase", ""), receipt["failure_category"], str(exc)[:180])
    finally:
        Path("h3076-vpn-scope-receipt.json").write_text(json.dumps(receipt, indent=2)+"\n")
    return int(receipt["status"] != "PASS")


if __name__ == "__main__":
    raise SystemExit(main())
