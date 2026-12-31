"""H3357 stock signed APK power lifecycle + independent real rooted CLI screen-off.

No su shim, no app-root grant, no whitelist, no disabled SELinux. Stock AOSP
shell root is used only for the separately labeled authentic CLI experiment.
The signed app may request its normal root path; failure to obtain root is
not a successful tunnel and is reported separately.
"""
import json,os,sys,time,re,tempfile,subprocess,zipfile
from pathlib import Path
from contextlib import ExitStack,contextmanager
import xml.etree.ElementTree as ET
import m0_android_root_fixture as f
import m0_android_root_business as b

SOURCE="04eaff1ad7ac58d2a476998fedb08e24a13a4851"
PKG="org.wbdnext.rootclient.h3125rxaux"

def power(out,name,need_off=False):
    raw=f.guest("dumpsys","power",timeout=12)
    lines=[l.strip() for l in raw.splitlines() if re.search(r"mWakefulness=|Display Power: state=|mHoldingWakeLockSuspendBlocker=|native-owner",l)]
    row={"lines":lines,"screen_off":bool(re.search(r"mWakefulness=(Asleep|Dozing)|Display Power: state=OFF",raw)),
         "app_wake_lock_present":any("PARTIAL_WAKE_LOCK" in l and PKG+":native-owner" in l for l in raw.splitlines())}
    (out/(name+".json")).write_text(json.dumps(row,indent=2)+"\n")
    if need_off:assert row["screen_off"],row
    return row

def sleep_screen(out,name):
    f.guest("svc","power","stayon","false")
    f.guest("input","keyevent","KEYCODE_SLEEP")
    f.wait_for(lambda:power(out,name)["screen_off"],12,"actual AVD display did not turn off")
    return power(out,name,True)

def wake():
    f.guest("input","keyevent","KEYCODE_WAKEUP")
    f.guest("wm","dismiss-keyguard")

def enter(label,value):
    f.click(f.find_view("M0_"+label,scroll=True))
    f.guest("input","keycombination","KEYCODE_CTRL_LEFT","KEYCODE_A")
    f.guest("input","text",value.replace(" ","%s"))
    if "mInputShown=true" in f.guest("dumpsys","input_method",timeout=12):
        f.guest("input","keyevent","KEYCODE_BACK")

def capture_failure(out):
    # Runs before the AVD context destroys its owned guest. Capture actual
    # foreground window/crash/readiness identity, never manufacture a nav.
    for name,args in (
        ("activity",("dumpsys","activity","activities")),
        ("services",("dumpsys","activity","services",PKG)),
        ("window",("dumpsys","window","windows")),
        ("crash",("logcat","-b","crash","-d","-t","150")),
        ("launch-log",("logcat","-d","-t","500","-s","AndroidRuntime:E","ActivityTaskManager:I","WBD_ROOT_POWER:I","WBD_ROOT_DIAG:I","*:S")),
        ("package",("dumpsys","package",PKG)),
        ("power",("dumpsys","power")),
    ):
        try:(out/("failure-"+name+".txt")).write_text(f.guest(*args,timeout=12))
        except Exception as exc:(out/("failure-"+name+".txt")).write_text(type(exc).__name__)
    try:(out/"failure-window.xml").write_bytes(ET.tostring(f.window(),encoding="utf-8"))
    except Exception as exc:(out/"failure-window-error.txt").write_text(type(exc).__name__)
    try:(out/"failure-screen.png").write_bytes(subprocess.check_output(
        ["adb","-s",f.SERIAL,"exec-out","screencap","-p"],timeout=12))
    except Exception:pass

@contextmanager
def capture_live_failure(out):
    try:yield
    except Exception:
        capture_failure(out)
        raise

