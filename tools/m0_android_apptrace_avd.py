"""Qualify the H3088 APK and observer on the official Android 16 owned fixture."""
from contextlib import contextmanager
import os
from pathlib import Path
import re
import subprocess
import tempfile
import time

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
        row=next((n for n in dialog.iter("node") if known_pkg in n.get("text","")),None)
        if row is None:
            all_rows=[n.get("text","") for n in dialog.iter("node") if "UID "+str(uid) in n.get("text","")]
            print("H3088_UI_FIRST_PAGE_DOES_NOT_SHOW_TEST_APP "+str(bool(all_rows)),flush=True)
        guest("input","keyevent","4")
        assert find_view("停止记录",scroll=True).get("enabled")=="false"
        print("H3088_STOCK_AOSP_APPTRACE_ENTRY_PASS",flush=True)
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
    helper=next((c for c in candidates if guest("sh","-c","test -x "+c+"; echo $?")=="0"),None)
    if helper is None:
        cp=re.search(r"(?m)^\s*codePath=(/data/app/\S+)\s*$",detail)
        assert cp,"the installed generated APK has no codePath"
        helper=cp[1]+"/lib/x86_64/libwbd_apptrace.so"
        assert guest("sh","-c","test -x "+helper+"; echo $?")=="0"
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
    udp=[q for q in fs if q[5]=="udp" and q[9:11]==["198.19.79.2","45923"] and int(q[20])>0]
    tcp=[q for q in fs if q[5]=="tcp" and q[9:11]==["198.19.79.2","45924"] and int(q[20])>=6553]
    assert udp and tcp,(udp,tcp,t)
    assert max(int(q[14])-int(q[11]) for q in udp)>=300,(udp,tcp)
    assert any(int(q[14])-int(q[11])>=400 for q in tcp),tcp
    assert all("interval_drops=0" in row for row in t.splitlines() if "\tCAPTURE\t" in row)
    Path("h3088-android-observer.tsv").write_text(t)
    print("H3088_AOSP36_OWNED_WBD_TUN_UDP_AND_LONG_TCP_FIRST_REPLY_PASS",flush=True)

