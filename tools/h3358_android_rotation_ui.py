"""H3358 signed APK cold rotation settings; no root or native Start."""
import json,os,sys,time,zipfile,re
from pathlib import Path
import xml.etree.ElementTree as ET
import m0_android_root_fixture as f
import h3357_android_background as common

SOURCE="b6cc4fdb56616269a60d8e3add4df2def8a485cf"
ROT="M0_NATIVE_ROTATION_MINUTES"
LABEL="Owned Rotation CI"

def select_interval(out,value):
    f.click_tab("设置")
    node=f.find_view(ROT,scroll=True)
    if value=="5":
        assert f.find_view("定时链路轮换（分钟，0 为关闭）",scroll=True).get("text")
        node=f.find_view(ROT,scroll=True)
    f.click(node)
    candidates=[n for n in f.app_nodes(f.window()) if n.get("text")==value and n.get("enabled")=="true"]
    assert len(candidates)==1,[(n.get("text"),n.get("class")) for n in candidates]
    f.click(candidates[0])
    f.spinner_value(ROT,value)
    (out/("selected-"+value+".xml")).write_bytes(ET.tostring(f.window(),encoding="utf-8"))

def rotation_roundtrip(out):
    f.click_tab("设置")
    f.spinner_value(ROT,"0")
    print("H3358_ROTATION_FRESH_DEFAULT 0",flush=True)
    result={"fresh_default_minutes":0,"saved_minutes":[],"named_profile_reloaded":[],"native_start":"NOT_RUN"}
    f.click_tab("服务器")
    for k,v in (("PROFILE_NAME",LABEL),("SERVER_ADDRESS",f.SERVER4),
        ("SERVER_SNI","example.test"),("USERNAME","bench"),
        ("PASSWORD","fixture-only-password"),("ROUTE_KEY","Abc12345")):common.enter(k,v)
    for value in ("5","15","30","0"):
        select_interval(out,value)
        f.click(f.find_view("M0_PROFILE_SAVE",scroll=True))
        receipt="已保存槽位1："+LABEL
        # The ordinary UI save result is on the Server page and status.
        f.click_tab("服务器")
        f.wait_for(lambda:any(n.get("text")==receipt for n in f.app_nodes(f.window())),12,"exact save acknowledgement not visible")
        print("H3358_ROTATION_SAVED "+value,flush=True)
        f.guest("am","force-stop",f.PACKAGE)
        common.launch_signed(out,"relaunch-"+value)
        f.click_tab("设置")
        f.spinner_value(ROT,value)
        result["saved_minutes"].append(int(value))
        print("H3358_ROTATION_RELAUNCHED "+value,flush=True)
        (out/"rotation-results.json").write_text(json.dumps(result,ensure_ascii=False,indent=2)+"\n")
        # Deliberately edit current UI only, then activate saved slot.
        select_interval(out,"15" if value=="5" else "5")
        f.click_tab("服务器")
        f.click(f.find_view("M0_PROFILE_RELOAD",scroll=True))
        f.wait_for(lambda:any(n.get("text")=="已载入槽位1："+LABEL for n in f.app_nodes(f.window())),12,"exact named-profile load acknowledgement not visible")
        assert f.find_view("M0_PROFILE_NAME",scroll=True).get("text")==LABEL
        f.click_tab("设置")
        f.spinner_value(ROT,value)
        result["named_profile_reloaded"].append(int(value))
        print("H3358_ROTATION_RELOADED "+value,flush=True)
        (out/"rotation-results.json").write_text(json.dumps(result,ensure_ascii=False,indent=2)+"\n")
    return result


def home_readback(out,transport):
    import subprocess
    import h3358_android_home_ipv6_readback as check
    f.click_tab("连接")
    # Only choose real framework-offered Network rows. DHCP absence does
    # not block the independent cold settings test below.
    f.click(f.find_view("M0_NETWORK_PICKER",scroll=True))
    rows=[n for n in f.app_nodes(f.window()) if n.get("text","").startswith(transport+" · ")]
    (out/("picker-"+transport+".xml")).write_bytes(ET.tostring(f.window(),encoding="utf-8"))
    if not rows:
        f.guest("input","keyevent","KEYCODE_BACK")
    else:
        f.click(rows[0])
    def selected_home():
        nodes=f.app_nodes(f.window())
        matches=[n.get("text","") for n in nodes if n.get("text","").startswith(transport+" · ") and "本机 IPv6：" in n.get("text","")]
        return matches[0] if len(matches)==1 else None
    summary=selected_home()
    if not summary and rows:
        f.wait_for(selected_home,12,"selected actual network did not appear on home")
        summary=selected_home()
    if not summary:
        return {"status":"NOT_RUN_NO_ACTUAL_NETWORK_OFFERED","transport":transport}
    iface=re.match(re.escape(transport)+r" · ([\w.-]+)",summary)[1]
    output=out/("home-"+transport+".json")
    # Read back actual LinkProperties and kernel addresses, no synthetic data.
    subprocess.run([sys.executable,check.__file__,"--serial",f.SERIAL,"--iface",iface,
                    "--transport",transport,"--out",str(output)],check=True,timeout=100)
    return dict(status="PASS",**json.loads(output.read_text()))

def main():
    f.hosted()
    assert os.environ["PRODUCT_SOURCE"]==SOURCE==os.environ["WBD_ANDROID_ARTIFACT_SOURCE"]
    apk,out=map(lambda x:Path(x).resolve(),sys.argv[1:3])
    out.mkdir(parents=True,exist_ok=True)
    with zipfile.ZipFile(apk) as z:
        assert z.read("assets/native-amd64/SOURCE").decode().strip()==SOURCE
    f.PACKAGE=common.PKG
    f.ACTIVITY=f.PACKAGE+"/org.wbdnext.rootclient.RootClientActivity"
    result={"source":SOURCE,"status":"INCOMPLETE","actual_native_start":"NOT_RUN",
            "scope":"stock signed APK cold UI; no su, root consent, address injection or external connectivity claim"}
    try:
        with f.wire("wifi"),f.owned_dhcp(out),f.emulator(out,medium="wifi",classic_wifi=True,api=36),common.capture_live_failure(out):
            result["stock_system"]=f.build_identity(api=36)
            assert f.guest("id","-u")=="2000" and f.guest("getenforce")=="Enforcing"
            f.adb("install",apk,timeout=80)
            common.launch_signed(out,"initial-launch")
            result["rotation"]=rotation_roundtrip(out)
            # Permit stock Wi-Fi enough time to acquire Network; do not
            # assign guest addresses or treat lack of IPv6 as nonzero.
            result["home_wifi"]=home_readback(out,"Wi-Fi")
            result["home_cellular"]=home_readback(out,"蜂窝")
            (out/"actual-connectivity.txt").write_text(f.guest("dumpsys","connectivity"))
            (out/"actual-nic-addresses.txt").write_text(f.guest("ip","-6","addr","show"))
            (out/"actual-crash.log").write_text(f.guest("logcat","-b","crash","-d","-t","150"))
            assert f.guest("id","-u")=="2000" and f.guest("getenforce")=="Enforcing"
            result["status"]="PASS_COLD_UI"
    finally:
        (out/"summary.json").write_text(json.dumps(result,ensure_ascii=False,indent=2)+"\n")
        print("H3358_SIGNED_UI "+json.dumps(result,ensure_ascii=False,separators=(",",":")))

if __name__=="__main__":main()
