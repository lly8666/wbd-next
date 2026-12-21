"""Signed baseline/candidate on stock API 36 and only our isolated mixed server."""
from contextlib import ExitStack
import hashlib
import json
import os
from pathlib import Path
import re
import shlex
import subprocess
import sys
import tempfile
import time
import zipfile

import m0_android_root_fixture as f
from m0_android_dns_socket_owner import own_advertised_dns
from m0_android_root_business import PORT, SERVER_TUN, android_network, rst
from m0_android_root_fec_switch import ready, start, TUN
from m0_android_root_managed_dns_check import EXCLUDED_PACKAGE, ManagedZone, managed_wire
from m0_android_root_route_qualification import stock_identity
from m0_android_system_dns_qualify import PKG, TUNNEL, kernel_owner, probe
from m0_android_h3090_system_tun_check import system_rows
from m0_outer_listen_linux import NAME as TLS_NAME, keys

PERFORMANCE=os.environ.get("WBD_H3106_PERFORMANCE")=="1"
CANDIDATE=PERFORMANCE or os.environ.get("WBD_H3090_GAME_CANDIDATE")=="1"
APK_NAME="WBD-Root-0.3106-amd64.apk" if PERFORMANCE else "WBD-Root-0.3090-amd64.apk" if CANDIDATE else "WBD-Root-0.3089-amd64.apk"
APK_PACKAGE="org.wbdnext.rootclient.h3106performance" if PERFORMANCE else "org.wbdnext.rootclient.h3090tun" if CANDIDATE else PKG
RECEIPT="h3106-android-performance.json" if PERFORMANCE else "h3090-game-candidate.json" if CANDIDATE else "h3090-game-baseline.json"


def trace_markers(raw, row):
    row["request_sent"]=raw.count("V4_PUBLIC_ANDROID_PROTECTED_REQUEST_WRITE_OK")
    row["policy_rejected"]=raw.count("V4_PUBLIC_ANDROID_PROTECTED_REPLY_FAILED role=client class=POLICY_REJECTED")
    row["protected_admitted"]=raw.count("V4_PUBLIC_ANDROID_ADMISSION_VERIFIED")
    row["lanes"]=sorted(set(map(int,re.findall(r"V4_PUBLIC_GAME_GROUP_LANE_READY role=client group_generation=\d+ lane=(\d+)",raw))))
    row["typed_ready"]="V4_ORIGINAL_GO_GAME_NATIVE_READY" in raw or "V4_ORIGINAL_GO_CLIENT_NATIVE_READY" in raw


