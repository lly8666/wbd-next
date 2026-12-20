"""Signed APK home/settings and real default-network system-UID/TUN boundary."""
from contextlib import contextmanager, ExitStack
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
from m0_android_dns_socket_owner import own_advertised_dns, owned_wire_log
from m0_android_root_business import PORT, SERVER_TUN, android_network
from m0_android_root_fec_switch import ready, start, TUN
from m0_android_root_managed_dns_check import EXCLUDED_PACKAGE, ManagedZone, managed_wire
from m0_android_root_route_qualification import stock_identity
from m0_android_system_dns_qualify import OUTER6, TUNNEL, kernel_owner, probe, carrier_reset
from m0_outer_listen_linux import NAME as TLS_NAME, keys

PKG="org.wbdnext.rootclient.h3090tun"
ACT=PKG+"/org.wbdnext.rootclient.RootClientActivity"
RECORD="h3090-system-tun-android16.json"


def inspect_home_and_settings():
    out=f.guest("am","start","-W","-n",ACT)
    assert "Status: ok" in out,out
    old=f.PACKAGE
    f.PACKAGE=PKG
    try:
        one=f.find_view("M0_CONNECT",scroll=True)
        second=f.find_view("M0_CHOOSE_SERVER",scroll=True)
        def width(node):
            x1,_,x2,_=map(int,re.findall(r"\d+",node.get("bounds","")))
            return x2-x1
        assert width(one)==width(second)>0
        assert not any(n.get("content-desc")=="M0_SCOPE_SETTINGS" for n in f.window().iter("node"))
        f.click_tab("设置")
        full=f.find_view("M0_SCOPE_ROOT_SYSTEM_TUN",scroll=True)
        assert "全系统 TUN" in full.get("text","")
        assert all(n.get("content-desc")!="M0_SCOPE_DEVICE_VPN" for n in f.window().iter("node"))
        f.click(full)
        f.click_tab("连接")
        f.wait_for(lambda:any("全系统 TUN" in n.get("text","") for n in f.window().iter("node")),
                   8,"Home summary did not reflect the selected Root mode")
    finally:
        f.PACKAGE=old
        f.guest("am","force-stop",PKG)


def system_rows(active):
    v4=f.guest("ip","-4","rule","show")
    v6=f.guest("ip","-6","rule","show")
    a=[r for r in v4.splitlines() if r.startswith("21990:")]
    b=[r for r in v6.splitlines() if r.startswith(("21990:","21991:"))]
    assert len(a)==int(active) and len(b)==2*int(active),("system_rule_inventory",a,b)
    if active:
        assert "lookup 19842" in a[0] and "fwmark 0x0/0x30000" in a[0]
        assert any("2000::/3" in r and "unreachable" in r for r in b)
        assert any("fc00::/7" in r and "unreachable" in r for r in b)


def route(net,fam,dest,explicit=False):
    uid=f.guest("id","-u")
    assert uid.isdecimal() and int(uid)<10000
    mark=(int(net["network_handle"])>>32)|(0x30000 if explicit else 0)
    args=["adb","-s",f.SERIAL,"shell","ip",fam,"route","get",dest,
          "mark",hex(mark),"uid",uid]
    call=f.call(args,check=False)
    return call.returncode,call.stdout.strip(),call.stderr.strip()


