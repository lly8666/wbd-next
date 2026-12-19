"""Inspect the installed Root APK's opt-in VPN and sharing entries in stock Android."""
from pathlib import Path
import json, os, re, sys
from m0_android_root_fixture import adb, emulator, guest, hosted, owned_dhcp, wait_for, window, wire

APK=Path(sys.argv[1])
ENTRY_CHECK=len(sys.argv)==3
PACKAGE=sys.argv[2] if ENTRY_CHECK else "org.wbdnext.rootclient.h3053"

def node(label, package=PACKAGE):
    return next((item for item in window().iter("node")
                 if item.get("package")==package and
                 (item.get("content-desc")==label or item.get("resource-id")==label)),None)

def tap(item):
    numbers=list(map(int,re.findall(r"\d+",item.get("bounds",""))))
    assert len(numbers)==4 and numbers[2]>numbers[0] and numbers[3]>numbers[1]
    guest("input","tap",(numbers[0]+numbers[2])//2,(numbers[1]+numbers[3])//2)

def check_sharing_entry():
    tap(wait_for(lambda:node("M0_NAV_APPS"),10,"Apps page missing"))
    sizes=re.findall(r"(\d+)x(\d+)",guest("wm","size"))
    width,height=map(int,sizes[-1])
    for _ in range(6):
        tree=window()
        hits={n.get("content-desc"):n for n in tree.iter("node") if n.get("package")==PACKAGE}
        share=hits.get("M0_TETHER_SHARING")
        if share is not None and hits.get("M0_TETHER_DOWNSTREAM") is not None:
            assert share.get("enabled")=="true","stock API36 sharing observer not available"
            tap(share)
            wait_for(lambda: next((n.get("enabled")=="true" for n in window().iter("node")
                                  if n.get("package")==PACKAGE and n.get("content-desc")=="M0_TETHER_DOWNSTREAM"),False),
                     8,"the downstream control did not enable")
            tap(wait_for(lambda:node("M0_TETHER_SHARING"),8,"sharing setting missing after selection"))
            return
        guest("input","swipe",width//2,height*3//4,width//2,height//3,350)
    raise AssertionError("actual sharing controls missing from Apps page")

def main():
    hosted()
    out=Path(os.environ["RUNNER_TEMP"])/"root-vpn-ui"
    out.mkdir()
    result={"status":"FAIL","stage":"STOCK_AVD","scope":"ACTUAL_SIGNED_ROOT_APK_CONSENT_DENIAL_ONLY"}
    try:
        with wire("ethernet"),owned_dhcp(out),emulator(out,api=36):
            adb("install",APK,timeout=55)
            if ENTRY_CHECK:
                result["stage"]="PACKAGE_MANAGER_COMPONENT"
                services=guest("cmd","package","query-services","--brief","-a","android.net.VpnService","-p",PACKAGE)
                expected=PACKAGE+"/org.wbdnext.rootclient.RootDeviceVpnService"
                assert any(line.strip()==expected for line in services.splitlines()),"signed APK does not resolve the actual Java VPN service"
                result["canonical_vpn_component"]=True
            guest("wm","dismiss-keyguard")
            guest("am","start","-n",PACKAGE+"/org.wbdnext.rootclient.RootClientActivity")
            result["stage"]="IDENTIFY_DEFAULT_AND_OPT_IN"
            wait_for(lambda:node("M0_CONNECT") is not None,15,"default App connection button missing")
            result["default_app_button"]=True
            item=node("M0_DEVICE_VPN_CONNECT")
            assert item is not None,"optional device VPN button missing"
            result["separate_opt_in_button"]=True
            tap(item)
            result["stage"]="SYSTEM_CONSENT"
            wait_for(lambda:node("android:id/button2","com.android.vpndialogs") is not None,15,"system VPN deny button missing")
            result["stock_system_dialog"]=True
            tap(node("android:id/button2","com.android.vpndialogs"))
            wait_for(lambda:node("M0_CONNECT") is not None,10,"App did not resume after cancel")
            services=guest("dumpsys","activity","services",PACKAGE)
            result["no_root_or_vpn_service_after_denial"]="ServiceRecord" not in services
            assert result["no_root_or_vpn_service_after_denial"]
            if ENTRY_CHECK:
                result["stage"]="SHARING_CONTROLS"
                result["scope"]="SIGNED_COMPONENT_UI_AND_CONSENT_DENIAL_NO_ROOT_NO_TETHER_TRAFFIC"
                check_sharing_entry()
                result["sharing_checkbox_and_downstream"]=True
            result.update(status="PASS",stage="COMPLETE")
    except (AssertionError,RuntimeError,TimeoutError,ValueError) as exc:
        result["failure_category"]=type(exc).__name__
        print("Android CLI/UI qualification stopped:",result["stage"],str(exc))
    finally:
        Path("root-vpn-ui-receipt.json").write_text(json.dumps(result,indent=2)+"\n")
    return result["status"]!="PASS"

if __name__=="__main__":
    raise SystemExit(main())
