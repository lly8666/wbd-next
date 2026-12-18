"""Source-locked standalone launcher acceptance, never a root or business test."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import xml.etree.ElementTree as ET
import zipfile

import m0_android_root_fixture as fixture

PACKAGE="org.wbdnext.rootclient.modes"
ACTIVITY=PACKAGE+"/org.wbdnext.rootclient.RootClientActivity"


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--apk",required=True,type=Path)
    p.add_argument("--apk-sha256",required=True)
    p.add_argument("--source",required=True)
    p.add_argument("--build-tools",required=True,type=Path)
    p.add_argument("--serial",required=True)
    p.add_argument("--adb-port",required=True,type=int)
    p.add_argument("--receipt",required=True,type=Path)
    check=p.add_mutually_exclusive_group()
    check.add_argument("--full",action="store_true",help="Also verify ordinary profile Save/reopen and H3044 DNS/routing UI")
    check.add_argument("--managed-dns-menu",choices=("capable","unavailable"),
                      help="Verify current per-mode DNS controls only; require an independently selected APK capability")
    check.add_argument("--managed-dns-persistence",action="store_true",
                       help="Verify H3047 exact APK dormant DNS fields through real Save/reopen")
    opts=p.parse_args()
    package="org.wbdnext.rootclient.h3047" if opts.managed_dns_persistence else PACKAGE
    # Standalone mode accepts only a locally isolated, exclusively owned
    # emulator inventory. Never send these operations to a connected phone.
    assert re.fullmatch(r"emulator-55[0-9]{2}",opts.serial)
    assert 5050<=opts.adb_port<=5099
    assert re.fullmatch(r"[0-9a-f]{40}",opts.source)
    assert re.fullmatch(r"[0-9a-f]{64}",opts.apk_sha256)
    receipt={"schema":"M0_ANDROID_STANDALONE_UI_V1","source":opts.source,
             "apk_sha256":opts.apk_sha256,"scope":"STOCK_API35_X64_UNPRIVILEGED_MENU_ONLY",
             "root_manager":"NOT_RUN","app_root_connect":"NOT_RUN","business":"NOT_RUN","status":"FAIL"}
    stage="AUTHENTIC_ARTIFACT"
    try:
        apk=opts.apk.resolve(strict=True)
        assert apk.stat().st_size<=32*1024*1024
        assert hashlib.sha256(apk.read_bytes()).hexdigest()==opts.apk_sha256
        with zipfile.ZipFile(apk) as z:
            assert z.getinfo("assets/native-amd64/SOURCE").file_size<=128
            assert z.read("assets/native-amd64/SOURCE").decode("ascii").strip()==opts.source
        fixture.run(opts.build_tools/"apksigner","verify",apk,timeout=35)
        actual=fixture.run(opts.build_tools/"aapt2","dump","badging",apk,timeout=18)
        assert "package: name='"+package+"'" in actual
        assert "launchable-activity: name='org.wbdnext.rootclient.RootClientActivity'" in actual
        stage="OWNED_STOCK_AVD"
        links=json.loads(fixture.run("ip","-j","link","show"))
        assert {x["ifname"] for x in links}=={"lo"}
        os.environ["ADB_SERVER_SOCKET"]="tcp:127.0.0.1:"+str(opts.adb_port)
        os.environ["ANDROID_ADB_SERVER_PORT"]=str(opts.adb_port)
        inventory=fixture.run("adb","devices").splitlines()
        assert [x.strip() for x in inventory[1:] if x.strip()]==[opts.serial+"\tdevice"]
        fixture.SERIAL=opts.serial
        fixture.PACKAGE=package
        fixture.ACTIVITY=package+"/org.wbdnext.rootclient.RootClientActivity"
        assert fixture.guest("id","-u")=="2000" and fixture.guest("getenforce")=="Enforcing"
        assert fixture.guest("getprop","ro.kernel.qemu")=="1"
        build=fixture.build_identity()
        assert build["ro.build.version.sdk"]=="35" and build["ro.product.cpu.abi"]=="x86_64"
        receipt["owned_stock_guest"]=True
        stage="SIGNED_APP_INSTALL"
        fixture.adb("install","-r",apk,timeout=80)
        fixture.guest("input","keyevent","KEYCODE_WAKEUP")
        stage="REAL_LAUNCHER"
        fixture.launch_menu()
        if opts.full:
            stage="PROFILE_SAVE_REOPEN"
            profile=fixture.ui_profile_roundtrip(check_defaults=True)
            assert profile["saved"] is True and profile["reopened"] is True
            receipt["profile_save_reopen"]=True
        stage="UI_CONTROLS"
        from m0_android_root_clean_ui import (
            qualify_clean_ui,qualify_managed_dns_ui,qualify_managed_dns_persistence,qualify_transport_ui,
        )
        if opts.managed_dns_persistence:
            readback=qualify_managed_dns_persistence()
        elif opts.managed_dns_menu:
            readback=qualify_managed_dns_ui(opts.managed_dns_menu=="capable")
        else:
            readback=qualify_clean_ui() if opts.full else qualify_transport_ui(all_modes=True)
        receipt["ui"]=readback
        stage="ORDINARY_STATE_AFTER_UI"
        assert fixture.guest("id","-u")=="2000" and fixture.guest("getenforce")=="Enforcing"
        receipt["adb_uid_after"]=2000
        receipt["status"]=readback["status"]
        stage="COMPLETE"
    except (AssertionError,RuntimeError,TimeoutError,ValueError,KeyError,OSError,zipfile.BadZipFile,subprocess.TimeoutExpired,ET.ParseError):
        pass
    finally:
        receipt["stage"]=stage
        opts.receipt.write_text(json.dumps(receipt,ensure_ascii=False,indent=2)+"\n",encoding="utf-8")
        print("M0_ANDROID_UI_ONLY",receipt["status"],stage)
    return 0 if receipt["status"]=="PASS" else 1


if __name__=="__main__":
    raise SystemExit(main())
