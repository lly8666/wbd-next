"""Real guest Ethernet ingress and authenticated WBD TUN, using a private host TAP.
No physical WLAN, USB gadget or vendor offload HAL is emulated by this fixture.
"""
from contextlib import contextmanager, ExitStack
import hashlib
import json
import os
from pathlib import Path
import re
import shlex
import sys
import tempfile
import zipfile
import time
import subprocess

import m0_android_root_fixture as f
from m0_android_dns_socket_owner import own_advertised_dns, owned_wire_log
from m0_android_root_business import android_network, PORT, SERVER_TUN, TRAFFIC_PKG
from m0_android_root_fec_switch import ready, start, TUN
from m0_android_root_managed_dns_check import EXCLUDED_PACKAGE, ManagedZone, managed_wire
from m0_android_h3095_tether_check import using_fixture_adbd, carrier_reset, OUTER6, TUNNEL
from m0_outer_listen_linux import NAME as TLS_NAME, keys

BRIDGE="h3096downbr"
APPD="192.168.49.1"
PFX="192.168.49.0/24"
BASE=Path(__file__).resolve().parent
STAMP="h3096-android-tether.json"
TARGET="10.66.0.1"
V6="fd42:9630::"
OK_DNS="192.0.2.42"
# First child before takeover; second is a newly connected client.
CLIENTS=("h3096-first","h3096-later")


@contextmanager
def downstream_guest(up):
    # The secondary QEMU TAP is not wired through when using classic Wi-Fi.
    # This tagged VLAN instead traverses the already proven wired TAP.
    down, tagged, vid = "wbdqa196", "h3096tag", "196"
    with ExitStack() as live:
        f.host("ip","link","add",BRIDGE,"type","bridge")
        live.callback(f.host,"ip","link","del",BRIDGE)
        f.host("ip","link","set",BRIDGE,"up")
        f.host("ip","link","add","link",f.TAP,"name",tagged,"type","vlan","id",vid)
        live.callback(f.host,"ip","link","del",tagged)
        f.host("ip","link","set",tagged,"master",BRIDGE,"up")
        f.guest("ip","link","add","link",up,"name",down,"type","vlan","id",vid)
        live.callback(f.guest,"ip","link","del",down)
        f.guest("ip","link","set",down,"up")
        index=int(f.guest("cat","/sys/class/net/"+down+"/ifindex"))
        f.guest("ip","-4","addr","add",APPD+"/24","dev",down)
        f.guest("ip","-6","addr","add",V6+"1/64","dev",down,"nodad")
        prior=f.guest("cat","/proc/sys/net/ipv4/ip_forward")
        if prior!="1":
            f.guest("ndc","ipfwd","enable","wbd_h3096_fixture")
            if f.guest("cat","/proc/sys/net/ipv4/ip_forward")=="1":
                live.callback(f.guest,"ndc","ipfwd","disable","wbd_h3096_fixture")
            else:
                f.guest("sysctl","-w","net.ipv4.ip_forward=1")
                live.callback(f.guest,"sysctl","-w","net.ipv4.ip_forward="+prior)
        assert f.guest("cat","/proc/sys/net/ipv4/ip_forward")=="1"
        yield down,index,live


def add_client(live,i):
    ns=CLIENTS[i]
    f.host("ip","netns","add",ns)
    live.callback(f.host,"ip","netns","del",ns)
    hostdev=f"h3096ct{i}"
    dev="client0"
    f.host("ip","link","add",hostdev,"type","veth","peer","name",dev,"netns",ns)
    live.callback(f.host,"ip","link","del",hostdev)
    f.host("ip","link","set",hostdev,"master",BRIDGE,"up")
    f.ns(ns,"ip","link","set","lo","up")
    f.ns(ns,"ip","link","set",dev,"up")
    f.ns(ns,"ip","addr","add",f"192.168.49.{20+i}/24","dev",dev)
    f.ns(ns,"ip","-6","addr","add",V6+str(20+i)+"/64","dev",dev,"nodad")
    f.ns(ns,"ip","-4","route","add","default","via",APPD)
    f.ns(ns,"ip","-6","route","add","default","via",V6+"1")
    if not ping(ns,APPD,required=None):
        raise AssertionError(("owned tagged VLAN no IPv4 link",f.ns(ns,"ip","neigh","show"),f.guest("ip","-d","link","show","wbdqa196")))
    return ns