@contextmanager
def client(work,guest_dir,net,zone,outer6,case,port):
    log=work/(case+".log")
    args=["env","LD_LIBRARY_PATH="+guest_dir,guest_dir+"/wbd-v4-client","--raw-interface",net["network_ifname"],
          "--local-port",str(port),"--peer-ip",OUTER6 if outer6 else f.SERVER4,"--peer-port",str(53 if outer6 else PORT),
          "--outer-mtu","1350","--tun-name",TUN,"--auto-ip","--username","bench",
          "--password-file",guest_dir+"/password","--route-key-hex-file",guest_dir+"/route-key.hex",
          "--installation-id-file",guest_dir+"/id-"+case,"--tls-verify-server","--tls-ca-pem",guest_dir+"/cert.pem",
          "--server-name",TLS_NAME,"--android-network-handle",net["network_handle"],
          "--android-route-all-apps","--android-route-exclude-appids",net["exclusions"],
          "--android-system-dns-managed","--outer-repair","off","--mode","normal",*zone.flags(guest_dir)]
    if not outer6:args+=["--local-ip",f.CLIENT4]
    if case!="apps":args+=["--android-root-system-tun"]
    pid=guest_dir+"/pid"
    with log.open("w") as out:
        proc=subprocess.Popen(["adb","-s",f.SERIAL,"shell",f"echo $$ > {pid}; exec "+shlex.join(args)],
                              stdout=out,stderr=subprocess.STDOUT)
        try:
            ready(proc,log,"V4_ORIGINAL_GO_CLIENT_NATIVE_READY",seconds=45)
            kernel_owner(True,carrier6=outer6)
            system_rows(case!="apps")
            raw=log.read_text()
            assert ("V4_PUBLIC_ANDROID_SYSTEM_TUN_READY" in raw)==(case!="apps")
            if outer6:assert "V4_PUBLIC_ANDROID_COLD_IPV6" in raw
            lease=re.search(r"\binet (10\.66\.0\.\d+)/32",f.guest("ip","-4","-o","addr","show","dev",TUN))
            assert lease, "no authenticated TUN lease in kernel"
            yield lease[1]
        except Exception:
            print("H3090_ROOT_TUN_PRODUCT_LAST",*[l[:280] for l in log.read_text(errors="replace").splitlines()[-13:]],sep="\n")
            raise
        finally:
            if proc.poll() is None:
                owner=f.guest("cat",pid)
                assert owner.isdecimal()
                f.guest("kill","-TERM",owner)
                proc.wait(timeout=28)
        assert proc.returncode==0
        kernel_owner(False)
        system_rows(False)


