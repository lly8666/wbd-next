"""Real Android kernel ingress and authenticated WBD TUN via a private test wire.
No physical WLAN, USB gadget or vendor offload HAL is emulated by this fixture.
"""
from contextlib import contextmanager, ExitStack
import hashlib
import json
import os
from pathlib import Path
import re
import select
import threading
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

ROUTER="h3096-client-router"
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
def downstream_guest(guest,work):
    # Two true host namespaces run ordinary sockets behind the lab adapter.
    # This adapter is a separate, fixture-only TUN; the WBD native TUN and
    # authenticated server continue to be the exact signed product.
    down,hostdev="wbdqa196","wbdqa197"
    def stop(q):
        if q.poll() is None:
            q.terminate()
            try:q.wait(6)
            except subprocess.TimeoutExpired:q.kill();q.wait(4)
    def hello(q,label):
        assert select.select([q.stdout],[],[],8)[0],f"no private {label} test wire"
        assert q.stdout.read(7)==b"WBDTUN\n",f"bad private {label} wire readiness"
    def pump(source,dest):
        try:
            while data:=os.read(source.fileno(),65536):
                view=memoryview(data)
                while view:
                    sent=os.write(dest.fileno(),view)
                    view=view[sent:]
        except OSError:
            pass
    with ExitStack() as live:
        f.host("ip","netns","add",ROUTER)
        live.callback(f.host,"ip","netns","del",ROUTER)
        log=live.enter_context((work/"testwire.log").open("wb"))
        host_port=subprocess.Popen(["sudo","-n","ip","netns","exec",ROUTER,os.environ["RUNNER_TEMP"]+"/h3096-linux-wire",hostdev],
                                    stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=log)
        live.callback(stop,host_port)
        guest_port=subprocess.Popen(["adb","-s",f.SERIAL,"shell","-T","exec "+guest+"/testwire "+down],
                                     stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=log)
        live.callback(stop,guest_port)
        hello(host_port,"Linux");hello(guest_port,"Android")
        if f.call(["adb","-s",f.SERIAL,"shell","ip","link","show",down],check=False).returncode:
            raise AssertionError(("fixture Android port vanished before the wire attached",guest_port.poll(),(work/"testwire.log").read_text()[-1000:]))
        f.ns(ROUTER,"ip","link","set","lo","up")
        f.ns(ROUTER,"ip","link","set",hostdev,"up")
        f.ns(ROUTER,"ip","addr","add","192.168.49.254/24","dev",hostdev)
        f.ns(ROUTER,"ip","-6","addr","add",V6+"fe/64","dev",hostdev,"nodad")
        f.ns(ROUTER,"ip","-4","route","add","default","dev",hostdev)
        f.ns(ROUTER,"ip","-6","route","add","default","dev",hostdev)
        f.ns(ROUTER,"sysctl","-qw","net.ipv4.ip_forward=1")
        f.ns(ROUTER,"sysctl","-qw","net.ipv6.conf.all.forwarding=1")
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
        for a,b in ((host_port,guest_port),(guest_port,host_port)):
            threading.Thread(target=pump,args=(a.stdout,b.stdin),daemon=True).start()
        yield down,index,live


def add_client(live,i,require_v6=True):
    ns=CLIENTS[i]
    f.host("ip","netns","add",ns)
    live.callback(f.host,"ip","netns","del",ns)
    hostdev=f"h3096ct{i}"
    dev="client0"
    f.host("ip","link","add",hostdev,"netns",ROUTER,"type","veth","peer","name",dev,"netns",ns)
    live.callback(f.ns,ROUTER,"ip","link","del",hostdev)
    f.ns(ROUTER,"ip","link","set",hostdev,"up")
    f.ns(ns,"ip","link","set","lo","up")
    f.ns(ns,"ip","link","set",dev,"up")
    a4=f"192.168.49.{20+i}"
    g4=f"192.168.49.{252+i}"
    a6=V6+str(20+i)
    g6=V6+f"f{i}"
    for family,address,gateway,width in (("-4",a4,g4,"/32"),("-6",a6,g6,"/128")):
        marks=["nodad"] if family=="-6" else []
        f.ns(ROUTER,"ip",family,"addr","add",gateway+width,"dev",hostdev,*marks)
        f.ns(ROUTER,"ip",family,"route","add",address+width,"dev",hostdev)
        f.ns(ns,"ip",family,"addr","add",address+width,"dev",dev,*marks)
        f.ns(ns,"ip",family,"route","add",gateway+width,"dev",dev)
        f.ns(ns,"ip",family,"route","add","default","via",gateway,"dev",dev)
    hostmac=f.ns(ROUTER,"cat","/sys/class/net/"+hostdev+"/address").strip()
    clientmac=f.ns(ns,"cat","/sys/class/net/"+dev+"/address").strip()
    f.ns(ROUTER,"ip","-6","neigh","replace",a6,"lladdr",clientmac,"nud","permanent","dev",hostdev)
    f.ns(ns,"ip","-6","neigh","replace",g6,"lladdr",hostmac,"nud","permanent","dev",dev)
    assert ping(ns,APPD,required=None),("fixture test wire no IPv4 link",f.ns(ns,"ip","neigh","show"))
    local6=ping(ns,V6+"1",required=None)
    if require_v6:assert local6,("fixture test wire no local IPv6 link",f.ns(ns,"ip","-6","route","show"),f.ns(ROUTER,"ip","-6","route","show"))
    return ns,local6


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
            # Match the fixture's stock tether-like physical pair for v6.
            for inport,outport in ((down,up),(up,down)):
                row=("-i",inport,"-o",outport,"-m","comment","--comment","h3096-physical6","-j","ACCEPT")
                f.guest("ip6tables","-w","2","-I","FORWARD",*row)
                live.callback(f.guest,"ip6tables","-w","2","-D","FORWARD",*row)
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
            # An authoritative static neighbour for each disposable wire
            # endpoint keeps Wi-Fi NDP variance out of this data-path test.
            smac=f.ns(f.SERVER,"cat","/sys/class/net/wan0/address").strip()
            gmac=f.guest("cat","/sys/class/net/"+up+"/address")
            f.guest("ip","-6","neigh","replace",OUTER6,"lladdr",smac,"nud","permanent","dev",up)
            live.callback(f.guest,"ip","-6","neigh","del",OUTER6,"dev",up)
            f.ns(f.SERVER,"ip","-6","neigh","replace",f.CLIENT6,"lladdr",gmac,"nud","permanent","dev","wan0")
            live.callback(f.ns,f.SERVER,"ip","-6","neigh","del",f.CLIENT6,"dev","wan0")
        yield


def snap(path,uid,down,index,enable,version,hardware=-1,kind=0,publish_scope=True,full_cone=False):
    present=f"{down} {index} {PFX} {kind}\n" if enable and publish_scope else ""
    header=f"v1 {uid}" if version==1 else f"v2 {uid} {int(enable)}"
    if version>=3: header=f"v3 {uid} {int(enable)} {hardware}"
    if version>=13: header=f"v4 {uid} {int(enable)} {hardware} {int(enable and full_cone)}"
    data=header+"\n"+present
    cmd=f"umask 077; printf %s {shlex.quote(data)} > {path}.tmp && chown {uid}:{uid} {path}.tmp && chmod 600 {path}.tmp && mv {path}.tmp {path}"
    f.guest("sh","-c",cmd)