def run_client(work,guest_dir,net,zone,case,mode,fec,identity,idx,row,server_log,scope="selected"):
    args=["env","LD_LIBRARY_PATH="+guest_dir,guest_dir+"/wbd-v4-client",
          "--raw-interface",net["network_ifname"],"--local-ip",f.CLIENT4,
          "--local-port",str(44440+idx*5),"--peer-ip",f.SERVER4,"--peer-port",str(PORT),
          "--outer-mtu","1350","--tun-name",TUN,"--auto-ip","--username","bench",
          "--password-file",guest_dir+"/password","--route-key-hex-file",guest_dir+"/route-key.hex",
          "--installation-id-file",guest_dir+"/"+identity,"--tls-verify-server","--tls-ca-pem",guest_dir+"/cert.pem",
          "--server-name",TLS_NAME,"--android-network-handle",net["network_handle"],
          "--android-system-dns-managed","--outer-repair","on" if PERFORMANCE else "off",
          "--mode",mode,*zone.flags(guest_dir)]
    row["route_scope"]=scope
    if scope=="selected":
        args+=["--android-route-uid",net["uid"]]
    else:
        args+=["--android-route-all-apps","--android-route-exclude-appids",net["exclusions"]]
        if scope=="root_system":
            args+=["--android-root-system-tun"]
    # The real APK omits the Game Off flag; the current Go default is Off.
    if mode.startswith("game") and (fec!="off" or not CANDIDATE):
        args+=["--game-fec",fec]
    if mode=="fec-fixed":
        args+=["--fec-profile","6"]
    if PERFORMANCE and mode.startswith("game"):
        args+=["--health.keepalive_min_seconds","1","--health.keepalive_max_seconds","2"]
    log=work/(case+".log")
    pid=guest_dir+"/pid"
    before=len(server_log.read_text())
    started=time.monotonic()
    with log.open("w") as out:
        child=subprocess.Popen(["adb","-s",f.SERIAL,"shell",f"echo $$ > {pid}; exec "+shlex.join(args)],
                                 stdout=out,stderr=subprocess.STDOUT)
        try:
            marker=(f"V4_ORIGINAL_GO_GAME_NATIVE_READY role=client lanes={mode[-1]} " if mode.startswith("game")
                    else "V4_ORIGINAL_GO_CLIENT_NATIVE_READY")
            ready(child,log,marker,seconds=78 if "same" in case else 36)
            row["ready_ms"]=round(1000*(time.monotonic()-started))
            kernel_owner(True)
            if CANDIDATE:
                system_rows(scope=="root_system")
                assert ("V4_PUBLIC_ANDROID_SYSTEM_TUN_READY" in log.read_text())==(scope=="root_system")
            # Retry only a proven instrumentation focus race, before a
            # query was attempted. Never retry a bad DNS/transport result.
            for attempt in range(3):
                try:
                    probe(net,"global",zone.selected_nonce,TUNNEL,business=True)
                    break
                except AssertionError as focus:
                    if "foreground focus not proven" not in str(focus) or attempt==2: raise
                    f.guest("wm","dismiss-keyguard")
                    time.sleep(0.45)
            row["ipv4_business_and_dns"]=True
            if PERFORMANCE:
                observed=log.read_text(errors="replace")
                assert re.search(r"V4_PUBLIC_TUN_TXQLEN role=client interface=\S+ packets=2048 readback=",observed)
                assert "V4_PUBLIC_ANDROID_LOCAL_TUN_GSO mode=local_write_only rx_gso=0" in observed
                row.update(tun_queue_readback=2048,local_gso="verified_vnet_10_bytes_RX_off")
                if mode.startswith("game"):
                    keepalive=f"M0_GAME_M4_HEALTH_STEADY_COPY lanes={mode[-1]} min_seconds=1 max_seconds=2"
                    f.wait_for(lambda:keepalive in log.read_text(errors="replace"),12,"no actual steady client Game health copy")
                    row["native_game_health_steady_copy"]=True
        finally:
            if child.poll() is None:
                current=f.guest("cat",pid)
                assert current.isdecimal()
                f.guest("kill","-TERM",current)
                child.wait(timeout=30)
            trace_markers(log.read_text(errors="replace"),row)
            subset=server_log.read_text(errors="replace")[before:]
            row["peer_replies"]=re.findall(r"V4_PUBLIC_(?:GAME_MULTI|MIXED)_ADMISSION_REJECT stage=([a-z0-9_]+) class=([^ \n]+)",subset)
            row["native_stop_exit"]=child.returncode
            row["product_rules_removed"]=False
            kernel_owner(False)
            if CANDIDATE: system_rows(False)
            row["product_rules_removed"]=True
    assert child.returncode==0
    if PERFORMANCE:
        observed=log.read_text(errors="replace")
        if mode=="normal":
            assert "V4_PUBLIC_M1_POOL role=client slots=2048 " in observed
            assert re.search(r"V4_PUBLIC_M2_OUTER role=client [^\n]*repair_enabled=1",observed)
            row.update(normal_off_owned_tx_pool=2048,outer_repair=True)
        if mode.startswith("game") and fec!="off":
            actual=re.search(r"M0_GAME_M4_FEC_BACKEND_READBACK [^\n]*native_linked=1 tx_native_quanta=(\d+)",observed)
            assert actual and int(actual[1])>0,"no Game FEC native TX math witness"
            row["fec_native_tx_work"]=int(actual[1])


