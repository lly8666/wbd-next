#!/usr/bin/env python3
"""UI acceptance on an isolated, user-authorized non-root emulator."""
import json, pathlib, re, subprocess, sys, time, xml.etree.ElementTree as ET
out=pathlib.Path(sys.argv[1]); api=int(sys.argv[2])
out.mkdir(parents=True,exist_ok=True)
package="org.wbdnext.rootlessprobe.fdboundary"
manager="moe.shizuku.privileged.api"
def adb(*args,check=True,timeout=45):
    p=subprocess.run(["adb",*args],capture_output=True,text=True,timeout=timeout)
    if check and p.returncode: raise RuntimeError((args,p.returncode,p.stdout,p.stderr))
    return p.stdout+p.stderr
def dump(label):
    try:
        adb("shell","uiautomator","dump","/sdcard/window-h3421.xml",timeout=15)
        s=adb("shell","cat","/sdcard/window-h3421.xml",timeout=10)
        root=ET.fromstring(s)
        (out/(label+".xml")).write_text(s)
        return list(root.iter("node"))
    except Exception:
        return []
def click(n):
    p=list(map(int,re.findall(r"\d+",n.attrib["bounds"])))
    adb("shell","input","tap",str((p[0]+p[2])//2),str((p[1]+p[3])//2))
def find(nodes,text=None,pkg=None,res=None):
    for n in nodes:
        a=n.attrib
        if text is not None and a.get("text")!=text: continue
        if pkg is not None and a.get("package")!=pkg: continue
        if res is not None and a.get("resource-id")!=res: continue
        return n
    return None
def wait_node(label,text,pkg,seconds=60):
    end=time.monotonic()+seconds
    while time.monotonic()<end:
        n=find(dump(label),text,pkg)
        if n is not None:return n
        time.sleep(1)
    raise RuntimeError("Missing UI node: "+text)
adb("shell","am","start","-n",package+"/org.wbdnext.rootlessprobe.MainActivity")
wait_node("no-shizuku","Shizuku 未运行，请打开并启动。",package)
adb("shell","monkey","-p",manager,"-c","android.intent.category.LAUNCHER","1",check=False)
time.sleep(2)
# Official manager's documented ADB startup command, no adb root or permission bypass.
cmd='apk_path=$(pm path moe.shizuku.privileged.api | sed -n "1s/^package://p") && $(dirname "$apk_path")/lib/*/libshizuku.so'
start=adb("shell",cmd,check=False,timeout=60)
(out/"manager-start.txt").write_text(start)
adb("shell","am","start","-n",package+"/org.wbdnext.rootlessprobe.MainActivity")
wait_node("connected","Shizuku 已连接，请选择检测。",package,seconds=65)
# Isolated test owner approves same ordinary UI grant as physical phone user.
click(wait_node("buttons","实际检测",package))
click(wait_node("active-consent","开始检测",package))
end=time.monotonic()+90
while time.monotonic()<end:
    nodes=dump("permission-or-result")
    grant=find(nodes,pkg=manager,res="android:id/button1")
    if grant is not None:
        (out/"grant-ui.txt").write_text(str(grant.attrib))
        click(grant);time.sleep(2)
    logs=adb("logcat","-d","-s","WBDRootlessProbe:I","*:S",check=False)
    (out/"probe-log.txt").write_text(logs)
    if "RESULT uid=" in logs:break
    if "FAILED " in logs:raise RuntimeError(logs)
    time.sleep(2)
else:raise RuntimeError("No finished UI result")
lines=[x for x in logs.splitlines() if "RESULT uid=" in x]
last=lines[-1]
reports=[x.split("H3421_JSON=",1)[1] for x in logs.splitlines() if "H3421_JSON=" in x]
assert reports,logs
r=json.loads(reports[-1])
(out/"fd-report.json").write_text(json.dumps(r,indent=2)+"\n")
assert r["uid"]>=10000 and r["sdk"]==36 and r["type"]=="user",r
assert r["shell_control"]["verdict"]=="LOCAL_VIRTUAL_LINK_PASS_UPSTREAM_UNTESTED",r
assert r["tap_cleanup"]["tap_removed"] is True,r
assert r["tap_setup"]["shell_uid"]==2000 and r["tap_setup"]["virtual_tether"]=="STARTED",r
if r.get("binder_fd_received"):
    assert "native_tungetiff_fcntl" in r,r
    n=r["native_tungetiff_fcntl"]
    if n["ioctl_rc"]==0:assert n["ifname"]==r["tap_setup"]["tap_name"] and n["tap"] and n["no_pi"],r
    if n["set_nonblock_rc"]==0:assert n["nonblock_readback"] and n["flags_restored"],r
    (out/"native-fd-report.json").write_text(json.dumps(n,indent=2)+"\n")
# A denied FD transfer/read/write is a measured capability result, not a fixture failure.
print(json.dumps(r,indent=2))
final_nodes=dump("result")
assert find(final_nodes,text="复制报告",pkg=package) is not None,final_nodes
assert find(final_nodes,text="分享报告",pkg=package) is not None,final_nodes
(out/"result-line.txt").write_text(last+"\n")
assert "testtap" not in adb("shell","ip","link"),"Temporary interface remains"
print(last)

# Independently consent to Android's ordinary VpnService grant UI.
def tun_names():
    return set(re.findall(r"^\d+: (tun\d+):",adb("shell","ip","link"),re.MULTILINE))
before=tun_names();(out/"tun-before.txt").write_text(str(before))
click(wait_node("reverse-button","反向 TUN 检查",package))
end=time.monotonic()+60
while time.monotonic()<end:
    nodes=dump("vpn-consent-or-result")
    grant=find(nodes,pkg="com.android.vpndialogs",res="android:id/button1")
    if grant is None:grant=find(nodes,pkg="com.android.vpndialogs",text="OK")
    if grant is not None:
        (out/"vpn-grant-ui.txt").write_text(str(grant.attrib));click(grant);time.sleep(1)
    logs=adb("logcat","-d","-s","WBDRootlessProbe:I","*:S",check=False)
    (out/"reverse-log.txt").write_text(logs)
    reports=[json.loads(x.split("H3421_JSON=",1)[1]) for x in logs.splitlines() if "H3421_JSON=" in x]
    tun=[x for x in reports if x.get("scope")=="APP_TO_SHELL_TUN_LOCAL_UDP_ONLY"]
    if tun:
        r=tun[-1];break
    time.sleep(1)
else:raise RuntimeError("No VPN reverse diagnostic result")
(out/"reverse-fd-report.json").write_text(json.dumps(r,indent=2)+"\n")
assert r["uid"]>=10000 and r["sdk"]==36 and r["type"]=="user",r
assert r["app_vpn_fd"] is True and r["app_owned_tun_closed"] is True,r
for _ in range(15):
    if tun_names()==before:break
    time.sleep(1)
after=tun_names();(out/"tun-after.txt").write_text(str(after))
assert after==before,(before,after)
(out/"reverse-cleanup.txt").write_text("APP_FD_CLOSED_AND_TUN_REMOVED\n")
# The app may be denied cross-domain descriptor transfer. That is an observed result.
print(json.dumps(r,indent=2))
