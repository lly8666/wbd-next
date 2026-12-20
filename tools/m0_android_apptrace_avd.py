"""Qualify the H3088 APK and observer on the official Android 16 owned fixture."""
from contextlib import contextmanager
import os
from pathlib import Path
import re
import shlex
import subprocess
import time
import zipfile

from m0_android_root_fixture import adb, guest, wait_for, click_tab, find_view, click
import m0_android_root_fixture as f

PKG="org.wbdnext.rootclient.h3088trace"
ACT=PKG+"/org.wbdnext.rootclient.RootClientActivity"
APK=Path("trace-apk/WBD-Root-0.3088-AppTrace-x86_64.apk")
SERIAL=f.SERIAL

def ui(known_pkg, uid):
    adb("install","-r",APK,timeout=65)
    output=guest("am","start","-W","-n",ACT)
    assert "Status: ok" in output, output
    old=f.PACKAGE
    f.PACKAGE=PKG
    try:
        click_tab("设置")
        click(find_view("诊断与恢复",scroll=True))
        click(find_view("M0_APP_TRACE_START",scroll=True))
        dialog=f.window()
        assert any("选择 1 到 3 个 App"==n.get("text") for n in dialog.iter("node"))
        # UI part deliberately does not grant su. Steady-state native part
        # below uses the already-attested official adb root fixture path.
        # The ZIP path is independent of the CLI producer. Select a visible
        # ordinary app; native traffic below still verifies the exact
        # controlled producer UID. Avoid scrolling a stock dialog by label.
        options=[]
        for n in dialog.iter("node"):
            m=re.search(r"\[([a-zA-Z0-9_.]+)\]\s*UID\s*(\d+)",n.get("text",""))
            if m and n.get("enabled")=="true":
                options.append((n,m[1],int(m[2])))
        assert options,"visible ordinary-app choices missing from signed App: "+str(
            [(n.get("class"),n.get("text")) for n in dialog.iter("node") if n.get("text")][:18])
        row,wanted_pkg,wanted_uid=next((o for o in options if o[1]==known_pkg and o[2]==int(uid)),options[0])
        click(row)
        click(find_view("开始 2 分钟记录"))
        click(find_view("停止记录",scroll=True))
        cache="/data/user/0/"+PKG+"/cache/app-traces-v1"
        def names():
            t=guest("sh","-c","ls "+cache+" 2>/dev/null || true")
            return re.findall(r"(?m)^wbd-apptrace-[0-9]{13}\.zip$",t)
        try:
            wait_for(names,10,"signed App did not create its local ZIP")
            value=names()
            assert len(value)==1,value
            local=Path(os.environ["RUNNER_TEMP"])/"on-device-apptrace.zip"
            adb("pull",cache+"/"+value[0],local)
            with zipfile.ZipFile(local) as z:
                assert set(z.namelist())=={"00-readme.txt","01-timeline.tsv","02-app-path.tsv",
                    "03-system-dns.tsv","04-wbd-session.txt"}
                assert ("app="+wanted_pkg+" uid="+str(wanted_uid)) in z.read("00-readme.txt").decode()
                assert "\tSTART\t" in z.read("01-timeline.tsv").decode()
            print("H3088_STOCK_AOSP_SIGNED_UI_SELECTION_AND_ZIP_PASS",flush=True)
        finally:
            guest("input","keyevent","4")
    finally:
        f.PACKAGE=old
        guest("am","force-stop",PKG)

@contextmanager
def tap(private,uid):
    detail=guest("dumpsys","package",PKG)
    loc=re.search(r"(?m)^\s*(?:nativeLibraryDir|legacyNativeLibraryDir)=(/data/app/\S+)\s*$",detail)
    assert loc, "the installed native helper directory is missing"
    path=loc[1]
    candidates=[path+"/libwbd_apptrace.so",path+"/x86_64/libwbd_apptrace.so"]
    helper=next((c for c in candidates if guest("sh","-c","test -x "+shlex.quote(c)+"; echo $?")=="0"),None)
    if helper is None:
        cp=re.search(r"(?m)^\s*codePath=(/data/app/\S+)\s*$",detail)
        assert cp,"the installed generated APK has no codePath"
        helper=cp[1]+"/lib/x86_64/libwbd_apptrace.so"
        assert guest("sh","-c","test -x "+shlex.quote(helper)+"; echo $?")=="0"
    boot=str(int(float(guest("cat","/proc/uptime").split()[0])*1000))
    dest=private/"apptrace-kernel.tsv"
    with dest.open("w") as out:
        p=subprocess.Popen(["adb","-s",SERIAL,"shell",helper,boot,str(uid)],
                          stdout=out,stderr=subprocess.STDOUT,stdin=subprocess.PIPE)
        try:
            wait_for(lambda:"status=attached" in dest.read_text(),9,"observer did not attach to the actual WBD TUN")
            time.sleep(.35)
            yield
        finally:
            if p.poll() is None:
                try: p.stdin.write(b"\n");p.stdin.flush()
                except BrokenPipeError: pass
                p.stdin.close()
                try:p.wait(5)
                except subprocess.TimeoutExpired:p.kill();p.wait(3)
        assert p.returncode==0,"owned observer error: "+dest.read_text()[:700]
    t=dest.read_text()
    assert "HELPER_END" in t and "proc_missing_mask=0" in t
    fs=[row.split("\t") for row in t.splitlines() if "\tFLOW\t" in row]
    assert all(int(line[2])==int(uid) for line in fs)
    udp=[q for q in fs if q[5]=="udp" and q[9:11]==["198.19.79.2","45923"] and int(q[21])>0]
    tcp=[q for q in fs if q[5]=="tcp" and q[9:11]==["198.19.79.2","45924"] and int(q[21])>=6553]
    assert udp and tcp,(udp,tcp,t)
    assert max(int(q[14])-int(q[11]) for q in udp)>=300,(udp,tcp)
    assert any(int(q[14])-int(q[11])>=400 for q in tcp),tcp
    assert all("interval_drops=0" in row for row in t.splitlines() if "\tCAPTURE\t" in row)
    Path("h3088-android-observer.tsv").write_text(t)
    print("H3088_AOSP36_OWNED_WBD_TUN_UDP_AND_LONG_TCP_FIRST_REPLY_PASS",flush=True)

