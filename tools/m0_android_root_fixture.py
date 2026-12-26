"""Source-locked stock AOSP userdebug/TAP fixture. No product or device privilege provisioning."""
import argparse
from contextlib import ExitStack, contextmanager
import hashlib
import json
import os
from pathlib import Path
import re
import shlex
import shutil
import subprocess
import tempfile
import time
import xml.etree.ElementTree as ET

REF = "refs/heads/experiment/m0-android-root-port"
REPLAY_SOURCE = "885c078a71269f4c0ec4044da215096f4fc3c02a"
H3045_FROZEN_PRODUCT = "a1b26c5d4756eb08c4e94d60cb119ce514f7f142"
AVD = "wbd-h3037-root-api35"
SERIAL = "emulator-5554"
BRIDGE, TAP, ISOLATED_WIRED_TAP = "m0droidbr0", "m0droidtap0", "m0droidnull0"
SERVER, ORIGIN = "wbd-droid-s", "wbd-droid-app"
PACKAGE = "org.wbdnext.rootclient.uitest"
ACTIVITY = PACKAGE + "/org.wbdnext.rootclient.RootClientActivity"
SERVER4, CLIENT4 = "10.248.79.2", "10.248.79.3"
SERVER6, CLIENT6 = "fd42:b0d:79::2", "fd42:b0d:79::3"
ORIGIN4 = "198.19.79.2"


def call(cmd, *, timeout=20, check=True, input=None, env=None):
    proc=subprocess.run(list(map(str,cmd)),text=True,capture_output=True,timeout=timeout,input=input,env=env)
    if check and proc.returncode:
        raise RuntimeError(f"{Path(str(cmd[0])).name} exited {proc.returncode}: {proc.stdout[-500:]} {proc.stderr[-1000:]}")
    return proc


def run(*cmd, timeout=20, input=None):
    return call(cmd,timeout=timeout,input=input).stdout


def host(*args):
    return run("sudo","-n",*args)


def ns(n,*args,timeout=20):
    return run("sudo","-n","ip","netns","exec",n,*args,timeout=timeout)


def adb(*args, timeout=20):
    return run("adb","-s",SERIAL,*args,timeout=timeout)


def guest(*args, timeout=20):
    return adb("shell",shlex.join(map(str,args)),timeout=timeout).strip()


def h3147_frozen_replay():
    return (os.environ.get("GITHUB_ACTIONS")=="true"
            and os.environ.get("RUNNER_ENVIRONMENT")=="github-hosted"
            and os.environ.get("GITHUB_REF")=="refs/heads/experiment/m0-win-android-integration-h3085"
            and os.environ.get("GITHUB_EVENT_NAME")=="push"
            and os.environ.get("GITHUB_WORKFLOW")=="H3147 exact Android remaining mode acceptance"
            and os.environ.get("WBD_H3147_FEC_VERIFY")=="1"
            and os.environ.get("WBD_ANDROID_ARTIFACT_SOURCE")=="62dc741bd9e62e7205d374c563356237a35f1011")

def h3284_scope():
    return (os.environ.get("GITHUB_ACTIONS")=="true" and
            os.environ.get("GITHUB_EVENT_NAME")=="push" and
            os.environ.get("GITHUB_REF")=="refs/heads/experiment/h3284-android-strong-purge" and
            os.environ.get("GITHUB_WORKFLOW")=="H3284 Android strong purge API34 paired qualification" and
            os.environ.get("WBD_H3284_ANDROID_MEMORY")=="1" and
            re.fullmatch(r"[0-9a-f]{40}",os.environ.get("PRODUCT_SOURCE","")) is not None and
            os.environ.get("WBD_ANDROID_ARTIFACT_SOURCE")==os.environ.get("PRODUCT_SOURCE") and
            os.environ.get("BASELINE_PRODUCT_SOURCE")=="5715585dd3c9738f6aac12fa77f8e6893c3c3043" and
            os.environ.get("BASELINE_CENTRAL_SOURCE")=="01e342643a977b1f77404994044e3cba8abd5f47")

def h3261_scope():
    return (os.environ.get("GITHUB_ACTIONS")=="true" and os.environ.get("GITHUB_EVENT_NAME")=="push"
            and os.environ.get("GITHUB_WORKFLOW")==os.environ.get("H3261_EXPECTED_WORKFLOW") and os.environ.get("H3261_EXPECTED_WORKFLOW","").startswith("H3261")
            and os.environ.get("GITHUB_REF")==os.environ.get("H3261_EXPECTED_REF")
            and os.environ.get("WBD_H3261_ANDROID_QUAL")=="1"
            and re.fullmatch(r"[0-9a-f]{40}",os.environ.get("PRODUCT_SOURCE","")) is not None
            and os.environ.get("WBD_ANDROID_ARTIFACT_SOURCE")==os.environ.get("PRODUCT_SOURCE"))

def h3246_frozen_replay():
    return (os.environ.get("GITHUB_REF")=="refs/heads/experiment/h3246-android-unlimited"
            and os.environ.get("GITHUB_EVENT_NAME")=="push"
            and os.environ.get("GITHUB_WORKFLOW")=="H3246 actual Android unlimited mixed qualification"
            and os.environ.get("WBD_H3246_MIXED")=="1"
            and os.environ.get("WBD_ANDROID_ARTIFACT_SOURCE")=="1769f1f27cd1254264ccee7cb06d5440a265211b")

