"""H3443 isolated stock Android host network. H3434 exact boot/wire helpers."""
import argparse,json,os,shutil,subprocess,tempfile,time,sys,secrets
from contextlib import ExitStack,contextmanager
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/"tools"))
# Only host bridge/link, DHCP, and ordinary adb shell helpers are imported.
from m0_android_root_fixture import (wire,owned_dhcp,host,ns,run,call,wait_for,no_previous,
                                    adb,guest,BRIDGE,TAP,ISOLATED_WIRED_TAP,SERVER,ORIGIN,
                                    SERVER4,CLIENT4,SERIAL)
AVD="h3443-stock-play-api36"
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
        "tcpdump","-i",iface,"-n","-U","-s","54","-w","-",
        "ip and tcp and host "+SERVER4+" and port 443"]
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
def peers(out,private,nonce,weak):
    ns(SERVER,"iptables","-A","OUTPUT","-o","wan0","-p","tcp","--sport","443","--tcp-flags","RST","RST","-j","DROP")
    ctrl=private/"control.log"; raw=private/"peer.log"
    with ctrl.open("w") as control_log,raw.open("w") as raw_log,subprocess.Popen(
        ["sudo","-n","ip","netns","exec",SERVER,sys.executable,"-u",str(Path(__file__).with_name("control_peer.py")),nonce],
        stdout=control_log,stderr=subprocess.STDOUT) as control,subprocess.Popen(
        ["sudo","-n","ip","netns","exec",SERVER,"env","H3443_PRIVATE_PEER=1",
         "H3443_WEAK="+weak,"H3443_NONCE="+nonce,"H3443_CERT="+str(private.parent/"cert.pem"),
         "H3443_KEY="+str(private.parent/"key.pem"),str(private.parent/"host-peer"),"-test.v","-test.run","^TestH3443HostPeer$","-test.timeout=3m"],
        stdout=raw_log,stderr=subprocess.STDOUT) as server:
        try:
            wait_for(lambda:control.poll() is None and '"event": "bound"' in ctrl.read_text(),8,"private UDP control did not bind")
            wait_for(lambda:server.poll() is None and "H3443_SERVER_READY" in raw.read_text(),8,"original qualified raw peer did not bind")
            yield server,raw,ctrl
        finally:
            for proc in [server,control]:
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


def sanitize(s):
    import re
    return re.sub(r'("snapshot_proof"\s*:\s*")[0-9a-f]{64}(")',r'\1<private-compared>\2',s)