def await_nav(out,label="nav"):
    # A real Android runtime notification permission prompt is allowed only
    # if its visible text identifies notifications. All other permission,
    # fatal or root dialogs are reported without synthetic consent.
    until=time.monotonic()+45
    while time.monotonic()<until:
        try:
            win=f.window()
            (out/(label+"-window.xml")).write_bytes(ET.tostring(win,encoding="utf-8"))
            nodes=list(win.iter("node"))
            nav=[n for n in nodes if n.get("package")==PKG and n.get("content-desc")=="M0_NAV_CONNECT"]
            if nav:
                f.bounds(nav[0]);return
            prompt=" ".join(n.get("text","") for n in nodes
                if "permissioncontroller" in n.get("package","")).lower()
            allow=[n for n in nodes if "permissioncontroller" in n.get("package","") and
                n.get("resource-id","").endswith(":id/permission_allow_button")]
            if allow and ("notification" in prompt or "通知" in prompt):
                f.click(allow[0])
            elif any("keeps stopping" in n.get("text","").lower() or
                     "has stopped" in n.get("text","").lower() for n in nodes):
                raise RuntimeError("actual signed APK crash dialog")
        except (AssertionError,subprocess.TimeoutExpired):
            pass
        except RuntimeError as exc:
            if str(exc)=="actual signed APK crash dialog":raise
        time.sleep(.5)
    raise TimeoutError("actual signed WBD navigation never appeared")

def launch_signed(out,label):
    wake()
    f.launch_menu()
    await_nav(out,label)