def hosted():
    assert os.environ.get("GITHUB_ACTIONS")=="true" and os.environ.get("RUNNER_ENVIRONMENT")=="github-hosted"
    selected_ref=os.environ.get("GITHUB_REF")
    integration_replay=(selected_ref=="refs/heads/experiment/m0-win-android-integration-h3085" and
                        os.environ.get("GITHUB_EVENT_NAME")=="push" and
                        os.environ.get("WBD_H3085_ANDROID_REPLAY")=="1" and
                        os.environ.get("WBD_ANDROID_ARTIFACT_SOURCE")=="0dcc8b0b4e0957bff367bed831cd64d398d15d7a")
    h3089_system_dns=(selected_ref=="refs/heads/experiment/m0-win-android-integration-h3085" and
                     os.environ.get("GITHUB_EVENT_NAME")=="push" and
                     os.environ.get("GITHUB_WORKFLOW")=="H3089 Android 16 actual system DNS qualification" and
                     os.environ.get("WBD_H3089_SYSTEM_DNS")=="1" and
                     os.environ.get("PRODUCT")=="57b97bbbbe53584e65d633fafec7ae837616efed")
    h3090_game=(selected_ref=="refs/heads/experiment/m0-win-android-integration-h3085" and
               os.environ.get("GITHUB_EVENT_NAME")=="push" and
               os.environ.get("GITHUB_WORKFLOW")=="H3090 Android Game Off baseline" and
               os.environ.get("WBD_H3090_GAME_BASELINE")=="1" and
               os.environ.get("PRODUCT")=="57b97bbbbe53584e65d633fafec7ae837616efed")
    h3090_system=(selected_ref=="refs/heads/experiment/m0-win-android-integration-h3085" and
                  os.environ.get("GITHUB_EVENT_NAME")=="push" and
                  os.environ.get("GITHUB_WORKFLOW")=="H3090 Android Root system TUN qualification" and
                  os.environ.get("WBD_H3090_SYSTEM_TUN")=="1" and
                  os.environ.get("PRODUCT")=="011c351c50e789f9a8a51352e7eff759bd855dba")
    h3090_game_candidate=(selected_ref=="refs/heads/experiment/m0-win-android-integration-h3085" and
               os.environ.get("GITHUB_EVENT_NAME")=="push" and
               os.environ.get("GITHUB_WORKFLOW")=="H3090 Android Game Off candidate" and
               os.environ.get("WBD_H3090_GAME_CANDIDATE")=="1" and
               os.environ.get("PRODUCT")=="011c351c50e789f9a8a51352e7eff759bd855dba")
    h3092_stall=(selected_ref=="refs/heads/experiment/m0-win-android-integration-h3085" and
                 os.environ.get("GITHUB_EVENT_NAME")=="push" and
                 os.environ.get("GITHUB_WORKFLOW")=="H3092 Android Fixed6 and Off ICMP under concurrent ordinary App reads" and
                 os.environ.get("WBD_H3092_STALL")=="1" and
                 os.environ.get("H3092_MODE") in ("fixed6","off") and
                 os.environ.get("PRODUCT")=="011c351c50e789f9a8a51352e7eff759bd855dba")
    h3095_tether=(selected_ref=="refs/heads/experiment/m0-win-android-integration-h3085" and
                 os.environ.get("GITHUB_EVENT_NAME")=="push" and
                 os.environ.get("GITHUB_WORKFLOW")=="H3095 Android 16 tether DNS and foreground qualification" and
                 os.environ.get("WBD_H3095_TETHER")=="1" and
                 re.fullmatch(r"[0-9a-f]{40}",os.environ.get("PRODUCT","")) is not None)
    h3106_performance=(selected_ref=="refs/heads/experiment/m0-win-android-integration-h3085" and
                        os.environ.get("GITHUB_EVENT_NAME")=="push" and
                        os.environ.get("GITHUB_WORKFLOW") in ("H3106 Android exact-APK device qualification",
                                                              "H3106 Android Root build and owned validation") and
                        os.environ.get("WBD_H3106_PERFORMANCE")=="1")
    h3108_matrix=(selected_ref=="refs/heads/experiment/m0-win-android-integration-h3085" and
                  os.environ.get("GITHUB_EVENT_NAME")=="push" and
                  os.environ.get("GITHUB_WORKFLOW")=="H3108 Android 9–16 compatibility" and
                  os.environ.get("WBD_H3108_MATRIX")=="1" and
                  (os.environ.get("PRODUCT")==os.environ.get("GITHUB_SHA") or
                   os.environ.get("PRODUCT")=="d1e7a77c125f7a9ce3529507fee4f4d1f9ed774a"))
    h3147_fec=(selected_ref=="refs/heads/experiment/m0-win-android-integration-h3085" and
               os.environ.get("GITHUB_EVENT_NAME")=="push" and
               os.environ.get("GITHUB_WORKFLOW") in ("H3147 cross-platform FEC defaults release","H3208 cross-platform native optimization qualification","H3216 three-platform exact release and native acceptance") and
               os.environ.get("WBD_H3147_FEC_VERIFY")=="1" and
               os.environ.get("WBD_ANDROID_ARTIFACT_SOURCE")==os.environ.get("GITHUB_SHA"))
    assert (h3284_scope() or h3261_scope() or h3246_frozen_replay() or h3147_fec or h3147_frozen_replay() or selected_ref==REF or integration_replay or h3089_system_dns or h3090_game
            or h3090_system or h3090_game_candidate or h3092_stall or h3095_tether or h3106_performance or h3108_matrix)
    assert os.environ.get("GITHUB_SHA")==run("git","rev-parse","HEAD").strip()


def wait_for(fn, timeout, message):
    deadline=time.monotonic()+timeout
    while time.monotonic()<deadline:
        val=fn()
        if val:
            return val
        time.sleep(.5)
    raise TimeoutError(message)


def no_previous(name):
    return call(["ip","link","show","dev",name],check=False).returncode!=0


@contextmanager
def wire(medium="ethernet"):
    # Only ephemeral runner-owned bridge/TAP and two netns. No system routes,
    # default gateway, forwarding tunables, physical interface, or NAT here.
    names={line.split()[0] for line in host("ip","netns","list").splitlines() if line}
    assert not names.intersection({SERVER,ORIGIN}),names
    links=(BRIDGE,TAP,ISOLATED_WIRED_TAP,"m0droids0","m0droido0")
    assert all(no_previous(n) for n in links)
    with ExitStack() as cleanup:
        for n in (SERVER,ORIGIN):
            host("ip","netns","add",n)
            cleanup.callback(host,"ip","netns","del",n)
            ns(n,"ip","link","set","lo","up")
        host("ip","link","add",BRIDGE,"type","bridge")
        cleanup.callback(host,"ip","link","del",BRIDGE)
        host("ip","link","set",BRIDGE,"up")
        host("ip","tuntap","add","dev",TAP,"mode","tap","user",str(os.getuid()))
        cleanup.callback(host,"ip","link","del",TAP)
        host("ip","link","set",TAP,"master",BRIDGE,"up")
        if medium=="wifi":
            # Stock emulator otherwise gives its *other* NIC userspace NAT.
            # An unused TAP with no bridge, IP, or uplink confines Ethernet.
            host("ip","tuntap","add","dev",ISOLATED_WIRED_TAP,"mode","tap","user",str(os.getuid()))
            cleanup.callback(host,"ip","link","del",ISOLATED_WIRED_TAP)
            host("ip","link","set",ISOLATED_WIRED_TAP,"up")
        for n,peer in ((SERVER,"m0droids0"),(ORIGIN,"m0droido0")):
            host("ip","link","add",peer,"type","veth","peer","name","wan0","netns",n)
            cleanup.callback(host,"ip","link","del",peer)
            host("ip","link","set",peer,"master",BRIDGE,"up")
            ns(n,"ip","link","set","wan0","mtu","1500","up")
        ns(SERVER,"ip","-4","addr","add",SERVER4+"/24","dev","wan0")
        ns(SERVER,"ip","-6","addr","add",SERVER6+"/64","dev","wan0")
        ns(SERVER,"ip","-4","route","add",ORIGIN4+"/32","dev","wan0")
        ns(ORIGIN,"ip","-4","addr","add",ORIGIN4+"/24","dev","wan0")
        ns(ORIGIN,"ip","-4","route","add",SERVER4+"/32","dev","wan0")
        yield


@contextmanager
def owned_legacy_dual_tap(enabled=False):
    # Some pre-R emulator images hand the old wlan0 driver the primary
    # QEMU NIC. Both possible paths are this test's isolated TAPs; neither
    # has a physical uplink. The Android lease/MAC and actual WBD ingress
    # remain required instead of assigning a fabricated framework network.
    if enabled:
        assert no_previous(BRIDGE) is False and no_previous(ISOLATED_WIRED_TAP) is False
        host("ip","link","set",ISOLATED_WIRED_TAP,"master",BRIDGE,"up")
    try:
        yield
    finally:
        if enabled:
            host("ip","link","set",ISOLATED_WIRED_TAP,"nomaster")


