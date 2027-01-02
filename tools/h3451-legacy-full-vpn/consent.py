"""Click only the Android system-owned VPN consent in the dedicated test AVD."""
import subprocess,sys,time,re,xml.etree.ElementTree as ET,pathlib
out=pathlib.Path(sys.argv[1]);nonce=sys.argv[2]
def adb(*a):
    return subprocess.check_output(["adb",*a],stderr=subprocess.STDOUT,text=True,timeout=15)
adb("shell","am","start","-n","org.wbdnext.rootlessprobe.h3447/org.wbdnext.fullvpn.ConsentActivity","--es","nonce",nonce)
deadline=time.monotonic()+90
while time.monotonic()<deadline:
    time.sleep(1)
    try:
        logs=adb("logcat","-v","epoch","-d","-s","H3451VPN")
        (out/"consent-progress.log").write_text(logs)
        if "CONSENT_GRANTED" in logs:sys.exit(0)
        adb("shell","uiautomator","dump","/sdcard/h3432vpn.xml")
        raw=adb("shell","cat","/sdcard/h3432vpn.xml")
        (out/"consent-ui.xml").write_text(raw)
        root=ET.fromstring(raw)
        assert_text=any("WBD Outer Carrier H3447" in node.get("text","") for node in root.iter("node"))
        if not assert_text:continue
        for node in root.iter("node"):
            if node.get("package") not in {"com.android.vpndialogs","com.google.android.vpndialogs"}: continue
            if node.get("resource-id")!="android:id/button1" and node.get("text","").lower() not in {"ok","allow"}:continue
            if node.get("enabled")!="true":continue
            bounds=list(map(int,re.findall(r"\d+",node.get("bounds",""))))
            if len(bounds)!=4:continue
            adb("shell","input","tap",str((bounds[0]+bounds[2])//2),str((bounds[1]+bounds[3])//2))
            with (out/"consent-click.txt").open("a") as fp:fp.write(str(node.attrib)+"\n")
            break
    except (subprocess.CalledProcessError,subprocess.TimeoutExpired,ET.ParseError): pass
for cmd,name in [(("shell","dumpsys","activity","activities"),"consent-activities.txt"),(("shell","dumpsys","window"),"consent-window.txt")]:
    try:(out/name).write_text(adb(*cmd))
    except Exception:pass
raise RuntimeError("system VPN consent dialog not confirmed within bounded isolated UI test")
