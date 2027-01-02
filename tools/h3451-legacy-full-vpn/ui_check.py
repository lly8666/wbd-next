#!/usr/bin/env python3
"""UI acceptance on an isolated, user-authorized non-root emulator."""
import json, pathlib, re, subprocess, sys, time, xml.etree.ElementTree as ET
out=pathlib.Path(sys.argv[1]); api=int(sys.argv[2]); token=sys.argv[3]
out.mkdir(parents=True,exist_ok=True)
package="org.wbdnext.rootlessprobe.h3447"
manager="moe.shizuku.privileged.api"
def adb(*args,check=True,timeout=45):
    p=subprocess.run(["adb",*args],capture_output=True,text=True,timeout=timeout)
    if check and p.returncode: raise RuntimeError((args,p.returncode,p.stdout,p.stderr))
    return p.stdout+p.stderr
def dump(label):
    try:
        adb("shell","uiautomator","dump","/sdcard/window-h3447.xml",timeout=15)
        s=adb("shell","cat","/sdcard/window-h3447.xml",timeout=10)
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
adb("shell","am","start","-n",package+"/org.wbdnext.rootlessprobe.MainActivity","--es","runner_nonce",token,"--ez","control_only","true" if api==33 else "false")
wait_node("no-shizuku","Shizuku 未运行，请打开并启动。",package)
adb("shell","monkey","-p",manager,"-c","android.intent.category.LAUNCHER","1",check=False)
time.sleep(2)
# Official manager's documented ADB startup command, no adb root or permission bypass.
cmd='apk_path=$(pm path moe.shizuku.privileged.api | sed -n "1s/^package://p") && $(dirname "$apk_path")/lib/*/libshizuku.so'
start=adb("shell",cmd,check=False,timeout=60)
(out/"manager-start.txt").write_text(start)
adb("shell","am","start","-n",package+"/org.wbdnext.rootlessprobe.MainActivity","--es","runner_nonce",token,"--ez","control_only","true" if api==33 else "false")
wait_node("connected","Shizuku 已连接，请选择检测。",package,seconds=65)
# Isolated test owner approves same ordinary UI grant as physical phone user.
subprocess.run(["python3","tools/h3451-legacy-full-vpn/consent.py",str(out),token],check=True)
def await_log(tag,needle,file,seconds=45):
    end=time.monotonic()+seconds
    while time.monotonic()<end:
        log=adb("logcat","-v","epoch","-d","-s",tag)
        (out/file).write_text(log)
        if needle in log:return
        time.sleep(1)
    raise RuntimeError("Missing log "+needle)
await_log("H3451VPN","VPN_ESTABLISHED","vpn-before.txt")
await_log("H3451VPN","APP_VPN_NETWORK","vpn-before.txt")
adb("shell","am","start","-n","org.wbdnext.fullvpnclient/.ClientActivity","--es","nonce",token)
(out/"second-started.txt").write_text("START_REQUEST_SENT\n")
(out/"connectivity-before.txt").write_text(adb("shell","dumpsys","connectivity"))
(out/"routes-before.txt").write_text(adb("shell","ip","route","show","table","all",check=False))
end=time.monotonic()+45
while time.monotonic()<end:
    log=adb("logcat","-v","epoch","-d","-s","H3451VPN")
    (out/"vpn-before.txt").write_text(log)
    cl=adb("logcat","-v","epoch","-d","-s","H3451CLIENT")
    (out/"client-before.txt").write_text(cl)
    ahits=set(re.findall(r"APP_ECHO fullvpn/"+token+r"/A/(\d+)",log))
    bhits=set(re.findall(r"CLIENT_ECHO fullvpn/"+token+r"/B/(\d+)",cl))
    if len(ahits)>=3 and len(bhits)>=3:break
    time.sleep(1)
else:raise RuntimeError("Fresh own sockets/independent second UID did not both produce 3 owned inner echoes; outer not started")
(out/"connectivity-before.txt").write_text(adb("shell","dumpsys","connectivity"))
(out/"routes-before.txt").write_text(adb("shell","ip","route","show","table","all",check=False))
adb("shell","am","start","-n",package+"/org.wbdnext.rootlessprobe.MainActivity","--es","runner_nonce",token)
click(wait_node("buttons","实际检测",package))
click(wait_node("active-consent","开始检测",package))
end=time.monotonic()+150
while time.monotonic()<end:
    nodes=dump("permission-or-result")
    grant=find(nodes,pkg=manager,res="android:id/button1")
    if grant is not None:
        (out/"grant-ui.txt").write_text(str(grant.attrib))
        click(grant);time.sleep(2)
    logs=adb("logcat","-v","epoch","-d","-s","WBDRootlessProbe:I","*:S",check=False)
    (out/"probe-log.txt").write_text(logs)
    if "H3451_CARRIER_READY" in logs and not "RESULT uid=" in logs:
        with (out/"tether-during.txt").open("a") as fp:fp.write(adb("shell","dumpsys","tethering")+"\n")
        (out/"connectivity-during.txt").write_text(adb("shell","dumpsys","connectivity"))
    if "RESULT uid=" in logs:break
    if "FAILED " in logs:raise RuntimeError(logs)
    time.sleep(2)
