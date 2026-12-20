"""H3089 exact signed APK and stock Android 16 with isolated real DNS authorities."""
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
import zipfile
import time

import m0_android_root_fixture as f
from m0_android_dns_socket_owner import own_advertised_dns, owned_wire_log
from m0_android_root_business import PORT, SERVER_TUN, TRAFFIC_PKG, android_network, rst, instrumentation_fields
from m0_android_root_fec_switch import ready, start, TUN
from m0_android_root_managed_dns_check import EXCLUDED_PACKAGE, ManagedZone, managed_wire
from m0_android_root_route_qualification import stock_identity
from m0_outer_listen_linux import NAME as TLS_NAME, keys

PKG="org.wbdnext.rootclient.h3095tether"
RECORD="h3095-system-dns-android16.json"
LOCKED="/data/local/tmp/wbd-next-root/system-dns-journal.json"
MARKER="wbd-system-dns-local-v1"
PHYSICAL="192.0.2.41"
TUNNEL="192.0.2.42"
ADVERTISED="198.18.0.53"
OUTER6="fd42:b0d:79::27"


def kernel_owner(active,carrier6=False):
    for fam,tool in (("-4","iptables"),("-6","ip6tables")):
        filter_state=f.guest(tool,"-w","2","-t","filter","-S","OUTPUT")
        rules=f.guest("ip",fam,"rule","show")
        count=len(re.findall(r"(?m)^839[45]:.*\blookup 19847(?:\s|$)",rules))
        assert count==(2 if active else 0),("rules",fam)
        guards=[line for line in filter_state.splitlines() if MARKER in line]
        assert len(guards)==((4 if carrier6 and fam=="-6" else 2) if active else 0),("guards",fam)
        hooks=f.guest(tool,"-w","2","-t","mangle","-S","PREROUTING")
        rows=[line for line in hooks.splitlines() if "wbd-system-dns-tproxy-v2" in line]
        assert len(rows)==(2 if active else 0),("tproxy",fam,rows)
        assert all(49152<=int(re.search(r" --on-port (\d+)",row)[1])<=65535 for row in rows),rows
    has_file=f.guest("sh","-c",f"test -f {LOCKED} && echo yes || echo no").strip()
    assert has_file==("yes" if active else "no")


def probe(net,kind,nonce,expected, explicit=False,pkg=TRAFFIC_PKG,business=False):
    output=f.adb("shell","am","instrument","-w","-r","-e","phase","system-dns-qual",
        "-e","dns_candidate",kind,"-e","dns_nonce",nonce,"-e","dns_handle",net["network_handle"],
        "-e","dns_expected",expected,"-e","dns_explicit","1" if explicit else "0",
        "-e","system_business","1" if business else "0",
        pkg+"/org.wbdnext.roottraffic.m0_android_root_traffic",timeout=32)
    fields=instrumentation_fields(output)
    assert "INSTRUMENTATION_CODE: -1" in output and fields.get("result")=="PASS",output[-1800:]
    assert fields["uid"]==net["uid"] and fields["system_answer"]==expected
    if explicit:assert fields["explicit_udp_tcp_and_aaaa"]=="true"
    if business:assert fields["system_business_io"]=="UDP47_AND_TCP6553"


@contextmanager
def carrier_reset(family):
    if family==4:
        with rst(4):
            yield
        return
    # Same existing lab-only RST isolation, but for its second explicit
    # IPv6 namespace address on TCP/53, not the advertised DNS end point.
    fields=("OUTPUT","-o","wan0","-s",OUTER6,"-d","fd42:b0d:79::/64","-p","tcp",
            "--sport","53","--tcp-flags","RST","RST","-j","DROP")
    f.ns(f.SERVER,"ip6tables","-I",*fields)
    try: yield
    finally: f.ns(f.SERVER,"ip6tables","-D",*fields)