def install_typed_roster_probe(guest,legacy=False):
    # The AVD offers real guest networking but no Wi-Fi AP chipset or USB gadget.
    # Replace only the membership/config lines of the ROOT observer for this test.
    # The real AOSP HAL event, real kernel wake, IP rules and native data are not faked.
    observation=('"$#" -eq 5 ] && [ "$1:$2:$3:$4:$5" = "-t:2:connectivity:tethering:--short"'
                 if legacy else '"$#" -eq 4 ] && [ "$1:$2:$3:$4" = "-t:2:tethering:--short"')
    script=("#!/system/bin/sh\n"
            f'if [ {observation} ]; then\n'
            '  /system/bin/cat '+guest+'/tether-test-report || exit 1\n'
            '  /system/bin/dumpsys "$@" | /system/bin/grep -E "^ +(Offload (HALs not started|HALs started|disabled)|Upstream wanted: (true|false)|Current upstream interface[(]s[)]: null)$" || :\n'
            '  exit 0\n'
            'fi\n'
            'exec /system/bin/dumpsys "$@"\n')
    f.guest("sh","-c",f"umask 077; printf %s {shlex.quote(script)} > {guest}/dumpsys; chmod 700 {guest}/dumpsys")


def typed_roster(guest,down,type_name,active):
    key={"Wi-Fi":"tetherableWifiRegexs","USB RNDIS":"tetherableUsbRegexs","USB NCM":"tetherableNcmRegexs"}[type_name]
    state="TetheredState" if active else "LocalHotspotState"
    report=f"Tethering:\n Configuration:\n  {key}: [{down}]\n Tether state:\n  {down} - {state} - lastError = 0\n Hardware offload:\n"
    file=guest+"/tether-test-report"
    f.guest("sh","-c",f"umask 077; printf %s {shlex.quote(report)} > {file}.new && mv {file}.new {file}")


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


@contextmanager
def dns_phase_ab(down, lease):
    # Header-only counters on self-owned DNS/TUN traffic of the CI fixture.
    # No rule changes verdict, mark, or production route.
    tests=[
        ("guest", "raw", "PREROUTING", "client_query", "-i", down, "-d", "192.0.2.53/32", "--dport"),
        ("guest", "mangle", "INPUT", "client_local", "-i", down, "-d", "192.0.2.53/32", "--dport"),
        ("guest", "raw", "OUTPUT", "root_any", "-d", "198.19.79.53/32", "--dport"),
        ("guest", "mangle", "POSTROUTING", "root_tun", "-o", TUN, "-d", "198.19.79.53/32", "--dport"),
        ("server", "raw", "PREROUTING", "server_tun", "-i", SERVER_TUN, "-d", "198.19.79.53/32", "--dport"),
        ("server", "mangle", "FORWARD", "server_return", "-i", "m0mdnss0", "-s", "198.19.79.53/32", "--sport"),
        ("guest", "raw", "PREROUTING", "root_return_raw", "-i", TUN, "-s", "198.19.79.53/32", "--sport"),
        ("guest", "mangle", "PREROUTING", "root_return_pre", "-i", TUN, "-s", "198.19.79.53/32", "--sport"),
        ("guest", "mangle", "PREROUTING", "root_return_lease", "-i", TUN, "-s", "198.19.79.53/32", "-d", lease+"/32", "--sport"),
        ("guest", "mangle", "PREROUTING", "root_return_bit", "-i", TUN, "-s", "198.19.79.53/32", "-m", "mark", "--mark", "0x4000000/0x4000000", "--sport"),
        ("guest", "mangle", "FORWARD", "root_return_forward", "-i", TUN, "-s", "198.19.79.53/32", "--sport"),
        ("guest", "mangle", "INPUT", "root_return_input", "-i", TUN, "-s", "198.19.79.53/32", "--sport"),
        ("guest", "mangle", "OUTPUT", "client_reply", "-s", "192.0.2.53/32", "-d", PFX, "--sport"),
    ]
    def runner(k, *a):
        return f.guest("iptables","-w","2",*a) if k=="guest" else f.ns(f.SERVER,"iptables","-w","2",*a)
    groups=set()
    with ExitStack() as live:
        for k,t,c,label,*tail in tests:
            selectors,port=tail[:-1],tail[-1]
            groups.add((k,t,c))
            for proto in ("udp","tcp"):
                marker="h3104-ab-"+label+"-"+proto
                row=(*selectors,"-p",proto,"-m",proto,port,"53","-m","comment","--comment",marker)
                runner(k,"-t",t,"-I",c,"1",*row)
                live.callback(runner,k,"-t",t,"-D",c,*row)
        def read():
            counts={}
            for kind,tab,chain in sorted(groups):
                dump=runner(kind,"-t",tab,"-vxnL",chain)
                for line in dump.splitlines():
                    marker=re.search(r"\bh3104-ab-([a-z_]+-(?:udp|tcp))\b",line)
                    if not marker:continue
                    cells=line.split()
                    assert cells[0].isdecimal(),line
                    counts[marker[1]]=int(cells[0])
            assert len(counts)==len(tests)*2,counts
            return counts
        yield read


def first_dns_ab(ns,zone,counters,label="global"):
    assert label in ("global","cn","stream-global","stream-cn")
    prior=counters()
    def rpf():
        try:
            rows=[x.split()[1:] for x in f.guest("cat","/proc/net/netstat").splitlines() if x.startswith("TcpExt:")]
            data=dict(zip(*rows)) if len(rows)==2 else {}
            return int(data.get("IPReversePathFilter","0"))
        except (OSError, ValueError, AssertionError, subprocess.SubprocessError):
            return 0
    rpf_before=rpf()
    found={}
    for transport in ("udp","tcp"):
        options=["+tcp"] if transport=="tcp" else []
        try:
            out=f.ns(ns,"dig","-4","@192.0.2.53","+time=5","+tries=1","+noall","+comments","+answer",
                     *options,f"{label}.{zone.excluded_nonce}.m0.test.","A",timeout=8)
        except BaseException as e:
            out=str(e)[:250]
        status=re.search(r"\bstatus:\s+([A-Z]+)",out)
        found[transport]={"status":status[1] if status else "NO_RESPONSE",
                          "answer_matches":OK_DNS in out}
    counts=counters()
    return {"client":found,"path":{k:v-prior[k] for k,v in counts.items()},
            "authority":[[role,row["transport"],row["outcome"]] for role,row in zone.authority_rows()
                         if row["fixture_nonce"]==zone.excluded_nonce and row["qtype"]=="A"],
            "kernel_rpf_drop_delta":rpf()-rpf_before}


def dns(ns,zone,reachable_v6=True,budget=3):
    # Explicit plain DNS on both downstream families, independent of the
    # caller's system resolver, Private DNS or browser DNS cache. Request
    # A and AAAA from the same selected WBD settings in both transports.
    families=[("-4","192.0.2.53")]
    if reachable_v6: families.append(("-6",f.SERVER6))
    for af,ipaddr in families:
        for tcp in ([],["+tcp"]):
            selectors=[("global","192.0.2.41" if zone.policy=="physical" else OK_DNS)]
            if zone.policy=="cn":selectors.append(("cn","192.0.2.41"))
            for kind,want in selectors:
                stem=f"{kind}.{zone.selected_nonce}.m0.test."
                opts=[af,"@"+ipaddr,f"+time={budget}","+tries=1","+short",*tcp]
                a=f.ns(ns,"dig",*opts,stem,"A",timeout=12).strip()
                assert a==want,(ipaddr,tcp,kind,a)
                print("H3096_DNS_A",af,"TCP" if tcp else "UDP",kind,a)
                aaa=f.ns(ns,"dig",*opts,stem,"AAAA",timeout=12).strip()
                assert not aaa,(ipaddr,tcp,kind,aaa)
    return "UDP_TCP_OVER_4_6_A_ONLY_PASS" if reachable_v6 else "UDP_TCP_OVER_4_A_ONLY_PASS_V6_FIXTURE_UNAVAILABLE"


