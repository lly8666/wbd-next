"""Identify actual signed Root APK's separate opt-in consent action and deny it."""
from pathlib import Path
import json, os, re, sys
from m0_android_root_fixture import adb, emulator, guest, hosted, owned_dhcp, wait_for, window, wire

APK=Path(sys.argv[1])
PACKAGE="org.wbdnext.rootclient.h3053"

def node(label, package=PACKAGE):
    return next((item for item in window().iter("node")
                 if item.get("package")==package and
                 (item.get("content-desc")==label or item.get("resource-id")==label)),None)

def tap(item):
    numbers=list(map(int,re.findall(r"\d+",item.get("bounds",""))))
    assert len(numbers)==4 and numbers[2]>numbers[0] and numbers[3]>numbers[1]
    guest("input","tap",(numbers[0]+numbers[2])//2,(numbers[1]+numbers[3])//2)

def main():
    hosted()
    out=Path(os.environ["RUNNER_TEMP"])/"root-vpn-ui"
    out.mkdir()
    result={"status":"FAIL","stage":"STOCK_AVD","scope":"ACTUAL_SIGNED_ROOT_APK_CONSENT_DENIAL_ONLY"}
    try:
        with wire("ethernet"),owned_dhcp(out),emulator(out,api=36):
            adb("install",APK,timeout=55)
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
            result.update(status="PASS",stage="COMPLETE")
    except (AssertionError,RuntimeError,TimeoutError,ValueError) as exc:
        result["failure_category"]=type(exc).__name__
    finally:
        Path("root-vpn-ui-receipt.json").write_text(json.dumps(result,indent=2)+"\n")
    return result["status"]!="PASS"

if __name__=="__main__":
    raise SystemExit(main())
