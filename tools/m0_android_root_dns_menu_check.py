"""Signed Root APK A/B on official Android; UI only, no permission or Connect."""
import hashlib
import json
import os
from pathlib import Path
import sys
import zipfile

import m0_android_root_fixture as f
from m0_android_root_clean_ui import (DNS_MODE_IDS, control, control_role, page_nodes, role_view)

OLD="org.wbdnext.rootclient.h3077qual"
NEW="org.wbdnext.rootclient.h3078qual"


def open_apps(package,apk):
    f.adb("install",apk,timeout=60)
    f.PACKAGE=package
    f.ACTIVITY=package+"/org.wbdnext.rootclient.RootClientActivity"
    f.guest("wm","dismiss-keyguard")
    f.launch_menu()
    f.find_view("M0_CONNECT")


def assert_four_radios():
    # Positives search for the exact visible radios; they do not need
    # to enumerate unrelated controls below them.
    f.click_tab("应用")
    for name in DNS_MODE_IDS.values():
        assert radio(name) is not None


def radio(name):
    return role_view(control_role(name,"android.widget.RadioButton"),scroll=True)


def main():
    f.hosted()
    assert len(sys.argv)==3
    old,new=(Path(arg).resolve(strict=True) for arg in sys.argv[1:])
    marker="assets/native-amd64/managed-dns-policy-v1"
    result={"status":"FAIL","stage":"SIGNED_ASSET_CONTROL","ui_only":True,
            "root_requested":False,"vpn_requested":False,"physical_phone":"NOT_RUN",
            "sha256":{p:hashlib.sha256(x.read_bytes()).hexdigest() for p,x in ((OLD,old),(NEW,new))}}
    out=Path(os.environ["RUNNER_TEMP"])/"h3078-dns-menu-avd"
    out.mkdir(mode=0o700)
    try:
        with zipfile.ZipFile(old) as a,zipfile.ZipFile(new) as b:
            assert marker not in a.namelist()
            assert b.read(marker)==b"ipv4-owned-dns-v1\n"
        result["stage"]="STOCK_ANDROID"
        with f.wire("ethernet"), f.emulator(out,api=36):
            f.build_identity(api=36)
            result["stage"]="H3077_MISSING_CONTROL"
            open_apps(OLD,old)
            pane=page_nodes("应用")
            assert not any(control(pane,n) for n in tuple(DNS_MODE_IDS.values())[1:])
            system=control(pane,DNS_MODE_IDS["system"])
            assert system and all(n.get("class")=="android.widget.TextView" for n in system)
            result["h3077_read_only_system_confirmed"]=True

            result["stage"]="H3078_ALL_APPS_DNS_CONTROLS"
            open_apps(NEW,new)
            f.click_tab("应用")
            assert radio("M0_ALL_APPS").get("checked")=="true"
            assert_four_radios()
            result["root_all_modes_visible"]=list(DNS_MODE_IDS)
            assert radio(DNS_MODE_IDS["system"]).get("checked")=="true"
            f.click(radio(DNS_MODE_IDS["tunnel"]))
            assert radio(DNS_MODE_IDS["tunnel"]).get("checked")=="true"
            assert role_view(control_role("M0_APP_DNS_TUNNEL_IP","android.widget.EditText"),scroll=True) is not None
            f.click(radio(DNS_MODE_IDS["direct"]))
            assert radio(DNS_MODE_IDS["direct"]).get("checked")=="true"
            assert role_view(control_role("M0_APP_DNS_FOLLOW_NETWORK","android.widget.CheckBox"),scroll=True) is not None
            f.click(radio(DNS_MODE_IDS["domain"]))
            assert radio(DNS_MODE_IDS["domain"]).get("checked")=="true"
            assert role_view(control_role("M0_APP_DNS_OFFICIAL_RULES","android.widget.Button"),scroll=True) is not None
            result["root_all_modes_selectable"]=list(DNS_MODE_IDS)

            result["stage"]="ROOT_SELECTED_AND_SYSTEM_SCOPE_CONTROL"
            f.click_tab("应用")
            f.click(radio("M0_SCOPE_SELECTED_APPS"))
            assert radio("M0_SCOPE_SELECTED_APPS").get("checked")=="true"
            # In this scope the full installed-app catalogue precedes DNS.
            # Use the product search field with a fixture-only absent app
            # name, leaving all selected UIDs and preferences unchanged.
            search=control_role("过滤已安装应用（仅本地）","android.widget.EditText")
            f.click(role_view(search,scroll=True))
            f.guest("input","text","zzwbdstockdnsfixtureabsent3078")
            f.click_tab("应用")
            assert role_view(search,scroll=True).get("text")=="zzwbdstockdnsfixtureabsent3078"
            assert_four_radios()
            result["root_selected_modes_visible"]=True
            f.click_tab("应用")
            f.click(radio("M0_SCOPE_DEVICE_VPN"))
            assert radio("M0_SCOPE_DEVICE_VPN").get("checked")=="true"
            pane=page_nodes("应用")
            assert not any(control(pane,n) for n in DNS_MODE_IDS.values())
            result["device_vpn_does_not_show_managed_dns"]=True
            f.click_tab("应用")
            f.click(radio("M0_ALL_APPS"))
            assert radio(DNS_MODE_IDS["domain"]).get("checked")=="true"
            result["root_choice_preserved"]=True
            assert f.guest("id","-u")=="2000"
        result.update(status="PASS",stage="COMPLETE")
    finally:
        Path("h3078-ui-receipt.json").write_text(json.dumps(result,indent=2)+"\n")
        print(json.dumps(result),flush=True)

if __name__=="__main__":
    main()
