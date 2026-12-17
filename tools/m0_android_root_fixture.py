"""Source-locked stock AOSP userdebug/TAP fixture. No product or device privilege provisioning."""
import argparse
from contextlib import ExitStack, contextmanager
import json
import os
from pathlib import Path
import re
import shlex
import subprocess
import time
import xml.etree.ElementTree as ET

REF = "refs/heads/experiment/m0-android-root-port"
AVD = "wbd-h3037-root-api35"
SERIAL = "emulator-5554"
BRIDGE, TAP = "m0droidbr0", "m0droidtap0"
SERVER, ORIGIN = "wbd-droid-s", "wbd-droid-app"
PACKAGE = "org.wbdnext.rootclient.uitest"
ACTIVITY = PACKAGE + "/org.wbdnext.rootclient.RootClientActivity"
SERVER4, CLIENT4 = "10.248.79.2", "10.248.79.3"
SERVER6, CLIENT6 = "fd42:b0d:79::2", "fd42:b0d:79::3"
ORIGIN4 = "198.19.79.2"


def call(cmd, *, timeout=20, check=True, input=None):
    proc=subprocess.run(list(map(str,cmd)),text=True,capture_output=True,timeout=timeout,input=input)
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


def hosted():
    assert os.environ.get("GITHUB_ACTIONS")=="true" and os.environ.get("RUNNER_ENVIRONMENT")=="github-hosted"
    assert os.environ.get("GITHUB_REF")==REF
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
def wire():
    # Only ephemeral runner-owned bridge/TAP and two netns. No system routes,
    # default gateway, forwarding tunables, physical interface, or NAT here.
    names={line.split()[0] for line in host("ip","netns","list").splitlines() if line}
    assert not names.intersection({SERVER,ORIGIN}),names
    assert all(no_previous(n) for n in (BRIDGE,TAP,"m0droids0","m0droido0"))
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
def emulator(out):
    sdk=Path(os.environ["ANDROID_HOME"])
    binary=sdk/"emulator/emulator"
    assert Path("/dev/kvm").is_char_device() and os.access("/dev/kvm",os.R_OK|os.W_OK), "CAPABILITY_UNAVAILABLE: hosted KVM"
    assert Path("/dev/net/tun").is_char_device(),"CAPABILITY_UNAVAILABLE: hosted TAP"
    assert not [l for l in run("adb","devices").splitlines()[1:] if l.strip()], "refuse a nonempty adb inventory"
    help_result=call([binary,"-help-net-tap"])
    assert "-net-tap" in help_result.stdout+help_result.stderr, "CAPABILITY_UNAVAILABLE: stock emulator has no identified TAP option"
    run(sdk/"cmdline-tools/latest/bin/avdmanager","create","avd","--name",AVD,
        "--package","system-images;android-35;default;x86_64","--device","pixel","--force",input="no\n")
    with (out/"emulator.log").open("w") as log:
        with subprocess.Popen([binary,"-avd",AVD,"-port","5554","-accel","on","-no-window","-no-audio",
                               "-no-boot-anim","-no-snapshot","-wipe-data","-gpu","swiftshader_indirect",
                               "-net-tap",TAP],stdout=log,stderr=subprocess.STDOUT) as proc:
            try:
                adb("wait-for-device",timeout=150)
                def boot():
                    assert proc.poll() is None,"emulator exited before boot"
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


def build_identity():
    fields={key:guest("getprop",key) for key in (
        "ro.build.type","ro.debuggable","ro.build.fingerprint","ro.product.cpu.abi",
        "ro.build.version.sdk","ro.kernel.qemu","ro.boot.qemu","ro.boot.verifiedbootstate")}
    assert fields["ro.build.type"] in ("eng","userdebug") and fields["ro.debuggable"]=="1",fields
    assert fields["ro.product.cpu.abi"]=="x86_64" and fields["ro.build.version.sdk"]=="35",fields
    assert "1" in (fields["ro.kernel.qemu"],fields["ro.boot.qemu"]),fields
    assert guest("id","-u")=="2000","regular app smoke must precede any adb-root CLI business"
    return fields


