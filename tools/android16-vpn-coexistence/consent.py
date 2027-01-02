"""Click only the Android system-owned VPN consent in the dedicated test AVD."""
import subprocess,sys,time,re,xml.etree.ElementTree as ET,pathlib
out=pathlib.Path(sys.argv[1]);nonce=sys.argv[2]
def adb(*a):
    return subprocess.check_output(["adb",*a],stderr=subprocess.STDOUT,text=True)
adb("shell","am","start","-n","org.wbdnext.vpncoexistence/.ConsentActivity","--es","nonce",nonce)
for trial in range(35):
    time.sleep(1)
    try:
        logs=adb("logcat","-v","epoch","-d","-s","H3420VPN")
        (out/"consent-progress.log").write_text(logs)
        if "CONSENT_GRANTED" in logs:sys.exit(0)
        adb("shell","uiautomator","dump","/sdcard/h3420vpn.xml")
        raw=adb("shell","cat","/sdcard/h3420vpn.xml")
        (out/"consent-ui.xml").write_text(raw)
        root=ET.fromstring(raw)
        assert_text=any("H3420 isolated VPN lab wants to set up a VPN connection" in node.get("text","") for node in root.iter("node"))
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
    except (subprocess.CalledProcessError,ET.ParseError): pass
raise RuntimeError("system VPN consent dialog not confirmed")
