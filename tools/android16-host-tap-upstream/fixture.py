"""Runner-only H3434 fixture, derived solely from the existing host-side helpers."""
import argparse,json,os,shutil,subprocess,tempfile,time,sys,secrets
from contextlib import ExitStack,contextmanager
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/"tools"))
# Only host bridge/link, DHCP, and ordinary adb shell helpers are imported.
from m0_android_root_fixture import (wire,owned_dhcp,host,ns,run,call,wait_for,no_previous,
                                    adb,guest,BRIDGE,TAP,ISOLATED_WIRED_TAP,SERVER,ORIGIN,
                                    SERVER4,CLIENT4,SERIAL)
AVD="h3434-stock-play-api36"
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


@contextmanager
def capture(out,name,iface,namespace=None):
    argv=["sudo","-n"]+(["ip","netns","exec",namespace] if namespace else [])+[
        "tcpdump","-i",iface,"-n","-U","-s","160","-w","-",
        "ip and udp and host "+SERVER4+" and port 34320"]
    with (out/(name+".log")).open("w") as log,(out/(name+".pcap")).open("wb") as pcap,subprocess.Popen(argv,stdout=pcap,stderr=log) as proc:
        try:
            wait_for(lambda:proc.poll() is None and "listening on" in (out/(name+".log")).read_text(),8,"capture did not attach")
            yield
        finally:
            if proc.poll() is None:
                proc.send_signal(2)
                try:proc.wait(8)
                except subprocess.TimeoutExpired:proc.terminate();proc.wait(5)

@contextmanager
def peer(out,nonce):
    with (out/"peer.jsonl").open("w") as log,subprocess.Popen(
        ["sudo","-n","ip","netns","exec",SERVER,sys.executable,"-u",str(Path(__file__).with_name("peer.py")),nonce],
        stdout=log,stderr=subprocess.STDOUT) as proc:
        try:
            wait_for(lambda:proc.poll() is None and '"event": "bound"' in (out/"peer.jsonl").read_text(),8,"owned local UDP peer did not bind")
            yield
        finally:
            if proc.poll() is None:
                proc.terminate()
                try:proc.wait(5)
                except subprocess.TimeoutExpired:proc.kill();proc.wait(5)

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

def main():
    ap=argparse.ArgumentParser();ap.add_argument("--out",type=Path,required=True);ap.add_argument("--jar",type=Path,required=True);args=ap.parse_args()
    out=args.out.resolve();out.mkdir(parents=True,exist_ok=True)
    assert os.environ.get("GITHUB_ACTIONS")=="true" and os.environ.get("RUNNER_ENVIRONMENT")=="github-hosted" and os.environ.get("GITHUB_REF")=="refs/heads/experiment/h3434-android16-host-tap-upstream" and os.environ.get("GITHUB_EVENT_NAME")=="push", "hosted isolated experiment only"
    assert os.environ.get("GITHUB_SHA")==run("git","rev-parse","HEAD").strip()
    nonce=secrets.token_hex(16);(out/"nonce.txt").write_text(nonce+"\n")
    rec={"source_sha":os.environ["GITHUB_SHA"],"stage":"INIT","scope":"isolated regular IPv4 UDP only"}
    try:
        with ExitStack() as stack:
            rec["stage"]="HOST_WIRE";stack.enter_context(wire("wifi"))
            rec["host_bridge_ports"]=json.loads(host("ip","-j","link","show","master",BRIDGE))
            rec["host_peer_routes"]=json.loads(ns(SERVER,"ip","-j","route","show"))
            assert not any(x.get("dst")=="default" for x in rec["host_peer_routes"])
            rec["host_wired_tap"]=json.loads(host("ip","-j","link","show","dev",ISOLATED_WIRED_TAP))
            assert "master" not in rec["host_wired_tap"][0], "unused wired TAP must not be bridged"
            rec["stage"]="DHCP";lease=stack.enter_context(owned_dhcp(out))
            stack.enter_context(capture(out,"host-wifi-tap",TAP))
            stack.enter_context(capture(out,"peer-wan0","wan0",SERVER))
            stack.enter_context(peer(out,nonce))
            rec["stage"]="STOCK_PLAY_AVD";stack.enter_context(play_emulator(out))
            rec["stage"]="IDENTITY";rec["identity"]=identity();guest("wm","dismiss-keyguard")
            rec["stage"]="FRAMEWORK_WLAN_LEASE"
            try:
                wait_for(lambda:lease.is_file() and CLIENT4 in lease.read_text() and CLIENT4 in guest("ip","-4","addr","show","dev","wlan0"),50,"stock Play wifi never acquired owned DHCP lease")
                rec["wifi_lease"]=lease.read_text()
            except TimeoutError as exc:rec["wifi_lease_error"]=str(exc)
            snapshot(out,"before")
            rec["stage"]="SHELL_PROBE"
            adb("push",str(args.jar.resolve()),"/data/local/tmp/h3434-probe.jar")
            guest("chmod","444","/data/local/tmp/h3434-probe.jar")
            try:
                # Owned guest process runs only with ordinary adb shell UID2000.
                proc=call(["adb","-s",SERIAL,"shell","CLASSPATH=/data/local/tmp/h3434-probe.jar","app_process","/system/bin","org.wbdnext.rootlessprobe.HostTapProbe",nonce],timeout=150,check=False)
                (out/"probe.log").write_text(proc.stdout+proc.stderr)
                rec["probe_exit"]=proc.returncode
                rows=[line.split("=",1)[1] for line in proc.stdout.splitlines() if line.startswith("H3434_JSON=")]
                if len(rows)==1:rec["probe"]=json.loads(rows[0])
            finally:
                guest("rm","-f","/data/local/tmp/h3434-probe.jar")
                snapshot(out,"after")
            rec["stage"]="GUEST_DONE"
    except Exception as exc:
        rec["error"]=type(exc).__name__+": "+str(exc)
    finally:
        rec["host_links_removed"]=all(no_previous(n) for n in (BRIDGE,TAP,ISOLATED_WIRED_TAP,"m0droids0","m0droido0"))
        rec["host_namespaces_removed"]=not {SERVER,ORIGIN}.intersection(line.split()[0] for line in host("ip","netns","list").splitlines() if line)
        (out/"fixture.json").write_text(json.dumps(rec,indent=2)+"\n")
        print(json.dumps(rec,indent=2))
if __name__=="__main__":main()