@contextmanager
def tap_capture(out):
    if not shutil.which("tcpdump"):
        yield
        return
    # The interface is only the owned lab TAP, no physical interface, and
    # only header summaries of discovery and ICMP are written.
    path=out/"tap-wire.log"
    with path.open("w") as log:
        with subprocess.Popen(["sudo","-n","tcpdump","-i",TAP,"-n","-e","-l","-s","96","-c","130",
            "arp or icmp or icmp6 or (udp and (port 67 or port 68))"],
            stdout=log,stderr=subprocess.STDOUT) as proc:
            try:
                wait_for(lambda:"listening on" in path.read_text(),6,"owned TAP capture did not attach")
                yield
            finally:
                if proc.poll() is None:
                    proc.terminate()
                    try:
                        proc.wait(7)
                    except subprocess.TimeoutExpired:
                        proc.kill()
                        proc.wait(5)


@contextmanager
def owned_dhcp(out, dns=None):
    # Stock Android's Ethernet agent must acquire the genuine framework
    # Network. Only our isolated S/wan0 TAP bridge has DHCP; never bind host
    # uplink/loopback, publish DNS, or provide a route to the outside Internet.
    lease_file=(out/"dhcp-lease.txt").resolve()
    with (out/"dhcp.log").open("w") as log:
        with subprocess.Popen(["sudo","-n","ip","netns","exec",SERVER,"dnsmasq",
            "--conf-file=/dev/null","--keep-in-foreground","--user=root","--group=root","--interface=wan0",
            "--bind-interfaces","--port=0","--dhcp-authoritative","--log-dhcp","--log-facility=-",
            "--dhcp-range="+CLIENT4+","+CLIENT4+",255.255.255.0,10m",
            "--dhcp-option=option:router,"+SERVER4,
            "--dhcp-option=option:dns-server"+(","+dns if dns else ""),
            "--dhcp-leasefile="+str(lease_file)],stdout=log,stderr=subprocess.STDOUT) as proc:
            try:
                wait_for(lambda:proc.poll() is None and "DHCP, IP range" in (out/"dhcp.log").read_text(),8,
                         "isolated dnsmasq did not show its owned single-address range")
                yield lease_file
            finally:
                if proc.poll() is None:
                    proc.terminate()
                    try:
                        proc.wait(8)
                    except subprocess.TimeoutExpired:
                        proc.kill()
                        proc.wait(5)


@contextmanager
def emulator(out,medium="ethernet",classic_wifi=False,*,api=35):
    assert api in range(28,37)
    sdk=Path(os.environ["ANDROID_HOME"])
    binary=sdk/"emulator/emulator"
    assert Path("/dev/kvm").is_char_device() and os.access("/dev/kvm",os.R_OK|os.W_OK), "CAPABILITY_UNAVAILABLE: hosted KVM"
    assert Path("/dev/net/tun").is_char_device(),"CAPABILITY_UNAVAILABLE: hosted TAP"
    assert not [l for l in run("adb","devices").splitlines()[1:] if l.strip()], "refuse a nonempty adb inventory"
    help_result=call([binary,"-help-net-tap"])
    assert "-net-tap" in help_result.stdout+help_result.stderr, "CAPABILITY_UNAVAILABLE: stock emulator has no wired TAP option"
    argv=["-net-tap",TAP]
    if medium=="wifi":
        help_result=call([binary,"-help-wifi-tap"])
        assert "-wifi-tap" in help_result.stdout+help_result.stderr,"CAPABILITY_UNAVAILABLE: stock emulator has no Wi-Fi TAP option"
        argv=["-net-tap",ISOLATED_WIRED_TAP,"-wifi-tap",TAP]
        if classic_wifi:
            # Host emulator networking model only. No guest security policy
            # switches; a real DHCP lease + public Network is still required.
            argv += ["-feature","VirtioWifi,-WiFiPacketStream","-verbose"]
    with tempfile.TemporaryDirectory(prefix="wbd-owned-avd-") as tmp:
        registry=Path(tmp)/"avd"
        registry.mkdir()
        env=dict(os.environ,ANDROID_HOME=str(sdk),ANDROID_SDK_ROOT=str(sdk),
                 ANDROID_AVD_HOME=str(registry))
        flavor="google_apis" if api==28 else "default"
        create=call([sdk/"cmdline-tools/latest/bin/avdmanager","create","avd","--name",AVD,
            "--path",registry/(AVD+".avd"),"--package",f"system-images;android-{api};{flavor};x86_64",
            "--device","pixel","--force"],input="no\n",env=env)
        (out/"avd-create.log").write_text(create.stdout+create.stderr)
        listed=call([binary,"-list-avds"],env=env)
        names=listed.stdout.splitlines()
        assert (registry/(AVD+".ini")).is_file() and AVD in names, (registry,names,listed.stderr)
        (out/"avd-inventory.log").write_text(listed.stdout+listed.stderr)
        with (out/"emulator.log").open("w") as log:
            with subprocess.Popen([binary,"-avd",AVD,"-port","5554","-accel","on","-no-window","-no-audio",
                                   "-no-boot-anim","-no-snapshot","-wipe-data","-gpu","swiftshader_indirect",
                                   *argv],stdout=log,stderr=subprocess.STDOUT,env=env) as proc:
                def alive():
                    if proc.poll() is not None:
                        raise RuntimeError(f"stock AVD exited {proc.returncode}: "+(out/"emulator.log").read_text()[-2500:])
                def attached():
                    alive()
                    try:
                        state=call(["adb","-s",SERIAL,"get-state"],timeout=5,check=False)
                        return state.returncode==0 and state.stdout.strip()=="device"
                    except subprocess.TimeoutExpired:
                        return False
                try:
                    wait_for(attached,150,"stock AOSP never attached adb")
                    def boot():
                        alive()
                        return guest("getprop","sys.boot_completed")=="1"
                    wait_for(boot,160,"stock AOSP Android did not finish boot")
                    guest("pm","path","android")
                    yield
                finally:
                    try:
                        call(["adb","-s",SERIAL,"emu","kill"],timeout=8,check=False)
                    except subprocess.TimeoutExpired:
                        pass
                    if proc.poll() is None:
                        proc.terminate()
                        try:
                            proc.wait(10)
                        except subprocess.TimeoutExpired:
                            proc.kill()
                            proc.wait(5)


def build_identity(*,api=35):
    assert api in range(28,37)
    fields={key:guest("getprop",key) for key in (
        "ro.build.type","ro.debuggable","ro.build.fingerprint","ro.product.cpu.abi",
        "ro.build.version.sdk","ro.kernel.qemu","ro.boot.qemu","ro.boot.verifiedbootstate")}
    assert fields["ro.build.type"] in ("eng","userdebug") and fields["ro.debuggable"]=="1",fields
    assert fields["ro.product.cpu.abi"]=="x86_64" and fields["ro.build.version.sdk"]==str(api),fields
    assert "1" in (fields["ro.kernel.qemu"],fields["ro.boot.qemu"]),fields
    assert guest("id","-u")=="2000","regular app smoke must precede any adb-root CLI business"
    return fields


def window():
    path="/data/local/tmp/wbd-root-h3037.xml"
    for n in range(3):
        guest("rm","-f",path)
        detail=""
        try:
            detail=guest("uiautomator","dump",path,timeout=20)
            root=ET.fromstring(guest("cat",path))
            guest("rm",path)
            return root
        except (RuntimeError,ET.ParseError,subprocess.TimeoutExpired) as e:
            if n==2:raise RuntimeError(f"unable to read a fresh app window: {detail[:200]}") from e
            time.sleep(1)