def main():
    ap=argparse.ArgumentParser()
    ap.add_argument("--out",type=Path,required=True);ap.add_argument("--private",type=Path,required=True)
    ap.add_argument("--gate",choices=["0","1"],required=True);ap.add_argument("--weak",choices=["0","1"],required=True)
    args=ap.parse_args()
    out=args.out.resolve();out.mkdir(parents=True,exist_ok=True)
    private=args.private.resolve()/("gate"+args.gate+"-weak"+args.weak);private.mkdir(mode=0o700)
    assert os.environ.get("GITHUB_ACTIONS")=="true" and os.environ.get("RUNNER_ENVIRONMENT")=="github-hosted" and os.environ.get("GITHUB_REF")=="refs/heads/experiment/h3443-stock-android-cold-tls", "hosted isolated experiment only"
    assert os.environ.get("GITHUB_SHA")==run("git","rev-parse","HEAD").strip()
    nonce=secrets.token_hex(16)
    rec={"source_sha":os.environ["GITHUB_SHA"],"stage":"INIT","scope":"stock ordinary App original cold TLS private host peer; no M4","gate":args.gate=="1","weak":args.weak=="1"}
    try:
        with ExitStack() as stack:
            rec["stage"]="HOST_WIRE";stack.enter_context(wire("wifi"))
            rec["host_bridge_ports"]=json.loads(host("ip","-j","link","show","master",BRIDGE))
            rec["host_peer_routes"]=json.loads(ns(SERVER,"ip","-j","route","show"))
            assert not any(x.get("dst")=="default" for x in rec["host_peer_routes"])
            rec["host_wired_tap"]=json.loads(host("ip","-j","link","show","dev",ISOLATED_WIRED_TAP))
            assert "master" not in rec["host_wired_tap"][0]
            rec["stage"]="DHCP";lease=stack.enter_context(owned_dhcp(out))
            stack.enter_context(capture(out,"host-wifi-tap-headers",TAP))
            stack.enter_context(capture(out,"peer-wan0-headers","wan0",SERVER))
            rec["stage"]="STOCK_PLAY_AVD";stack.enter_context(play_emulator(out))
            rec["stage"]="IDENTITY";rec["identity"]=identity();guest("wm","dismiss-keyguard")
            rec["stage"]="FRAMEWORK_WLAN_LEASE"
            wait_for(lambda:lease.is_file() and CLIENT4 in lease.read_text() and CLIENT4 in guest("ip","-4","addr","show","dev","wlan0"),50,"stock Play wifi never acquired owned DHCP lease")
            rec["wifi_lease"]=lease.read_text()
            snapshot(out,"before")
            rec["stage"]="APK_INSTALL"
            adb("install",str(private.parent/"shizuku.apk"))
            adb("install",str(private.parent/"probe.apk"))
            rec["stage"]="PRIVATE_PEERS"
            server,raw,ctrl=stack.enter_context(peers(out,private,nonce,args.weak))
            rec["stage"]="ORDINARY_APP_UI_AUTHORIZED_TAP"
            ui=private/"ui";ui.mkdir()
            proc=call([sys.executable,"-u",str(Path(__file__).with_name("ui_check.py")),ui,"36",nonce,"true" if args.gate=="1" else "false"],timeout=155,check=False)
            (private/"ui-command.log").write_text(proc.stdout+proc.stderr)
            if proc.returncode!=0:
                raise RuntimeError("ordinary App authorization/native fixture failed; private logs summarized below")
            rec["stage"]="COMPARE_ACTUAL_SERVER_APP"
            wait_for(lambda:server.poll() is not None,12,"private original Go host peer did not finish")
            assert server.returncode==0,"original raw host peer failed"
            r=json.loads((ui/"fd-report.json").read_text())
            lines=[x.split("H3443_SERVER_JSON=",1)[1] for x in raw.read_text().splitlines() if "H3443_SERVER_JSON=" in x]
            assert len(lines)==1,"missing host proof"
            srv=json.loads(lines[0]);n=r["native"]
            app_proof=n.pop("snapshot_proof");peer_proof=srv.pop("snapshot_proof")
            assert app_proof==peer_proof and len(app_proof)==64,"original exporter comparison failed"
            assert n["epoch"]==srv["epoch"] and n["authenticated_inner_lease"]==srv["authenticated_inner_lease"] and n["record_limits"]==srv["record_limits"],"protected snapshot mismatch"
            assert srv["real_server_commit"] and srv["nat_ip"]==[10,248,79,3] and srv["original_syn_mss"]==1420,"actual host NAT or original MSS mismatch"
            assert n["detach_next"]-srv["peer_tls_end"]==(0 if args.gate=="1" else srv["test_marker_len"]),"exact original RX handoff mismatch"
            assert srv["actual_retry"]==(args.weak=="1") and srv["fragmented"]==(args.weak=="1"),"weak actual retransmission missing"
            assert '"event": "matching_control"' in ctrl.read_text(),"ordinary App UDP private control absent"
            rec.update({"app":r,"server":srv,"exporter_match":True,"epoch_lease_limits_match":True,
                "ui_shizuku_grant_observed":(ui/"grant-ui.txt").is_file(),"stage":"GUEST_DONE"})
            # User-authorized Shizuku cleanup and actual FD/interface removal
            snapshot(out,"after")
    except Exception as exc:
        rec["error"]=type(exc).__name__+": "+str(exc)
        for p in [private/"peer.log",private/"control.log",private/"ui-command.log",private/"ui"/"probe-log.txt"]:
            if p.is_file():
                (out/(p.name+".sanitized.txt")).write_text(sanitize(p.read_text())[-16000:])
    finally:
        rec["host_links_removed"]=all(no_previous(n) for n in (BRIDGE,TAP,ISOLATED_WIRED_TAP,"m0droids0","m0droido0"))
        rec["host_namespaces_removed"]=not {SERVER,ORIGIN}.intersection(line.split()[0] for line in host("ip","netns","list").splitlines() if line)
        (out/"fixture.json").write_text(json.dumps(rec,indent=2)+"\n")
        print(json.dumps(rec,indent=2))
    if rec["stage"]!="GUEST_DONE" or not rec["host_links_removed"] or not rec["host_namespaces_removed"]:raise SystemExit(1)
if __name__=="__main__":main()