@contextmanager
def owner(work,guest,net,zone,path,port,exclusions,system,outer6,fixed6=None,test_roster=False,packet_probe=False):
    mode="system" if system else "apps"
    wants_fec=system if fixed6 is None else fixed6
    args=["env","LD_LIBRARY_PATH="+guest,guest+"/wbd-v4-client",
          "--raw-interface",net["network_ifname"],"--local-port",str(port),
          "--peer-ip",OUTER6 if outer6 else f.SERVER4,"--peer-port",str(53 if outer6 else PORT),
          "--outer-mtu","1350","--tun-name",TUN,"--auto-ip","--username","bench","--password-file",guest+"/password",
          "--route-key-hex-file",guest+"/route-key.hex","--installation-id-file",guest+"/install-"+mode,
          "--tls-verify-server","--tls-ca-pem",guest+"/cert.pem","--server-name",TLS_NAME,
          "--android-network-handle",net["network_handle"],"--android-route-all-apps","--android-route-exclude-appids",exclusions,
          "--android-system-dns-managed","--android-tether-snapshot",path,
          "--outer-repair","off","--mode","fec-fixed" if wants_fec else "normal",*zone.flags(guest)]
    if wants_fec: args+=["--fec-profile","6"]
    if system: args+=["--android-root-system-tun"]
    if not outer6: args+=["--local-ip",f.CLIENT4]
    if packet_probe: args.insert(1,"WBD_ANDROID_TETHER_PACKET_WITNESS=1")
    filename=work/"client.log"
    pidfile=guest+"/pid"
    enable_fixture_path=('export PATH='+shlex.quote(guest)+':"$PATH"; ') if test_roster else ""
    with filename.open("w") as out:
        proc=subprocess.Popen(["adb","-s",f.SERIAL,"shell",enable_fixture_path+f"echo $$ > {pidfile}; exec "+shlex.join(args)],
                              stdout=out,stderr=subprocess.STDOUT)
        try:
            ready(proc,filename,"V4_ORIGINAL_GO_CLIENT_NATIVE_READY",seconds=50)
            if outer6: assert "V4_PUBLIC_ANDROID_COLD_IPV6" in filename.read_text()
            assert ("V4_PUBLIC_ANDROID_SYSTEM_TUN_READY" in filename.read_text())==system
            yield filename
        except BaseException:
            print("H3096_OWNER_TAIL",*[l[:350] for l in filename.read_text(errors="replace").splitlines()[-33:]],sep="\n")
            for s in ("ip -4 rule show","ip -6 rule show","ip -6 route show table main",
                      "ip6tables -t mangle -w 2 -vxnL PREROUTING","ip6tables -w 2 -vxnL FORWARD",
                      "iptables -w 2 -vxnL FORWARD","iptables -w 2 -t nat -vxnL POSTROUTING"):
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


def h3107_owned_cone(ns,work):
    # Both peers are on this isolated Linux WBD peer's authenticated TUN.
    # The second source has not been contacted. This tests the second NAT
    # without requiring the first NAT's Internet policy.
    first,other="10.66.0.1","10.66.0.11"
    port=43127
    f.ns(f.SERVER,"ip","addr","add",other+"/32","dev",SERVER_TUN)
    with ExitStack() as clean:
        clean.callback(f.ns,f.SERVER,"ip","addr","del",other+"/32","dev",SERVER_TUN)
        server=start(clean,["sudo","-n","ip","netns","exec",f.SERVER,sys.executable,"-u","-c",f"""
import socket
a=socket.socket(socket.AF_INET,socket.SOCK_DGRAM);a.bind(('{first}',{port}));a.settimeout(6)
b=socket.socket(socket.AF_INET,socket.SOCK_DGRAM);b.bind(('{other}',{port}))
print('H3107_CONE_PEERS_READY')
data,addr=a.recvfrom(256)
assert data==b'h3107-outbound' and addr[0].startswith('10.66.0.')
a.sendto(b'known',addr)
b.sendto(b'new',addr)
"""],work/"h3107-cone-peer.log")
        ready(server,work/"h3107-cone-peer.log","H3107_CONE_PEERS_READY")
        r=f.ns(ns,sys.executable,"-c",f"""
import socket
u=socket.socket(socket.AF_INET,socket.SOCK_DGRAM);u.settimeout(5)
u.sendto(b'h3107-outbound',('{first}',{port}))
seen={{}}
for _ in range(2):
 data,addr=u.recvfrom(256)
 seen[data]=addr[0]
assert seen=={{b'known':'{first}',b'new':'{other}'}},seen
print('H3107_CONE_ANDROID_DIFFERENT_REMOTE_PASS')
""",timeout=9)
        assert "H3107_CONE_ANDROID_DIFFERENT_REMOTE_PASS" in r