@contextmanager
def physical_forward(down,up,outer6):
    # Reproduce the normal tether-only Android stock data path: an ingress
    # rule pointing to the physical netId table and exact MASQUERADE pair.
    # Android framework does not enumerate this lab Ethernet link as a real AP.
    rules=f.guest("ip","-4","rule","show")
    table=next((re.search(r"\blookup (\S+)",line)[1] for line in rules.splitlines()
                if "lookup "+up in line and not re.search(r"lookup "+up+r"_",line)),None)
    if not table:
        rows=f.guest("ip","-4","route","show","table","all")
        table=next((m[1] for row in rows.splitlines() if row.startswith("default ") and f" dev {up} " in row+" " and (m:=re.search(r"\btable (\S+)",row))),None)
    assert table,("no physical routing table",rules[-2500:])
    with ExitStack() as live:
        ip=("ip","-4","rule")
        a=("pref","21027","iif",down,"lookup",table)
        f.guest(*ip,"add",*a)
        live.callback(f.guest,*ip,"del",*a)
        # The fixture VLAN is not registered by stock Tethering. Emulate
        # the downstream subnet's usual netd local-network output routes.
        for family,prefix in (("-4",PFX),("-6",V6+"/64")):
            for prev,indir in (("21028",up),("20008","lo")):
                tuple_=("pref",prev,"to",prefix,"iif",indir,"lookup","main")
                f.guest("ip",family,"rule","add",*tuple_)
                live.callback(f.guest,"ip",family,"rule","del",*tuple_)
        for args in (
            ("iptables","filter","FORWARD","-i",down,"-o",up,"-s",PFX,"-m","comment","--comment","h3096-physical","-j","ACCEPT"),
            ("iptables","filter","FORWARD","-i",up,"-o",down,"-d",PFX,"-m","comment","--comment","h3096-physical","-j","ACCEPT"),
            ("iptables","nat","POSTROUTING","-s",PFX,"-o",up,"-m","comment","--comment","h3096-physical","-j","MASQUERADE"),
        ):
            tool,t,ch,*fields=args
            f.guest(tool,"-w","2","-t",t,"-I",ch,*fields)
            live.callback(f.guest,tool,"-w","2","-t",t,"-D",ch,*fields)
        # Physical v6 after Stop is a real positive control, not merely a
        # FIB inspection. Direct DNS traffic remains within the owned lab.
        if outer6:
            old=f.guest("cat","/proc/sys/net/ipv6/conf/all/forwarding")
            if old!="1":
                f.guest("sysctl","-w","net.ipv6.conf.all.forwarding=1")
                live.callback(f.guest,"sysctl","-w","net.ipv6.conf.all.forwarding="+old)
            f.guest("ip","-6","route","add",OUTER6+"/128","dev",up,"table","main")
            live.callback(f.guest,"ip","-6","route","del",OUTER6+"/128","dev",up,"table","main")
            f.guest("ip","-6","rule","add","pref","21027","iif",down,"lookup","main")
            live.callback(f.guest,"ip","-6","rule","del","pref","21027","iif",down,"lookup","main")
            f.ns(f.SERVER,"ip","-6","route","add",V6+"/64","via",f.CLIENT6,"dev","wan0")
            live.callback(f.ns,f.SERVER,"ip","-6","route","del",V6+"/64","via",f.CLIENT6,"dev","wan0")
        yield


def snap(path,uid,down,index,enable,version):
    present=f"{down} {index} {PFX} 0\n" if enable else ""
    header=f"v1 {uid}" if version==1 else f"v2 {uid} {int(enable)}"
    data=header+"\n"+present
    cmd=f"umask 077; printf %s {shlex.quote(data)} > {path}.tmp && chown {uid}:{uid} {path}.tmp && chmod 600 {path}.tmp && mv {path}.tmp {path}"
    f.guest("sh","-c",cmd)


def ping(ns,target,required=True):
    status=f.call(["sudo","-n","ip","netns","exec",ns,"ping","-6" if ":" in target else "-4",
                   "-c","2","-W","2",target],timeout=7,check=False)
    print("H3096_ICMP",ns,target,status.returncode,(status.stdout+status.stderr).strip().splitlines()[-2:])
    if required is not None: assert (status.returncode==0)==required,(target,status.stdout,status.stderr)
    return status.returncode==0