def signed_ui(apk,out):
    out.mkdir(parents=True)
    with zipfile.ZipFile(apk) as z:
        assert z.read("assets/native-amd64/SOURCE").decode().strip()==SOURCE
    f.PACKAGE=PKG;f.ACTIVITY=PKG+"/org.wbdnext.rootclient.RootClientActivity"
    result={"source":SOURCE,"status":"INCOMPLETE","signed_app_authenticated_screenoff":"NOT_RUN",
            "app_root_consent":"NOT_RUN","scope":"stock app UID, Enforcing; no privilege provisioning"}
    try:
        with f.wire("ethernet"),f.owned_dhcp(out) as dhcp,f.emulator(out,api=36),capture_live_failure(out):
            result["stock_system"]=f.build_identity(api=36)
            assert f.guest("id","-u")=="2000" and f.guest("getenforce")=="Enforcing"
            f.adb("install",apk,timeout=80)
            launch_signed(out,"initial-launch")
            perms=f.guest("dumpsys","package",PKG)
            assert "android.permission.WAKE_LOCK: granted=true" in perms, "installed APK has no actual normal WAKE_LOCK permission"
            f.click_tab("设置")
            resident=f.find_view("M0_BACKGROUND_RESIDENT",scroll=True)
            assert resident.get("checked")=="true",resident.attrib
            battery=f.find_view("M0_BACKGROUND_POWER_STATUS",scroll=True)
            assert "电池优化" in battery.get("text","") or "省电" in battery.get("text",""),battery.attrib
            f.click(resident)
            assert f.find_view("M0_BACKGROUND_RESIDENT",scroll=True).get("checked")=="false"
            f.guest("am","force-stop",PKG);launch_signed(out,"relaunch-explicit-off");f.click_tab("设置")
            assert f.find_view("M0_BACKGROUND_RESIDENT",scroll=True).get("checked")=="false","saved explicit false lost"
            f.click(f.find_view("M0_BACKGROUND_RESIDENT",scroll=True))
            # An explicit selection may request notification permission.
            # Back dismisses only if there is a real Android permission dialog.
            time.sleep(.5)
            for n in f.window().iter("node"):
                if "permissioncontroller" in n.get("package","") and n.get("resource-id","").endswith(":id/permission_allow_button"):
                    f.click(n);break
            f.wait_for(lambda:f.find_view("M0_BACKGROUND_RESIDENT",scroll=True).get("checked")=="true",8,"background toggle not saved")
            f.guest("am","force-stop",PKG);launch_signed(out,"relaunch-explicit-on");f.click_tab("设置")
            assert f.find_view("M0_BACKGROUND_RESIDENT",scroll=True).get("checked")=="true"
            result["default_true_explicit_false_persisted"]=True
            result["battery_ui"]=battery.get("text")
            result["idle_power"]=power(out,"signed-idle-before")
            assert not result["idle_power"]["app_wake_lock_present"],"cold disconnected app owns wake lock"
            # Normal user click path, fixture-owned peer only. Never forge UI
            # READY, root credentials, app private files or service intent.
            f.click_tab("服务器")
            for k,v in (("PROFILE_NAME","Owned Power CI"),("SERVER_ADDRESS",f.SERVER4),
                ("SERVER_SNI","example.test"),("USERNAME","bench"),
                ("PASSWORD","fixture-only-password"),("ROUTE_KEY","Abc12345")):enter(k,v)
            f.click_tab("设置")
            if f.find_view("M0_ALL_APPS",scroll=True).get("checked")!="true":
                f.click(f.find_view("M0_ALL_APPS",scroll=True))
            f.click_tab("连接")
            f.wait_for(lambda:dhcp.exists() and f.CLIENT4 in dhcp.read_text() and f.CLIENT4 in f.guest("ip","-4","-o","addr","show"),
                35,"isolated Android framework DHCP not available")
            f.click(f.find_view("M0_NETWORK_PICKER",scroll=True))
            wire=[n for n in f.window().iter("node") if n.get("text","").startswith("有线 · ") and f.bounds(n)]
            assert len(wire)==1, "cannot select the actual isolated Ethernet Network"
            f.click(wire[0])
            result["start_attempt"]="APP_UI_CLICK"
            f.click(f.find_view("M0_CONNECT",scroll=True))
            # Power evidence is read from the actual app log tag, even when
            # stock su refuses immediately before any authenticated owner.
            def power_log():
                return f.guest("logcat","-d","-s","WBD_ROOT_POWER:I","WBD_ROOT_DIAG:I","*:S",timeout=8)
            deadline=time.monotonic()+20
            while time.monotonic()<deadline:
                raw=power_log()
                if "OWNER_WAKE_LOCK_ACQUIRED" in raw or "START_REFUSED" in raw or "UI_START_REJECTED" in raw:break
                time.sleep(.25)
            result["after_start_power"]=power(out,"signed-owner-attempt")
            result["screenoff"]=sleep_screen(out,"signed-screenoff")
            time.sleep(5)
            result["screenoff_after"]=power(out,"signed-off-five-seconds",True)
            launch_signed(out,"after-screenoff")
            # If the platform accepted a real su invocation, cancel it
            # through the app's own STOP (not force-stop or a root signal).
            try:
                stop=f.find_view("M0_DISCONNECT",scroll=True)
                if stop.get("enabled")=="true":f.click(stop)
            except (AssertionError,RuntimeError,TimeoutError):
                pass
            if "OWNER_WAKE_LOCK_ACQUIRED" in power_log():
                f.wait_for(lambda:"OWNER_WAKE_LOCK_RELEASED" in power_log() and not power(out,"signed-owner-stop")["app_wake_lock_present"],
                    30,"owner wake lock not released after native refusal/explicit STOP")
                result["actual_app_wake_acquire_release"]="PASS"
            else:
                result["actual_app_wake_acquire_release"]="NOT_RUN_PRE_OWNER_START_REFUSED"
            raw=power_log();(out/"signed-power-markers.log").write_text(raw)
            result["root_launch_failure_observed"]=("ROOT_LAUNCH_FAILED" in raw or "ROOT_PROCESS_EXIT_NONZERO" in raw)
            result["actual_native_ready_observed"]="NATIVE_M4_AND_UID_READY" in raw
            assert not result["actual_native_ready_observed"],"isolated app attempt has no authentic server and cannot claim READY"
            assert not power(out,"signed-after-stop")["app_wake_lock_present"]
            assert f.guest("id","-u")=="2000" and f.guest("getenforce")=="Enforcing"
            result["status"]="PASS_SCOPED_UI"
    finally:(out/"signed-ui.json").write_text(json.dumps(result,ensure_ascii=False,indent=2)+"\n")
    return result

