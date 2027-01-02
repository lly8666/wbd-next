#!/usr/bin/env python3
import sys,pathlib,subprocess,time,re,xml.etree.ElementTree as ET
out=pathlib.Path(sys.argv[1]);out.mkdir(exist_ok=True,parents=True)
pkg="org.wbdnext.vpncallbackprobe"
def adb(*a,check=True,timeout=30):
    p=subprocess.run(["adb",*a],capture_output=True,text=True,timeout=timeout)
    if check and p.returncode:raise RuntimeError((a,p.stdout,p.stderr))
    return p.stdout+p.stderr
def ui(label):
    try:
        adb("shell","uiautomator","dump","/sdcard/h3436.xml",timeout=15)
        s=adb("shell","cat","/sdcard/h3436.xml");(out/(label+".xml")).write_text(s)
        return list(ET.fromstring(s).iter("node"))
    except Exception:return []
def pick(label,predicate,secs=30):
    end=time.monotonic()+secs
    while time.monotonic()<end:
        found=next((n for n in ui(label) if predicate(n.attrib)),None)
        if found is not None:return found
        time.sleep(.5)
    raise RuntimeError("missing UI "+label)
def click(n):
    x,y,x2,y2=map(int,re.findall(r"[0-9]+",n.attrib["bounds"]))
    adb("shell","input","tap",str((x+x2)//2),str((y+y2)//2))
def logs():return adb("logcat","-d","-s","H3436:I","*:S",check=False)
def waitlog(mode,marker,secs=45):
    end=time.monotonic()+secs
    while time.monotonic()<end:
        raw=logs();(out/(str(mode)+"-log.txt")).write_text(raw)
        if marker in raw:return raw
        if "FIXTURE_ERROR" in raw or "NATIVE_START_FAIL" in raw:raise RuntimeError(raw)
        time.sleep(.5)
    raise RuntimeError("Missing "+marker+" "+raw)
def tun_names():
    s=adb("shell","ip","link")
    return {x.split()[1].rstrip(":") for x in s.splitlines() if len(x.split())>=2 and x.split()[0].endswith(":") and x.split()[1].startswith("tun") and not x.split()[1].startswith("tunl")}
baseline=tun_names()
(out/"baseline.txt").write_text(str(baseline))
for mode,reason,rc in [(0,"CANCEL_BEFORE",2),(2,"CANCEL_AFTER",3),(1,"NORMAL_STOP",1),(3,"SYSTEM_REVOKE",1)]:
    adb("shell","am","force-stop",pkg)
    adb("logcat","-c")
    adb("shell","am","start","-W","-n",pkg+"/.ProbeActivity","--ei","mode",str(mode))
    click(pick("start-"+str(mode),lambda a:a.get("text","").lower()=="start local fixture" and a.get("package")==pkg))
    end=time.monotonic()+30
    while time.monotonic()<end:
        raw=logs();(out/("consent-"+str(mode)+"-log.txt")).write_text(raw)
        if "USER_CONSENT_OK" in raw:break
        nodes=ui("consent-"+str(mode))
        grant=next((n for n in nodes if n.attrib.get("package")=="com.android.vpndialogs" and (n.attrib.get("resource-id")=="android:id/button1" or n.attrib.get("text")=="OK")),None)
        if grant is not None:click(grant)
        time.sleep(.5)
    else:
        (out/("consent-"+str(mode)+"-full-log.txt")).write_text(adb("logcat","-d","-s","AndroidRuntime:E","H3436:I","*:S",check=False));raise RuntimeError("VPN dialog approval missing "+raw)
    if mode==3:
        waitlog(mode,"JAVA_NONCE_ECHO_PASS mode=3")
        (out/"revoke-before-link.txt").write_text(adb("shell","ip","link"))
        adb("shell","am","start","-a","android.settings.VPN_SETTINGS")
        # Normal Settings interface: click the test VPN row, then Disconnect.
        click(pick("vpn-settings",lambda a:a.get("text") in ["H3436 VPN Callback Fixture","H3436 local fixture"],secs=30))
        click(pick("vpn-disconnect",lambda a:a.get("text","").lower()=="disconnect",secs=20))
    raw=waitlog(mode,"STOP reason="+reason+" native_rc="+str(rc)+" pfd_closed=true",60)
    assert "SERVICE_READY_NO_TUN mode="+str(mode) in raw and "LOCAL_FIXTURE_GATE" in raw,raw
    if mode==0:
        assert "JAVA_ESTABLISHED" not in raw and "ACQUIRED lease=" not in raw and "CANCEL_BEFORE_ACQUIRE" in raw,raw
    else:
        assert "JAVA_ESTABLISHED lease=10.66.93.1 mtu=1280 mss=1400 client=1300 server=1280" in raw,raw
        assert "ACQUIRED lease=10.66.93.1 mss=1400 client=1300 server=1280 name=tun" in raw,raw
        assert "RUST_ATTACH rc=1 local=10.66.93.1" in raw or "RUST_ATTACH rc=0" in raw,raw
    if mode in [1,3]:assert "NATIVE_NONCE_MATCH_AND_REPLY" in raw and "JAVA_NONCE_ECHO_PASS" in raw,raw
    if mode==3:assert "SYSTEM_VPN_REVOKED" in raw,raw
    for _ in range(25):
        if tun_names()==baseline:break
        time.sleep(.2)
    assert tun_names()==baseline,(mode,baseline,tun_names())
    (out/(str(mode)+"-cleanup.txt")).write_text("TUN_INVENTORY_RESTORED")
    (out/(str(mode)+"-link.txt")).write_text(adb("shell","ip","link"))
    print(raw)
print("H3436_ALL_FOUR_CASES_PASS")