def ordinary(ns):
    script="""import socket
a=('198.19.79.2',45923)
with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as u:
 u.settimeout(4)
 for n in (47,1200):
  d=(b' H3096'*(n//6+1))[:n]
  u.sendto(d,a)
  got,p=u.recvfrom(16384)
  assert got==d and p==a
with socket.create_connection(('198.19.79.2',45924),timeout=7) as c:
 d=(b' root-tether' * 700)[:6553]
 c.sendall(d)
 c.shutdown(socket.SHUT_WR)
 got=b''
 while True:
  b=c.recv(8192)
  if not b:break
  got+=b
 assert got==d
print('UDP47_1200_TCP6553_EOF_PASS')
"""
    return f.ns(ns,sys.executable,"-c",script,timeout=18).strip()


def dns(ns,zone):
    # dig uses the unmodified client Ethernet route. Both original family
    # tuples are intentional; only the resolver's IPv4 upstream sees them.
    for af,ipaddr in (("-4","192.0.2.53"),("-6","fd42:b0d:79::53")):
        for tcp in ([],["+tcp"]):
            stem=f"global.{zone.selected_nonce}.m0.test."
            opts=[af,"@"+ipaddr,"+time=3","+tries=1","+short",*tcp]
            a=f.ns(ns,"dig",*opts,stem,"A",timeout=12).strip()
            assert a==OK_DNS,(ipaddr,tcp,a)
            aaa=f.ns(ns,"dig",*opts,stem,"AAAA",timeout=12).strip()
            assert not aaa,(ipaddr,tcp,aaa)
    return "UDP_TCP_OVER_4_6_A_ONLY_PASS"


@contextmanager
def owner(work,guest,net,zone,path,port,exclusions,system,outer6):
    mode="system" if system else "apps"
    args=["env","LD_LIBRARY_PATH="+guest,guest+"/wbd-v4-client",
          "--raw-interface",net["network_ifname"],"--local-port",str(port),
          "--peer-ip",OUTER6 if outer6 else f.SERVER4,"--peer-port",str(53 if outer6 else PORT),
          "--outer-mtu","1350","--tun-name",TUN,"--auto-ip","--username","bench","--password-file",guest+"/password",
          "--route-key-hex-file",guest+"/route-key.hex","--installation-id-file",guest+"/install-"+mode,
          "--tls-verify-server","--tls-ca-pem",guest+"/cert.pem","--server-name",TLS_NAME,
          "--android-network-handle",net["network_handle"],"--android-route-all-apps","--android-route-exclude-appids",exclusions,
          "--android-system-dns-managed","--android-tether-snapshot",path,
          "--outer-repair","off","--mode","fec-fixed" if system else "normal",*zone.flags(guest)]
    if system: args+=["--fec-profile","6"]
    if system: args+=["--android-root-system-tun"]
    if not outer6: args+=["--local-ip",f.CLIENT4]
    filename=work/"client.log"
    pidfile=guest+"/pid"
    with filename.open("w") as out:
        proc=subprocess.Popen(["adb","-s",f.SERIAL,"shell",f"echo $$ > {pidfile}; exec "+shlex.join(args)],
                              stdout=out,stderr=subprocess.STDOUT)
        try:
            ready(proc,filename,"V4_ORIGINAL_GO_CLIENT_NATIVE_READY",seconds=50)
            if outer6: assert "V4_PUBLIC_ANDROID_COLD_IPV6" in filename.read_text()
            assert ("V4_PUBLIC_ANDROID_SYSTEM_TUN_READY" in filename.read_text())==system
            yield filename
        except BaseException:
            print("H3096_OWNER_TAIL",*[l[:350] for l in filename.read_text(errors="replace").splitlines()[-33:]],sep="\n")
            for s in ("ip -4 rule show","ip -6 rule show","iptables -w 2 -vxnL FORWARD","iptables -w 2 -t nat -vxnL POSTROUTING"):
                print("H3096_OWNED_ANDROID_STATE",s,f.guest("sh","-c",s)[-3000:])
            raise
        finally:
            if proc.poll() is None:
                known=f.guest("cat",pidfile)
                assert known.isdecimal()
                f.guest("kill","-TERM",known)
                proc.wait(timeout=28)
        assert proc.returncode==0


