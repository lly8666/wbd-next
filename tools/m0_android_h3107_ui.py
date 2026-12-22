"""H3107 exact signed launcher and scoped tether control from the user's UI."""
from m0_android_root_clean_ui import control, page_nodes
import m0_android_root_fixture as f
import re

def ui(package):
    previous=(f.PACKAGE,f.ACTIVITY)
    f.PACKAGE=package
    f.ACTIVITY=package+"/org.wbdnext.rootclient.RootClientActivity"
    try:
        f.guest("svc","power","stayon","true")
        f.guest("input","keyevent","KEYCODE_WAKEUP")
        f.guest("wm","dismiss-keyguard")
        def home_is_visible():
            try:
                return f.find_view("M0_NAV_CONNECT")
            except (AssertionError,RuntimeError):
                return None
        try:
            f.launch_menu()
            try:
                f.wait_for(home_is_visible,14,"installed signed WBD launcher did not become visible")
            except TimeoutError:
                f.guest("am","force-stop",package)
                f.guest("wm","dismiss-keyguard")
                f.launch_menu()
                f.wait_for(home_is_visible,14,"installed signed WBD launcher not visible after relaunch")
        except (AssertionError,RuntimeError,TimeoutError):
            # The test device contains only fixture data. Keep only enough
            # launcher/crash information to distinguish boot timing from app faults.
            focus=f.guest("dumpsys","window","windows")
            print("WBD_HOSTED_LAUNCHER_FOCUS",
                  [line.strip() for line in focus.splitlines() if re.search(r"mCurrentFocus|mFocusedApp",line)][-6:],flush=True)
            crash=f.guest("logcat","-b","crash","-d","-t","80")
            print("WBD_HOSTED_LAUNCHER_CRASH",crash[-5000:],flush=True)
            try:
                packages=sorted({n.get("package") for n in f.window().iter("node") if n.get("package")})
                print("WBD_HOSTED_LAUNCHER_VISIBLE_PACKAGES",packages,flush=True)
            except (AssertionError,RuntimeError,TimeoutError):
                pass
            raise
        settings=page_nodes("设置")
        choices=control(settings,"M0_NETWORK_RECOVERY")
        assert choices and all(n.get("text")=="切网自动重连" for n in choices)
        assert not any(n.get("content-desc") in ("M0_RECOVERY_FOREGROUND","M0_RECOVERY_BACKGROUND") for n in settings)
        f.click_tab("设置")
        item=f.find_view("M0_NETWORK_RECOVERY",scroll=True)
        assert item.get("checked")=="false"
        f.click(item)
        assert f.find_view("M0_NETWORK_RECOVERY",scroll=True).get("checked")=="true"
        f.click(f.find_view("M0_NETWORK_RECOVERY",scroll=True))
        check=f.find_view("M0_TETHER_FULL_CONE",scroll=True)
        assert check.get("checked")=="false"
        assert check.get("enabled")=="true"
        f.click(check)
        assert f.find_view("M0_TETHER_FULL_CONE",scroll=True).get("checked")=="true"
        f.click(f.find_view("M0_TETHER_FULL_CONE",scroll=True))
        assert f.find_view("M0_TETHER_FULL_CONE",scroll=True).get("checked")=="false"
        return {"one_recovery_checkbox":True,"cone_in_settings":True,"cone_default_off":True,"cone_user_can_enable_and_disable":True,
                "root_manager_and_default_network_transition":"NOT_RUN"}
    finally:
        f.PACKAGE,f.ACTIVITY=previous
