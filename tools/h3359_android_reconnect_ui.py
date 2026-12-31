"""H3359 signed APK cold reconnect settings/persistence, no native Start."""
import json,os,sys,zipfile
from pathlib import Path
import xml.etree.ElementTree as ET
import m0_android_root_fixture as f
import h3357_android_background as common

SOURCE="06e93cd48dcad3b988f10cdafeca62bc73331cac"
FIELD="M0_RECONNECT_MAX_ATTEMPTS"
LABEL="Owned Reconnect CI"

def read_value(out,label,value):
    f.click_tab("设置")
    node=f.find_view(FIELD,scroll=True)
    assert node.get("text")==str(value),(label,node.attrib)
    assert node.get("class")=="android.widget.EditText",node.attrib
    (out/(label+".xml")).write_bytes(ET.tostring(f.window(),encoding="utf-8"))
    print("H3359_RECONNECT_UI",label,value,flush=True)
    return int(node.get("text"))

def set_value(out,label,value):
    f.click_tab("设置")
    common.enter("RECONNECT_MAX_ATTEMPTS",str(value))
    return read_value(out,label,value)

def roundtrip(out):
    result={"fresh_default":read_value(out,"fresh-default",0),"saved":[],"reloaded":[]}
    f.click_tab("服务器")
    for key,value in (("PROFILE_NAME",LABEL),("SERVER_ADDRESS",f.SERVER4),
        ("SERVER_SNI","example.test"),("USERNAME","bench"),
        ("PASSWORD","fixture-only-password"),("ROUTE_KEY","Abc12345")):
        common.enter(key,value)
    for value in (7,0):
        set_value(out,"edited-"+str(value),value)
        f.click(f.find_view("M0_PROFILE_SAVE",scroll=True))
        f.click_tab("服务器")
        receipt="已保存槽位1："+LABEL
        f.wait_for(lambda:any(n.get("text")==receipt for n in f.app_nodes(f.window())),12,"exact save acknowledgement not visible")
        (out/("saved-"+str(value)+".xml")).write_bytes(ET.tostring(f.window(),encoding="utf-8"))
        f.guest("am","force-stop",f.PACKAGE)
        common.launch_signed(out,"relaunch-"+str(value))
        result["saved"].append(read_value(out,"force-stop-readback-"+str(value),value))
        set_value(out,"unsaved-edit-"+str(value),3)
        f.click_tab("服务器")
        f.click(f.find_view("M0_PROFILE_RELOAD",scroll=True))
        f.wait_for(lambda:any(n.get("text")=="已载入槽位1："+LABEL for n in f.app_nodes(f.window())),12,"exact named-profile load acknowledgement not visible")
        assert f.find_view("M0_PROFILE_NAME",scroll=True).get("text")==LABEL
        result["reloaded"].append(read_value(out,"named-profile-readback-"+str(value),value))
        (out/"reconnect-results.json").write_text(json.dumps(result,ensure_ascii=False,indent=2)+"\n")
    return result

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
            result["reconnect"]=roundtrip(out)
            (out/"actual-crash.log").write_text(f.guest("logcat","-b","crash","-d","-t","150"))
            assert f.guest("id","-u")=="2000" and f.guest("getenforce")=="Enforcing"
            result["status"]="PASS_COLD_UI"
    finally:
        (out/"summary.json").write_text(json.dumps(result,ensure_ascii=False,indent=2)+"\n")
        print("H3359_SIGNED_UI "+json.dumps(result,ensure_ascii=False,separators=(",",":")))

if __name__=="__main__":main()