def scope_ready(log):
    f.wait_for(lambda:"V4_PUBLIC_ANDROID_TETHER_AUTO_READY" in log.read_text(),12,"no live sharing readback")


def main():
    assert os.environ.get("GITHUB_ACTIONS")=="true" and os.environ.get("RUNNER_ENVIRONMENT")=="github-hosted"
    assert os.environ.get("GITHUB_REF")=="refs/heads/experiment/m0-win-android-integration-h3085"
    src=os.environ["PRODUCT"]; version=int(os.environ["WIRE_VERSION"])
    assert re.fullmatch(r"[0-9a-f]{40}",src)
    pkg=f"org.wbdnext.rootclient.h{3095 if version==1 else 3096}tether"
    apk=Path(f"candidate/WBD-Root-0.{3095 if version==1 else 3096}-amd64.apk").resolve()
    linux=Path("linux-peer").resolve()
    work=Path(tempfile.mkdtemp(prefix="wbd-owned-h3096-"))
    receipt=dict(product=src,stage="EXACT_SOURCE",status="FAIL",results={},physical_hardware=False)
    try:
        manifest=json.loads(Path("candidate/source.json").read_text())
        assert manifest["source_sha"]==src and manifest["go_arch"]=="amd64"
        with zipfile.ZipFile(apk) as zipf:
            assert zipf.read("assets/native-amd64/SOURCE").decode().strip()==src
            for name,entry in (("wbd-v4-client","wbd-v4-client-amd64"),("libwbd_engine.so","libwbd_engine-amd64.so")):
                data=zipf.read("assets/native-amd64/"+entry)
                assert hashlib.sha256(data).hexdigest()==manifest["sha256"][name]
                (work/name).write_bytes(data)
        secrets=work/"lab-keys";secrets.mkdir(mode=0o700);keys(secrets)
        receipt["stage"]="BOOT_AND_OWNED_LINK"
        with managed_wire(), own_advertised_dns(work,managed_fixture=True) as (dhcp,advert), \
             owned_wire_log(work,include_tcp=True) as wire, f.emulator(work,"ethernet",api=36):
            assert f.build_identity(api=36)["ro.build.version.sdk"]=="36"
            f.adb("install","-r",apk,timeout=65)
            f.guest("wm","dismiss-keyguard")
            with using_fixture_adbd() as enforce, ExitStack() as live:
                assert enforce=="Enforcing"
                f.guest("svc","wifi","disable")
                f.guest("settings","put","global","private_dns_mode","off")
                link=f.witness_links({},dhcp,require_ipv6=True,medium="ethernet")
                a,b=work/"id-a",work/"id-b";a.mkdir();b.mkdir()
                net=android_network(work,a,link["guest_iface"],"ethernet")
                excepted=android_network(work,b,link["guest_iface"],"ethernet",EXCLUDED_PACKAGE)
                uid=f.guest("stat","-c","%u","/data/user/0/"+pkg)
                excluded=",".join(map(str,sorted({int(uid),int(excepted["uid"])})))
                assert uid.isdecimal() and len(excluded.split(","))==2
                app_dir="/data/user/0/"+pkg+"/files"
                f.guest("mkdir","-p",app_dir);f.guest("chown",uid+":"+uid,app_dir)
                snapfile=app_dir+"/wbd-tether-"+"76"*16+".state"
                guest="/data/local/tmp/h3096-owned"
                f.guest("mkdir","-m","700",guest);live.callback(f.guest,"rm","-rf",guest)
                for name in ("wbd-v4-client","libwbd_engine.so","route-key.hex","cert.pem","password"):
                    f.adb("push",work/name if (work/name).exists() else secrets/name,guest+"/"+name,timeout=40)
                    f.guest("chmod","700" if name=="wbd-v4-client" else "600",guest+"/"+name)
                sink=work/"sink.log"
                q=start(live,["sudo","-n","ip","netns","exec",f.ORIGIN,sys.executable,"-u",
                    str(BASE/"m0_android_root_fec_switch.py"),"--owned-sink"],sink)
                ready(q,sink,"OWNED_ORIGIN_READY")
                f.ns(f.SERVER,"ip","-6","addr","add",OUTER6+"/64","dev","wan0","nodad")
                with downstream_guest(link["guest_iface"]) as (down,index,cleanup), physical_forward(down,link["guest_iface"],True):
                    receipt["stage"]="DOWNSTREAM_POSITIVE"
                    first=add_client(cleanup,0)
                    assert ping(first,f.SERVER4)
                    assert ping(first,OUTER6)
                    assert not ping(first,TARGET,required=False)
                    # Case 1 hotspot already active; Case 2 an opt-in snapshot
                    # arriving after the carrier against the same native path.
                    for n,system in enumerate((True,) if version==1 else (True,False)):
                        case="system" if system else "apps"
                        receipt["stage"]="CASE_"+case.upper()
                        result=receipt["results"].setdefault(case,{})
                        w=work/case;w.mkdir()
                        zone=ManagedZone(w,"tunnel")
                        snap(snapfile,uid,down,index,system,version)
                        with zone.authorities(), carrier_reset(6), ExitStack() as conn:
                            zone.prepare(w,guest)
                            server=start(conn,["sudo","-n","ip","netns","exec",f.SERVER,"env","LD_LIBRARY_PATH="+str(linux),
                                str(linux/"wbd-v4-server"),"--raw-interface","wan0","--local-ip",OUTER6,
                                "--local-port","53","--tun-name",SERVER_TUN,"--tun-ipv4",TARGET+"/24",
                                "--lease-pool","10.66.0.128/25","--route-key-hex-file",str(secrets/"route-key.hex"),
                                "--users-file",str(secrets/"users.json"),"--tls-cert",str(secrets/"cert.pem"),
                                "--tls-key",str(secrets/"key.pem"),"--server-name",TLS_NAME,"--mode","shared"],w/"server.log")
                            ready(server,w/"server.log","V4_PUBLIC_MIXED_MULTI_SERVER_READY")
                            with owner(w,guest,net,zone,snapfile,44915+n,excluded,system,True) as log:
                                if not system:
                                    assert ping(first,f.SERVER4)
                                    snap(snapfile,uid,down,index,True,version)
                                receipt["stage"]="OFFLOAD_PAUSE_"+case.upper()
                                scope_ready(log)
                                dump=f.guest("dumpsys","-t","2","tethering","--short")
                                result["owned_hal_report"]=next((l.strip() for l in dump.splitlines() if l.strip() in
                                   ("Offload HALs not started","Offload disabled","Offload HALs started")), "unknown")
                                assert result["owned_hal_report"] in ("Offload disabled","Offload HALs not started")
                                result["route_get"]=f.guest("ip","-4","route","get",TARGET,"from","192.168.49.20","iif",down)
                                assert "dev "+TUN in result["route_get"],result["route_get"]
                                receipt["stage"]="ICMP_AND_BUSINESS_"+case.upper()
                                result["ping_inner"]=ping(first,TARGET)
                                result["app_forwarding"]=ordinary(first)
                                result["ipv6_block"]=not ping(first,OUTER6,required=False)
                                if version>1:
                                    receipt["stage"]="DIRECT_DNS_"+case.upper()
                                    result["dns"]=dns(first,zone)
                                    if system: later=add_client(cleanup,1)
                                    assert ping(later,TARGET)
                                    result["late_client"]=ordinary(later)
                                    if not system:
                                        receipt["stage"]="LIVE_RELEASE"
                                        snap(snapfile,uid,down,index,False,version)
                                        f.wait_for(lambda:"V4_PUBLIC_ANDROID_TETHER_AUTO_OFF" in log.read_text(),10,"live switch didn't release")
                                        assert ping(first,f.SERVER4) and ping(first,OUTER6)
                                result["authenticated_outer_v6"]=True
                            assert ping(first,f.SERVER4) and ping(first,OUTER6)
                            result["physical_after_stop"]=True
        receipt.update(status="PASS",stage="COMPLETE")
    except Exception as e:
        receipt["error"]=str(e)[-3200:]
        print("H3096_TETHER_FAIL",receipt["stage"],receipt["error"])
    finally:
        Path(STAMP).write_text(json.dumps(receipt,indent=2)+"\n")
    return int(receipt["status"]!="PASS")


if __name__=="__main__":
    sys.exit(main())
