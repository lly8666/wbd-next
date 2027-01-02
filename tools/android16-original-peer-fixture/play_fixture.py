"""Runner-only H3440 reusable H3434 stock Play launcher, derived solely from the existing host-side helpers."""
import argparse,json,os,shutil,subprocess,tempfile,time,sys,secrets
from contextlib import ExitStack,contextmanager
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
# The harness is on the exact production base; no privileged guest helper is called.
sys.path.insert(0,str(ROOT/"tools"))
# Only host bridge/link, DHCP, and ordinary adb shell helpers are imported.
from m0_android_root_fixture import (wire,owned_dhcp,host,ns,run,call,wait_for,no_previous,
                                    adb,guest,BRIDGE,TAP,ISOLATED_WIRED_TAP,SERVER,ORIGIN,
                                    SERVER4,CLIENT4,SERIAL)
AVD="h3440-stock-play-api36"
@contextmanager
def play_emulator(out,medium="wifi",classic_wifi=True,*,api=36):
    assert api==36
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
        flavor="google_apis_playstore"
        create=call([sdk/"cmdline-tools/latest/bin/avdmanager","create","avd","--name",AVD,
            "--path",registry/(AVD+".avd"),"--package",f"system-images;android-{api};{flavor};x86_64",
            "--device","pixel_6","--force"],input="no\n",env=env)
        (out/"avd-create.log").write_text(create.stdout+create.stderr)
        listed=call([binary,"-list-avds"],env=env)
        names=listed.stdout.splitlines()
        assert (registry/(AVD+".ini")).is_file() and AVD in names, (registry,names,listed.stderr)
        (out/"avd-inventory.log").write_text(listed.stdout+listed.stderr)
        with (out/"emulator.log").open("w") as log:
            with subprocess.Popen([binary,"-avd",AVD,"-port","5554","-accel","on","-no-window","-no-audio",
                                   "-no-boot-anim","-no-snapshot","-wipe-data","-gpu","swiftshader_indirect","-memory","2048",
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
                    wait_for(attached,150,"stock Google Play never attached adb")
                    def boot():
                        alive()
                        try:
                            state=call(["adb","-s",SERIAL,"shell","getprop","sys.boot_completed"],timeout=5,check=False)
                            if state.returncode!=0 or state.stdout.strip()!="1":return False
                            pm=call(["adb","-s",SERIAL,"shell","pm","path","android"],timeout=5,check=False)
                            return pm.returncode==0 and "package:" in pm.stdout
                        except subprocess.TimeoutExpired:return False
                    wait_for(boot,210,"stock Google Play Android did not finish stable boot")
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


def identity():
    fields={k:guest("getprop",k) for k in ("ro.build.type","ro.debuggable","ro.build.fingerprint","ro.product.cpu.abi","ro.build.version.sdk","ro.kernel.qemu","ro.boot.qemu")}
    fields["uid"]=guest("id","-u")
    assert fields["ro.build.type"]=="user" and fields["ro.debuggable"]=="0" and ":user/release-keys" in fields["ro.build.fingerprint"] and "google/sdk_gphone" in fields["ro.build.fingerprint"],fields
    assert fields["ro.product.cpu.abi"]=="x86_64" and fields["ro.build.version.sdk"]=="36" and fields["uid"]=="2000",fields
    assert "1" in (fields["ro.kernel.qemu"],fields["ro.boot.qemu"]),fields
    return fields

def snapshot(out,label):
    for cmd,name in [(("ip","addr"),"addr"),(("ip","link"),"links"),(("dumpsys","connectivity"),"connectivity"),(("dumpsys","tethering"),"tethering"),(("cmd","wifi","status"),"wifi")]:
        r=call(["adb","-s",SERIAL,"shell",*cmd],check=False,timeout=20)
        (out/(label+"-"+name+".txt")).write_text(r.stdout+r.stderr)

