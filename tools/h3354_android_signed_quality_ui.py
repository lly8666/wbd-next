"""H3354 signed real APK cold-home quality card on owned stock AVD.

No su, adb root, mocked native event, synthetic connected state or physical
Root consent claim. The independent native and host parser tests qualify
actual samples, while this UI test checks the real signed cold-home card.
"""
import json
import os
from pathlib import Path
import subprocess
import sys
import xml.etree.ElementTree as ET
import zipfile

import m0_android_root_fixture as f

SOURCE="f90a873057b9af48b130c8e93d505af512867393"
PACKAGE="org.wbdnext.rootclient.h3125rxaux"

def main():
    f.hosted()
    assert os.environ["PRODUCT_SOURCE"]==SOURCE==os.environ["WBD_ANDROID_ARTIFACT_SOURCE"]
    apk=Path(sys.argv[1]).resolve()
    out=Path(sys.argv[2]).resolve();out.mkdir(parents=True,exist_ok=True)
    with zipfile.ZipFile(apk) as z:
        assert z.read("assets/native-amd64/SOURCE").decode().strip()==SOURCE
    f.PACKAGE=PACKAGE
    f.ACTIVITY=PACKAGE+"/org.wbdnext.rootclient.RootClientActivity"
    result=dict(source=SOURCE,package=PACKAGE,status="INCOMPLETE",
        scope="signed APK actual stock AVD cold home; no active native owner or root approval",
        connected_ui="NOT_RUN",native_sample_to_ui="NOT_RUN",physical_phone="NOT_RUN")
    try:
        with f.wire("ethernet"),f.emulator(out,api=36):
            result["stock_system"]=f.build_identity(api=36)
            assert f.guest("getenforce")=="Enforcing"
            f.adb("install",apk,timeout=80)
            f.guest("wm","dismiss-keyguard")
            f.adb("shell","input","keyevent","KEYCODE_WAKEUP")
            f.launch_menu()
            f.find_view("M0_NAV_CONNECT")
            expected={"M0_OUTER_QUALITY_STATUS":"当前未连接",
                **{f"M0_OUTER_QUALITY_{minutes}":f"{minutes}分  上 —  下 —  RTT —/—"
                    for minutes in (5,30,60)}}
            seen={}
            for key,word in expected.items():
                node=f.find_view(key,scroll=True)
                assert node.get("text")==word,(key,node.attrib,word)
                assert f.bounds(node),node.attrib
                seen[key]=dict(node.attrib)
                (out/f"{key}.xml").write_bytes(ET.tostring(f.window(),encoding="utf-8"))
            for word in ("外层网络质量（估计）","上 / 下行丢包 · RTT P50/P95（毫秒）","* 样本少（<100） · — 未知"):
                node=f.find_view(word,scroll=True)
                assert node.get("text")==word,node.attrib
            (out/"quality-home.png").write_bytes(subprocess.check_output(
                ["adb","-s",f.SERIAL,"exec-out","screencap","-p"],timeout=12))
            f.click_tab("设置")
            f.click_tab("连接")
            for key,word in expected.items():
                assert f.find_view(key,scroll=True).get("text")==word
            assert f.guest("id","-u")=="2000" and f.guest("getenforce")=="Enforcing"
            result.update(status="PASS",rows=seen,home_revisit_unknown=True,
                legend_sample_unknown=True,adb_uid=2000,selinux="Enforcing")
    finally:
        (out/"h3354-android-signed-ui.json").write_text(json.dumps(result,ensure_ascii=False,indent=2)+"\n")
if __name__=="__main__":main()
