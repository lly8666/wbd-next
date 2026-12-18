"""Stock AVD: real system VPN authorization and app-to-root transient TUN FD."""
from pathlib import Path
import json
import os
import re
import secrets
import subprocess
import tempfile
import zipfile

from m0_android_root_fixture import (
    SERIAL, adb, build_identity, emulator, guest, hosted, owned_dhcp, run, wait_for, window,
)
from m0_android_root_dns_policy_check import witnessed_stock_root
from m0_android_root_managed_dns_check import managed_wire

PACKAGE = "org.wbdnext.vpnfdtest"
HERE = Path(__file__).resolve().parent
PROBE = "/data/local/tmp/wbd-vpnfd-owned"
MANIFEST = """<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="org.wbdnext.vpnfdtest">
<uses-sdk android:minSdkVersion="28" android:targetSdkVersion="35"/>
<application android:label="WBD isolated VPN fixture">
<activity android:name=".VpnFdProbe" android:exported="true"/>
<service android:name=".VpnFdProbe$Service" android:permission="android.permission.BIND_VPN_SERVICE" android:exported="true">
<intent-filter><action android:name="android.net.VpnService"/></intent-filter>
</service></application></manifest>"""


def products(tmp):
    sdk = Path(os.environ["ANDROID_HOME"])
    build = sdk / "build-tools/35.0.0"
    android = sdk / "platforms/android-35/android.jar"
    javac = tmp / "VpnFdProbe.java"
    javac.write_bytes((HERE / "m0_android_vpnfd_probe.java").read_bytes())
    classes, dex = tmp / "classes", tmp / "dex"
    classes.mkdir()
    dex.mkdir()
    manifest = tmp / "AndroidManifest.xml"
    manifest.write_text(MANIFEST)
    run("javac", "--release", "8", "-cp", android, "-d", classes, javac)
    run(build/"d8", "--min-api", "28", "--lib", android, "--output", dex, *classes.rglob("*.class"))
    plain, apk, key = (tmp / n for n in ("plain.apk", "probed.apk", "fixture.p12"))
    run(build/"aapt2", "link", "-I", android, "--manifest", manifest, "-o", plain)
    with zipfile.ZipFile(plain, "a", compression=zipfile.ZIP_DEFLATED) as z:
        z.write(dex/"classes.dex", "classes.dex")
    run("keytool", "-genkeypair", "-alias", "owner", "-keystore", key, "-storepass", "android",
        "-keypass", "android", "-dname", "CN=Isolated CI VPN descriptor test", "-keyalg", "RSA", "-noprompt")
    run(build/"apksigner", "sign", "--ks", key, "--ks-pass", "pass:android", "--out", apk, plain)
    run(build/"apksigner", "verify", apk)
    binary = tmp/"vpnfd-probe"
    cc = sdk/"ndk/27.2.12479018/toolchains/llvm/prebuilt/linux-x86_64/bin/x86_64-linux-android28-clang"
    run(cc, "-O2", "-Wall", "-Wextra", "-Werror", HERE/"m0_android_vpnfd_probe.c", "-o", binary)
    return apk, binary


def agree_visible_system_dialog():
    for node in window().iter("node"):
        if node.get("package") == "com.android.vpndialogs" and node.get("resource-id") == "android:id/button1":
            coords = list(map(int, re.findall(r"\d+", node.get("bounds", ""))))
            if len(coords) == 4:
                guest("input", "tap", (coords[0]+coords[2])//2, (coords[1]+coords[3])//2)
                return True
    return False


def main():
    hosted()
    private = Path(os.environ["RUNNER_TEMP"]) / "wbd-vpnfd-private"
    private.mkdir()
    summary = {"status": "FAIL", "scope": "STOCK_AOSP_AVD_AUTHORIZED_FD_ONLY", "stage": "BUILD"}
    try:
        with tempfile.TemporaryDirectory() as d:
            apk, probe = products(Path(d))
            summary["stage"] = "STOCK_AVD_ENFORCING"
            with managed_wire(), owned_dhcp(private), emulator(private, api=36):
                build_identity(api=36)
                adb("install", apk, timeout=35)
                guest("wm", "dismiss-keyguard")
                uid = int(re.search(r"\buid:(\d+)\b", guest("pm", "list", "packages", "-U", PACKAGE))[1])
                assert uid >= 10000
                with witnessed_stock_root(summary):
                    name = "wbd-vpnfd-"+secrets.token_hex(12)
                    adb("push", probe, PROBE)
                    guest("chmod", "0700", PROBE)
                    guest("logcat", "-c")
                    with (private/"root.log").open("w") as log:
                        with subprocess.Popen(["adb","-s",SERIAL,"shell",PROBE,name,str(uid)],
                                              stdout=log,stderr=subprocess.STDOUT) as root:
                            root_log = private/"root.log"
                            wait_for(lambda: "ROOT_READY" in root_log.read_text(), 8, "root not ready")
                            summary["stage"] = "SYSTEM_CONSENT_DIALOG"
                            guest("am","start","-n",PACKAGE+"/.VpnFdProbe","--es","session",name)
                            wait_for(agree_visible_system_dialog, 16, "no stock VPN consent button")
                            summary["stage"] = "ENFORCING_OS_TUN_FD_HANDOFF"
                            root.wait(36)
                    app = guest("logcat","-d","-s","WBDVPNFD:I","*:S")
                    for marker in ("APP_UID_ORDINARY=true","CONSENT_REQUESTED","CONSENT_GRANTED","OS_TUN_ESTABLISHED",
                                   "ROOT_ACKED_OS_TUN","ORDINARY_ORIGINAL_CLOSED"):
                        summary[marker] = marker in app
                    root_text = root_log.read_text()
                    summary["root_authenticated_exact_uid_tun_and_close"] = "ROOT_EXACT_UID_TUN_AND_CLOSE" in root_text
                    summary["root_failure_stage"] = (re.findall(r"FAILED_([A-Z_]+)", root_text) or ["NONE"])[0]
                    summary["app_failure_category"] = (re.findall(r"FIXTURE_FAILED=([A-Za-z]+)", app) or ["NONE"])[0]
                    summary["selinux_still_enforcing"] = guest("getenforce") == "Enforcing"
                    assert root.returncode == 0 and all(summary[k] for k in (
                        "CONSENT_GRANTED","OS_TUN_ESTABLISHED","ROOT_ACKED_OS_TUN","ORDINARY_ORIGINAL_CLOSED",
                        "root_authenticated_exact_uid_tun_and_close","selinux_still_enforcing"))
            summary.update(status="PASS",stage="COMPLETE")
    except (AssertionError, TypeError, OSError, RuntimeError, ValueError, subprocess.TimeoutExpired) as exc:
        summary["failure_category"] = type(exc).__name__
        if summary["stage"] == "BUILD":
            # Build subprocesses contain only public fixture sources and SDK paths.
            print("FIXTURE_BUILD_FAILURE", str(exc)[-1500:])
        (private/"runner-only-error.txt").write_text(repr(exc))
    finally:
        Path("vpnfd-receipt.json").write_text(json.dumps(summary, indent=2)+"\n")
    return summary["status"] != "PASS"


if __name__ == "__main__":
    raise SystemExit(main())