def main():
    f.hosted()
    src=os.environ["PRODUCT"]
    apk=Path("candidate/WBD-Root-0.3090-amd64.apk").resolve(strict=True)
    linux=Path("linux-peer").resolve(strict=True)
    checker=Path(os.environ["RUNNER_TEMP"])/"system-uid-check"
    work=Path(os.environ["RUNNER_TEMP"])/"h3090-root-tun"
    work.mkdir()
    receipt={"result":"FAIL","source":src,"scope":"STOCK_AOSP36_SIGNED_APK_AND_OWN_SERVER",
             "phone_root_manager":"NOT_RUN","stage":"PACKAGE","cases":{}}
    try:
        m=json.loads(Path("candidate/source.json").read_text())
        assert m["source_sha"]==src and m["go_arch"]=="amd64"
        with zipfile.ZipFile(apk) as z:
            prefix="assets/native-amd64/"
            assert z.read(prefix+"SOURCE").decode().strip()==src
            for name,entry in (("wbd-v4-client","wbd-v4-client-amd64"),("libwbd_engine.so","libwbd_engine-amd64.so")):
                b=z.read(prefix+entry)
                assert hashlib.sha256(b).hexdigest()==m["sha256"][name]
                (work/name).write_bytes(b)
        k=work/"keys"
        k.mkdir(mode=0o700)
        keys(k)
        with managed_wire(),own_advertised_dns(work,managed_fixture=True) as (dhcp,_), \
             owned_wire_log(work,include_tcp=True) as wire,f.emulator(work,"wifi",True,api=36):
            f.adb("install","-r",apk,timeout=65)
            f.guest("wm","dismiss-keyguard")
            keeper=stock_identity(PKG)
            receipt["stage"]="VISIBLE_SETTINGS"
            inspect_home_and_settings()
            receipt["signed_ui_scope"]=True
            with f.root_guest() as enforcing,ExitStack() as live:
                assert enforcing=="Enforcing"
                f.guest("settings","put","global","private_dns_mode","off")
                link=f.witness_links({},dhcp,require_ipv6=True,medium="wifi")
                with tempfile.TemporaryDirectory() as td:
                    tmp=Path(td)
                    second=tmp/"other";second.mkdir()
                    net=android_network(work,tmp,link["guest_iface"],"wifi")
                    excluded=android_network(work,second,link["guest_iface"],"wifi",EXCLUDED_PACKAGE)
                    assert len({keeper,int(net["uid"]),int(excluded["uid"])})==3
                    net["exclusions"]=",".join(map(str,sorted((keeper,int(excluded["uid"])))))
                guest_dir="/data/local/tmp/wbd-h3090-system-test"
                f.guest("mkdir","-m","700",guest_dir)
                live.callback(f.guest,"rm","-rf",guest_dir)
                for name in ("wbd-v4-client","libwbd_engine.so","password","route-key.hex","cert.pem","system-uid-check"):
                    path=checker if name=="system-uid-check" else work/name if (work/name).is_file() else k/name
                    f.adb("push",path,guest_dir+"/"+name,timeout=30)
                    f.guest("chmod","700" if name in ("wbd-v4-client","system-uid-check") else "600",guest_dir+"/"+name)
                ol=work/"origin.log"
                q=start(live,["sudo","-n","ip","netns","exec",f.ORIGIN,sys.executable,"-u",
                    str(Path(__file__).with_name("m0_android_root_fec_switch.py").resolve()),"--owned-sink"],ol)
                ready(q,ol,"OWNED_ORIGIN_READY")
                f.ns(f.SERVER,"ip","-6","addr","add",OUTER6+"/64","dev","wan0","nodad")
                system_rows(False)
                for family,cases in ((4,("apps","system4")),(6,("system6",))):
                    with ExitStack() as server_owner,carrier_reset(family):
                        slog=work/(f"peer-{family}.log")
                        server=start(server_owner,["sudo","-n","ip","netns","exec",f.SERVER,"env","LD_LIBRARY_PATH="+str(linux),
                            str(linux/"wbd-v4-server"),"--raw-interface","wan0","--local-ip",OUTER6 if family==6 else f.SERVER4,
                            "--local-port",str(53 if family==6 else PORT),"--tun-name",SERVER_TUN,"--tun-ipv4","10.66.0.1/24",
                            "--lease-pool","10.66.0.128/25","--route-key-hex-file",str(k/"route-key.hex"),"--users-file",str(k/"users.json"),
                            "--tls-cert",str(k/"cert.pem"),"--tls-key",str(k/"key.pem"),"--server-name",TLS_NAME,"--mode","shared"],slog)
                        ready(server,slog,"V4_PUBLIC_MIXED_MULTI_SERVER_READY")
                        for idx,case in enumerate(cases):
                            receipt["stage"]=case
                            case_dir=work/case;case_dir.mkdir()
                            zone=ManagedZone(case_dir,"tunnel")
                            row=receipt["cases"].setdefault(case,{})
                            active=case!="apps"
                            first=len(wire.read_text())
                            with zone.authorities(),client(work,guest_dir,net,zone,family==6,case,44621+family*5+idx) as lease:
                                c,o,e=route(net,"-4",f.ORIGIN4)
                                assert c==0 and (("dev "+TUN+" ") in (o+" "))==active,(case,c,o,e)
                                c,o,e=route(net,"-4",f.ORIGIN4,True)
                                assert c==0 and "dev "+net["network_ifname"]+" " in o+" ",(case,c,o,e)
                                row["explicit_network_not_captured"]=True
                                if active:
                                    check=f.guest(guest_dir+"/system-uid-check",lease,timeout=15)
                                    assert "system_uid=0 udp_result=0 tcp_result=0" in check,check
                                    row["uid0_tcp_udp_from_authenticated_lease"]=True
                                    c,o,e=route(net,"-6",OUTER6)
                                    assert c!=0 and "unreachable" in (o+e).lower(),(c,o,e)
                                    c,o,e=route(net,"-6",OUTER6,True)
                                    assert c==0 and "dev "+net["network_ifname"] in o,(c,o,e)
                                    row["default_ipv6_rejected_explicit_carrier_kept"]=True
                                # With no repeated profile/service changes around the
                                # lookup, a transient UI focus race is retryable only
                                # before any network assertion ran.
                                for attempt in range(3):
                                    try:
                                        probe(net,"global",zone.selected_nonce,TUNNEL,explicit=True,business=True)
                                        break
                                    except AssertionError as focus:
                                        if "foreground focus not proven" not in str(focus) or attempt==2:raise
                                        f.guest("wm","dismiss-keyguard")
                                        time.sleep(.5)
                                assert zone.selected_nonce not in wire.read_text()[first:]
                                row["app_tcp_udp_dns_and_no_ipv6_dns_wire"]=True
                            c,o,e=route(net,"-4",f.ORIGIN4)
                            assert c==0 and "dev "+net["network_ifname"]+" " in o+" ",(c,o,e)
                            row["stop_restored"]=True
                receipt.update(result="PASS",stage="PRODUCT_CHECKS_COMPLETE")
    except Exception as e:
        if receipt["result"]=="PASS":receipt["result"]="PRODUCT_PASS_FIXTURE_TEARDOWN"
        receipt["error"]=str(e)[:1200]
        print("H3090_ROOT_TUN",receipt["stage"],receipt["error"])
    finally:
        Path(RECORD).write_text(json.dumps(receipt,indent=2)+"\n")
    print("H3090_ROOT_TUN_ANDROID16",receipt["result"])
    return int(receipt["result"]!="PASS")


if __name__=="__main__":
    raise SystemExit(main())