def main():
    f.hosted()
    source=os.environ["PRODUCT"]
    apk=(Path("candidate")/APK_NAME).resolve(strict=True)
    linux=Path("linux-peer").resolve(strict=True)
    work=Path(os.environ["RUNNER_TEMP"])/"h3090-probe"
    work.mkdir()
    receipt={"result":"FAIL","source":source,"peer_source":os.environ["PEER_PRODUCT"],
             "scope":"STOCK_API36_OWNED_PEER_NOT_THE_USER_SERVER","stage":"PACKAGE","cases":{}}
    try:
        meta=json.loads(Path("candidate/source.json").read_text())
        assert meta["source_sha"]==source and meta["go_arch"]=="amd64"
        with zipfile.ZipFile(apk) as z:
            root="assets/native-amd64/"
            assert z.read(root+"SOURCE").decode().strip()==source
            for name,entry in (("wbd-v4-client","wbd-v4-client-amd64"),("libwbd_engine.so","libwbd_engine-amd64.so")):
                b=z.read(root+entry)
                assert hashlib.sha256(b).hexdigest()==meta["sha256"][name]
                (work/name).write_bytes(b)
        lease_dir=work/"keys"
        lease_dir.mkdir(mode=0o700)
        keys(lease_dir)
        with managed_wire(),own_advertised_dns(work,managed_fixture=True) as (dhcp,_),f.emulator(work,"wifi",True,api=36):
            f.adb("install","-r",apk,timeout=65)
            f.guest("wm","dismiss-keyguard")
            keeper=stock_identity(APK_PACKAGE)
            if PERFORMANCE:
                receipt["stage"]="SIGNED_LAUNCHER_SETTINGS"
                from m0_android_h3106_ui import ui
                receipt["ui"]=ui(APK_PACKAGE,Path("h3106-android-home.png"))
            with f.root_guest() as enforce,ExitStack() as live,rst(4):
                assert enforce=="Enforcing"
                f.guest("settings","put","global","private_dns_mode","off")
                link=f.witness_links({},dhcp,require_ipv6=True,medium="wifi")
                with tempfile.TemporaryDirectory() as tmp:
                    parent=Path(tmp)
                    net=android_network(work,parent,link["guest_iface"],"wifi")
                    if CANDIDATE:
                        excluded_dir=parent/"other";excluded_dir.mkdir()
                        other=android_network(work,excluded_dir,link["guest_iface"],"wifi",EXCLUDED_PACKAGE)
                        assert len({int(other["uid"]),int(net["uid"]),keeper})==3
                        net["exclusions"]=",".join(map(str,sorted((int(other["uid"]),keeper))))

                guest_dir="/data/local/tmp/wbd-h3090-baseline"
                f.guest("mkdir","-m","700",guest_dir)
                live.callback(f.guest,"rm","-rf",guest_dir)
                for name in ("wbd-v4-client","libwbd_engine.so","route-key.hex","password","cert.pem"):
                    src=work/name if (work/name).exists() else lease_dir/name
                    f.adb("push",src,guest_dir+"/"+name,timeout=35)
                    f.guest("chmod","700" if name=="wbd-v4-client" else "600",guest_dir+"/"+name)
                server_log=work/"server.log"
                server=start(live,["sudo","-n","ip","netns","exec",f.SERVER,"env","LD_LIBRARY_PATH="+str(linux),
                    str(linux/"wbd-v4-server"),"--raw-interface","wan0","--local-ip",f.SERVER4,"--local-port",str(PORT),
                    "--tun-name",SERVER_TUN,"--tun-ipv4","10.66.0.1/24","--lease-pool","10.66.0.128/25",
                    "--route-key-hex-file",str(lease_dir/"route-key.hex"),"--users-file",str(lease_dir/"users.json"),
                    "--tls-cert",str(lease_dir/"cert.pem"),"--tls-key",str(lease_dir/"key.pem"),"--server-name",TLS_NAME,"--mode","shared"],server_log)
                ready(server,server_log,"V4_PUBLIC_MIXED_MULTI_SERVER_READY")
                origin_log=work/"origin.log"
                origin=start(live,["sudo","-n","ip","netns","exec",f.ORIGIN,sys.executable,"-u",
                    str(Path(__file__).with_name("m0_android_root_fec_switch.py").resolve()),"--owned-sink"],origin_log)
                ready(origin,origin_log,"OWNED_ORIGIN_READY")
                baseline=(
                        ("fresh_game2_off","game2","off","fresh-2"),
                        ("fresh_game4_off","game4","off","fresh-4"),
                        ("same_account_normal","fec-fixed","off","warm"),
                        ("same_install_game4_off","game4","off","warm"),
                        ("same_install_game4_fixed","game4","fixed6","warm"),
                        ("same_install_game4_off_again","game4","off","warm"))
                performance=(
                        ("normal_off","normal","off","fresh-normal"),
                        ("normal_fixed6","fec-fixed","off","fresh-normal-fixed"),
                        ("game2_off","game2","off","fresh-game2"),
                        ("game2_fixed","game2","fixed6","fresh-game2-fixed"),
                        ("game4_off","game4","off","fresh-game4"),
                        ("game4_fixed","game4","fixed6","fresh-game4-fixed"))
                for idx,(case,mode,fec,identity) in enumerate(performance if PERFORMANCE else baseline):
                    receipt["stage"]=case
                    case_dir=work/case
                    case_dir.mkdir()
                    zone=ManagedZone(case_dir,"tunnel")
                    row=receipt["cases"].setdefault(case,{})
                    with zone.authorities():
                        scope=("root_system" if identity=="warm" else "all_apps") if CANDIDATE else "selected"
                        run_client(work,guest_dir,net,zone,case,mode,fec,identity,idx,row,server_log,scope=scope)
                        assert row["protected_admitted"]>=(int(mode[-1]) if mode.startswith("game") else 1)
                        if mode.startswith("game"):
                            assert row["lanes"]==list(range(1,int(mode[-1])+1))

                receipt.update(result="PASS",stage="COMPLETE_PRODUCTS")
    except Exception as e:
        receipt["exception"]=str(e)[:350]
        print("H3090_GAME_BASELINE",receipt["stage"],receipt["exception"])
        if receipt["result"]=="PASS":receipt["result"]="PRODUCT_PASS_FIXTURE_TEARDOWN"
    finally:
        Path(RECEIPT).write_text(json.dumps(receipt,indent=2)+"\n")
    print("H3090_GAME_BASELINE",receipt["result"])
    return int(receipt["result"]!="PASS")


if __name__=="__main__":
    raise SystemExit(main())