else:raise RuntimeError("No finished UI result")
lines=[x for x in logs.splitlines() if "RESULT uid=" in x]
last=lines[-1]
parts={}
total=None
for x in logs.splitlines():
    m=re.search(r"H3447_JSON_PART (\d+)/(\d+):(.*)$",x)
    if m:parts[int(m.group(1))]=m.group(3);total=int(m.group(2))
assert total is not None and len(parts)==total,logs
r=json.loads("".join(parts[i] for i in range(total)))
(out/"fd-report.json").write_text(json.dumps(r,indent=2)+"\n")
assert r["uid"]>=10000 and r["sdk"]==api and r["type"]=="user",r
assert r["carrier_kind"]==("VIRTUAL_7" if api==36 else "ETHERNET_5"),r
assert r["tap_cleanup"]["tap_removed"] is True and r["tap_cleanup"]["owner_cleanup"]=="PASS",r
assert r["tap_setup"]["uid"]==2000 and r["tap_setup"]["requester_uid"]==r["uid"] and r["tap_setup"]["shell_packet_io"] is False and r["tap_setup"]["shell_control_fd_retained"],r
assert r["second_detach_rejected"],r
if api==36:assert r["tap_setup"]["virtual_tether"]=="STARTED" and r["tap_cleanup"]["stop_confirmed_no_downstream"] and r["tap_cleanup"]["tap_present_after_stop_before_control_close"],r
else:assert r["tap_setup"]["ethernet_tether"]=="STARTED" and r["tap_cleanup"]["flag_restore"]=="OFF_CONFIRMED" and not r["tap_cleanup"]["tracked_after_fd_close"],r
print(json.dumps(r,indent=2))
final_nodes=dump("result")
assert find(final_nodes,text="复制报告",pkg=package) is not None,final_nodes
assert find(final_nodes,text="分享报告",pkg=package) is not None,final_nodes
(out/"result-line.txt").write_text(last+"\n")
assert "testtap" not in adb("shell","ip","link"),"Temporary interface remains"
print(last)


assert r["binder_fd_received"] is True,r
if api==33:
    assert r["control_only"] and r["app_control_only_fd_valid"] and r["app_control_only_fd_closed"] and "native" not in r and r["verdict"]=="OUTER_CARRIER_APP_CONTROL_FD_PASS",r
    print("H3447 ORDINARY APP FD CONTROL PASS (no native packet test)")
    sys.exit(0)

assert r["full_vpn_active_before_carrier"] is True and r["runner_control_before"] is False,r
native=r["native"]
assert native["owned_fd_closed"] is True and r["app_fd_close"]=="OK",r
assert native["attach"]=="OK",r
assert (native["interface_flags"] & 0x1003)==0x1002,r
assert native["lease_acquired"] is True and native["udp_echoes"]==3 and native["accepted_ipv4_writes"]>=3,r
assert native["cold_echo"] and native["cold_ready_without_read"] and native["handoff_consumed"],r
assert native["steady_echo1"] and native["steady_echo2"] and not native["early_tail"],r
assert native["batch_accepted_prefix"]==1 and native["batch_uncertain_none"],r
assert native["actual_parallel_wait_write"] and all(x>28 for x in native["steady_echo_ip_lengths"]),r
assert native["failure"]=="NONE" and r["verdict"]=="OUTER_CARRIER_RUST_APP_PASS",r
host=[json.loads(x) for x in (out/"runner-endpoint.jsonl").read_text().splitlines() if x.strip()]
rx={x["payload"] for x in host if x["event"]=="rx_and_reply" and x["local"]==["127.0.0.1",34320]}
assert "control/"+token not in rx,host
assert all(f"h3420/{token}/{i}" in rx for i in range(3)),host
print("H3447 RUST_APP_CARRIER_PASS", sorted(rx))

# The invalid middle item must not submit the third tail before explicit TX.
hits=[x["payload"] for x in host if x["event"]=="rx_and_reply"]
assert hits.count(f"h3420/{token}/1")==1 and hits.count(f"h3420/{token}/2")==1,host
assert hits.index(f"h3420/{token}/1")<hits.index(f"h3420/{token}/2"),host