def rooted_cli(android,linux,out):
    out.mkdir(parents=True)
    result={"source":SOURCE,"status":"INCOMPLETE","scope":"independent genuine stock adb-root CLI native TLS/RAW/TUN; NO signed app service wake lock",
            "screenoff_business_rounds":[]}
    try:
        # Verified hosted fixture scope remains in effect. Do not invoke the
        # unrelated H3261 bulk mixed/AB workload; qualify exact native defaults.
        assert f.h3261_scope()
        b.h3261_scope=lambda:False
        with f.wire("ethernet"),f.owned_dhcp(out) as dhcp,f.emulator(out,api=36):
            result["stock_system"]=f.build_identity(api=36)
            with f.root_guest() as enforcing:
                assert enforcing=="Enforcing"
                result["link"]={};tap=f.witness_links(result["link"],dhcp,False,"ethernet")
                result["native_sha256"]=f.native_products(android,linux,SOURCE)
                dev=tap["guest_iface"]
                with tempfile.TemporaryDirectory() as scratch:
                    net=b.android_network(out,Path(scratch),dev,"ethernet")
                original_exchange=b.app_exchange
                def screenoff_exchange(case,lease,mtu,network,**kwargs):
                    assert not kwargs.get("foreground",False) and not kwargs.get("direct",False)
                    sleep_screen(case,"native-screenoff-start")
                    began=time.monotonic()
                    final=None
                    try:
                        for i,at in enumerate((0,30,60)):
                            time.sleep(max(0,began+at-time.monotonic()))
                            power(case,"native-before-"+str(i),True)
                            child=case/("screenoff-exchange-"+str(i));child.mkdir()
                            final=original_exchange(child,lease,mtu,network,**kwargs)
                            power(case,"native-after-"+str(i),True)
                            result["screenoff_business_rounds"].append({"elapsed_s":time.monotonic()-began,"exchange":final})
                        assert time.monotonic()-began>=60
                        return final
                    finally:wake()
                b.app_exchange=screenoff_exchange
                try:
                    case=out/"normal-fixed4";case.mkdir()
                    result["actual_native"]=b.qualified_service(case,linux,android/"wbd-v4-client",android/"libwbd_engine.so",
                        dev,"normal-fixed4",net,outer_mtu=1350,fixed_profile=6)
                finally:b.app_exchange=original_exchange
                assert len(result["screenoff_business_rounds"])==3
                result["status"]="PASS_SCOPED_CLI_SCREENOFF"
            assert f.guest("id","-u")=="2000" and f.guest("getenforce")=="Enforcing"
    finally:(out/"rooted-cli.json").write_text(json.dumps(result,ensure_ascii=False,indent=2)+"\n")
    return result

def main():
    f.hosted()
    assert os.environ["PRODUCT_SOURCE"]==SOURCE==os.environ["WBD_ANDROID_ARTIFACT_SOURCE"]
    assert len(sys.argv)==6 and sys.argv[1] in ("signed","cli")
    mode=sys.argv[1]
    apk,android,linux,out=map(lambda x:Path(x).resolve(),sys.argv[2:6])
    out.mkdir(parents=True,exist_ok=True)
    errors={}
    try:
        if mode=="signed":signed_ui(apk,out/"signed")
        else:rooted_cli(android,linux,out/"cli")
    except Exception as exc:
        import traceback
        errors[mode]={"type":type(exc).__name__,"trace":traceback.format_exc()}
    (out/"summary.json").write_text(json.dumps({"source":SOURCE,"mode":mode,"errors":errors},indent=2)+"\n")
    if errors:raise AssertionError(errors)

if __name__=="__main__":main()