def menu_readback(apk):
    adb("install",apk,timeout=80)
    adb("shell","input","keyevent","KEYCODE_WAKEUP")
    started=guest("am","start","-W","-a","android.intent.action.MAIN","-c","android.intent.category.LAUNCHER","-n",ACTIVITY)
    assert "Status: ok" in started,started
    path="/data/local/tmp/wbd-root-h3037.xml"
    guest("uiautomator","dump",path,timeout=20)
    root=ET.fromstring(guest("cat",path))
    guest("rm",path)
    labels={txt for n in root.iter("node") if n.get("package")==PACKAGE
            for txt in (n.get("text"),n.get("content-desc")) if txt}
    expected={"连接","服务器","应用","设置"}
    assert expected<=labels,labels
    assert guest("id","-u")=="2000"
    return {"activity":ACTIVITY,"navigation":sorted(expected),"adb_uid":2000,
            "third_party_root_manager_consent":"NOT_RUN","app_root_launch":"NOT_RUN"}


@contextmanager
def root_guest():
    # Explicit Android-supported adb root, only on the just-attested official
    # emulator image. Never provision a root manager or change security state.
    before=guest("getenforce")
    assert before=="Enforcing","official hosted AOSP must use its stock enforcing SELinux"
    root=adb("root")
    try:
        adb("wait-for-device",timeout=30)
        assert guest("id","-u")=="0",root
        assert guest("getenforce")==before
        yield before
    finally:
        adb("unroot")
        adb("wait-for-device",timeout=30)
        assert guest("id","-u")=="2000" and guest("getenforce")==before


def witness_links():
    links=guest("ip","-o","link","show")
    choices=re.findall(r"(?m)^\d+: (eth\d+)(?:[@:]|\s)",links)
    assert len(choices)==1, f"CAPABILITY_UNAVAILABLE: stock TAP did not expose one identifiable guest Ethernet: {links}"
    dev,=choices
    mac=guest("cat",f"/sys/class/net/{dev}/address")
    assert re.fullmatch(r"(?:[0-9a-f]{2}:){5}[0-9a-f]{2}",mac),mac
    guest("ip","link","set",dev,"up")
    guest("ip","-4","addr","add",CLIENT4+"/24","dev",dev)
    guest("ip","-6","addr","add",CLIENT6+"/64","dev",dev)
    wait_for(lambda:CLIENT6 in (out:=guest("ip","-o","-6","addr","show","dev",dev))
             and not any("tentative" in line or "dadfailed" in line for line in out.splitlines() if CLIENT6 in line),
             12,"stock guest IPv6 DAD did not reach preferred")
    for opts, target in ((("-4",),CLIENT4),(("-6",),CLIENT6)):
        ns(SERVER,"ping",*opts,"-c","2","-W","2",target,timeout=12)
    neighbors=json.loads(ns(SERVER,"ip","-j","neigh","show","dev","wan0"))
    for addr in (CLIENT4,CLIENT6):
        assert any(r.get("dst")==addr and r.get("lladdr","").lower()==mac for r in neighbors),neighbors
    guest("ping","-c","1","-W","2",SERVER4)
    return {"guest_ethernet":dev,"guest_mac":mac,"server_observed_neighbor_mac":mac,
            "link":"official stock Android emulator TAP -> fixture-private bridge -> Linux netns wan0",
            "icmpv4":True,"icmpv6":True,"guest_ipv4":CLIENT4,"guest_ipv6":CLIENT6,
            "server_ipv4":SERVER4,"server_ipv6":SERVER6,"host_fixture_nat":False}


def main():
    cli=argparse.ArgumentParser()
    cli.add_argument("--apk",type=Path)
    cli.add_argument("--out",type=Path,required=True)
    opts=cli.parse_args()
    hosted()
    opts.out.mkdir(exist_ok=True,parents=True)
    record={"source_sha":os.environ["GITHUB_SHA"],"status":"INCOMPLETE",
            "business_qualification":"NOT_RUN","physical_phone":"NOT_RUN"}
    try:
        with wire(),emulator(opts.out):
            record["stock_system"]=build_identity()
            if opts.apk:
                record["app_menu"]=menu_readback(opts.apk)
            with root_guest() as enforce:
                record["stock_selinux"]=enforce
                record["tap"]=witness_links()
            record.update(adbd_uid_after=2000,status="PASS_LINK_ONLY")
        assert all(no_previous(n) for n in (BRIDGE,TAP,"m0droids0","m0droido0"))
    except Exception as e:
        record["error"]=repr(e)[-3000:]
        raise
    finally:
        (opts.out/"result.json").write_text(json.dumps(record,ensure_ascii=False,indent=2)+"\n")


if __name__=="__main__":
    main()