@contextmanager
def client(private,guest_dir,selected,zone,case,port,log):
    mark6=case=="cn"
    args=["env","LD_LIBRARY_PATH="+guest_dir,guest_dir+"/wbd-v4-client",
          "--raw-interface",selected["network_ifname"],
          "--local-port",str(port),"--peer-ip",OUTER6 if mark6 else f.SERVER4,
          "--peer-port",str(53 if mark6 else PORT),"--outer-mtu","1350","--tun-name",TUN,"--auto-ip","--username","bench",
          "--password-file",guest_dir+"/password","--route-key-hex-file",guest_dir+"/route-key.hex",
          "--installation-id-file",guest_dir+f"/id-{case}","--tls-verify-server","--tls-ca-pem",guest_dir+"/cert.pem",
          "--server-name",TLS_NAME,"--android-network-handle",selected["network_handle"],"--android-route-uid",selected["uid"],
          "--android-system-dns-managed","--outer-repair","off",
          "--mode","fec-fixed" if case=="tunnel" else "normal",*zone.flags(guest_dir)]
    if not mark6:args+=["--local-ip",f.CLIENT4]
    if case=="tunnel":args+=["--fec-profile","6"]
    pid=guest_dir+"/pid"
    with log.open("w") as out:
        proc=subprocess.Popen(["adb","-s",f.SERIAL,"shell",f"echo $$ > {pid}; exec "+shlex.join(args)],
            stdout=out,stderr=subprocess.STDOUT)
        try:
            ready(proc,log,"V4_ORIGINAL_GO_CLIENT_NATIVE_READY",seconds=45)
            kernel_owner(True,carrier6=mark6)
            content=log.read_text()
            assert "V4_PUBLIC_ANDROID_SYSTEM_DNS_READY" in content
            yield content
        except BaseException:
            # The fixture contains no real service, user data or credentials in the printed lanes.
            lines=log.read_text(errors="replace").splitlines()
            print("H3095_PRODUCT_LAST",*[l[:360] for l in lines[-16:]],sep="\n")
            raise
        finally:
            if proc.poll() is None:
                own=f.guest("cat",pid)
                assert own.isdecimal()
                f.guest("kill","-TERM",own)
                proc.wait(timeout=30)
        assert proc.returncode==0
        kernel_owner(False)


@contextmanager
def platform_port53(guest_dir,work):
    log=work/"platform-port53.log"
    pidfile=guest_dir+"/port53-pid"
    with log.open("w") as out:
        proc=subprocess.Popen(["adb","-s",f.SERIAL,"shell",
            f"echo $$ > {pidfile}; exec {guest_dir}/hold-port53"],stdout=out,stderr=subprocess.STDOUT)
        try:
            ready(proc,log,"H3095_PLATFORM_PORT53_READY",seconds=12)
            yield proc
            assert proc.poll() is None,log.read_text()
        finally:
            if proc.poll() is None:
                pid=f.guest("cat",pidfile)
                assert pid.isdecimal()
                f.guest("kill","-TERM",pid)
                proc.wait(timeout=12)

def background_preference():
    namespace=PKG+"/org.wbdnext.rootclient.RootClientActivity"
    f.guest("pm","grant",PKG,"android.permission.POST_NOTIFICATIONS")
    old=f.PACKAGE;f.PACKAGE=PKG
    try:
        for step,before in enumerate(("false","true")):
            f.guest("am","start","-W","-n",namespace)
            f.click_tab("设置")
            item=f.find_view("M0_BACKGROUND_RESIDENT",scroll=True)
            assert item.get("checked")==before,(step,item.attrib)
            f.click(item)
            f.wait_for(lambda:f.find_view("M0_BACKGROUND_RESIDENT",scroll=False).get("checked")!=before,
                       8,"background setting not changed")
            f.guest("am","force-stop",PKG)
    finally:f.PACKAGE=old


@contextmanager
def using_fixture_adbd():
    before=f.guest("getenforce")
    assert before=="Enforcing"
    def transition(command,expected):
        for attempt in range(2):
            result=f.call(["adb","-s",f.SERIAL,command],timeout=15,check=False)
            text=(result.stdout+result.stderr).lower()
            assert result.returncode==0 or ("closed" in text and "unable to connect" in text),text
            try:
                f.wait_for_owned_adbd(expected,before)
                return
            except AssertionError:
                if attempt or "closed" not in text: raise
    transition("root","0")
    try:
        yield before
    finally:
        transition("unroot","2000")


