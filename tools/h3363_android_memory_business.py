"""Real same-source Android-root CLI + native Linux TLS/RAW/TUN application test."""
from contextlib import ExitStack, contextmanager
import hashlib
from ipaddress import ip_address, ip_network
import json
import os
from pathlib import Path
import re
import secrets
import shlex
import signal
import socket
import subprocess
import sys
import tempfile
import time
import time
import threading
import zipfile

from m0_android_root_fixture import CLIENT4, CLIENT6, ORIGIN, ORIGIN4, SERVER, SERVER4, SERVER6
from m0_android_root_fixture import SERIAL, adb, call, guest, ns, run, wait_for, h3261_scope
from m0_outer_listen_linux import NAME as TLS_NAME, keys

LEASES="10.66.0.128/25"
TUN,SERVER_TUN="wbdc0","wbds0"
PORT,UDP,TCP=443,45911,45912
TRAFFIC_PKG="org.wbdnext.roottraffic"
TRAFFIC_CLASS=TRAFFIC_PKG+"/.m0_android_root_traffic"
HERE=Path(__file__).resolve().parent
TEST_MANIFEST=f"""<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="{TRAFFIC_PKG}">
<uses-sdk android:minSdkVersion="26" android:targetSdkVersion="35"/>
<uses-permission android:name="android.permission.INTERNET"/>
<uses-permission android:name="android.permission.ACCESS_NETWORK_STATE"/>
<application android:label="Owned Android traffic test" android:allowBackup="false">
    <activity android:name="org.wbdnext.roottraffic.m0_android_root_traffic$Foreground" android:exported="false"/>
</application>
<instrumentation android:name=".m0_android_root_traffic" android:targetPackage="{TRAFFIC_PKG}"/>
</manifest>
"""
PROFILES={
    "normal4":(4,"normal","off"),
    "normal-fixed4":(4,"fec-fixed","fixed6"),
    "normal-auto4":(4,"fec-auto","auto"),
    "game2-off4":(4,"game2","off"),
    "game2-fixed4":(4,"game2","fixed6"),
    "game4-off4":(4,"game4","off"),
    "game4-fixed4":(4,"game4","fixed6"),
    "normal6":(6,"normal","off"),
    "normal6-default":(6,"normal","off"),
    "normal-fixed6":(6,"fec-fixed","fixed6"),
    "game2-6":(6,"game2","fixed6"),
}
# Normal4 already passed the exact-product entry gate; run the remaining
# seven arms in four independent x86 hosted jobs (two short arms per pair).
MATRIX_GROUPS={
    "normal-fec":("normal-fixed4","normal-auto4"),
    "game2":("game2-off4","game2-fixed4"),
    "game4":("game4-off4","game4-fixed4"),
    "ipv6-qos":("normal6",),
}


def sha(data):
    return hashlib.sha256(data).hexdigest()


