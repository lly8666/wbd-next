"""H3107 exact signed launcher and scoped tether control from the user's UI."""
from m0_android_root_clean_ui import control, page_nodes
import m0_android_root_fixture as f

def ui(package):
    previous=(f.PACKAGE,f.ACTIVITY)
    f.PACKAGE=package
    f.ACTIVITY=package+"/org.wbdnext.rootclient.RootClientActivity"
    try:
        f.launch_menu()
        f.find_view("M0_NAV_CONNECT")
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
        f.click_tab("应用")
        assert f.find_view("M0_TETHER_FULL_CONE",scroll=True).get("checked")=="false"
        scope=f.find_view("M0_TETHER_SHARING",scroll=True)
        assert scope.get("enabled")=="true"
        f.click(scope)
        check=f.find_view("M0_TETHER_FULL_CONE",scroll=True)
        assert check.get("enabled")=="true"
        f.click(check)
        assert f.find_view("M0_TETHER_FULL_CONE",scroll=True).get("checked")=="true"
        f.click(f.find_view("M0_TETHER_FULL_CONE",scroll=True))
        assert f.find_view("M0_TETHER_FULL_CONE",scroll=True).get("checked")=="false"
        return {"one_recovery_checkbox":True,"cone_default_off":True,"cone_user_can_enable_and_disable":True,
                "root_manager_and_default_network_transition":"NOT_RUN"}
    finally:
        f.PACKAGE,f.ACTIVITY=previous
