"""Exact signed APK + isolated native TUN/ordinary App on each Android release.

The AVD is stock and enforcing. The ordinary app exercises the user-visible
settings; the owned adb-root fixture separately runs the exact APK binaries.
This does not emulate a third-party root manager, a carrier, or a hotspot radio.
"""
import hashlib
import json
import os
from pathlib import Path
import re
import tempfile
import zipfile

import m0_android_root_fixture as f
from m0_android_h3107_ui import ui
from m0_android_root_business import android_network, qualified_service

PACKAGE="org.wbdnext.rootclient.h3108compat"


def stock_tether_status():
    """Observe each OS's real idle roster shape; don't retain its contents."""
    for label,command in (("module",("tethering","--short")),
                          ("connectivity",("connectivity","tethering","--short"))):
        r=f.call(["adb","-s",f.SERIAL,"shell","dumpsys","-t","2",*command],timeout=6,check=False)
        lines={v.strip() for v in r.stdout.splitlines()}
        if r.returncode!=0 or "Tether state:" not in lines or "Configuration:" not in lines:
            continue
        offload=next((v for v in ("Offload HALs not started","Offload disabled","Offload HALs started") if v in lines),"UNOBSERVED")
        assert any(re.match(r"tetherable(?:Wifi|Usb)Regexs: ",s) for s in lines)
        return {"backend":label,"roster_schema":True,"offload":offload}
    return {"backend":"UNAVAILABLE","roster_schema":False}


def sharing_toggle():
    saved=f.PACKAGE,f.ACTIVITY
    f.PACKAGE=PACKAGE
    f.ACTIVITY=PACKAGE+"/org.wbdnext.rootclient.RootClientActivity"
    try:
        f.click_tab("应用")
        c=f.find_view("M0_TETHER_SHARING",scroll=True)
        assert c.get("enabled")=="true" and c.get("checked")=="false","initial all-app sharing checkbox"
        f.click(c)
        assert f.find_view("M0_TETHER_SHARING",scroll=True).get("checked")=="true","sharing selection readback"
        f.click(f.find_view("M0_TETHER_SHARING",scroll=True))
        f.click_tab("设置")
        c=f.find_view("M0_TETHER_FULL_CONE",scroll=True)
        f.click(c)
        assert f.find_view("M0_TETHER_FULL_CONE",scroll=True).get("checked")=="true","Full Cone selection readback"
        f.guest("input","keyevent","KEYCODE_HOME")
        f.guest("am","force-stop",PACKAGE)
        f.launch_menu()
        f.click_tab("设置")
        c=f.find_view("M0_TETHER_FULL_CONE",scroll=True)
        assert c.get("checked")=="true","Full Cone preference after relaunch"
        f.click(c)
        return {"sharing_toggle_enabled":True,"full_cone_persisted_in_settings":True}
    finally:
        f.PACKAGE,f.ACTIVITY=saved


def main():
    f.hosted()
    api=int(os.environ["H3108_ANDROID_API"])
    src=os.environ["PRODUCT"]
    out=Path("h3108-api-"+str(api)).resolve()
    out.mkdir()
    evidence=out/"receipt.json"
    record={"source":src,"android_api":api,"install_and_ui":"NOT_RUN",
            "rooted_native_data":"NOT_RUN","physical_phone":"NOT_RUN",
            "android_root_manager_and_physical_switch":"NOT_RUN","status":"FAIL"}
    failures=[]
    try:
        apk=Path("candidate/WBD-Root-0.3108-amd64.apk").resolve()
        meta=json.loads(Path("candidate/source.json").read_text())
        assert meta["source_sha"]==src and meta["go_arch"]=="amd64"
        linux=Path("linux-peer").resolve()
        with tempfile.TemporaryDirectory(dir=os.environ["RUNNER_TEMP"]) as temp:
            runner=Path(temp)
            with zipfile.ZipFile(apk) as payload:
                assert payload.read("assets/native-amd64/SOURCE").decode().strip()==src
                for n,a in (("wbd-v4-client","wbd-v4-client-amd64"),("libwbd_engine.so","libwbd_engine-amd64.so")):
                    blob=payload.read("assets/native-amd64/"+a)
                    assert hashlib.sha256(blob).hexdigest()==meta["sha256"][n]
                    (runner/n).write_bytes(blob)
            dual=api<30 and os.environ.get("H3108_TARGETED")=="1"
            record["owned_link_model"]="two_isolated_taps" if dual else "classic_wifi_tap"
            with f.wire("wifi"),f.owned_legacy_dual_tap(dual), \
                 f.owned_dhcp(runner) as lease,f.emulator(runner,"wifi",True,api=api):
                record["build"]=f.build_identity(api=api)
                try:
                    assert "Success" in f.adb("install","-r",apk,timeout=85)
                    record["apk_installed"]=True
                    f.guest("wm","dismiss-keyguard")
                    record["ui"]=ui(PACKAGE)
                    record["ui"].update(sharing_toggle())
                    record["install_and_ui"]="PASS"
                except Exception as e:
                    record["install_and_ui"]="FAILED"
                    failures.append(("ui",repr(e)[-900:]))
                try:
                    with f.root_guest() as enforcing:
                        record["selinux"]=enforcing
                        record["stock_sharing_status"]=stock_tether_status()
                        record["core_stage"]="OWNED_WIFI_DHCP"
                        diagnostic={}
                        try:
                            link=f.witness_links(diagnostic,lease,require_ipv6=False,medium="wifi")
                        finally:
                            if "candidate_guest_ipv4" in diagnostic:
                                record["ipv4_lease_witness"]={
                                    "owned_dhcp_rows":len(diagnostic.get("dhcp_observed",[])),
                                    "expected_owned_ipv4_seen":any(f.CLIENT4+"/24" in l for l in
                                                                 diagnostic["candidate_guest_ipv4"]),
                                    "guest_ipv4_rows":len(diagnostic["candidate_guest_ipv4"])}
                        (runner/"ordinary").mkdir()
                        record["core_stage"]="ORDINARY_ANDROID_NETWORK"
                        net=android_network(runner,runner/"ordinary",link["guest_iface"],"wifi")
                        fixture=runner/"business"
                        fixture.mkdir()
                        exit_info={}
                        record["core_stage"]="NATIVE_TUN_BUSINESS"
                        qualified_service(fixture,linux,runner/"wbd-v4-client",runner/"libwbd_engine.so",
                            link["guest_iface"],"normal4",net,outer_mtu=1350,fixture_exit=exit_info)
                        assert exit_info.get("client_exit_code")==0
                        record["core_stage"]="COMPLETE"
                        record["rooted_native_data"]="PASS"
                        record["native"]={"normal_off":True,"unbound_ordinary_app_tcp_udp":True,
                                          "joined_stop":True,"authenticated_outer_ipv4":True}
                except Exception as e:
                    if record["rooted_native_data"]!="PASS":record["rooted_native_data"]="FAILED"
                    message=repr(e)
                    failures.append(("core",message if len(message)<=900 else message[:490]+" ... "+message[-380:]))
                    log=runner/"business/android-root-client.log"
                    if log.is_file():
                        record["native_last_stages"]=[
                            match.group(0) for line in log.read_text(errors="replace").splitlines()[-180:]
                            if (match:=re.search(r"\bV4_(?:PUBLIC|ORIGINAL)_[A-Z0-9_]+\b",line))][-16:]
                assert not failures, failures
        record["status"]="PASS"
    finally:
        record["failures"]=failures
        evidence.write_text(json.dumps(record,ensure_ascii=False,indent=2)+"\n")


if __name__=="__main__":
    main()
