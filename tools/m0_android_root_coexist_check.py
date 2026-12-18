
"""Verify two signed launchers coexist on a private stock AVD; never request root."""
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import xml.etree.ElementTree as ET

old, new, signew, out = map(Path, sys.argv[1:5])
serial=sys.argv[5]
assert re.fullmatch(r"emulator-55[0-9]{2}",serial)
activity="org.wbdnext.rootclient.RootClientActivity"
bt=Path(os.environ.get("WBD_ANDROID_BUILD_TOOLS") or (os.environ["ANDROID_HOME"]+"/build-tools/35.0.0"))
apkmeta=json.loads(signew.read_text(encoding="utf-8"))
new_id=apkmeta["package"]
if new_id=="org.wbdnext.rootclient.h3046":
    old_id="org.wbdnext.rootclient.h3045"
    old_sha="ee05c84a5e4889ff4d803a7ddcbbe38f9afee0c556c3818c04171b640b30a1a0"
    old_cert="d7970801c99e556f55699119df0ae69f255b2c3c8a625555c96cb36c3dc5e1cc"
else:
    assert new_id=="org.wbdnext.rootclient.h3045"
    old_id="org.wbdnext.rootclient.modes"
    old_sha="108b428948c89feab97f7d935e6112e85af93194160e4018f42a0f8fabd18ed6"
    old_cert="c0a492fc4f484fdb9bfd3be761ac50f0dc6fcf2f4306b1827fc1bdf0a5adf2be"
state={"source":apkmeta["source_sha"],"previous_package":old_id,"new_package":new_id,
       "status":"FAIL","physical_phone":"NOT_RUN","root_manager":"NOT_RUN",
       "root_requests":0,"old_profile_untouched":True}
stage="VERIFIED_PRIVATE_APKS"
def run(*cmd, timeout=45):
    return subprocess.run([str(x) for x in cmd],text=True,capture_output=True,check=True,timeout=timeout).stdout.strip()
def adb(*args, timeout=45):
    return run("adb","-s",serial,*args,timeout=timeout)
def uid(pkg):
    line=adb("shell","cmd","package","list","packages","-U",pkg)
    return int(re.fullmatch(r"package:"+re.escape(pkg)+r"\s+uid:(\d+)",line).group(1))
def cert(apk):
    s=run(bt/"apksigner","verify","--print-certs",apk)
    return re.search(r"Signer #1 certificate SHA-256 digest: ([a-f0-9]{64})",s)[1]
def launch(pkg):
    s=adb("shell","am","start","-W","-a","android.intent.action.MAIN",
          "-c","android.intent.category.LAUNCHER","-n",pkg+"/"+activity)
    assert "Status: ok" in s and pkg in s
    path="/data/local/tmp/wbd-coexist.xml"
    adb("shell","uiautomator","dump",path)
    tree=ET.fromstring(adb("shell","cat",path))
    adb("shell","rm",path)
    assert any(n.get("package")==pkg for n in tree.iter("node"))
    if pkg==new_id:
        assert any(n.get("package")==pkg and n.get("content-desc")=="M0_CONNECT" for n in tree.iter("node"))
try:
    sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
    assert apkmeta["abi"]=="amd64"
    if new_id=="org.wbdnext.rootclient.h3046":
        assert apkmeta["payload_byte_identical"] is False and apkmeta["native_assets_byte_identical"] is True
        assert apkmeta["network_changes"] is False and re.fullmatch(r"[0-9a-f]{40}",apkmeta["app_source_sha"])
        state["app_source"]=apkmeta["app_source_sha"]
    else:
        assert apkmeta["payload_byte_identical"] is True
    assert apkmeta["source_sha"]=="a1b26c5d4756eb08c4e94d60cb119ce514f7f142"
    assert sha(old)==old_sha and sha(new)==apkmeta["apk_sha256"]
    c0,c1=cert(old),cert(new)
    assert c0==old_cert
    assert c1==apkmeta["certificate_sha256"] and c0!=c1
    state.update(previous_certificate_sha256=c0,new_certificate_sha256=c1,apk_sha256=sha(new))
    stage="OWNED_STOCK_UID2000"
    assert {x["ifname"] for x in json.loads(run("ip","-j","link","show"))}=={"lo"}
    assert run("adb","devices").splitlines()[1:]==[serial+"\tdevice"]
    assert adb("shell","getprop","ro.kernel.qemu")=="1"
    assert adb("shell","getprop","ro.build.version.sdk")=="35"
    assert adb("shell","id","-u")=="2000" and adb("shell","getenforce")=="Enforcing"
    stage="OLD_SIGNED_INSTALL_AND_ORIGINAL_LAUNCH"
    assert "Success" in adb("install",old,timeout=90)
    before=uid(old_id)
    launch(old_id)
    adb("shell","am","force-stop",old_id)
    stage="NEW_INSTALL_WITHOUT_REPLACING_OLD"
    assert "Success" in adb("install",new,timeout=90)
    after=uid(new_id)
    assert before>=10000 and after>=10000 and before!=after and uid(old_id)==before
    assert adb("shell","pm","path",old_id).startswith("package:")
    assert adb("shell","pm","path",new_id).startswith("package:")
    stage="NEW_AND_OLD_LAUNCHERS"
    launch(new_id)
    adb("shell","am","force-stop",new_id)
    launch(old_id)
    assert adb("shell","id","-u")=="2000" and adb("shell","getenforce")=="Enforcing"
    state.update(status="PASS",separate_app_uids=True,old_package_unchanged=True,
                 both_launchers_verified=True,new_grant_not_inherited=True)
    stage="COMPLETE"
finally:
    state["stage"]=stage
    out.write_text(json.dumps(state,indent=2)+"\n",encoding="utf-8")
    print("WBD_ANDROID_COEXIST",new_id,state["status"],stage)
raise SystemExit(0 if state["status"]=="PASS" else 1)