def main():
    f.hosted()
    src=os.environ["PRODUCT"]
    apk=Path("candidate/WBD-Root-0.3095-amd64.apk").resolve(strict=True)
    linux=Path("linux-peer").resolve(strict=True)
    private=Path(os.environ["RUNNER_TEMP"])/"h3095-system-dns"
    private.mkdir()
    receipt={"status":"FAIL","source":src,"scope":"STOCK_AOSP_API36_OWN_WIFI_AUTHENTICATED_NATIVE",
             "primary_phone_sim2":"NOT_RUN","third_party_apps":"NOT_RUN","results":{},"stage":"OWNED_WIRE_AND_STOCK_BOOT"}
    try:
        manifest=json.loads(Path("candidate/source.json").read_text())
        assert manifest["source_sha"]==src and manifest["go_arch"]=="amd64"
        with zipfile.ZipFile(apk) as z:
            prefix="assets/native-amd64/"
            assert z.read(prefix+"SOURCE").decode().strip()==src
            for native,entry in (("wbd-v4-client","wbd-v4-client-amd64"),("libwbd_engine.so","libwbd_engine-amd64.so")):
                data=z.read(prefix+entry)
                assert hashlib.sha256(data).hexdigest()==manifest["sha256"][native]
                (private/native).write_bytes(data)
        lease_dir=private/"server-keys"
        lease_dir.mkdir(mode=0o700)
        keys(lease_dir)
        with managed_wire(), own_advertised_dns(private,managed_fixture=True) as (dhcp,advert), \
             owned_wire_log(private,include_tcp=True) as wire, f.emulator(private,"wifi",True,api=36):
            assert f.build_identity(api=36)["ro.build.version.sdk"]=="36"
            f.adb("install","-r",apk,timeout=65)
            f.guest("wm","dismiss-keyguard")
            stock_identity(PKG)
            receipt["stage"]="BACKGROUND_SETTINGS"
            background_preference()
            receipt["background_switch_persists_and_can_be_disabled"]=True
            receipt["stage"]="ADBD_ROOT_READBACK"
            with using_fixture_adbd() as enforce,ExitStack() as live:
                assert enforce=="Enforcing"
                receipt["stage"]="OWNED_NETWORK_LINK"
                f.guest("settings","put","global","private_dns_mode","off")
                link=f.witness_links({},dhcp,require_ipv6=True,medium="wifi")
                with tempfile.TemporaryDirectory() as td:
                    tmp=Path(td)
                    other=tmp/"other"
                    other.mkdir()
                    net=android_network(private,tmp,link["guest_iface"],"wifi")
                    exclude=android_network(private,other,link["guest_iface"],"wifi",EXCLUDED_PACKAGE)
                assert net["uid"]!=exclude["uid"] and net["network_handle"]==exclude["network_handle"]
                netid=int(net["network_handle"])>>32
                # Probe the stock cache API before priming any of the owned
                # qualification names. Separate its capability from the wire proof.
                probe_rx=f.call(["adb","-s",f.SERIAL,"shell","service","call","dnsresolver","11","i32",str(netid)],check=False)
                receipt["stock_cache_reply"]=probe_rx.stdout[:160].strip()
                receipt["stock_cache_command_exit"]=probe_rx.returncode
                probe_dump=f.call(["adb","-s",f.SERIAL,"shell","dumpsys","-t","2","dnsresolver"],check=False)
                receipt["stock_cache_dump_has_selected"]=f"NetId: {netid}" in probe_dump.stdout

                guest_dir="/data/local/tmp/wbd-h3095-system-dns"
                f.guest("mkdir","-m","700",guest_dir)
                live.callback(f.guest,"rm","-rf",guest_dir)
                for item in ("wbd-v4-client","libwbd_engine.so","route-key.hex","password","cert.pem"):
                    srcfile=private/item if (private/item).exists() else lease_dir/item
                    f.adb("push",srcfile,guest_dir+"/"+item,timeout=35)
                    f.guest("chmod","700" if item=="wbd-v4-client" else "600",guest_dir+"/"+item)
                f.adb("push",Path(os.environ["RUNNER_TEMP"])/"hold-port53",guest_dir+"/hold-port53",timeout=30)
                f.guest("chmod","700",guest_dir+"/hold-port53")
                origin_log=private/"origin.log"
                origin=start(live,["sudo","-n","ip","netns","exec",f.ORIGIN,sys.executable,"-u",
                    str(Path(__file__).with_name("m0_android_root_fec_switch.py").resolve()),"--owned-sink"],origin_log)
                ready(origin,origin_log,"OWNED_ORIGIN_READY")
                f.ns(f.SERVER,"ip","-6","addr","add",OUTER6+"/64","dev","wan0","nodad")
                for idx,case in enumerate(("tunnel","physical","cn")):
                    receipt["stage"]="CASE_"+case.upper()
                    case_dir=private/case
                    case_dir.mkdir()
                    row=receipt["results"].setdefault(case,{})
                    zone=ManagedZone(case_dir,case)
                    family=6 if case=="cn" else 4
                    with ExitStack() as own,zone.authorities(),carrier_reset(family):
                        zone.prepare(case_dir,guest_dir)
                        slog=case_dir/"server.log"
                        server=start(own,["sudo","-n","ip","netns","exec",f.SERVER,"env","LD_LIBRARY_PATH="+str(linux),
                            str(linux/"wbd-v4-server"),"--raw-interface","wan0","--local-ip",OUTER6 if family==6 else f.SERVER4,
                            "--local-port",str(53 if family==6 else PORT),"--tun-name",SERVER_TUN,"--tun-ipv4","10.66.0.1/24","--lease-pool","10.66.0.128/25",
                            "--route-key-hex-file",str(lease_dir/"route-key.hex"),"--users-file",str(lease_dir/"users.json"),
                            "--tls-cert",str(lease_dir/"cert.pem"),"--tls-key",str(lease_dir/"key.pem"),
                            "--server-name",TLS_NAME,"--mode","shared"],slog)
                        ready(server,slog,"V4_PUBLIC_MIXED_MULTI_SERVER_READY")
                        # Seed a real, different response from the only advertised IPv6 resolver first.
                        probe(net,"global",zone.selected_nonce,ADVERTISED)
                        row["cached_v6_before"]=True
                        probe(exclude,"global",zone.selected_nonce,ADVERTISED,pkg=EXCLUDED_PACKAGE)
                        wire_before=len(wire.read_text())
                        advert_before=len(advert.read_text())
                        with ExitStack() as startup:
                            if idx==0: startup.enter_context(platform_port53(guest_dir,case_dir))
                            log=startup.enter_context(client(case_dir,guest_dir,net,zone,case,44181+idx,case_dir/"client.log"))
                            if idx!=0: startup.enter_context(platform_port53(guest_dir,case_dir))
                            row["independent_platform_port53"]="before_tunnel" if idx==0 else "after_tunnel"
                            row["actual_outer_ipv6"]=family==6 and "V4_PUBLIC_ANDROID_COLD_IPV6" in log
                            row["cache_flush_flag"]="V4_PUBLIC_ANDROID_SYSTEM_DNS_CACHE_FLUSHED" in log
                            assert row["cache_flush_flag"],"stock Android system resolver did not acknowledge all active caches"
                            probe(net,"global",zone.selected_nonce,PHYSICAL if case=="physical" else TUNNEL,explicit=True)
                            probe(net,"cn",zone.selected_nonce,TUNNEL if case=="tunnel" else PHYSICAL,explicit=case=="cn")
                            probe(exclude,"global",zone.excluded_nonce,PHYSICAL if case=="physical" else TUNNEL,pkg=EXCLUDED_PACKAGE)
                            row["android_cache_and_other_app"]=True
                            probe(net,"global",zone.selected_nonce,PHYSICAL if case=="physical" else TUNNEL,business=True)
                            row["ordinary_ipv4_business"]=True
                            assert zone.selected_nonce not in wire.read_text()[wire_before:]
                            assert zone.excluded_nonce not in wire.read_text()[wire_before:]
                            assert zone.selected_nonce not in advert.read_text()[advert_before:]
                            assert zone.excluded_nonce not in advert.read_text()[advert_before:]
                            row["no_ipv6_DNS_wire"]=True
                            seen={(r["case"],role,r["transport"]) for role,r in zone.authority_rows() if r["qtype"]=="A"}
                            global_role="physical" if case=="physical" else "tunnel"
                            cn_role="tunnel" if case=="tunnel" else "physical"
                            assert ("GLOBAL",global_role,"UDP") in seen and ("GLOBAL",global_role,"TCP") in seen and ("CN",cn_role,"UDP") in seen
                            assert all(kind not in ("CN","GLOBAL") or role==(global_role if kind=="GLOBAL" else cn_role) for kind,role,_ in seen)
                            row["correct_ipv4_upstream_split_and_tcp"]=True
                        probe(net,"global",zone.selected_nonce,ADVERTISED)
                        row["restored_live_ipv6_resolver_after_stop"]=True
                        if family==6:
                            assert row["actual_outer_ipv6"],"outer IPv6 source receipt missing"
        receipt.update(status="PASS",stage="COMPLETE")
    except Exception as e:
        receipt["failure"]=type(e).__name__
        print("H3095_SYSTEM_DNS_FAIL",receipt.get("stage"),str(e)[:2400])
    finally:
        Path(RECORD).write_text(json.dumps(receipt,indent=2)+"\n")
    print("H3095_SYSTEM_DNS_ANDROID16",receipt["status"],receipt.get("stage"))
    return int(receipt["status"]!="PASS")


if __name__=="__main__":
    raise SystemExit(main())