def main():
    assert os.environ.get("GITHUB_ACTIONS")=="true" and os.environ.get("RUNNER_ENVIRONMENT")=="github-hosted"
    assert os.environ.get("GITHUB_REF")=="refs/heads/experiment/m0-win-android-integration-h3085"
    src=os.environ["PRODUCT"]; version=int(os.environ["WIRE_VERSION"])
    assert re.fullmatch(r"[0-9a-f]{40}",src)
    assert version in range(1,16)
    if version==15:
        assert os.environ.get("WBD_H3112_TX_TURN")=="1" and src==os.environ["WBD_H3112_BUILD_SOURCE"]
        assert os.environ["GITHUB_WORKFLOW"]=="H3112 first-send lifetime native release and verification"
    sdk_api=int(os.environ.get("H3108_ANDROID_API","36"))
    assert sdk_api==36 or version==14 and sdk_api in range(28,36)
    build=3112 if version==15 else 3094+version
    field_policy=version>=8 and os.environ.get("H3103_FIELD_POLICY")=="1"
    dns_off_control=field_policy and os.environ.get("H3103_DNS_OFF_CONTROL")=="1"
    dns_scope_ab=field_policy and version>=9 and os.environ.get("H3103_DNS_SCOPE_AB")=="1"
    dns_phase_compare=field_policy and os.environ.get("H3104_DNS_PHASE_COMPARE")=="1"
    field_dns_policy=os.environ.get("H3105_DNS_POLICY","tunnel") if version>=11 and field_policy else "tunnel"
    assert field_dns_policy in ("tunnel","physical","cn")
    pkg={8:"org.wbdnext.rootclient.h3102sharetrace",9:"org.wbdnext.rootclient.h3103sharefix",
         10:"org.wbdnext.rootclient.h3104portfix",11:"org.wbdnext.rootclient.h3105dnsreturn",
         12:"org.wbdnext.rootclient.h3106performance",13:"org.wbdnext.rootclient.h3107sharecone",
         14:"org.wbdnext.rootclient.h3108compat",15:"org.wbdnext.rootclient.h3112tx"}.get(
        version,f"org.wbdnext.rootclient.h{build}tether")
    apk=Path(f"candidate/WBD-Root-0.{build}-amd64.apk").resolve()
    linux=Path("linux-peer").resolve()
    work=Path(tempfile.mkdtemp(prefix="wbd-owned-h3096-"))
    receipt=dict(product=src,stage="EXACT_SOURCE",status="FAIL",results={},physical_hardware=False,android_api=sdk_api)
    if dns_off_control: receipt["controlled_carrier"]="Normal Off; unchanged APK and marked DNS scope"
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
        dual=sdk_api<30 and os.environ.get("H3108_TARGETED")=="1"
        receipt["owned_link_model"]="two_isolated_taps" if dual else "classic_wifi_tap"
        with managed_wire(), f.owned_legacy_dual_tap(dual), own_advertised_dns(work,managed_fixture=True) as (dhcp,advert), \
             owned_wire_log(work,include_tcp=True) as wire, f.emulator(work,"wifi",True,api=sdk_api):
            assert f.build_identity(api=sdk_api)["ro.build.version.sdk"]==str(sdk_api)
            f.adb("install","-r",apk,timeout=65)
            f.guest("wm","dismiss-keyguard")
            if version>=13 and field_policy:
                receipt["stage"]="USER_SETTINGS_ENTRYPOINT"
                from m0_android_h3107_ui import ui
                receipt["ui"]=ui(pkg)
            hardware=-1
            if version>=3 and sdk_api>=36:
                receipt["stage"]="ANDROID_PLATFORM_EVENT_UNPRIVILEGED"
                f.adb("install","-r",Path(os.environ["RUNNER_TEMP"])/"h3097-tether-probe.apk",timeout=55)
                observer="org.wbdnext.roottetherprobe/org.wbdnext.rootclient.m0_android_h3097_tether_probe"
                obs=f.adb("shell","am","instrument","-w","-r",observer,timeout=16)
                print("H3097_ANDROID_PUBLIC_REGISTRATION",obs)
                hardware=int(re.search(r"(?m)^INSTRUMENTATION_RESULT: hardware_status=(\d+)$",obs)[1])
                assert hardware in (0,2) and "INSTRUMENTATION_CODE: -1" in obs
                receipt["framework_hardware_event"]=hardware
                receipt["stage"]="BOOT_AND_OWNED_LINK"
            with using_fixture_adbd() as enforce, ExitStack() as live:
                assert enforce=="Enforcing"
                if version>=14:
                    from m0_android_h3108_compat import stock_tether_status
                    receipt["stock_observer"]=stock_tether_status()
                    assert receipt["stock_observer"]["roster_schema"],receipt["stock_observer"]
                f.guest("settings","put","global","private_dns_mode","off")
                receipt["stage"]="OWNED_PHYSICAL_WIFI_DHCP"
                link=f.witness_links({},dhcp,require_ipv6=True,medium="wifi")
                a,b=work/"id-a",work/"id-b";a.mkdir();b.mkdir()
                net=android_network(work,a,link["guest_iface"],"wifi")
                excepted=android_network(work,b,link["guest_iface"],"wifi",EXCLUDED_PACKAGE)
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
                f.adb("push",Path(os.environ["RUNNER_TEMP"])/"h3096-android-wire",guest+"/testwire",timeout=35)
                f.guest("chmod","700",guest+"/testwire")
                if version>=4:install_typed_roster_probe(guest,legacy=sdk_api<30)
                sink=work/"sink.log"
                q=start(live,["sudo","-n","ip","netns","exec",f.ORIGIN,sys.executable,"-u",
                    str(BASE/"m0_android_root_fec_switch.py"),"--owned-sink"],sink)
                ready(q,sink,"OWNED_ORIGIN_READY")
                f.ns(f.SERVER,"ip","-6","addr","add",OUTER6+"/64","dev","wan0","nodad")
                with downstream_guest(guest,work) as (down,index,cleanup), physical_forward(down,link["guest_iface"],True):
                    receipt["stage"]="DOWNSTREAM_POSITIVE"
                    first,local6=add_client(cleanup,0,require_v6=version<3)
                    receipt["downstream_local_v6_positive"]=local6
                    assert ping(first,f.SERVER4)
                    baseline6=ping(first,OUTER6,required=None) if local6 else False
                    assert not ping(first,TARGET,required=False)
                    receipt["direct_v6_before"] = baseline6
                    # Case 1 hotspot already active; Case 2 an opt-in snapshot
                    # arriving after the carrier against the same native path.
                    scopes=(False,) if field_policy else ((True,) if version==1 else (True,False))
                    for n,system in enumerate(scopes):
                        case="apps_field" if field_policy else ("system" if system else "apps")
                        receipt["stage"]="CASE_"+case.upper()
                        result=receipt["results"].setdefault(case,{})
                        w=work/case;w.mkdir()
                        zone=ManagedZone(w,field_dns_policy if field_policy else "tunnel" if system else "cn")
                        result["dns_policy"]=zone.policy
                        outer6=system or version<3
                        if version>=4:
                            type_name="Wi-Fi" if system or field_policy else "USB RNDIS" if sdk_api<31 else "USB NCM"
                            initial_live=version>=7 and system
                            typed_roster(guest,down,type_name,initial_live)
                            snap(snapfile,uid,down,index,True,version,hardware,publish_scope=False)
                            initial_state=f.guest("sha256sum",snapfile).split()[0]
                        else:
                            snap(snapfile,uid,down,index,system,version,hardware)
                        with zone.authorities(), carrier_reset(6 if outer6 else 4), ExitStack() as conn:
                            zone.prepare(w,guest)
                            # A dual-homed lab peer also owns the inner test
                            # address, so an IPv4 physical fallback would
                            # otherwise be a false positive while WBD holds
                            # takeover. Scope this only to the isolated lab
                            # server's underlay interface, not the native TUN.
                            deny_direct=("INPUT","-i","wan0","-d",TARGET+"/32","-m","comment","--comment","h3097-distinct-tunnel","-j","DROP")
                            f.ns(f.SERVER,"iptables","-w","2","-I",*deny_direct)
                            conn.callback(f.ns,f.SERVER,"iptables","-w","2","-D",*deny_direct)
                            deny_origin=("FORWARD","-i","wan0","-s",f.CLIENT4+"/32","-d",f.ORIGIN4+"/32","-m","comment","--comment","h3097-distinct-origin","-j","DROP")
                            f.ns(f.SERVER,"iptables","-w","2","-I",*deny_origin)
                            conn.callback(f.ns,f.SERVER,"iptables","-w","2","-D",*deny_origin)
                            server=start(conn,["sudo","-n","ip","netns","exec",f.SERVER,"env","LD_LIBRARY_PATH="+str(linux),
                                str(linux/"wbd-v4-server"),"--raw-interface","wan0","--local-ip",OUTER6 if outer6 else f.SERVER4,
                                "--local-port",str(53 if outer6 else PORT),"--tun-name",SERVER_TUN,"--tun-ipv4",TARGET+"/24",
                                "--lease-pool","10.66.0.128/25","--route-key-hex-file",str(secrets/"route-key.hex"),
                                "--users-file",str(secrets/"users.json"),"--tls-cert",str(secrets/"cert.pem"),
                                "--tls-key",str(secrets/"key.pem"),"--server-name",TLS_NAME,"--mode","shared"],w/"server.log")
                            ready(server,w/"server.log","V4_PUBLIC_MIXED_MULTI_SERVER_READY")
                            if version>=8:
                                endpoint_source="""import socket,threading
a=('10.66.0.1',31802)
q=b'WBD-H3102-private-probe'
u=socket.socket(socket.AF_INET,socket.SOCK_DGRAM);u.bind(a)
c=socket.socket(socket.AF_INET,socket.SOCK_STREAM)
c.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1);c.bind(a);c.listen(3)
def receive():
 while True:
  d,p=u.recvfrom(256)
  if d==q:u.sendto(q,p)
threading.Thread(target=receive,daemon=True).start()
print('H3102_PRIVATE_PROBE_READY',flush=True)
while True:
 f,p=c.accept()
 with f:
  f.settimeout(5)
  d=b''
  while len(d)<len(q):
   k=f.recv(len(q)-len(d))
   if not k:break
   d+=k
  print('H3102_PRIVATE_PROBE_TCP_REQUEST',len(d),flush=True)
  if d==q:f.sendall(q)
"""
                                qs=start(conn,["sudo","-n","ip","netns","exec",f.SERVER,sys.executable,"-u",
                                               "-c",endpoint_source],w/"h3102-probe.log")
                                try:
                                    ready(qs,w/"h3102-probe.log","H3102_PRIVATE_PROBE_READY")
                                except BaseException:
                                    print((w/"h3102-probe.log").read_text(errors="replace")[-1500:])
                                    raise
                            compatibility_case=version>=5 and not system
                            if compatibility_case:
                                # Do not change unrelated Android policy: model an OEM
                                # terminal that only drops the test downstream/TUN pair.
                                chain="h3099_oem_tether"
                                f.guest("iptables","-w","2","-N",chain)
                                conn.callback(f.guest,"iptables","-w","2","-X",chain)
                                for inport,outport in ((down,TUN),(TUN,down)):
                                    row=("-i",inport,"-o",outport,"-j","DROP")
                                    f.guest("iptables","-w","2","-A",chain,*row)
                                    conn.callback(f.guest,"iptables","-w","2","-D",chain,*row)
                                f.guest("iptables","-w","2","-I","FORWARD","1","-j",chain)
                                conn.callback(f.guest,"iptables","-w","2","-D","FORWARD","-j",chain)
                            with owner(w,guest,net,zone,snapfile,44915+n,excluded,system,outer6,
                                       fixed6=False if dns_off_control else
                                              ((version>=6 or not compatibility_case) if version>=3 else None),
                                       test_roster=version>=4,packet_probe=version>=6) as log:
                                path_for=lambda: f.guest("ip","-4","route","get",TARGET,"from","192.168.49.20","iif",down)
                                if version>=7 and system:
                                    receipt["stage"]="ANDROID_ALREADY_ACTIVE_PREPARATION"
                                    scope_ready(log)
                                    current=log.read_text()
                                    assert "V4_PUBLIC_ANDROID_TETHER_PLATFORM_PREPARED" in current
                                    assert current.index("V4_PUBLIC_ANDROID_TETHER_PLATFORM_PREPARED")<current.index("V4_PUBLIC_ANDROID_GO_ENTRY role=client")
                                    assert "V4_PUBLIC_ANDROID_TETHER_PLATFORM_NETD_READY" in current
                                    assert "V4_PUBLIC_ANDROID_TETHER_PLATFORM_CHAIN_READY" in current
                                    assert "20504:" in f.guest("ip","-4","rule","show")
                                    assert f.guest("sha256sum",snapfile).split()[0]==initial_state
                                    result.update(pre_takeover_stock_ipv4=True,already_active_before_go_entry=True,
                                                  named_netd_forwarding=True,root_discovery_type=type_name,
                                                  app_snapshot_unchanged=True)
                                elif version>=4:
                                    receipt["stage"]="DIRECT_THEN_AUTOMATIC_"+case.upper()
                                    f.wait_for(lambda:"V4_PUBLIC_ANDROID_TETHER_AUTO_WAITING" in log.read_text(),
                                               12,"no unverified sharing baseline")
                                    assert "V4_PUBLIC_ANDROID_TETHER_AUTO_ROOT_DISCOVERED" not in log.read_text()
                                    assert "lookup 19851" not in f.guest("ip","-4","rule","show")
                                    assert "dev "+net["network_ifname"] in path_for()
                                    assert ping(first,f.SERVER4)
                                    assert not ping(first,TARGET,required=False)
                                    typed_roster(guest,down,type_name,True)
                                    # Actual RTM_NEWLINK multicast without changing link state or the App snapshot.
                                    f.guest("ip","link","set","dev",down,"alias","h3098-interface-ready")
                                    f.wait_for(lambda:"V4_PUBLIC_ANDROID_TETHER_AUTO_ROOT_DISCOVERED" in log.read_text(),
                                               14,"no root typed discovery on real topology wake")
                                    assert f.guest("sha256sum",snapfile).split()[0]==initial_state
                                    result.update(pre_takeover_stock_ipv4=True,root_discovery_type=type_name,
                                                  app_snapshot_unchanged=True,trigger="kernel_RTM_NEWLINK")
                                elif not system:
                                    assert ping(first,f.SERVER4)
                                    if version==3:
                                        receipt["stage"]="HAL_ACTIVE_VETO_APPS"
                                        # Exercise the worker with a controlled active event.
                                        # Stock AVD has no hardware accelerator to force on.
                                        snap(snapfile,uid,down,index,True,version,1,kind=9)
                                        f.wait_for(lambda:"V4_PUBLIC_ANDROID_TETHER_AUTO_HARDWARE_ACTIVE" in log.read_text()
                                                   or "V4_PUBLIC_ANDROID_TETHER_AUTO_HARDWARE_RESTART_WAIT" in log.read_text(),
                                                   12,"active HAL was not reported as pending")
                                        assert "lookup 19851" not in f.guest("ip","-4","rule","show")
                                        actual=f.guest("ip","-4","route","get",TARGET,"from","192.168.49.20","iif",down)
                                        assert "dev "+net["network_ifname"] in actual and "dev "+TUN not in actual,actual
                                        assert not ping(first,TARGET,required=False)
                                        result["active_mock_signal_routes_withheld"]=True
                                        snap(snapfile,uid,down,index,True,version,2,kind=9)
                                    else:
                                        snap(snapfile,uid,down,index,True,version,hardware)
                                receipt["stage"]="OFFLOAD_PAUSE_"+case.upper()
                                scope_ready(log)
                                if version>=7 and compatibility_case:
                                    receipt["stage"]="AUTOMATIC_AND_MANUAL_PLATFORM_CHAINS"
                                    before=log.read_text()
                                    assert "V4_PUBLIC_ANDROID_TETHER_PLATFORM_CHAIN_READY" in before
                                    assert "V4_PUBLIC_ANDROID_TETHER_PLATFORM_NETD_READY" in before
                                    assert "wbd_share_fw1" in f.guest("iptables","-w","2","-S","FORWARD")
                                    assert ping(first,TARGET)
                                    result["automatic_scoped_chain_before_earlier_terminal"]=True
                                    result["named_netd_forwarding"]=True
                                    snap(snapfile,uid,down,index,True,version,hardware,kind=9)
                                    f.wait_for(lambda:"V4_PUBLIC_ANDROID_TETHER_LEGACY_PRIORITY_APPLIED" in log.read_text()[len(before):],
                                               15,"manual rooted platform profile not published")
                                    assert "9534:" in f.guest("ip","-4","rule","show")
                                    result["actual_legacy_priority_same_carrier"]=True
                                elif compatibility_case:
                                    receipt["stage"]="ACTUAL_OLD_COMPATIBILITY_PRECEDENCE"
                                    assert "dev "+TUN in path_for()
                                    assert not ping(first,TARGET,required=False)
                                    result["auto_ready_but_earlier_vendor_chain_blocked"]=True
                                    # This is an explicit per-interface selection, not a
                                    # new global behavior. The outer carrier stays put.
                                    snap(snapfile,uid,down,index,True,version,hardware,kind=9)
                                    f.wait_for(lambda:"V4_PUBLIC_ANDROID_TETHER_LEGACY_PRIORITY_APPLIED" in log.read_text(),14,
                                               "did not apply the real old IPv4 rule priority")
                                    cutoff=log.read_text()
                                    assert "V4_PUBLIC_ANDROID_TETHER_V4_FWD_NONE" in cutoff
                                    if version==6:
                                        # mangle FORWARD sees the ICMP even though the
                                        # later OEM-like filter chain still blocks it.
                                        for marker in ("SELECTED_SEEN","RAW_SELECTED","FORWARD_TUN"):
                                            assert "V4_PUBLIC_ANDROID_TETHER_PATH_"+marker in cutoff
                                        result["actual_probe_before_late_filter_drop"]=True
                                    result["actual_legacy_priority_same_carrier"]=True
                                if dns_phase_compare:
                                    receipt["stage"]="DNS_PHASE_COMPARE_EARLY"
                                    lines=f.guest("ip","-4","-o","addr","show","dev",TUN)
                                    lease=re.search(r"\binet (10\.66\.0\.[0-9]+)/[0-9]+\b",lines)[1]
                                    path_counts=conn.enter_context(dns_phase_ab(down,lease))
                                    print("H3104_DNS_PHASE_CONTROL_DATA",ordinary(first))
                                    result["dns_ab_early"]=first_dns_ab(first,zone,path_counts)
                                    print("H3104_DNS_PHASE_EARLY",json.dumps(result["dns_ab_early"],sort_keys=True))
                                    if version>=10 and os.environ.get("H3104_DNS_RETURN_AB")=="1":
                                        # Temporary isolated diagnostic. Restrict it to the
                                        # self-owned authenticated TUN, authority and lease.
                                        receipt["stage"]="DNS_RETURN_ROUTE_AB"
                                        print("H3104_DNS_REVERSE_POLICY",{
                                            k:f.guest("cat","/proc/sys/net/ipv4/conf/"+k+"/rp_filter").strip()
                                            for k in ("all",TUN)})
                                        ip=("ip","-4","rule")
                                        prefixes=("from","198.19.79.53/32","to",lease+"/32","iif",TUN)
                                        variants=[("exact_marked_return",("fwmark","0x4000000/0x4000000"),"cn"),
                                                  ("exact_tun_return",(),"stream-global")]
                                        for variant,mark,label in variants:
                                            rule=("pref","8393",*prefixes,*mark,"lookup","19847")
                                            with ExitStack() as probe:
                                                f.guest(*ip,"add",*rule)
                                                probe.callback(f.guest,*ip,"del",*rule)
                                                value=first_dns_ab(first,zone,path_counts,label)
                                            result[variant]=value
                                            print("H3104_DNS_RETURN_ROUTE_AB",variant,json.dumps(value,sort_keys=True))
                                        if os.environ.get("H3104_DNS_REVERSE_AB")=="1":
                                            # Compare a correct reverse route, not disabled
                                            # validation. Root/lease and selected resolver only.
                                            rule=("pref","8388","from",lease+"/32","to","198.19.79.53/32",
                                                  "iif","lo","uidrange","0-0","lookup","19848")
                                            with ExitStack() as probe:
                                                f.guest(*ip,"add",*rule)
                                                probe.callback(f.guest,*ip,"del",*rule)
                                                value=first_dns_ab(first,zone,path_counts,"stream-cn")
                                            result["exact_local_reverse_route"]=value
                                            print("H3104_DNS_RETURN_ROUTE_AB","exact_local_reverse_route",json.dumps(value,sort_keys=True))
                                if version>=9:
                                    expect="SCOPED_DNS_READY" if version==9 else "DNS_PORT_QUALIFIED"
                                    f.wait_for(lambda:"V4_PUBLIC_ANDROID_TETHER_"+expect in log.read_text(),
                                               12,"owned downstream DNS policy not read back")
                                    for family in ("-4","-6"):
                                        rules=f.guest("ip",family,"rule","show")
                                        if version==9:
                                            assert "8393:" not in rules and "lookup 19861" in rules,rules
                                        else:
                                            assert rules.count("8393:")==2 and "lookup 19861" not in rules,rules
                                    mark_base=("PREROUTING","-i",down)
                                    mark_body=("-m","comment","--comment","h3103-owned-oem-mark-fixture","-j","MARK",
                                               "--set-xmark","0x4000000/0x4000000")
                                    if dns_scope_ab and not dns_phase_compare:
                                        receipt["stage"]="DIRECT_DNS_BEFORE_ANY_FIXTURE_MARK"
                                        print("H3103_CONTROL_DNS_BEFORE_FIXTURE",ordinary(first))
                                        result["before_fixture_dns"]=dns(first,zone,reachable_v6=False,budget=5)
                                        print("H3103_CONTROL_DNS_BEFORE_FIXTURE_PASS",result["before_fixture_dns"])
                                        # Real device logs prove this marker on non-DNS
                                        # ICMP, not on the DNS upstream itself.
                                        qualifiers=[("-p","icmp"),("-p","tcp","-m","tcp","!","--dport","53"),
                                                    ("-p","udp","-m","udp","!","--dport","53")]
                                    elif dns_phase_compare:
                                        qualifiers=[("-p","icmp"),("-p","tcp","-m","tcp","!","--dport","53"),
                                                    ("-p","udp","-m","udp","!","--dport","53")]
                                    else:
                                        qualifiers=[()]
                                    mark_fixtures=[mark_base+extra+mark_body for extra in qualifiers]
                                    for mark_fixture in mark_fixtures:
                                        f.guest("iptables","-w","2","-t","mangle","-I",*mark_fixture)
                                        conn.callback(f.guest,"iptables","-w","2","-t","mangle","-D",*mark_fixture)
                                    result["oem_mark_fixture_without_touching_other_ingress"]=True
                                dump=f.guest("dumpsys","-t","2",*("connectivity","tethering","--short") if sdk_api<30 else ("tethering","--short"))
                                result["owned_hal_report"]=next((l.strip() for l in dump.splitlines() if l.strip() in
                                   ("Offload HALs not started","Offload disabled","Offload HALs started")), "unknown")
                                assert result["owned_hal_report"] in ("Offload disabled","Offload HALs not started")
                                result["route_get"]=f.guest("ip","-4","route","get",TARGET,"from","192.168.49.20","iif",down)
                                assert "dev "+TUN in result["route_get"],result["route_get"]
                                receipt["stage"]="ICMP_AND_BUSINESS_"+case.upper()
                                result["ping_inner"]=ping(first,TARGET)
                                result["app_forwarding"]=ordinary(first)
                                if version>=13:
                                    receipt["stage"]="LIVE_CONE_TOGGLE_"+case.upper()
                                    offset=len(log.read_text())
                                    snap(snapfile,uid,down,index,True,version,hardware,publish_scope=False,full_cone=True)
                                    def cone_status():
                                        current=log.read_text()[offset:]
                                        if "V4_PUBLIC_ANDROID_TETHER_CONE_ACTIVE" in current:return "KERNEL_ACTIVE"
                                        if "V4_PUBLIC_ANDROID_TETHER_CONE_UNAVAILABLE" in current:return "KERNEL_UNAVAILABLE_ORDINARY_NAT"
                                    cone=f.wait_for(cone_status,18,"no owned Full Cone capability/readback")
                                    result["full_cone"]=cone
                                    evidence=[line for line in log.read_text()[offset:].splitlines()
                                        if "V4_PUBLIC_ANDROID_TETHER_CONE_" in line]
                                    print("H3107_ANDROID_CONE_EVIDENCE",*[x[:420] for x in evidence],sep="\n")
                                    if cone=="KERNEL_ACTIVE":
                                        result["cone_backend"]="iptables-kernel-nat" if any(
                                            "backend=iptables-kernel-nat" in x for x in evidence) else "nft-netlink"
                                        h3107_owned_cone(first,w)
                                    result["full_cone_new_peer"]=cone=="KERNEL_ACTIVE"
                                    assert ordinary(first)
                                    offset=len(log.read_text())
                                    snap(snapfile,uid,down,index,True,version,hardware,publish_scope=False)
                                    f.wait_for(lambda:"V4_PUBLIC_ANDROID_TETHER_CONE_OFF" in log.read_text()[offset:],20,"sharing cone did not withdraw")
                                    assert "wbd_afc_" not in f.guest("iptables","-w","2","-S","FORWARD")
                                    assert ordinary(first)
                                    result["cone_off_regular_data"]=True
                                if version>=8:
                                    witness_client="""import socket
a=('10.66.0.1',31802)
q=b'WBD-H3102-private-probe'
with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as u:
 u.settimeout(4);u.sendto(q,a);assert u.recvfrom(256)==(q,a)
with socket.create_connection(a,timeout=6) as c:
 d=b'';c.sendall(q)
 while len(d)<len(q):
  k=c.recv(len(q)-len(d))
  if not k:break
  d+=k
 assert d==q,('private probe TCP reply length',len(d))
print('H3102_PRIVATE_TCP_UDP_ROUNDTRIP_PASS')
"""
                                    try:
                                        s=f.ns(first,sys.executable,"-c",witness_client,timeout=14)
                                    except BaseException:
                                        print((w/"h3102-probe.log").read_text(errors="replace")[-1000:])
                                        raise
                                    assert "H3102_PRIVATE_TCP_UDP_ROUNDTRIP_PASS" in s
                                    result["exact_private_three_protocols"]=True
                                    # Some stock Android iproute front ends do not
                                    # support an L4 selector on an incoming query.
                                    # Probe that capability independently while the
                                    # observed route owner is still installed.
                                    marked_query=f.call(
                                        ["adb","-s",f.SERIAL,"shell","ip","-4","route","get",TARGET,
                                          "from","192.168.49.20","iif",down,"ipproto","icmp","mark",
                                         "0x4000000" if version>=9 else "0x0"],
                                        timeout=7,check=False)
                                    can_replay_mark=marked_query.returncode==0
                                    if can_replay_mark:
                                        assert "dev "+TUN in marked_query.stdout,marked_query.stdout
                                    result["marked_ipproto_query_supported"]=can_replay_mark
                                    print("H3102_STOCK_MARKED_ICMP_QUERY",marked_query.returncode,
                                          (marked_query.stdout+marked_query.stderr).strip()[:280])
                                declined6=not ping(first,OUTER6,required=False) if baseline6 else None
                                result["ipv6_block"]=declined6 if baseline6 else "NO_BASELINE"
                                if version>1:
                                    receipt["stage"]="DIRECT_DNS_"+case.upper()
                                    if version>=9 or field_policy:
                                        # Counter-only witness on the isolated lab's UDP DNS tuple.
                                        witness=("-i",down,"-d","192.0.2.53/32","-p","udp","-m","udp",
                                                 "--dport","53","-m","comment","--comment","h3103-lab-dns-udp")
                                        for tbl,chain in (("raw","PREROUTING"),("mangle","INPUT"),("mangle","FORWARD")):
                                            f.guest("iptables","-w","2","-t",tbl,"-I",chain,"1",*witness)
                                            conn.callback(f.guest,"iptables","-w","2","-t",tbl,"-D",chain,*witness)
                                        return_witness=("-s","192.0.2.53/32","-d",PFX,"-p","udp","-m","udp",
                                                        "--sport","53","-m","comment","--comment","h3103-lab-dns-udp-out")
                                        for tbl,chain in (("mangle","OUTPUT"),("filter","OUTPUT"),("mangle","POSTROUTING")):
                                            f.guest("iptables","-w","2","-t",tbl,"-I",chain,"1",*return_witness)
                                            conn.callback(f.guest,"iptables","-w","2","-t",tbl,"-D",chain,*return_witness)
                                        for chain,direction,endpoint,verb in (("OUTPUT","-o","-d","--dport"),
                                                                               ("INPUT","-i","-s","--sport")):
                                            rule=(direction,TUN,endpoint,"198.19.79.53/32",
                                                  "-p","udp","-m","udp",verb,"53","-m","comment",
                                                  "--comment","h3103-lab-dns-peer-path")
                                            f.guest("iptables","-w","2","-t","mangle","-I",chain,"1",*rule)
                                            conn.callback(f.guest,"iptables","-w","2","-t","mangle","-D",chain,*rule)
                                        for transport in ([],["+tcp"]):
                                            reply=f.ns(first,"dig","-4","@192.0.2.53","+time=4","+tries=1",
                                                "+noall","+comments",*transport,
                                                f"global.{zone.selected_nonce}.m0.test.","AAAA",timeout=7)
                                            assert "status: NOERROR" in reply and "ANSWER: 0," in reply,reply
                                        result["marked_local_aaaa_udp_tcp_without_upstream"]=True
                                        print("H3103_LAB_LOCAL_DNS_AAAA_UDP_TCP_PASS",case)
                                    if dns_phase_compare:
                                        path_before=counters_before_late=path_counts()
                                        print("H3104_DNS_PHASE_BEFORE_LATE",json.dumps(counters_before_late,sort_keys=True))
                                    try:
                                        result["dns"]=dns(first,zone,reachable_v6=local6,budget=5 if (version>=9 or field_policy) else 3)
                                    except BaseException as e:
                                        if version>=9 or field_policy:
                                            print("H3103_LAB_ORIGINAL_DNS_FAILURE",str(e)[:800])
                                            for tbl,chain in (("raw","PREROUTING"),("mangle","PREROUTING"),
                                                              ("mangle","INPUT"),("mangle","FORWARD"),("mangle","OUTPUT"),
                                                              ("filter","INPUT"),("filter","OUTPUT"),("mangle","POSTROUTING")):
                                                rules=f.guest("iptables","-w","2","-t",tbl,"-vxnL",chain)
                                                print("H3103_LAB_DNS_STAGE",tbl,chain,*[
                                                    x.strip() for x in rules.splitlines() if "h3103-lab-dns-" in x
                                                    or ("TPROXY" in x and "wbd-next-root-tether" in x)],sep=" | ")
                                            print("H3103_LAB_DNS_AUTHORITY_ROLES",[(role,row["case"],row["transport"],row["outcome"]) for role,row in zone.authority_rows()])
                                        raise
                                    finally:
                                        if dns_phase_compare:
                                            after=path_counts()
                                            late={"path":{k:v-path_before[k] for k,v in after.items()},
                                                  "authority":[[role,row["transport"],row["outcome"]]
                                                       for role,row in zone.authority_rows()
                                                       if row["fixture_nonce"]==zone.selected_nonce and row["qtype"]=="A"]}
                                            result["dns_ab_late"]=late
                                            print("H3104_DNS_PHASE_LATE",json.dumps(late,sort_keys=True))
                                    assert zone.selected_nonce not in advert.read_text()
                                    assert zone.selected_nonce not in wire.read_text()
                                    roles={(row["case"],role) for role,row in zone.authority_rows() if row["qtype"]=="A"
                                           and (not dns_phase_compare or row["fixture_nonce"]==zone.selected_nonce)}
                                    expected={("GLOBAL","physical" if zone.policy=="physical" else "tunnel")}
                                    if zone.policy=="cn":expected.add(("CN","physical"))
                                    assert roles==expected,roles
                                    result["dns_ipv4_upstream_roles"]=sorted(roles)
                                    if n==0: later,_=add_client(cleanup,1,require_v6=version<3)
                                    assert ping(later,TARGET)
                                    result["late_client"]=ordinary(later)
                                    if version>=4:
                                        receipt["stage"]="ROOT_ROSTER_WITHDRAW_"+case.upper()
                                        offset=len(log.read_text())
                                        typed_roster(guest,down,type_name,False)
                                        if compatibility_case:
                                            # The real Activity would stop publishing the
                                            # explicit scope after losing Android membership.
                                            snap(snapfile,uid,down,index,True,version,hardware,publish_scope=False)
                                        f.guest("ip","link","set","dev",down,"alias","h3098-interface-withdrawn")
                                        f.wait_for(lambda:"V4_PUBLIC_ANDROID_TETHER_AUTO_WAITING" in log.read_text()[offset:],
                                                   14,"typed withdrawal without restarting the carrier failed")
                                        if version>=5:
                                            evidence=log.read_text()[offset:]
                                            assert "V4_PUBLIC_ANDROID_TETHER_V4_FWD_BOTH" in evidence
                                            assert "V4_PUBLIC_ANDROID_TETHER_V4_SNAT_SEEN" in evidence
                                            result["ready_installed_and_packet_counters_positive"]=True
                                            if version>=7:
                                                assert "wbd_share_fw1" not in f.guest("iptables","-w","2","-S")
                                                assert "wbd_share_nat1" not in f.guest("iptables","-w","2","-t","nat","-S")
                                                result["platform_chains_removed"]=True
                                            if version>=6:
                                                for marker in ("SELECTED_SEEN","RAW_SELECTED","FORWARD_TUN","REAL_FIB_TUN"):
                                                    assert "V4_PUBLIC_ANDROID_TETHER_PATH_"+marker in evidence
                                                assert "V4_PUBLIC_ANDROID_TETHER_PATH_CLEANUP_UNAVAILABLE" not in evidence
                                                result["actual_packet_link_raw_forward_fib_proved"]=True
                                                for table, where in (("raw","PREROUTING"),("mangle","FORWARD")):
                                                    assert "wbd-tether-probe-" not in f.guest("iptables","-w","2","-t",table,"-S",where)
                                            if version>=8:
                                                for protocol in ("ICMP","TCP","UDP"):
                                                    for stage in ("RAW","RAW_END","PRE","PRE_END","FORWARD_TUN","FORWARD_TUN_ORIG"):
                                                        assert f"V4_PUBLIC_ANDROID_TETHER_STAGE_{protocol}_{stage}" in evidence
                                                if version>=9:
                                                    assert "V4_PUBLIC_ANDROID_TETHER_STAGE_ICMP_MARK_DNSBIT" in evidence
                                                    assert "V4_PUBLIC_ANDROID_TETHER_STAGE_ICMP_DNS_END" in evidence
                                                    assert "V4_PUBLIC_ANDROID_TETHER_STAGE_ICMP_INPUT" not in evidence
                                                    # Rule removal must not disturb the existing marking actor.
                                                    for mark_fixture in mark_fixtures:
                                                        f.guest("iptables","-w","2","-t","mangle","-C",*mark_fixture)
                                                    assert "lookup 19861" not in f.guest("ip","-4","rule","show")
                                                    result["real_vendor_bit_preserved_and_non_dns_still_forwarded"]=True
                                                    if version>=10:
                                                        assert f.guest("ip","-4","rule","show").count("8393:")==2
                                                else:
                                                    assert "V4_PUBLIC_ANDROID_TETHER_STAGE_ICMP_MARK_ZERO" in evidence
                                                # Real FORWARD/TUN evidence and the captured
                                                # mark are mandatory. The exact route replay
                                                # is required only on the independently
                                                # demonstrated iproute capability.
                                                suffix="TUN" if can_replay_mark else "UNAVAILABLE"
                                                assert "V4_PUBLIC_ANDROID_TETHER_STAGE_ICMP_MARK_FIB_"+suffix in evidence
                                                assert "V4_PUBLIC_ANDROID_TETHER_STAGE_COUNTERS_UNAVAILABLE" not in evidence
                                                assert "V4_PUBLIC_ANDROID_TETHER_STAGE_CLEANUP_UNAVAILABLE" not in evidence
                                                for table in ("raw","mangle"):
                                                    assert "wbd-tether-stage-" not in f.guest("iptables","-w","2","-t",table,"-S")
                                                result["real_probe_stage_receipts_and_exact_cleanup"]=True
                                        assert "dev "+net["network_ifname"] in path_for() and "dev "+TUN not in path_for()
                                        assert ping(first,f.SERVER4)
                                        assert not ping(first,TARGET,required=False)
                                        assert f.guest("sha256sum",snapfile).split()[0]==initial_state
                                        result["live_framework_withdrawal_restores_direct"]=True
                                    if not system:
                                        receipt["stage"]="LIVE_RELEASE"
                                        offset=len(log.read_text())
                                        snap(snapfile,uid,down,index,False,version,hardware)
                                        f.wait_for(lambda:"V4_PUBLIC_ANDROID_TETHER_AUTO_OFF" in log.read_text()[offset:],12,"live switch didn't release")
                                        assert ping(first,f.SERVER4)
                                        if baseline6:assert ping(first,OUTER6)
                                result["authenticated_outer_family"]="IPv6" if outer6 else "IPv4"
                            assert ping(first,f.SERVER4)
                            result["physical_after_stop"]=True
                            if version>=11:
                                for family in ("-4","-6"):
                                    dump=f.guest("ip",family,"rule","show")
                                    assert not re.search(r"(?m)^(838[4-9]|839[0-6]):",dump),dump
                                reply=f.ns(first,"dig","-4","@10.248.79.4","+time=5","+tries=1",
                                           "+short",f"global.{zone.excluded_nonce}.m0.test.","A",timeout=8).strip()
                                assert reply=="192.0.2.41",reply
                                result["actual_physical_dns_and_owned_rules_restored"]=True
                            result["direct_v6_after"]=ping(first,OUTER6,required=True if baseline6 else None) if local6 else "NO_FIXTURE_BASELINE"
        receipt.update(status="PASS",stage="COMPLETE")
    except Exception as e:
        receipt["error"]=str(e)[-3200:]
        print("H3096_TETHER_FAIL",receipt["stage"],receipt["error"])
        debug=work/"testwire.log"
        if debug.is_file():
            print("H3096_TESTWIRE",debug.read_text(errors="replace")[-800:])
    finally:
        Path(os.environ.get("TETHER_RECEIPT",STAMP)).write_text(json.dumps(receipt,indent=2)+"\n")
    return int(receipt["status"]!="PASS")


if __name__=="__main__":
    sys.exit(main())
