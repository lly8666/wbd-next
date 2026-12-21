"""Launcher and settings of the exact APK. No fake grant: su is not exercised here."""
import json
import os
from pathlib import Path
import subprocess
import tempfile

import m0_android_root_fixture as f
from m0_android_root_clean_ui import control, page_nodes, role_view

PACKAGE="org.wbdnext.rootclient.h3106performance"
RETIRED=("M0_TETHER_COMPAT_PICK","M0_TETHER_PACKET_WITNESS","记录一次共享路径","TUN 队列（包）","旧版转发顺序")


def ui(package,screenshot=None,check_full=True):
    previous=(f.PACKAGE,f.ACTIVITY)
    f.PACKAGE=package
    f.ACTIVITY=package+"/org.wbdnext.rootclient.RootClientActivity"
    try:
        f.launch_menu()
        f.find_view("M0_NAV_CONNECT")
        if screenshot:
            screenshot.write_bytes(subprocess.check_output(
                ["adb","-s",f.SERIAL,"exec-out","screencap","-p"],timeout=12))
        if not check_full:
            f.click_tab("设置")
            f.find_view("M0_RECOVERY_FOREGROUND",scroll=True)
            return {"app_launch":True,"settings_accessible":True}
        assert not f.find_view("M0_NAV_CONNECT").get("selected")=="false" or f.app_nodes(f.window())
        f.click_tab("设置")
        advanced=role_view(lambda n:n.get("content-desc")=="M0_ADVANCED_TRANSPORT_TOGGLE",scroll=True)
        f.click(advanced)
        settings=page_nodes("设置")
        applications=page_nodes("应用")
        visible=" ".join((node.get("text") or "")+" "+(node.get("content-desc") or "")
                         for node in settings+applications)
        assert not any(s in visible for s in RETIRED),"retired control found in product UI"
        assert control(applications,"M0_TETHER_SHARING"),"automatic tethering control was removed"
        assert any(n.get("text")=="外层重传" and n.get("checked")=="true" for n in settings)
        f.click_tab("设置")
        select=lambda name:f.find_view("M0_RECOVERY_"+name,scroll=True)
        foreground=select("FOREGROUND")
        assert foreground.get("checked")=="false"
        f.click(foreground)
        background=select("BACKGROUND")
        assert background.get("checked")=="false"
        f.click(background)
        assert select("FOREGROUND").get("checked")=="false"
        assert select("BACKGROUND").get("checked")=="true"
        return {"app_launch":True,"outer_repair_default_on":True,"retired_controls_absent":True,
                "automatic_tether_option_kept":True,"recovery_choices_exclusive":True}
    finally:
        f.PACKAGE,f.ACTIVITY=previous


def main():
    f.hosted()
    out=Path(os.environ["RUNNER_TEMP"])
    with tempfile.TemporaryDirectory(dir=out) as temp, f.wire("ethernet"),f.emulator(Path(temp),api=28):
        assert f.build_identity(api=28)["ro.build.version.sdk"]=="28"
        f.adb("install","-r",Path("candidate/WBD-Root-0.3106-amd64.apk").resolve(),timeout=65)
        f.guest("wm","dismiss-keyguard")
        result=ui(PACKAGE,Path("h3106-android9-home.png"),check_full=False)
        Path("h3106-android9-smoke.json").write_text(json.dumps({"result":"PASS","api":28,**result})+"\n")


if __name__=="__main__":
    main()