def data(length,salt):
    return bytes((i*17+i//251+salt)&255 for i in range(length))


def build_traffic_apk(tmp,package=TRAFFIC_PKG):
    sdk=Path(os.environ["ANDROID_HOME"])
    bt=sdk/"build-tools/35.0.0"
    android=sdk/"platforms/android-35/android.jar"
    man,classes,dex=(tmp/n for n in ("AndroidManifest.xml","classes","dex"))
    assert package in (TRAFFIC_PKG,TRAFFIC_PKG+".b")
    manifest=TEST_MANIFEST.replace('android:name=".m0_android_root_traffic"',
                                   'android:name="org.wbdnext.roottraffic.m0_android_root_traffic"')
    if package!=TRAFFIC_PKG:
        manifest=manifest.replace(f'package="{TRAFFIC_PKG}"',f'package="{package}"')
        manifest=manifest.replace(f'android:targetPackage="{TRAFFIC_PKG}"',
                                  f'android:targetPackage="{package}"')
    man.write_text(manifest)
    classes.mkdir()
    dex.mkdir()
    run("javac","--release","8","-cp",android,"-d",classes,
        HERE/"m0_android_root_traffic.java",HERE/"H3246Mixed.java",HERE/"m0_android_root_dns_audit.java",
        HERE/"m0_android_root_owned_https.java", HERE/"m0_android_root_dns_v6.java",
        HERE/"m0_android_root_ipv6_privacy.java")
    run(bt/"d8","--min-api","26","--lib",android,"--output",dex,*classes.rglob("*.class"))
    z,aligned,signed=(tmp/n for n in ("raw.apk","aligned.apk","root-traffic.apk"))
    run(bt/"aapt2","link","-I",android,"--manifest",man,"-o",z)
    with zipfile.ZipFile(z,"a",compression=zipfile.ZIP_DEFLATED) as apk:
        apk.write(dex/"classes.dex","classes.dex")
    run(bt/"zipalign","-f","4",z,aligned)
    key=tmp/"fixture-keystore.jks"
    run("keytool","-genkeypair","-alias","fixture","-keystore",key,"-storetype","JKS",
        "-storepass","android","-keypass","android","-dname","CN=Owned Android CI traffic",
        "-keyalg","RSA","-keysize","2048","-validity","2","-noprompt")
    run(bt/"apksigner","sign","--ks",key,"--ks-key-alias","fixture","--ks-pass","pass:android",
        "--key-pass","pass:android","--out",signed,aligned)
    run(bt/"apksigner","verify",signed)
    return signed


def origin_endpoint(salt,mtu,direct=False,alias=False):
    # Only fixture-private addresses; direct control uses the server's owned
    # WLAN-side listener, not the separate through-tunnel business namespace.
    address,expected_peer=(("10.248.79.4" if alias else SERVER4),CLIENT4) if direct else (ORIGIN4,SERVER4)
    udp_port,tcp_port=(UDP+2,TCP+2) if direct else (UDP,TCP)
    with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as udp, socket.socket() as tcp:
        udp.bind((address,udp_port))
        udp.settimeout(22)
        tcp.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)
        tcp.bind((address,tcp_port))
        tcp.listen(1)
        tcp.settimeout(20)
        print("ANDROID_OWNED_ORIGIN_BOUND",flush=True)
        up,down,peers=bytearray(),bytearray(),[]
        for seq,size in enumerate((47,512,987,mtu)):
            payload,peer=udp.recvfrom(2048)
            assert peer[0]==expected_peer and payload==data(size,salt+seq),(peer,len(payload))
            reply=data(size,salt+32+seq)
            assert udp.sendto(reply,peer)==size
            up.extend(payload)
            down.extend(reply)
            peers.append(peer)
        sock,peer=tcp.accept()
        with sock:
            assert peer[0]==expected_peer,peer
            sock.settimeout(12)
            received=bytearray()
            while chunk:=sock.recv(32768):
                received.extend(chunk)
                assert len(received)<=65573,len(received)
            assert received==data(65573,salt+64)
            reply=data(131101,salt+96)
            sock.sendall(reply)
            sock.shutdown(socket.SHUT_WR)
        print(json.dumps({"udp_up":sha(up),"udp_down":sha(down),"udp_datagrams":"4","udp_peer":peers,
                          "udp_bytes_each":len(up),"tcp_up":sha(received),"tcp_down":sha(reply),
                          "tcp_eof":"true","tcp_bytes":[len(received),len(reply)],"tcp_peer":peer}),flush=True)


def instrumentation_fields(output):
    return dict(re.findall(r"(?m)^INSTRUMENTATION_RESULT: ([a-z][a-z0-9_]*)=([^\r\n]+)\r?$",output))


def android_network(out,tmp,guest_iface,medium,package=TRAFFIC_PKG):
    apk=build_traffic_apk(tmp,package)
    traffic_class=package+"/org.wbdnext.roottraffic.m0_android_root_traffic"
    adb("install","-r",apk,timeout=70)
    txt=guest("cmd","package","list","packages","-U",package)
    known=re.fullmatch(r"package:"+re.escape(package)+r" uid:(\d+)",txt)
    assert known and int(known[1])>=10000,txt
    transport={"ethernet":"ETHERNET","wifi":"WIFI"}[medium]
    trace=adb("shell","am","instrument","-w","-r","-e","phase","network",
              "-e","iface",guest_iface,"-e","ipv4",CLIENT4,"-e","transport",transport,traffic_class,timeout=27)
    (out/"android-physical-network.log").write_text(trace)
    found=instrumentation_fields(trace)
    assert "INSTRUMENTATION_CODE: -1" in trace and found.get("result")=="PASS",trace
    assert found["uid"]==known[1] and found["network_ifname"]==guest_iface and found["network_ipv4"]==CLIENT4,found
    assert found["network_transport"]==transport and int(found["network_handle"])>0,found
    assert all(found.get(k) in ("true","false") for k in
               ("network_cap_internet","network_cap_validated","network_is_active")),found
    return found


def app_exchange(out,lease,mtu,net,*,direct=False,foreground=False,alias=False,traffic_class=TRAFFIC_CLASS):
    # Only the production Android UID router provisioned this app route.
    # Do not insert a fixture route or force a Network on the app sockets.
    uid=net["uid"]
    salt=secrets.randbelow(192)
    namespace,action=(SERVER,"wifi-direct-alias" if alias else "wifi-control") if direct else (ORIGIN,"business")
    origin_log=out/"origin.log"
    with origin_log.open("w") as f:
        peer=subprocess.Popen(["sudo","-n","ip","netns","exec",namespace,
            sys.executable,"-u",str(Path(__file__).resolve()),action,str(salt),str(mtu)],
            stdout=f,stderr=subprocess.STDOUT)
        try:
            wait_for(lambda:"ANDROID_OWNED_ORIGIN_BOUND" in origin_log.read_text(),8,"owned origin did not bind")
            instrument=adb("shell","am","instrument","-w","-r",
                "-e","phase",action,"-e","lease",lease,"-e","salt",str(salt),
                "-e","foreground","true" if foreground else "false","-e","udp_mtu",str(mtu),traffic_class,timeout=55)
            (out/"android-ordinary-app.log").write_text(instrument)
            # A rejected application call is the first failure, not the later
            # observer timeout. Preserve its source/errno before the cleanup.
            observed=instrumentation_fields(instrument)
            assert "INSTRUMENTATION_CODE: -1" in instrument and observed.get("result")=="PASS",instrument
            assert observed["uid"]==uid and observed["traffic_phase"]==action
            assert observed["app_foreground_requested"]==str(foreground).lower(),observed
            if foreground:
                assert observed["app_importance"]=="100" and observed["app_window_focused"]=="true",observed
                assert observed["app_window_focused_after"]=="true",observed
            assert observed["socket_path"]=="default-unbound" and observed["udp_source"]==observed["tcp_source"]==lease,observed
            assert peer.wait(timeout=12)==0,origin_log.read_text()[-2500:]
        finally:
            if peer.poll() is None:
                peer.terminate()
                try:
                    peer.wait(7)
                except subprocess.TimeoutExpired:
                    peer.kill()
                    peer.wait(5)
    origin=json.loads(origin_log.read_text().splitlines()[-1])
    for field in ("udp_up","udp_down","udp_datagrams","tcp_up","tcp_down","tcp_eof"):
        assert observed[field]==origin[field],(field,observed,origin)
    return {"ordinary_android_uid":int(uid),"android":observed,"origin":origin}


def route_snapshot(out,phase,uid,table=None):
    # Read-only: these are kernel lookup/counter observations, not a
    # replacement for the normal UID socket or a fixture-installed rule.
    commands={
        "ipv4_rules":("ip","-4","-o","rule","show"),
        "unmarked_uid_route_to_origin":("ip","-4","-o","route","get",ORIGIN4,"uid",uid),
        "unmarked_uid_route_to_wlan":("ip","-4","-o","route","get",SERVER4,"uid",uid),
        "tun_link_counters":("ip","-j","-s","link","show","dev",TUN),
        "selinux":("getenforce",),
    }
    if table is not None:
        commands["owned_ipv4_table"]=("ip","-4","-o","route","show","table",table)
    snapshot={}
    for label,args in commands.items():
        try:
            proc=call(["adb","-s",SERIAL,"shell",shlex.join(args)],timeout=6,check=False)
            snapshot[label]={"exit":proc.returncode,"stdout":proc.stdout[-8000:],"stderr":proc.stderr[-2000:]}
        except (OSError,subprocess.TimeoutExpired) as err:
            snapshot[label]={"error":str(err)}
    (out/f"route-{phase}.json").write_text(json.dumps(snapshot,indent=2)+"\n")


def wifi_control(out,phase,net,*,foreground=False):
    case=out/f"direct-wlan-{phase}"
    case.mkdir()
    receipt=app_exchange(case,CLIENT4,1228,net,direct=True,foreground=foreground)
    (case/"result.json").write_text(json.dumps(receipt,indent=2)+"\n")
    return receipt


@contextmanager
def rst(family,*,server_address=None,server_interface="wan0"):
    # Exact fixture-owned collision guard for the two controlled TCP endpoints.
    tool="iptables" if family==4 else "ip6tables"
    server,client=(SERVER4,CLIENT4) if family==4 else (SERVER6,CLIENT6)
    if server_address is not None:
        assert family==6 and server_address=="fd42:b0d:80::2" and server_interface=="r6wan"
        server=server_address
    # Explicit host-only listener uses the fixture's scoped rule; the
    # Android product owns its own exact tuple. No competing guest mutation.
    cfg=["OUTPUT","-o",server_interface,"-s",server,"-d",client,"-p","tcp","--sport",str(PORT),
         "--tcp-flags","RST","RST","-j","DROP"]
    ns(SERVER,tool,"-I",*cfg)
    try:
        yield
    finally:
        ns(SERVER,tool,"-D",*cfg)


def detach_flags(profile):
    family,mode,fec=PROFILES[profile]
    selected=["--mode",mode]
    if mode.startswith("game"):
        selected += ["--game-fec",fec]
    elif mode=="fec-fixed":
        selected += ["--fec-profile","6"]
    return family,mode,fec,selected


def terminate(p):
    if p.poll() is None:
        p.send_signal(signal.SIGTERM)
        p.wait(timeout=20)


def stop_counts(text):
    starts=re.findall(r"WBD_DUAL_RUST_TCP_OWNER_START generation=(\d+)",text)
    ends=re.findall(r"WBD_DUAL_RUST_TCP_OWNER_STOP generation=(\d+)",text)
    assert starts and sorted(starts)==sorted(ends), (starts,ends,text[-2000:])
    assert re.search(r"V4_PUBLIC_SHARED_TUN_STOP generation=\d+[^\n]*reader_joined=1",text),text[-1600:]
    return {"generations":sorted(ends),"joined_reader":True}


def qualified_service(out,linux,android_client,android_library,dev,profile,net,route_case=None,bootstrap=None,
                      *,outer_mtu=None,connected_dns=None,managed_dns=None,fixed_profile=None,
                      unpinned_ipv6_literal=False,fixture_routed_ipv6=False,fixture_exit=None):
    assert not unpinned_ipv6_literal or (profile=="normal6-default" and bootstrap is None)
    assert not fixture_routed_ipv6 or unpinned_ipv6_literal
    assert fixed_profile is None or (profile in ("normal-fixed4","normal-fixed6") and fixed_profile in range(7) and outer_mtu is not None)
    def phase(name):
        if route_case or managed_dns or profile in ("normal-fixed4","normal-auto4"):
            (out/"h3045-native-phase.txt").write_text(name,encoding="ascii")
    phase("INPUT")
    system_vpn = route_case is not None and getattr(route_case, "system_vpn", False)
    family,mode,fec,flags=detach_flags(profile)
    server_flags=flags
    if outer_mtu is not None:
        assert outer_mtu==1350
        # Match the actual Android app defaults, not the older maximum-
        # strength experimental CLI. The server remains shared/default MTU.
        server_flags=["--mode","shared","--outer-repair","off"]
        if mode.startswith("game") and fec!="off":
            fec="fixed"+os.environ["H3317_FEC_GRADE"] if h3261_scope() else "fixed1"
            flags=["--mode",mode,"--game-fec",fec]
        elif mode=="fec-fixed":
            strength=str(fixed_profile if fixed_profile is not None else 1)
            fec="fixed"+strength
            flags=["--mode",mode,"--fec-profile",strength]
        if connected_dns is None and managed_dns is None:
            flags += ["--outer-mtu",str(outer_mtu)]
        # The follow-up case intentionally exercises the Android CLI 1350
        # default (read back below) rather than setting it for the process.
        flags += ["--outer-repair","off","--rotation-interval","20s","--rotation-jitter","0s"]
    if managed_dns is not None:
        assert profile in ("normal4","normal-fixed4","normal-auto4","normal6-default") and connected_dns is None and route_case is None
        assert net["network_transport"]=="WIFI"
    ipv6_bootstrap=bootstrap is not None and profile in ("normal6-default","normal-fixed6")
    if bootstrap is not None:
        assert (route_case is None or ipv6_bootstrap) and (managed_dns is not None or profile=="normal4" or
                                       (profile=="normal-fixed4" and connected_dns is not None) or ipv6_bootstrap)
        if ipv6_bootstrap:
            assert net["network_transport"]=="WIFI" and bootstrap.family==6
    if connected_dns is not None:
        assert profile in ("normal4","normal-fixed4") and route_case is None and net["network_transport"]=="WIFI"
        assert net.get("network_dns_ipv4")==connected_dns.address,"actual selected Network DHCP DNS did not match owned resolver"
        flags+=["--android-system-local-dns",net["network_dns_ipv4"]]
    game=mode.startswith("game")
    lanes=int(mode.removeprefix("game")) if game else 1
    qos=["--client-priority","high","--packet-scheduler","flow-fair"] if h3261_scope() else (["--client-priority","high","--packet-scheduler","small-strict"] if profile=="normal6" else [])
    src,dst=(CLIENT4,SERVER4) if family==4 else (CLIENT6,SERVER6)
    server_dev="r6wan" if fixture_routed_ipv6 else "wan0"
    if fixture_routed_ipv6:
        dst="fd42:b0d:80::2"
    # Both controlled DNS arms need genuinely fresh pre/post controls.
    diagnose=(route_case is None and net["network_transport"]=="WIFI" and
              (profile=="normal4" or connected_dns is not None))
    controls={}
    connected={}
    dns_rules={}
    non_dns_tcp=None
    managed=None
    foreground=os.environ.get("WBD_ANDROID_FIXTURE_FOREGROUND")=="1"
    if diagnose:
        phase("BEFORE_PHYSICAL_WIFI_CONTROL")
        route_snapshot(out,"before",net["uid"])
        if foreground:
            # Same AVD/UID/origin; foreground is the only fixture difference.
            # This contrasted control is allowed to fail, but cannot replace
            # the required foreground before/after and actual business reads.
            try:
                controls["background_before"]=wifi_control(out,"background-before",net)
            except Exception as err:
                (out/"direct-wlan-background-before/error.log").write_text(repr(err))
        controls["before"]=wifi_control(out,"before",net,foreground=foreground)
        if connected_dns:
            dns_rules["before"]=connected_dns.rule_snapshot(out,"before")
            connected["before"]=connected_dns.exchange(out,profile,"before",net["uid"])
    if managed_dns:
        phase("BEFORE_MANAGED_DNS_SCOPE")
        managed_dns.before(out,net)
    phase("PREPARE_PRIVATE_SESSION")
    with tempfile.TemporaryDirectory() as td, ExitStack() as owners:
        private=Path(td)
        keys(private)
        guest_dir="/data/local/tmp/wbd-h3037-"+secrets.token_hex(5)
        guest("mkdir","-m","700",guest_dir)
        owners.callback(guest,"rm","-rf",guest_dir)
        for local,name in ((android_client,"wbd-v4-client"),(android_library,"libwbd_engine.so"),
                           (private/"route-key.hex","route-key.hex"),(private/"password","password"),
                           (private/"cert.pem","cert.pem")):
            adb("push",local,f"{guest_dir}/{name}",timeout=35)
        if managed_dns:
            managed_dns.prepare(private,guest_dir)
            flags+=managed_dns.flags(guest_dir)
        guest("chmod","700",guest_dir+"/wbd-v4-client")
        guest("chmod","600",*[guest_dir+"/"+n for n in ("route-key.hex","password","cert.pem")])
        with rst(family,server_address=dst if fixture_routed_ipv6 else None,server_interface=server_dev), \
                (out/"linux-server.log").open("w") as lf, (out/"android-root-client.log").open("w") as af:
            common=["--server-name",TLS_NAME]
            # Only the named, same-source hosted qualification opts into the
            # existing native trial switches. Real ADB and WSL processes do
            # not inherit arbitrary host settings from the test shell.
            opt=(os.environ.get("WBD_H3208_OPT_QUAL")=="1" and
                 os.environ.get("GITHUB_ACTIONS")=="true" and
                 os.environ.get("GITHUB_WORKFLOW")=="H3208 cross-platform native optimization qualification" and
                 os.environ.get("WBD_ANDROID_ARTIFACT_SOURCE")==os.environ.get("GITHUB_SHA"))
            optimization=["WBD_H3206_CHECKSUM_RX=1","WBD_H3206_CHECKSUM_INNER=1","WBD_H3206_ELASTIC_ALL_SHARED=1","WBD_H3188_ELASTIC_RESERVE=32"] if opt else []
            client_optimization=optimization+(["WBD_H3207_A4_CLIENT=1"] if opt and not game else [])
            if h3261_scope():
                arm=os.environ["H3261_ARM"]
                assert arm in ("A","B")
                short_key="WBD_H3342_GAME_SHORT_REPAIR" if game else "WBD_H3341_SHORT_REPAIR"
                options=(["WBD_H3342_GAME_AUDIT=1"] if game else [])
                if arm=="A":options.append(short_key+"=0")
                client_optimization.extend(options)
                optimization.extend(options)
                if arm=="echo0":
                    assert not game
                    optimization.append("WBD_H3247_ECHO_READY=0");client_optimization.append("WBD_H3247_ECHO_READY=0")
                if arm=="raw0":
                    assert profile=="normal4"
                    client_optimization.append("WBD_H3257_OFF_PARTIAL_REOBSERVE=0")
            phase("WAIT_ORIGINAL_SERVER")
            server=subprocess.Popen(["sudo","-n","ip","netns","exec",SERVER,
                "env","LD_LIBRARY_PATH="+str(linux),*optimization,str(linux/"wbd-v4-server"),
                "--raw-interface",server_dev,"--local-ip",dst,"--local-port",str(PORT),
                "--tun-name",SERVER_TUN,"--tun-ipv4","10.66.0.1/24","--lease-pool",LEASES,
                "--route-key-hex-file",str(private/"route-key.hex"),"--users-file",str(private/"users.json"),
                "--tls-cert",str(private/"cert.pem"),"--tls-key",str(private/"key.pem"),*common,*server_flags],
                stdout=lf,stderr=subprocess.STDOUT)
            owners.callback(terminate,server)
            listening=(f"V4_PUBLIC_GAME_MULTI_SERVER_READY role=server port={PORT} lanes_per_group={lanes} "
                       if game else "V4_PUBLIC_MULTI_SERVER_READY")
            if outer_mtu is not None:
                listening=f"V4_PUBLIC_MIXED_MULTI_SERVER_READY role=server port={PORT} policy=protected_normal_game2_game4 "
            wait_for(lambda:listening in (out/"linux-server.log").read_text(),18,"native Linux server never ready")
            phase("SPAWN_ORIGINAL_CLIENT")
            source_args=[] if ipv6_bootstrap or unpinned_ipv6_literal else ["--local-ip",src]
            command=["env",f"LD_LIBRARY_PATH={guest_dir}",*client_optimization,f"{guest_dir}/wbd-v4-client",
                "--raw-interface",dev,*source_args,"--local-port","44100",*(bootstrap.client_peer_args if bootstrap else ("--peer-ip",dst)),"--peer-port",str(PORT),
                "--tun-name",TUN,"--auto-ip","--username","bench","--password-file",guest_dir+"/password",
                "--route-key-hex-file",guest_dir+"/route-key.hex","--installation-id-file",guest_dir+"/install",
                "--tls-verify-server","--tls-ca-pem",guest_dir+"/cert.pem",
                "--android-network-handle",net["network_handle"],
                *(route_case.flags if route_case else managed_dns.route_flags(net) if managed_dns
                  else ("--android-route-uid",net["uid"])),
                *common,*flags,*qos]
            # Write the guest PID from the shell that execs the one product
            # process, then use guest TERM and the real returned exit status.
            shell=f"echo $$ > {guest_dir}/pid; exec "+shlex.join(command)
            client=subprocess.Popen(["adb","-s",SERIAL,"shell",shell],stdout=af,stderr=subprocess.STDOUT)
            def stop_client():
                if client.poll() is None:
                    pid=guest("cat",guest_dir+"/pid")
                    assert pid.isdecimal(),pid
                    guest("kill","-TERM",pid)
                    client.wait(timeout=20)
            if fixture_exit is not None:
                def record_exit():
                    fixture_exit["client_exit_code"]=client.poll()
                    terminate(server)
                    fixture_exit["server_exit_code"]=server.poll()
                owners.callback(record_exit)
            owners.callback(stop_client)
            ready=(f"V4_ORIGINAL_GO_GAME_NATIVE_READY role=client lanes={lanes} original_tls=1 rust_m4=1"
                   if game else "V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client Rust_owner=active real_raw_tun=1")
            phase("WAIT_ANDROID_NATIVE_READY")
            if system_vpn:
                route_case.launch(out, client)
                owners.callback(route_case.stop)
            def ready_or_exit():
                if fixture_exit is not None and client.poll() is not None:
                    fixture_exit["early_client_exit"]=client.returncode
                    raise RuntimeError("Android original client exited before native readiness")
                return ready in (out/"android-root-client.log").read_text()
            wait_for(ready_or_exit,25,"Android protected original client not ready")
            if fixture_exit is not None:
                fixture_exit["native_ready_before_stop"]=True
            phase("OWNED_ROUTE_AND_MTU")
            attach=f"peer_ip={dst} peer_port={PORT}"
            assert attach in (out/"android-root-client.log").read_text(),"real peer tuple not observed"
            client_tun=route_case.tun_name(out) if system_vpn else TUN
            alink=guest("ip","-o","link","show","dev",client_tun)
            addr=guest("ip","-4","-o","addr","show","dev",client_tun)
            lease,=re.findall(r"\binet (\d+\.\d+\.\d+\.\d+)/32",addr)
            assert ip_address(lease) in ip_network(LEASES),lease
            client_mtu,=map(int,re.findall(r"\bmtu (\d+)",alink))
            slink,=json.loads(ns(SERVER,"ip","-j","link","show","dev",SERVER_TUN))
            inner=min(client_mtu,slink["mtu"])
            running=(out/"android-root-client.log").read_text()
            if outer_mtu is not None:
                assert 576<=client_mtu<=outer_mtu-40 and 576<=slink["mtu"]<=1460-40
                # Configured outer budget and actual live kernel TUN MTU are
                # distinct values. The near-MTU application datagram below
                # uses the smaller of the two independently read devices.
                assert re.search(r"V4_PUBLIC_MTU_PREPARE role=client mtu_budget_version=3 outer_config="
                                 +str(outer_mtu)+r"\b",running)
            if system_vpn:
                assert "V4_PUBLIC_ANDROID_UID_ROUTE_INSTALLED" not in running
                owned_route="ANDROID_SYSTEM_VPNSERVICE"
            else:
                assert "V4_PUBLIC_ANDROID_UID_ROUTE_INSTALLED" in running,running[-3200:]
                owned_route=next(l for l in running.splitlines() if "V4_PUBLIC_ANDROID_UID_ROUTE_INSTALLED" in l)
            if h3261_scope():
                # Read only the named non-secret experiment selectors from the
                # actual guest PID, not the arbitrary process environment.
                pid=guest("cat",guest_dir+"/pid").strip()
                assert pid.isdecimal()
                selected_keys=("WBD_H3341_SHORT_REPAIR","WBD_H3342_GAME_SHORT_REPAIR","WBD_H3342_GAME_AUDIT","WBD_H3349_GAME_WIDE_CACHE","WBD_H3349_GAME_WIDE_PRESSURE","WBD_H3352_FAIR_TURNS","WBD_H3338_GAME4_FIRST_DATA","WBD_H3332_GAME_PHYSICAL_AUDIT","WBD_H3330_ANDROID_GAME4_EARLY","WBD_H3329_ANDROID_ROW_COORD","WBD_H3313_FEC_MTU_GROUP_FILL","WBD_H3299_DELAYED_MIDDLE_RETRANS","WBD_H3307_DOWNLINK_PAIR","WBD_H3305_RAW_SNDBUF","WBD_H3305_RAW_SNDBUF_ADAPT","WBD_H3305_RAW_CREDIT","WBD_H3305_RAW_RELAY","WBD_H3306_ANDROID_GAME_RESERVE","WBD_H3306_ANDROID_GAME_TCP_ADMISSION","WBD_H3306_GAME_RAW_SNDBUF_ADAPT","WBD_XDP_GAME_DOWNLOAD_DIAG","WBD_H3289_GAME_RX_BATCH","WBD_M0_RX_PACKET_STATS","WBD_H3288_SPARSE_ISOLATION","WBD_H3288_BULK_PRESSURE","WBD_H3247_ECHO_READY","WBD_H3257_OFF_PARTIAL_REOBSERVE","WBD_H3221_SPARSE_UDP_ADMISSION",
                               "WBD_H3188_ELASTIC_RESERVE","WBD_M0_ACK_PROBE","WBD_H3227_UPLINK_WIRE_MBIT","WBD_H3220_UPLINK_WIRE_MBIT")
                path="/proc/"+pid+"/environ"
                query="test -r "+path+" || exit 43; envlines=$(tr '\\000' '\\n' < "+path+") || exit 44; printf '%s\\n' \"$envlines\" | grep -E '^("+("|".join(selected_keys))+")=' || true; printf 'H3261_ENV_READ_OK\\n'"
                actual=guest("sh","-c",query)
                assert actual.splitlines()[-1]=="H3261_ENV_READ_OK",actual
                observed=dict(l.split("=",1) for l in actual.splitlines()[:-1] if "=" in l)
                arm=os.environ["H3261_ARM"]
                expected={"WBD_H3342_GAME_AUDIT":"1"} if game else {}
                if arm=="A":expected["WBD_H3342_GAME_SHORT_REPAIR" if game else "WBD_H3341_SHORT_REPAIR"]="0"
                assert observed==expected,(arm,observed,expected)
                # The Linux server child inherits host environment only when
                # explicitly passed; the workflow clears all relevant knobs.
                server_selected={k:v for k,v in os.environ.items() if k in selected_keys}
                server_selected.update(dict(x.split("=",1) for x in optimization if "=" in x and x.split("=",1)[0] in selected_keys))
                server_expected=expected
                assert server_selected==server_expected,(arm,server_selected)
                from h3246_android_mixed import exact_server_pid
                server_pid=exact_server_pid(server.pid)
                # Verify the fixture's requested policy on the actual peer
                # process; log only this allowlisted argument, never argv.
                server_argv=subprocess.check_output(["sudo","-n","cat",f"/proc/{server_pid}/cmdline"]).decode().split("\0")
                oi=server_argv.index("--outer-repair")
                assert server_argv[oi+1]=="off"
                (out/"h3358-server-policy.json").write_text(json.dumps({"pid":server_pid,"outer_repair_argument":"off"}))
                rawenv=subprocess.check_output(["sudo","-n","cat",f"/proc/{server_pid}/environ"])
                actual_server={k:v for k,v in (x.decode().split("=",1) for x in rawenv.split(b"\0") if b"=" in x) if k in selected_keys}
                assert actual_server==server_expected,(arm,actual_server)
                (out/"h3261-selector.json").write_text(json.dumps(dict(arm=arm,client_pid=pid,client=observed,server_launch=server_selected,server_pid=server_pid,server_actual=actual_server,keys=list(selected_keys))))
            failure=None
            owned_table=None
            if diagnose:
                match=re.search(r"\btable=(\d+)\b",owned_route)
                assert match and int(match[1])>0,owned_route
                owned_table=match[1]
                route_snapshot(out,"owner-live",net["uid"],owned_table)
            try:
                phase("ORDINARY_APPLICATION_EXCHANGE")
                # The sparse qualification itself proves ordinary foreground UID,
                # source lease, exact payload and echo. Do not run a warm bulk
                # exchange before the measured short-group receipt lifetime.
                outcome=None if h3261_scope() else (route_case.exchange(out,lease,inner-28) if route_case else app_exchange(out,lease,inner-28,net,foreground=foreground))
                h3246_run=(os.environ.get("GITHUB_ACTIONS")=="true" and os.environ.get("GITHUB_REF")=="refs/heads/experiment/h3246-android-unlimited" and os.environ.get("GITHUB_WORKFLOW")=="H3246 actual Android unlimited mixed qualification" and os.environ.get("WBD_ANDROID_ARTIFACT_SOURCE")=="1769f1f27cd1254264ccee7cb06d5440a265211b" and os.environ.get("WBD_H3246_MIXED")=="1")
                if h3246_run or h3261_scope():
                    from h3246_android_mixed import qualify
                    before={"pid":guest("cat",guest_dir+"/pid").strip(),"tun":guest("ip","-o","link","show","dev",TUN)}
                    # Same real native CLI PID and TUN for both loads,
                    # cooling and many actual authenticated owner rotations.
                    # Java is only the ordinary traffic app, never GUI/service.
                    pid=before["pid"]; assert pid.isdecimal()
                    records=[];bad=[];stop_samples=threading.Event()
                    current_phase={"name":"connected-baseline"}
                    log_path=out/"android-root-client.log"
                    def kb(lines,keys):
                        values={}
                        for line in lines.splitlines():
                            k,_,v=line.partition(":")
                            if k in keys:values[k]=int(v.split()[0])
                        return values
                    def proc_read(p):
                        assert str(p).isdecimal()
                        base="/proc/"+str(p)
                        raw=guest("sh","-c",f"cat {base}/status; echo WBD_MEM_SPLIT; cat {base}/smaps_rollup; echo WBD_MEM_SPLIT; ls -1 {base}/fd | wc -l; ls -1 {base}/task | wc -l; wc -l < {base}/maps; cat {base}/stat")
                        status,smaps,rest=raw.split("WBD_MEM_SPLIT")
                        vals=rest.strip().splitlines()
                        st=vals[3].rsplit(")",1)[1].split()
                        return {"pid":int(p),"starttime":int(st[19]),"fd_count":int(vals[0]),"thread_count":int(vals[1]),"map_count":int(vals[2]),
                                "status_kib":kb(status,("VmRSS","VmHWM","RssAnon","RssFile","RssShmem","VmSwap","VmData")),
                                "smaps_kib":kb(smaps,("Rss","Pss","Pss_Anon","Pss_File","Pss_Shmem","Anonymous","Private_Dirty","Private_Clean","Shared_Clean","Shared_Dirty","Swap"))}
                    def snapshot():
                        assert client.poll() is None and server.poll() is None
                        native=proc_read(pid)
                        assert native["smaps_kib"].get("Pss",0)>0 and native["smaps_kib"].get("Rss",0)>0
                        if records:assert native["starttime"]==records[0]["native"]["starttime"]
                        # Java workload process is independent; absence during idle
                        # is ordinary Android lifecycle behavior, not native RSS.
                        jp=guest("sh","-c","pidof "+TRAFFIC_PKG+" || true").strip().split()
                        java=[]
                        for p in jp:
                            try:java.append(proc_read(p))
                            except Exception:pass
                        txt=log_path.read_text(errors="replace")
                        row={"phase":current_phase["name"],"monotonic_ns":time.monotonic_ns(),"native":native,"java_traffic_app":java,
                             "native_ready_count":txt.count("V4_PUBLIC_PATH_NEW_GENERATION_READY role=client"),
                             "m4_proven_count":txt.count("V4_PUBLIC_NORMAL_REMOTE_M4_PROVEN role=client"),
                             "owner_exact_stop_count":txt.count("V4_PUBLIC_PATH_OLD_EXACT_STOP role=client")}
                        records.append(row)
                        with (out/"h3363-memory-samples.jsonl").open("a") as f:f.write(json.dumps(row)+"\n")
                        print("H3363_ANDROID_MEMORY_SAMPLE "+json.dumps(row,separators=(",",":")),flush=True)
                    def monitor():
                        while not stop_samples.is_set():
                            try:snapshot()
                            except Exception as e:bad.append(repr(e));return
                            if stop_samples.wait(5):return
                    sampler=threading.Thread(target=monitor,daemon=True)
                    sample0=time.monotonic()
                    sampler.start()
                    original_direction=os.environ["H3246_DIRECTION"]
                    rounds=[]
                    def cool(seconds):
                        deadline=time.monotonic()+seconds
                        while time.monotonic()<deadline:
                            assert not bad,bad
                            assert client.poll() is None and server.poll() is None
                            time.sleep(min(.5,max(0,deadline-time.monotonic())))
                    try:
                        cool(20)
                        for number,direction in enumerate(("up","down"),1):
                            current_phase["name"]="load-"+str(number)+"-"+direction
                            os.environ["H3246_DIRECTION"]=direction
                            rd=out/("h3363-round-"+str(number));rd.mkdir()
                            result=qualify(rd,lease,net,server,guest_dir,adb=adb,guest=guest,wait_for=wait_for,instrumentation_fields=instrumentation_fields,traffic_class=TRAFFIC_CLASS,origin_ns=ORIGIN)
                            assert result and all(x["tcp_exact"] for x in result),result
                            rounds.extend(result)
                            assert guest("cat",guest_dir+"/pid").strip()==pid
                            current_phase["name"]="cool-"+str(number)
                            cool(120)
                        current_phase["name"]="post-cool-business"
                        endapp=out/"h3363-post-cool-business";endapp.mkdir()
                        proof=app_exchange(endapp,lease,inner-28,net,foreground=True)
                        # Require genuine promoted M4 events rather than timer attempts.
                        txt=log_path.read_text(errors="replace")
                        m4=txt.count("V4_PUBLIC_NORMAL_REMOTE_M4_PROVEN role=client")
                        exact=txt.count("V4_PUBLIC_PATH_OLD_EXACT_STOP role=client")
                        assert m4>=10 and exact>=9,(m4,exact)
                        outcome=rounds
                        (out/"h3363-live.json").write_text(json.dumps({"pid":pid,"m4_proven":m4,"old_exact_stops":exact,"elapsed_s":time.monotonic()-sample0,"post_cool_app":proof,"java_scope":"ordinary traffic app only; product GUI/service not started","sample_count":len(records)},indent=2))
                    finally:
                        stop_samples.set();sampler.join(timeout=30)
                        os.environ["H3246_DIRECTION"]=original_direction
                    assert not sampler.is_alive() and not bad and len(records)>=30,bad
                    after={"pid":guest("cat",guest_dir+"/pid").strip(),"tun":guest("ip","-o","link","show","dev",TUN)}
                    (out/"h3358-rotation-live.json").write_text(json.dumps({"before":before,"after":after}))
                    assert before["pid"]==after["pid"] and before["tun"].split(":",1)[0]==after["tun"].split(":",1)[0],(before,after)
                if connected_dns:
                    dns_rules["connected"]=connected_dns.rule_snapshot(out,"connected")
                    connected["connected"]=connected_dns.exchange(out,profile,"connected",net["uid"],lease=lease)
                    non_dns_tcp=connected_dns.non_dns_tcp(out,net["uid"],lease)
            except Exception as err:
                failure=err
            # An ordinary IP exchange that stalls must not hide whether the
            # independent app resolver works over that still-live native path.
            if managed_dns:
                try:
                    managed=managed_dns.active(out,net,lease)
                except Exception as err:
                    if failure is None:
                        failure=err
            if diagnose:
                route_snapshot(out,"after-app-attempt",net["uid"],owned_table)
            # Qualification only: preserve the exact terminal FEC applied/pending
            # assertion below. A short application can end before asynchronous
            # protected feedback; independently test a bounded still-live drain.
            if (os.environ.get("WBD_H3216_FEC_SETTLE_SECONDS")=="35" and
                failure is None and not game and fec.startswith("fixed") and outer_mtu is not None):
                phase("H3216_FEC_STILL_LIVE_SETTLE_35S")

                deadline=time.monotonic()+35
                while time.monotonic()<deadline:
                    assert client.poll() is None and server.poll() is None,"native endpoint exited before FEC settle"
                    time.sleep(.25)
            phase("OWNED_STOP")
            if system_vpn:
                route_case.stop()
                client.wait(timeout=20)
            stop_client()
            terminate(server)
            if diagnose:
                route_snapshot(out,"after-stop",net["uid"],owned_table)
                try:
                    controls["after"]=wifi_control(out,"after",net,foreground=foreground)
                    if connected_dns:
                        dns_rules["after"]=connected_dns.rule_snapshot(out,"after")
                        connected["after"]=connected_dns.exchange(out,profile,"after",net["uid"])
                except Exception as err:
                    if failure is None:
                        raise
                    (out/"direct-wlan-after/error.log").write_text(repr(err))
            if failure is not None and managed_dns is None:
                raise failure
            cls=(out/"android-root-client.log").read_text()
            sls=(out/"linux-server.log").read_text()
            stopped_markers=[l for l in cls.splitlines() if any(k in l for k in ("H3284_FEC_IDLE_STOP","V4_PUBLIC_PATH_OLD_EXACT_STOP","V4_PUBLIC_SHARED_TUN_STOP_DRAINED","H3284_MEMORY_RECLAIM_POLICY","WBD_DUAL_RUST_TCP_OWNER_RELEASE"))]
            (out/"h3363-native-stop.json").write_text(json.dumps({"client_exit":client.returncode,"server_exit":server.returncode,"markers":stopped_markers},indent=2))
            assert any("H3284_FEC_IDLE_STOP" in l for l in stopped_markers)
            print("H3363_NATIVE_STOP "+json.dumps({"client_exit":client.returncode,"server_exit":server.returncode,"markers":stopped_markers}),flush=True)
            if managed_dns:
                managed_dns.after(out,cls)
            assert client.returncode==server.returncode==0,(client.returncode,server.returncode,cls[-1000:],sls[-1000:])
            if system_vpn:
                wait_for(lambda:client_tun not in guest("ip","-o","link","show"),8,"Android platform TUN did not close")
            assert TUN not in guest("ip","-o","link","show") and SERVER_TUN not in ns(SERVER,"ip","-o","link","show")
            if managed_dns:
                managed_dns.witness["native_business_stop"]={"android_joined":stop_counts(cls)["joined_reader"],
                    "linux_joined":stop_counts(sls)["joined_reader"],"owned_tuns_removed":True}
            if failure is not None:
                raise failure
            marker=f"carrier={mode if game else 'normal'} backend="
            android_applied_set=set(re.findall(r"WBD_CLIENT_QOS_APPLIED server=false [^\n]*"+marker+r"(raw|l4)",cls))
            linux_applied_set=set(re.findall(r"WBD_CLIENT_QOS_APPLIED server=true [^\n]*"+marker+r"(raw|l4)",sls))
            assert android_applied_set=={"raw"} and linux_applied_set=={"l4"},(android_applied_set,linux_applied_set)
            android_applied="raw";linux_applied="l4"
            if h3261_scope():
                carrier=mode if game else "normal"
                assert f"WBD_CLIENT_QOS_APPLIED server=false priority=2 small=false carrier={carrier}" in cls
                assert f"WBD_CLIENT_QOS_APPLIED server=true priority=2 small=false carrier={carrier}" in sls
                if not game: assert re.search(r"V4_PUBLIC_CLIENT_QOS_AUTHENTICATED role=server[^\n]+priority=2 scheduler=0\b",sls)
            elif qos:
                assert "WBD_CLIENT_QOS_APPLIED server=false priority=2 small=true carrier=normal" in cls
                assert "WBD_CLIENT_QOS_APPLIED server=true priority=2 small=true carrier=normal" in sls
            if profile=="normal6-default":
                assert "WBD_CLIENT_QOS_APPLIED server=false priority=0 small=false carrier=normal" in cls
                assert "WBD_CLIENT_QOS_APPLIED server=true priority=0 small=false carrier=normal" in sls
                assert re.search(r"V4_PUBLIC_CLIENT_QOS_AUTHENTICATED role=server[^\n]+priority=0 scheduler=0 carrier=normal",sls)
            if profile=="normal6":
                assert re.search(r"V4_PUBLIC_CLIENT_QOS_AUTHENTICATED role=server[^\n]+priority=2 scheduler=1 carrier=normal",sls)
            fec_receipt=None
            outer_repair=None
            if outer_mtu is not None:
                marker=(rf"V4_PUBLIC_GAME_OUTER role=client lanes={lanes} repair_enabled=0 outer_data_retransmitted=0\b"
                        if game else r"V4_PUBLIC_M2_OUTER role=client [^\n]+\brepair_enabled=0\b")
                assert re.search(marker,cls),"native Android outer-repair off did not read back"
                server_marker=(rf"V4_PUBLIC_GAME_OUTER role=server lanes={lanes} repair_enabled=0 outer_data_retransmitted=0\b"
                               if game else r"V4_PUBLIC_M2_OUTER role=server [^\n]+\brepair_enabled=0\b")
                if game:
                    assert re.search(server_marker,sls),"native Linux server Game outer-repair off did not read back"
                else:
                    # Mixed shared Normal Stop reports FEC readback, not
                    # the standalone server M2_OUTER marker. Retain actual
                    # process argument proof and check any real marker.
                    assert json.loads((out/"h3358-server-policy.json").read_text())["outer_repair_argument"]=="off"
                    actual=re.findall(r"V4_PUBLIC_M2_OUTER role=server [^\n]+\brepair_enabled=(\d+)\b",sls)
                    assert all(v=="0" for v in actual),actual
                outer_repair="off"
                if not game:
                    assert re.search(r"V4_PUBLIC_MIXED_NORMAL_STOP_DRAINED reason=\S+ remaining_flows=0",sls)
            if game:
                strength="mode=fixed profile="+fec[-1] if fec.startswith("fixed") else "mode=off profile=0"
                child=f"V4_PUBLIC_GAME_FEC_APPLIED role=client lanes={lanes} {strength}"
                server_note=f"V4_PUBLIC_GAME_FEC_APPLIED role=server lanes={lanes} {strength}"
                assert child in cls and server_note in sls,(child,server_note)
                lane_ids=set(re.findall(
                    r"V4_PUBLIC_GAME_GROUP_LANE_READY role=client group_generation=\d+ lane=(\d+)"
                    r" local_port=\d+ server_port="+str(PORT)+r" protected_TLS=1 original_Rust_M4=1 grouped_commit=1",cls))
                assert lane_ids=={str(i) for i in range(1,lanes+1)},lane_ids
                assert f"V4_PUBLIC_GAME_NATIVE_STOP_DRAINED role=client lanes={lanes}" in cls
                assert re.search(r"V4_PUBLIC_GAME_GROUP_STOP_DRAINED reason=\S+ remaining_flows=0",sls)
                fec_receipt={"android":child,"linux":server_note}
                if outer_mtu is not None and fec!="off":
                    for side,role,logs in (("android","client",cls),("linux","server",sls)):
                        seen=re.search(rf"V4_PUBLIC_GAME_FEC_COUNTERS role={role} lanes={lanes} source_offered=(\d+) parity_offered=(\d+) parity_copied=(\d+) systematic_candidate=(\d+) recovered_candidate=(\d+)",logs)
                        assert seen and 0<=int(seen[3])<=int(seen[2]) and int(seen[1])>0
                        fec_receipt[side+"_data"]={"source_offered":int(seen[1]),"parity_copied":int(seen[3]),
                                                   "recovered_candidate":int(seen[5])}
            elif fec!="off" and outer_mtu is not None:
                cm=re.search(r"V4_PUBLIC_FEC2_READBACK role=client mode=(fixed|auto) requested=(\d+) applied=(\d+) profile=([0-6]) pending=(true|false)",cls)
                sm=re.search(r"V4_PUBLIC_MIXED_NORMAL_FEC_EFFECTIVE mode=(fixed|auto) profile=([0-6]) requested=(\d+) applied=(\d+)",sls)
                assert cm and sm,"native negotiated Android/shared Linux FEC states missing"
                fec_receipt={"android":{"mode":cm[1],"requested":int(cm[2]),"applied":int(cm[3]),
                                        "profile":int(cm[4]),"pending":cm[5]=="true"},
                             "linux":{"mode":sm[1],"requested":int(sm[3]),"applied":int(sm[4]),"profile":int(sm[2]),
                                      "pending":sm[3]!=sm[4]}}
                want="fixed" if fec.startswith("fixed") else "auto"
                assert cm[1]==sm[1]==want
                for state in fec_receipt.values():
                    assert 0<=state["applied"]<=state["requested"] and state["requested"]>0
                    assert state["pending"]==(state["applied"]!=state["requested"])
                    if want=="fixed":
                        assert state["profile"]==int(fec[-1]) and state["applied"]>0 and not state["pending"]
                rx=re.search(r"V4_PUBLIC_FEC2_RX_PROOF role=client source_seen=(\d+) source_accepted=(\d+) parity_seen=(\d+) parity_accepted=(\d+) systematic_candidate=(\d+) recovered_candidate=(\d+) systematic_tun=(\d+) recovered_tun=(\d+) tun_failed=0",cls)
                assert rx and 0<int(rx[2])<=int(rx[1]) and 0<=int(rx[4])<=int(rx[3])
                fec_receipt["android_rx"]={"source_accepted":int(rx[2]),"parity_accepted":int(rx[4]),
                                           "systematic_tun":int(rx[7]),"recovered_tun":int(rx[8])}
            elif fec!="off":
                want="fixed profile=6" if fec=="fixed6" else "auto profile="
                fec_receipt=next(line for line in sls.splitlines()
                                 if f"V4_PUBLIC_MULTI_NATIVE_FEC_EFFECTIVE role=server mode={want}" in line)
            dns_receipt=bootstrap.verify(out,net) if bootstrap else None
            return {"bootstrap_dns":dns_receipt,"connected_system_dns":connected if connected_dns else None,
                    "selected_network_dns_verified":bool(connected_dns),
                    "managed_app_dns":managed,
                    "same_resolver_non_dns_tcp":non_dns_tcp,
                    "owned_dns_rule_lifecycle":connected_dns.rule_lifecycle(dns_rules,cls) if connected_dns else None,
                    "profile":profile,"family":family,"mode":mode,"lanes":lanes,"outer_mtu":outer_mtu,
                    "live_tun_mtu":{"android":client_mtu,"linux":slink["mtu"]},
                    "configured_fec":fec,"observed_fec":fec_receipt,"android_outer_repair":outer_repair,
                    "linux_server_mode":"shared" if outer_mtu is not None else mode,
                    "android_lease":lease,"inner_mtu":inner,
                    "carriers":{"android":android_applied,"linux":linux_applied},"qos_flags":qos,
                    "origin_fixture_nat":False,"tcp_udp":outcome,"direct_wlan_controls":controls,
                    "stock_android_network":net,"production_selected_app_route":owned_route,
                    "production_route_stop":"ANDROID_SYSTEM_VPNSERVICE_CLOSED" if system_vpn else
                            next(l for l in cls.splitlines() if "V4_PUBLIC_ANDROID_UID_ROUTE_REMOVED" in l),
                    "stop":{"android":stop_counts(cls),"linux":stop_counts(sls),"owned_tuns_removed":True}}


if __name__=="__main__":
    role,salt,mtu=sys.argv[1:]
    assert role in ("business","wifi-control","wifi-direct-alias")
    origin_endpoint(int(salt),int(mtu),role!="business",role=="wifi-direct-alias")
