#!/usr/bin/env python3
"""UI acceptance on an isolated, user-authorized non-root emulator."""
import json, pathlib, re, subprocess, sys, time, xml.etree.ElementTree as ET
out=pathlib.Path(sys.argv[1]); api=int(sys.argv[2]); mode=sys.argv[3]
out.mkdir(parents=True,exist_ok=True)
package="org.wbdnext.rootlessprobe.lifecycle"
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
adb("shell","am","start","-n",package+"/org.wbdnext.rootlessprobe.MainActivity","--es","lifecycle_mode",mode)
wait_node("no-shizuku","Shizuku 未运行，请打开并启动。",package)
adb("shell","monkey","-p",manager,"-c","android.intent.category.LAUNCHER","1",check=False)
time.sleep(2)
# Official manager's documented ADB startup command, no adb root or permission bypass.
cmd='apk_path=$(pm path moe.shizuku.privileged.api | sed -n "1s/^package://p") && $(dirname "$apk_path")/lib/*/libshizuku.so'
start=adb("shell",cmd,check=False,timeout=60)
(out/"manager-start.txt").write_text(start)
adb("shell","am","start","-n",package+"/org.wbdnext.rootlessprobe.MainActivity","--es","lifecycle_mode",mode)
wait_node("connected","Shizuku 已连接，请选择检测。",package,seconds=65)
# Isolated test owner approves same ordinary UI grant as physical phone user.
click(wait_node("buttons","实际检测",package))
click(wait_node("active-consent","开始检测",package))
def logs():
    return adb("logcat","-d","-s","WBDRootlessProbe:I","*:S",check=False)
def parse_marker(raw, marker):
    return [json.loads(line.split(marker,1)[1]) for line in raw.splitlines() if marker in line]
end=time.monotonic()+90
while time.monotonic()<end:
    nodes=dump("permission-or-ready")
    grant=find(nodes,pkg=manager,res="android:id/button1")
    if grant is not None:
        (out/"grant-ui.txt").write_text(str(grant.attrib));click(grant);time.sleep(2)
    raw=logs()
    ready=parse_marker(raw,"H3429_READY=")
    if ready:break
    if "FAILED " in raw:raise RuntimeError(raw)
    time.sleep(1)
else:raise RuntimeError("No READY session")
r=ready[-1]
(out/"ready.json").write_text(json.dumps(r,indent=2)+"\n")
assert r["uid"]>=10000 and r["sdk"]==36 and r["type"]=="user",r
assert r["app_dhcp"]=="PASS_MATCHED_OFFER" and r["tap_setup"]["shell_uid"]==2000,r
iface=r["tap_setup"]["tap_name"]
shellpid=r["tap_setup"]["shell_pid"]
apppid=r["pid"]
def snapshot(label):
    link=adb("shell","ip","link",check=False)
    tether=adb("shell","dumpsys","tethering",check=False)
    ps=adb("shell","ps","-A",check=False)
    (out/(label+"-link.txt")).write_text(link)
    (out/(label+"-tether.txt")).write_text(tether)
    (out/(label+"-ps.txt")).write_text(ps)
    d={"label":label,"iface":iface,"link_present":any(x.split()[1]==iface+":" for x in link.splitlines() if len(x.split())>=2 and x.split()[0].endswith(":")),
       "app_pid_present":any(len(x.split())>=2 and x.split()[1]==str(apppid) for x in ps.splitlines()),
       "shell_pid_present":any(len(x.split())>=2 and x.split()[1]==str(shellpid) for x in ps.splitlines()),
       "tether_current":any(x.strip().startswith(iface+" - TetheredState") for x in tether.splitlines()),
       "tether_lines":[x.strip() for x in tether.splitlines() if iface in x]}
    print(json.dumps(d));return d
snap=[snapshot("before")]
assert snap[0]["link_present"] and snap[0]["app_pid_present"] and snap[0]["shell_pid_present"],snap
if mode=="normal":
    click(wait_node("end-button","结束会话",package))
elif mode=="app-force-stop":
    adb("shell","am","force-stop",package)
elif mode=="manager-stop":
    adb("shell","monkey","-p",manager,"-c","android.intent.category.LAUNCHER","1",check=False)
    end=time.monotonic()+30
    while time.monotonic()<end:
        nodes=dump("manager-menu")
        overflow=next((n for n in nodes if n.attrib.get("content-desc")=="More options"),None)
        if overflow is not None:break
        time.sleep(1)
    else:raise RuntimeError("Official manager overflow menu was not found")
    click(overflow)
    click(wait_node("manager-stop-menu","Stop Shizuku",manager,seconds=15))
    click(wait_node("manager-stop-confirm","OK",manager,seconds=15))
else:raise RuntimeError("invalid mode")
for delay in [0,2,5,10,15]:
    time.sleep(delay);snap.append(snapshot("after-"+str(len(snap))))
raw=logs();(out/"lifecycle-log.txt").write_text(raw)
events=parse_marker(raw,"H3429_EVENT=")
final=parse_marker(raw,"H3421_JSON=")
report={"mode":mode,"ready":r,"events":events,"final":final,"snapshots":snap}
(out/"lifecycle.json").write_text(json.dumps(report,indent=2)+"\n")
# Only normal stop has a contractual success assertion. Unexpected lifecycle outcomes are results.
if mode=="normal":
    assert final and final[-1]["tap_cleanup"]["tap_removed"] is True,report
    assert not snap[-1]["link_present"],snap
if mode=="app-force-stop":assert not snap[-1]["app_pid_present"],snap
if mode=="manager-stop":
    assert events or final,report
print(json.dumps(report,indent=2))
