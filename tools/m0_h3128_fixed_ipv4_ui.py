"""Run the H3128 server-profile editor in this job's offline stock emulator."""
import json
import os
from pathlib import Path
import re
import sys
import zipfile

import m0_android_root_fixture as fx


def edit(field, value):
    fx.click(fx.find_view(field, scroll=True))
    fx.guest("input", "keycombination", "KEYCODE_CTRL_LEFT", "KEYCODE_A")
    fx.guest("input", "keyevent", "KEYCODE_DEL")
    if value:
        fx.guest("input", "text", value)
    if "mInputShown=true" in fx.guest("dumpsys", "input_method", timeout=12):
        fx.guest("input", "keyevent", "KEYCODE_BACK")


def check_field(expected):
    node = fx.find_view("M0_EXPECTED_LEASE4", scroll=True)
    assert node.get("class") == "android.widget.EditText"
    assert node.get("text", "") == expected, ("IPv4 editor readback", expected, node.get("text"))


def save_status(expected):
    fx.click(fx.find_view("M0_PROFILE_SAVE", scroll=True))
    fx.wait_for(lambda: any(expected in n.get("text", "") for n in fx.app_nodes(fx.window())),
                12, "profile save status missing: " + expected)


def restart():
    fx.guest("am", "force-stop", fx.PACKAGE)
    fx.launch_menu()
    fx.click_tab("服务器")


def main():
    apk, source = Path(sys.argv[1]), sys.argv[2]
    assert os.environ.get("GITHUB_ACTIONS") == "true"
    assert os.environ.get("RUNNER_ENVIRONMENT") == "github-hosted"
    assert re.fullmatch("[0-9a-f]{40}", source)
    assert {x["ifname"] for x in json.loads(fx.run("ip", "-j", "link", "show"))} == {"lo"}
    assert [v.strip() for v in fx.run("adb", "devices").splitlines()[1:] if v.strip()] == ["emulator-5566\tdevice"]
    fx.SERIAL = "emulator-5566"
    assert fx.PACKAGE == "org.wbdnext.rootclient.uitest"
    build = fx.build_identity(api=35)
    assert fx.guest("getenforce") == "Enforcing"
    with zipfile.ZipFile(apk) as z:
        assert "classes.dex" in z.namelist()
        assert not any(n.startswith(("lib/", "assets/native-", "assets/apptrace")) for n in z.namelist())
    fx.adb("install", apk, timeout=80)
    fx.launch_menu()
    fx.click_tab("服务器")
    check_field("")
    print("PASS real server settings: blank initial IPv4", flush=True)
    for field, value in (
        ("M0_PROFILE_NAME", "IPv4-UI-CI"),
        ("M0_SERVER_ADDRESS", "192.0.2.71"),
        ("M0_SERVER_SNI", "example.test"),
        ("M0_USERNAME", "fixture"),
        ("M0_PASSWORD", "fixture-only-password"),
        ("M0_ROUTE_KEY", "Abc12345"),
    ):
        edit(field, value)
    fixed = "10.67.0.42"
    edit("M0_EXPECTED_LEASE4", fixed)
    check_field(fixed)
    save_status("已保存槽位1：IPv4-UI-CI")
    restart()
    check_field(fixed)
    assert fx.find_view("M0_PROFILE_NAME", scroll=True).get("text") == "IPv4-UI-CI"
    print("PASS fixed IPv4 saved and restored across process restart", flush=True)
    edit("M0_EXPECTED_LEASE4", "203.0.113.42")
    save_status("保存失败")
    restart()
    check_field(fixed)
    print("PASS invalid IPv4 does not replace the saved profile", flush=True)
    edit("M0_EXPECTED_LEASE4", "")
    check_field("")
    save_status("已保存槽位1：IPv4-UI-CI")
    restart()
    check_field("")
    assert fx.guest("id", "-u") == "2000" and fx.guest("getenforce") == "Enforcing"
    print(json.dumps({"source": source, "status": "PASS", "api": build["ro.build.version.sdk"],
                      "abi": build["ro.product.cpu.abi"], "fixed_ipv4_restarted": True,
                      "invalid_ipv4_preserved": True, "clear_restarted": True, "native_payload": False,
                      "connected": False}))


if __name__ == "__main__":
    main()