def app_nodes(root):
    return [n for n in root.iter("node") if n.get("package")==PACKAGE]


def bounds(node):
    box=tuple(map(int,re.findall(r"\d+",node.get("bounds",""))))
    assert len(box)==4 and box[2]>box[0] and box[3]>box[1],node.attrib
    return box


def find_view(label, scroll=False):
    root=window()
    for direction in [0,*([1,-1] if scroll else [])]:
        for _ in range(1 if direction==0 else 6):
            matches=[n for n in app_nodes(root) if label in (n.get("text"),n.get("content-desc"))]
            if matches:
                node,=matches
                return node
            panes=[n for n in app_nodes(root) if n.get("scrollable")=="true"]
            if not panes or direction==0:
                break
            x0,y0,x1,y1=max(map(bounds,panes),key=lambda v:(v[2]-v[0])*(v[3]-v[1]))
            x=(x0+x1)//2
            ys=(y0+(y1-y0)//4,y0+3*(y1-y0)//4)
            start,end=ys if direction<0 else ys[::-1]
            guest("input","swipe",x,start,x,end,280)
            root=window()
    raise AssertionError(f"actual root app control not visible: {label}")


def click(node):
    assert node.get("enabled")=="true",node.attrib
    x0,y0,x1,y1=bounds(node)
    guest("input","tap",(x0+x1)//2,(y0+y1)//2)


def launch_menu():
    started=guest("am","start","-W","-a","android.intent.action.MAIN","-c","android.intent.category.LAUNCHER","-n",ACTIVITY)
    assert "Status: ok" in started,started


MODE_UI_LABELS={
    "normal":("normal","Normal"),
    "fec-fixed":("fec-fixed","Normal · 固定 FEC"),
    "fec-auto":("fec-auto","Normal · 自动 FEC"),
    "game2":("game2","Game 2"),
    "game4":("game4","Game 4"),
    "game2-fixed":("game2-fixed","Game 2 · 固定 FEC"),
    "game4-fixed":("game4-fixed","Game 4 · 固定 FEC"),
}
NAV_IDS={"连接":"M0_NAV_CONNECT","服务器":"M0_NAV_SERVERS","应用":"M0_NAV_APPS","设置":"M0_NAV_SETTINGS"}


def click_tab(label):
    # Keep a previous signed APK compatible, but prefer the distinct role
    # identifier on the current product. Never select the Connect action.
    buttons=[n for n in app_nodes(window()) if n.get("class")=="android.widget.Button"]
    nodes=[n for n in buttons if n.get("content-desc")==NAV_IDS[label]]
    if nodes:
        node,=nodes
    else:
        candidates=[n for n in buttons if n.get("text")==label]
        assert candidates,f"top-level tab not found: {label}"
        node=min(candidates,key=lambda n:bounds(n)[1])
    click(node)


def spinner_value(label,expected):
    node=find_view(label,scroll=True)
    labels=MODE_UI_LABELS[expected] if label=="M0_TRANSPORT_MODE" else (expected,)
    assert any(n.get("text") in labels for n in node.iter("node")),f"{label} selection not read back"


def gui_defaults(saved=False):
    click_tab("连接")
    spinner_value("M0_NETWORK_PICKER","自动：跟随可用的系统网络")
    spinner_value("M0_TRANSPORT_MODE","fec-fixed" if saved else "normal")
    if saved:
        spinner_value("M0_FEC_PROFILE","1")
    click_tab("设置")
    assert find_view("M0_OUTER_MTU",scroll=True).get("text")=="1350"
    click_tab("应用")
    policy=find_view("M0_SYSTEM_DNS",scroll=True)
    previous=(policy.get("checked")=="true" and policy.get("text")=="跟随 Android 解析设置（不修改私人 DNS）")
    current=(policy.get("class")=="android.widget.TextView" and policy.get("clickable")=="false"
             and policy.get("text","").startswith("跟随 Android 解析设置；私人 DNS 不变。"))
    active=(policy.get("class")=="android.widget.RadioButton" and policy.get("checked")=="true"
            and policy.get("text")=="跟随系统")
    assert previous or current or active
    return {"outer_mtu":1350,"network_policy":"PEER_COMPATIBLE_ANDROID_DEFAULT",
            "dns_policy":"ANDROID_SYSTEM_PRIVATE_DNS_UNCHANGED","mode":"fec-fixed" if saved else "normal",
            "fixed_profile":1 if saved else None}


def ui_profile_roundtrip(check_defaults=False):
    initial=gui_defaults() if check_defaults else None
    if check_defaults:
        from m0_android_root_clean_ui import choose_transport_mode
        choose_transport_mode("fec-fixed",{})
        spinner_value("M0_FEC_PROFILE","1")
    label,peer="Owned CI IPv6","2001:db8::71"
    click(find_view("服务器"))
    for name,value in (("PROFILE_NAME",label),("SERVER_ADDRESS",peer),("SERVER_SNI","example.test"),
                       ("USERNAME","bench"),("PASSWORD","fixture-only-password"),("ROUTE_KEY","Abc12345")):
        click(find_view("M0_"+name,scroll=True))
        guest("input","keycombination","KEYCODE_CTRL_LEFT","KEYCODE_A")
        guest("input","text",value.replace(" ","%s"))
        if "mInputShown=true" in guest("dumpsys","input_method",timeout=12):
            guest("input","keyevent","KEYCODE_BACK")
    click(find_view("M0_PROFILE_SAVE",scroll=True))
    # Actual footer/result before a process restart. Do not merely assert that
    # editor controls exist or use SQLite/ADB to populate private app storage.
    saved=f"已保存槽位1：{label}"
    wait_for(lambda:any(saved in n.get("text","") for n in app_nodes(window())),8,
             "did not observe the normal root app Save result")
    guest("am","force-stop",PACKAGE)
    launch_menu()
    click(find_view("服务器"))
    if find_view("M0_SERVER_ADDRESS",scroll=True).get("text")!=peer:
        click(find_view("M0_PROFILE_RELOAD",scroll=True))
    assert find_view("M0_SERVER_ADDRESS",scroll=True).get("text")==peer
    assert find_view("M0_PROFILE_NAME",scroll=True).get("text")==label
    reopened=gui_defaults(saved=True) if check_defaults else None
    return {"saved":True,"reopened":True,"synthetic_ipv6":peer,"profile":label,
            "cold_defaults":initial,"reopened_settings":reopened,"root_connection_attempted":False}


def menu_readback(apk,check_profile=False,qualified_native=False,check_defaults=False,check_clean_ui=False):
    global PACKAGE, ACTIVITY
    if qualified_native:
        assert guest("id","-u")=="2000"
        sdk=Path(os.environ["ANDROID_HOME"])
        badging=run(sdk/"build-tools/35.0.0/aapt2","dump","badging",apk,timeout=30)
        package=re.search(r"(?m)^package: name='([^']+)'",badging)
        assert package and package[1]=="org.wbdnext.rootclient.modes"
        assert "launchable-activity: name='org.wbdnext.rootclient.RootClientActivity'" in badging
        PACKAGE=package[1]
        ACTIVITY=PACKAGE+"/org.wbdnext.rootclient.RootClientActivity"
    adb("install",apk,timeout=80)
    adb("shell","input","keyevent","KEYCODE_WAKEUP")
    launch_menu()
    labels={txt for n in app_nodes(window()) for txt in (n.get("text"),n.get("content-desc")) if txt}
    expected={"连接","服务器","应用","设置"}
    assert expected<=labels,labels
    profile=ui_profile_roundtrip(check_defaults=check_defaults) if check_profile else "NOT_RUN"
    clean_ui=None
    if check_clean_ui:
        from m0_android_root_clean_ui import qualify_clean_ui
        clean_ui=qualify_clean_ui()
    assert guest("id","-u")=="2000"
    return {"activity":ACTIVITY,"navigation":sorted(expected),"adb_uid":2000,"profile_readback":profile,
            "clean_ui":clean_ui,"third_party_root_manager_consent":"NOT_RUN","app_root_launch":"NOT_RUN"}

def wait_for_owned_adbd(expected_uid, enforcing):
    # "wait-for-device" can become ready on the pre-restart adbd transport.
    # Wait for the intended official test-guest UID without relaxing SELinux.
    def readback():
        try:
            uid=guest("id","-u",timeout=5)
            if uid != expected_uid:
                return False
            assert guest("getenforce",timeout=5)==enforcing
            return True
        except (RuntimeError,subprocess.TimeoutExpired):
            return False
    wait_for(readback,30,"owned stock guest did not establish the intended adb UID")

@contextmanager
def root_guest():
    # Explicit Android-supported adb root, only on the just-attested official
    # emulator image. Never provision a root manager or change security state.
    before=guest("getenforce")
    assert before=="Enforcing","official hosted AOSP must use its stock enforcing SELinux"
    adb("root")
    try:
        wait_for_owned_adbd("0",before)
        yield before
    finally:
        adb("unroot")
        wait_for_owned_adbd("2000",before)


def witness_links(diagnostic,dhcp=None,require_ipv6=True,medium="ethernet"):
    links=guest("ip","-o","link","show")
    diagnostic["guest_links"]=links.splitlines()
    prefix="wlan" if medium=="wifi" else "eth"
    choices=re.findall(r"(?m)^\d+: ("+prefix+r"\d+)(?:[@:]|\s)",links)
    assert len(choices)==1, f"CAPABILITY_UNAVAILABLE: stock TAP did not expose one identifiable guest {medium}: {links}"
    dev,=choices
    def devmac():
        mac=guest("cat",f"/sys/class/net/{dev}/address")
        assert re.fullmatch(r"(?:[0-9a-f]{2}:){5}[0-9a-f]{2}",mac),mac
        return mac
    mac=devmac()
    diagnostic.update(guest_iface=dev,guest_mac=mac,medium=medium)
    diagnostic["host_bridge_ports"]=json.loads(host("ip","-j","link","show","master",BRIDGE))
    interface,=json.loads(ns(SERVER,"ip","-j","link","show","dev","wan0"))
    hostmac=interface["address"]
    diagnostic["host_wan_mac"]=hostmac
    def wifi_state():
        proc=call(["adb","-s",SERIAL,"shell","cmd wifi status"],timeout=12,check=False)
        return {"exit":proc.returncode,"out":proc.stdout.splitlines(),"err":proc.stderr.splitlines()}
    if medium=="ethernet":
        guest("ip","link","set",dev,"up")
    else:
        # Leave the stock system Wi-Fi connection manager in control. Its
        # association/Network is not synthesized using root ip configuration.
        diagnostic["wifi_at_boot"]=wifi_state()
        assert dhcp,"Wi-Fi qualification requires an observed framework DHCP lease"
    if dhcp:
        def leased():
            observed=guest("ip","-4","-o","addr","show","dev",dev)
            leases=dhcp.read_text().splitlines() if dhcp.exists() else []
            diagnostic["candidate_guest_ipv4"]=observed.splitlines()
            diagnostic["dhcp_observed"]=leases
            current=devmac()
            diagnostic["guest_mac"]=current
            return current if (CLIENT4+"/24" in observed and any(line.split()[1:3]==[current,CLIENT4] for line in leases)) else None
        try:
            mac=wait_for(leased,45,f"stock Android {medium} never acquired its owned DHCP IPv4 lease")
        finally:
            if medium=="wifi":
                diagnostic["wifi_after_dhcp"]=wifi_state()
    else:
        guest("ip","-4","addr","add",CLIENT4+"/24","dev",dev)
    guest("ip","-6","addr","add",CLIENT6+"/64","dev",dev)
    wait_for(lambda:CLIENT6 in (out:=guest("ip","-o","-6","addr","show","dev",dev))
             and not any("tentative" in line or "dadfailed" in line for line in out.splitlines() if CLIENT6 in line),
             12,"stock guest IPv6 DAD did not reach preferred")
    diagnostic["guest_addr"]=guest("ip","-o","addr","show","dev",dev).splitlines()
    guest_status,host_status={},{}
    for family,src,target in ((4,SERVER4,CLIENT4),(6,SERVER6,CLIENT6)):
        remote=call(["adb","-s",SERIAL,"shell",shlex.join(
            ("ping","-"+str(family),"-I",dev,"-c","2","-W","2",src))],timeout=10,check=False)
        guest_status[family]={"exit":remote.returncode,"out":remote.stdout[-700:],"err":remote.stderr[-700:]}
        local=call(["sudo","-n","ip","netns","exec",SERVER,"ping","-"+str(family),"-I","wan0",
                    "-c","2","-W","2",target],timeout=10,check=False)
        host_status[family]={"exit":local.returncode,"out":local.stdout[-700:],"err":local.stderr[-700:]}
        diagnostic["icmp_from_guest"]=guest_status
        diagnostic["icmp_from_host"]=host_status
    neighbors=json.loads(ns(SERVER,"ip","-j","neigh","show","dev","wan0"))
    guest_neighbors=guest("ip","neigh","show","dev",dev)
    diagnostic.update(host_neighbor_table=neighbors,guest_neighbor_table=guest_neighbors.splitlines(),
                      host_bridge_fdb=json.loads(host("bridge","-j","fdb","show","br",BRIDGE)))
    mac_witness={}
    for family,client,server in ((4,CLIENT4,SERVER4),(6,CLIENT6,SERVER6)):
        host_saw_guest=any(
            r.get("dst")==client and r.get("lladdr","").lower()==mac and not
            re.search(r"FAILED|INCOMPLETE",str(r.get("state",[]))) for r in neighbors)
        guest_saw_host=any(l.split()[0]==server and f"lladdr {hostmac}" in l and
                           not re.search(r"\b(?:FAILED|INCOMPLETE)\b",l) for l in guest_neighbors.splitlines() if l)
        mac_witness[family]={"host_saw_guest":host_saw_guest,"guest_saw_host":guest_saw_host}
    diagnostic["bidirectional_neighbor_mac"]=mac_witness
    assert all(mac_witness[4].values()),"stock TAP IPv4 ARP did not prove both link-layer neighbors; see link_preflight"
    if require_ipv6:
        assert all(mac_witness[6].values()),"stock TAP IPv6 NDP did not prove both link-layer neighbors; see link_preflight"
    return {"guest_iface":dev,"medium":medium,"guest_mac":mac,"server_observed_neighbor_mac":mac,
            "link":f"official stock Android emulator {medium} TAP -> fixture-private bridge -> Linux netns wan0",
            "ipv4_arp":all(mac_witness[4].values()),"ipv6_ndp":all(mac_witness[6].values()),
            "icmpv4_from_host":host_status[4]["exit"]==0,"icmpv4_from_guest":guest_status[4]["exit"]==0,
            "icmpv6_from_host":host_status[6]["exit"]==0,"icmpv6_from_guest":guest_status[6]["exit"]==0,
            "guest_ipv4":CLIENT4,"guest_ipv6":CLIENT6,"server_ipv4":SERVER4,"server_ipv6":SERVER6,
            "host_fixture_nat":False,"guest_ipv4_source":"isolated_dhcp_readback" if dhcp else "manual_link_qualification_only"}


def native_products(android, linux, source, *, h3045_replay_inputs=None, replay_inputs=None, only_android=False):
    assert h3045_replay_inputs is None or replay_inputs is None
    inputs=h3045_replay_inputs or replay_inputs
    if inputs is None:
        assert source in (os.environ["GITHUB_SHA"],REPLAY_SOURCE)
    else:
        if h3045_replay_inputs is not None:
            assert source==H3045_FROZEN_PRODUCT
        else:
            assert re.fullmatch(r"[0-9a-f]{40}",source) and source==os.environ["WBD_ANDROID_ARTIFACT_SOURCE"]
        current=(inputs/"product-inputs-current.log").read_bytes()
        previous=(inputs/"product-inputs-replayed.log").read_bytes()
        assert 0<len(current)<=512*1024 and current==previous, "frozen product input mismatch"
        if replay_inputs is not None:
            paths={line.partition(b"\t")[2] for line in current.splitlines()}
            required={b"android/root-app",b"crates",b"r0",b"Cargo.toml",b"Cargo.lock",
                      b"tools/m0_android_root_native_build.sh",b"tools/m0_plan029_linux_dual_native_build.sh"}
            assert required<=paths, "incomplete trusted replay product input set"
    result={}
    products=[("android",android,("wbd-v4-client","libwbd_engine.so"))]
    if not only_android:products.append(("linux",linux,("wbd-v4-server","libwbd_engine.so")))
    for label,base,files in products:
        manifest=json.loads((base/"manifest.json").read_text())
        assert manifest.get("source_sha",manifest.get("source"))==source,(label,manifest)
        checks={}
        for line in (base/"SHA256SUMS").read_text().splitlines():
            digest,name=line.split(maxsplit=1)
            canonical=name.strip().removeprefix("*").removeprefix("./")
            assert canonical not in checks and re.fullmatch(r"[0-9a-f]{64}",digest),(label,line)
            checks[canonical]=digest
        result[label]={}
        for name in files:
            path=base/name
            digest=hashlib.sha256(path.read_bytes()).hexdigest()
            assert digest==checks[name],(label,name)
            h=run("readelf","-h",path)
            assert "ELF64" in h and "Advanced Micro Devices X86-64" in h,(label,name,h)
            result[label][name]=digest
    assert "/system/bin/linker64" in run("readelf","-l",android/"wbd-v4-client")
    if not only_android:assert "/system/bin/linker64" not in run("readelf","-l",linux/"wbd-v4-server")
    return result


def main():
    from m0_android_root_business import MATRIX_GROUPS, PROFILES, android_network, qualified_service
    cli=argparse.ArgumentParser()
    cli.add_argument("--apk",type=Path)
    cli.add_argument("--check-profile",action="store_true")
    cli.add_argument("--h3045-normal-fec-replay",action="store_true",
                     help="recheck only the verified immutable H3045 Normal Fixed and Auto product")
    cli.add_argument("--check-clean-ui",action="store_true")
    cli.add_argument("--android-native",type=Path)
    cli.add_argument("--linux-native",type=Path)
    cli.add_argument("--baseline-android-native",type=Path)
    cli.add_argument("--baseline-linux-native",type=Path)
    business=cli.add_mutually_exclusive_group()
    business.add_argument("--business",action="append",choices=tuple(PROFILES))
    business.add_argument("--business-group",choices=tuple(MATRIX_GROUPS))
    business.add_argument("--qualification-group",choices=("normal4", "normal-fec", "normal-auto", "normal-fixed-reprobe", "game2", "game4", "normal-dns"))
    cli.add_argument("--medium",choices=("ethernet","wifi"),default="ethernet")
    cli.add_argument("--classic-wifi",action="store_true")
    cli.add_argument("--android-api",type=int,choices=(35,36),default=35)
    cli.add_argument("--route-qualification",action="store_true")
    cli.add_argument("--hostname-bootstrap",action="store_true")
    cli.add_argument("--replay-hostname-bootstrap-v6",action="store_true")
    cli.add_argument("--connected-system-dns",action="store_true")
    cli.add_argument("--out",type=Path,required=True)
    opts=cli.parse_args()
    hosted()
    if opts.business_group:
        assert opts.medium=="wifi" and opts.classic_wifi
        assert os.environ.get("WBD_ANDROID_FIXTURE_FOREGROUND")=="1"
        opts.business=MATRIX_GROUPS[opts.business_group]
    if opts.qualification_group:
        assert opts.medium=="wifi" and opts.classic_wifi and not opts.route_qualification and not opts.hostname_bootstrap
        assert os.environ.get("WBD_ANDROID_FIXTURE_FOREGROUND")=="1"
        assert bool(opts.apk)==opts.check_profile==(opts.qualification_group in ("normal4","normal-dns"))
        if opts.qualification_group=="normal4":
            opts.business=("normal4",)
        elif opts.qualification_group=="normal-dns":
            opts.business=("normal4","normal-fixed4")
        elif opts.qualification_group in ("normal-auto","normal-fixed-reprobe"):
            opts.business=("normal-auto4" if opts.qualification_group=="normal-auto" else "normal-fixed4",)
        else:
            opts.business=MATRIX_GROUPS[opts.qualification_group]
    assert bool(opts.business)==bool(opts.android_native)==bool(opts.linux_native)
    assert bool(opts.baseline_android_native)==bool(opts.baseline_linux_native)==h3284_scope()
    assert not opts.check_profile or opts.apk
    assert not opts.check_clean_ui or (bool(opts.apk) and opts.check_profile)
    assert not opts.business or len(opts.business)==len(set(opts.business))
    assert opts.medium!="wifi" or opts.business
    assert not opts.classic_wifi or opts.medium=="wifi"
    assert not opts.route_qualification or (opts.business==["normal4"] and opts.medium=="wifi" and opts.apk)
    assert not opts.hostname_bootstrap or (opts.business in (["normal4"],["normal6-default"])
        and opts.medium=="wifi" and opts.classic_wifi and not opts.route_qualification)
    assert not opts.connected_system_dns or opts.qualification_group in ("normal4","normal-dns")
    assert opts.qualification_group!="normal-dns" or opts.connected_system_dns
    opts.out.mkdir(exist_ok=True,parents=True)
    harness=os.environ["GITHUB_SHA"]
    product=os.environ.get("WBD_ANDROID_ARTIFACT_SOURCE",harness)
    h3045_replay=opts.h3045_normal_fec_replay
    if opts.replay_hostname_bootstrap_v6:
        assert not h3045_replay and opts.hostname_bootstrap and opts.business==["normal6-default"]
        assert opts.medium=="wifi" and opts.classic_wifi and product!=harness
    elif h3284_scope():
        assert product==os.environ["PRODUCT_SOURCE"] and product!=harness
        assert opts.business in (["normal4"],["normal-fixed4"],["game4-fixed4"])
    elif h3261_scope():
        assert product==os.environ["PRODUCT_SOURCE"]
        assert opts.business and all(p in ("normal4","normal-fixed4","normal-auto4","game4-off4") for p in opts.business)
    elif h3246_frozen_replay():
        assert product=="1769f1f27cd1254264ccee7cb06d5440a265211b" and product!=harness
        assert opts.business and all(p in ("normal4","normal-fixed4","normal-auto4","game4-off4") for p in opts.business)
    elif h3147_frozen_replay():
        assert product=="62dc741bd9e62e7205d374c563356237a35f1011" and product!=harness
        assert opts.qualification_group in ("normal-auto","normal-fixed-reprobe","game4")
    elif h3045_replay:
        assert product==H3045_FROZEN_PRODUCT and opts.qualification_group in ("normal-fec","normal-auto","normal-fixed-reprobe")
    else:
        assert product in (harness,REPLAY_SOURCE)
        if opts.qualification_group:
            assert product==harness, "fresh qualification requires same-source artifact inputs"
    if opts.business_group:
        gate=json.loads((opts.out/"h3038-matrix-entry-gate.json").read_text())
        assert product==REPLAY_SOURCE and gate["source"]==product and gate["profile"]=="normal4",gate
        assert gate["socket_path"]=="default-unbound" and gate["wlan_bookends"] is True and gate["owned_tuns_removed"] is True and gate["foreground"] is True,gate
    if product!=harness:
        # Replay source equivalence is computed by the job from separate
        # exact shallow checkouts before any previous artifact is accepted.
        current=opts.out/"product-inputs-current.log"
        prior=opts.out/"product-inputs-replayed.log"
        assert opts.business and current.stat().st_size and current.read_bytes()==prior.read_bytes()
    record={"source_sha":product,"harness_sha":harness,"medium":opts.medium,"status":"INCOMPLETE",
            "emulator_wifi_profile":"VirtioWifi,-WiFiPacketStream" if opts.classic_wifi else "stock-default",
            "business_qualification":"NOT_RUN","physical_phone":"NOT_RUN",
            "business_group":opts.business_group or opts.qualification_group,
            "expected_business_profiles":list(opts.business or []),"active_business_profile":None,
            "fixture_stage":"OWNED_WIRE"}
    try:
        with ExitStack() as owned:
            owned.enter_context(wire(opts.medium))
            owned.enter_context(tap_capture(opts.out))
            connected_dns=None
            fixed_bootstrap=None
            if opts.qualification_group=="normal-dns":
                from m0_android_root_bootstrap_dns import scoped_bootstrap_dns
                # Site-local bootstrap resolver listens only at the primary
                # address, before the distinct DHCP system-DNS alias exists.
                record["fixture_stage"]="BOOTSTRAP_AUTHORITY"
                fixed_bootstrap=owned.enter_context(scoped_bootstrap_dns(opts.out,exact_only=True))
            if opts.connected_system_dns:
                from m0_android_root_connected_dns import connected_system_dns
                record["fixture_stage"]="SYSTEM_DNS_AUTHORITY"
                connected_dns=owned.enter_context(connected_system_dns(opts.out,opts.business))
            record["fixture_stage"]="DHCP"
            lease_file=owned.enter_context(owned_dhcp(opts.out,dns=connected_dns.address if connected_dns else None)) if opts.business else None
            record["fixture_stage"]="STOCK_AVD"
            owned.enter_context(emulator(opts.out,opts.medium,opts.classic_wifi,api=opts.android_api))
            bootstrap=None
            if opts.hostname_bootstrap:
                from m0_android_root_bootstrap_dns import scoped_bootstrap_dns
                bootstrap=owned.enter_context(scoped_bootstrap_dns(
                    opts.out,family=6 if opts.business==["normal6-default"] else 4))
            record["stock_system"]=build_identity(api=opts.android_api)
            if opts.route_qualification:
                # Install the exact replay product APK only to obtain its real
                # ordinary app ID. Its activity and privileged path are not run.
                from m0_android_root_route_qualification import OWNER_PACKAGE,stock_identity
                adb("install",opts.apk,timeout=80)
                record["route_exclusion_owner"]={"package":OWNER_PACKAGE,"uid":stock_identity(OWNER_PACKAGE),
                                                 "apk_purpose":"ordinary_appid_only","gui_and_root_consent":"NOT_RUN"}
            elif opts.apk:
                record["fixture_stage"]="GUI"
                try:
                    record["app_menu"]=menu_readback(opts.apk,opts.check_profile,
                        qualified_native=bool(opts.qualification_group),
                        check_defaults=opts.connected_system_dns or opts.check_clean_ui,check_clean_ui=opts.check_clean_ui)
                except (AssertionError,RuntimeError,TimeoutError,ValueError,subprocess.TimeoutExpired,ET.ParseError) as e:
                    if not (opts.connected_system_dns or opts.check_clean_ui):
                        raise
                    # Keep GUI red, but keep the independent CLI business
                    # and actual ordinary app resolver evidence measurable.
                    record["app_menu"]={"status":"FAIL","reason":"REAL_APK_UI_QUALIFICATION_FAILED"}
                    (opts.out/"gui-runner-only-error.log").write_text(repr(e),encoding="utf-8")
                if opts.connected_system_dns or opts.check_clean_ui:
                    assert guest("id","-u")=="2000"
                    guest("am","force-stop","org.wbdnext.rootclient.modes")
            record["fixture_stage"]="STOCK_ADB_ROOT"
            with root_guest() as enforce:
                record["stock_selinux"]=enforce
                record["link_preflight"]={}
                needs_ipv6=not opts.business or any(PROFILES[m][0]==6 for m in opts.business)
                record["fixture_stage"]="OWNED_LINK"
                record["tap"]=witness_links(record["link_preflight"],lease_file,needs_ipv6,opts.medium)
                if opts.business:
                    record["fixture_stage"]="NATIVE_PROVENANCE"
                    android,linux=opts.android_native.resolve(),opts.linux_native.resolve()
                    record["native_sha256"]=native_products(android,linux,product,only_android=h3284_scope(),
                        h3045_replay_inputs=opts.out if h3045_replay else None,
                        replay_inputs=opts.out if (h3284_scope() or opts.replay_hostname_bootstrap_v6 or h3147_frozen_replay() or h3246_frozen_replay() or (h3261_scope() and product!=harness)) else None)
                    if h3284_scope():
                        # Independent frozen baseline build provenance. Temporarily
                        # match native_products' exact replay source check only;
                        # restore candidate scope before either runtime arm.
                        old_src=os.environ["WBD_ANDROID_ARTIFACT_SOURCE"]
                        baseline_source=os.environ["BASELINE_PRODUCT_SOURCE"]
                        try:
                            os.environ["WBD_ANDROID_ARTIFACT_SOURCE"]=baseline_source
                            record["baseline_native_sha256"]=native_products(
                                opts.baseline_android_native.resolve(),opts.baseline_linux_native.resolve(),baseline_source,
                                replay_inputs=opts.out/"baseline-provenance")
                        finally:os.environ["WBD_ANDROID_ARTIFACT_SOURCE"]=old_src
                        record["baseline_source_sha"]=baseline_source
                    if opts.business_group:
                        assert record["native_sha256"]==gate["native_sha256"],"matrix artifacts differ from successful Normal4"
                    device=record["tap"]["guest_iface"]
                    record["fixture_stage"]="ANDROID_NETWORK_READBACK"
                    with tempfile.TemporaryDirectory() as tmp:
                        record["ordinary_app_network"]=android_network(opts.out,Path(tmp),device,opts.medium)
                    record["fixture_stage"]="NATIVE_BUSINESS"
                    record["direct_cli_business"]={}
                    if opts.route_qualification:
                        from m0_android_root_route_qualification import qualify_routes
                        record["direct_cli_business"]=qualify_routes(opts.out,linux,android,device,
                                                                      record["ordinary_app_network"])
                    elif h3284_scope():
                        errors={}
                        plan=os.environ["H3284_ARM_ORDER"].split(",")
                        assert sorted(plan)==["baseline","candidate"]
                        profile=opts.business[0]
                        for arm in plan:
                            tag=profile+"-"+arm
                            record["active_business_profile"]=tag
                            case=opts.out/tag;case.mkdir()
                            use_android=opts.baseline_android_native.resolve() if arm=="baseline" else android
                            use_linux=opts.baseline_linux_native.resolve() # Same frozen H3282 Linux peer in both arms.
                            os.environ["H3284_ARM"]=arm
                            os.environ["H3284_ARM_SOURCE"]=os.environ["BASELINE_PRODUCT_SOURCE"] if arm=="baseline" else product
                            try:
                                record["direct_cli_business"][tag]=qualified_service(
                                    case,use_linux,use_android/"wbd-v4-client",use_android/"libwbd_engine.so",
                                    device,profile,record["ordinary_app_network"])
                                record["direct_cli_business"][tag]["source_sha"]=os.environ["H3284_ARM_SOURCE"]
                                record["direct_cli_business"][tag]["server_source_sha"]=os.environ["BASELINE_PRODUCT_SOURCE"]
                            except Exception as exc:
                                errors[tag]=repr(exc)
                                record["direct_cli_business"][tag]={"error":repr(exc),"source_sha":os.environ["H3284_ARM_SOURCE"]}
                                print("H3284_LEG_FAIL",tag,repr(exc),flush=True)
                                assert "wbdc0" not in guest("ip","-o","link","show") and "wbds0" not in ns(SERVER,"ip","-o","link","show"),errors
                            finally:
                                os.environ.pop("H3284_ARM",None)
                                os.environ.pop("H3284_ARM_SOURCE",None)
                        assert not errors,errors
                    elif h3261_scope():
                        errors={}
                        plan=[tuple(x.split(":")) for x in os.environ["H3261_PLAN"].split(",")]
                        assert plan and len(plan)==len(set(plan))
                        for profile,direction,arm in plan:
                            assert profile in opts.business and direction in ("up","down") and arm in ("default","echo0","raw0")
                            tag=profile+"-"+direction+"-"+arm
                            record["active_business_profile"]=tag
                            case=opts.out/tag
                            case.mkdir()
                            os.environ["H3246_DIRECTION"]=direction
                            os.environ["H3261_ARM"]=arm
                            try:
                                record["direct_cli_business"][tag]=qualified_service(
                                    case,linux,android/"wbd-v4-client",android/"libwbd_engine.so",
                                    device,profile,record["ordinary_app_network"],
                                    outer_mtu=1350,fixed_profile=6 if profile=="normal-fixed4" else None)
                            except Exception as exc:
                                errors[tag]=repr(exc)
                                record["direct_cli_business"][tag]={"error":repr(exc)}
                                print("H3261_LEG_FAIL",tag,repr(exc),flush=True)
                                assert "wbdc0" not in guest("ip","-o","link","show") and "wbds0" not in ns(SERVER,"ip","-o","link","show"),errors
                            finally:
                                os.environ.pop("H3246_DIRECTION",None)
                                os.environ.pop("H3261_ARM",None)
                        assert not errors,errors
                    elif h3246_frozen_replay():
                        errors={}
                        for profile in opts.business:
                            for direction in ("up","down"):
                                tag=profile+"-"+direction
                                record["active_business_profile"]=tag
                                case=opts.out/tag
                                case.mkdir()
                                os.environ["H3246_DIRECTION"]=direction
                                try:
                                    record["direct_cli_business"][tag]=qualified_service(
                                        case,linux,android/"wbd-v4-client",android/"libwbd_engine.so",
                                        device,profile,record["ordinary_app_network"],
                                        outer_mtu=1350,fixed_profile=6 if profile=="normal-fixed4" else None)
                                except Exception as exc:
                                    errors[tag]=repr(exc)
                                    record["direct_cli_business"][tag]={"error":repr(exc)}
                                    print("H3246_LEG_FAIL",tag,repr(exc),flush=True)
                                    # No contaminated session may enter the next leg.
                                    assert "wbdc0" not in guest("ip","-o","link","show") and "wbds0" not in ns(SERVER,"ip","-o","link","show"),errors
                                finally:
                                    os.environ.pop("H3246_DIRECTION",None)
                        assert not errors,errors
                    else:
                        for profile in opts.business:
                            record["active_business_profile"]=profile
                            case=opts.out/profile
                            case.mkdir()
                            record["direct_cli_business"][profile]=qualified_service(
                                case,linux,android/"wbd-v4-client",android/"libwbd_engine.so",
                                device,profile,record["ordinary_app_network"],
                                bootstrap=fixed_bootstrap if profile=="normal-fixed4" else bootstrap,
                                outer_mtu=1350 if (opts.qualification_group or h3246_frozen_replay()) else None,connected_dns=connected_dns,
                                fixed_profile=6 if h3246_frozen_replay() and profile=="normal-fixed4" else None)
                        record["active_business_profile"]=None
                    record["business_qualification"]="PASS_SCOPED_STOCK_ROOTED_CLI"
            record.update(adbd_uid_after=2000,status="PASS_SCOPED" if opts.business else "PASS_LINK_ONLY",
                          fixture_stage="OWNED_CLEANUP")
        assert all(no_previous(n) for n in (BRIDGE,TAP,ISOLATED_WIRED_TAP,"m0droids0","m0droido0"))
        record["fixture_stage"]="COMPLETE"
    except Exception as e:
        record["error"]=repr(e)[-3000:]
        raise
    finally:
        if opts.medium=="wifi" and (emlog:=opts.out/"emulator.log").is_file():
            lines=re.findall(r".*(?:WiFiPacketStream|virtio-wifi|wifi-tap|Netsim WiFi|netsim WiFi).*",emlog.read_text())
            record["emulator_wifi_backend_log"]=lines[:32]
        (opts.out/"result.json").write_text(json.dumps(record,ensure_ascii=False,indent=2)+"\n")


if __name__=="__main__":
    main()
