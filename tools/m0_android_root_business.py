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
import zipfile

from m0_android_root_fixture import CLIENT4, CLIENT6, ORIGIN, ORIGIN4, SERVER, SERVER4, SERVER6
from m0_android_root_fixture import SERIAL, adb, call, guest, ns, run, wait_for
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
<application android:label="Owned Android traffic test" android:allowBackup="false"/>
<instrumentation android:name=".m0_android_root_traffic" android:targetPackage="{TRAFFIC_PKG}"/>
</manifest>
"""
PROFILES={"normal4":(4,"normal"),"normal6":(6,"normal"),"game2-6":(6,"game2")}


def sha(data):
    return hashlib.sha256(data).hexdigest()


def data(length,salt):
    return bytes((i*17+i//251+salt)&255 for i in range(length))


def build_traffic_apk(tmp):
    sdk=Path(os.environ["ANDROID_HOME"])
    bt=sdk/"build-tools/35.0.0"
    android=sdk/"platforms/android-35/android.jar"
    man,classes,dex=(tmp/n for n in ("AndroidManifest.xml","classes","dex"))
    man.write_text(TEST_MANIFEST)
    classes.mkdir()
    dex.mkdir()
    run("javac","--release","8","-cp",android,"-d",classes,HERE/"m0_android_root_traffic.java")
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


def origin_endpoint(salt,mtu):
    # No test network configuration here. The invoking fixture enters only
    # the previously created namespace whose sole address is ORIGIN4.
    with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as udp, socket.socket() as tcp:
        udp.bind((ORIGIN4,UDP))
        udp.settimeout(22)
        tcp.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)
        tcp.bind((ORIGIN4,TCP))
        tcp.listen(1)
        tcp.settimeout(20)
        print("ANDROID_OWNED_ORIGIN_BOUND",flush=True)
        up,down,peers=bytearray(),bytearray(),[]
        for seq,size in enumerate((47,512,987,mtu)):
            payload,peer=udp.recvfrom(2048)
            assert peer[0]==SERVER4 and payload==data(size,salt+seq),(peer,len(payload))
            reply=data(size,salt+32+seq)
            assert udp.sendto(reply,peer)==size
            up.extend(payload)
            down.extend(reply)
            peers.append(peer)
        sock,peer=tcp.accept()
        with sock:
            assert peer[0]==SERVER4,peer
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


def android_network(out,tmp,guest_iface,medium):
    apk=build_traffic_apk(tmp)
    adb("install","-r",apk,timeout=70)
    txt=guest("cmd","package","list","packages","-U",TRAFFIC_PKG)
    known=re.fullmatch(r"package:"+re.escape(TRAFFIC_PKG)+r" uid:(\d+)",txt)
    assert known and int(known[1])>=10000,txt
    transport={"ethernet":"ETHERNET","wifi":"WIFI"}[medium]
    trace=adb("shell","am","instrument","-w","-r","-e","phase","network",
              "-e","iface",guest_iface,"-e","ipv4",CLIENT4,"-e","transport",transport,TRAFFIC_CLASS,timeout=27)
    (out/"android-physical-network.log").write_text(trace)
    found=instrumentation_fields(trace)
    assert "INSTRUMENTATION_CODE: -1" in trace and found.get("result")=="PASS",trace
    assert found["uid"]==known[1] and found["network_ifname"]==guest_iface and found["network_ipv4"]==CLIENT4,found
    assert found["network_transport"]==transport and int(found["network_handle"])>0,found
    return found


def app_exchange(out,lease,mtu,net):
    # Only the production Android UID router provisioned this app route.
    # Do not insert a fixture route or force a Network on the app sockets.
    uid=net["uid"]
    salt=secrets.randbelow(192)
    origin_log=out/"origin.log"
    with origin_log.open("w") as f:
        peer=subprocess.Popen(["sudo","-n","ip","netns","exec",ORIGIN,
            sys.executable,"-u",str(Path(__file__).resolve()),"origin",str(salt),str(mtu)],
            stdout=f,stderr=subprocess.STDOUT)
        try:
            wait_for(lambda:"ANDROID_OWNED_ORIGIN_BOUND" in origin_log.read_text(),8,"owned origin did not bind")
            instrument=adb("shell","am","instrument","-w","-r",
                "-e","lease",lease,"-e","salt",str(salt),"-e","udp_mtu",str(mtu),TRAFFIC_CLASS,timeout=50)
            (out/"android-ordinary-app.log").write_text(instrument)
            assert peer.wait(timeout=12)==0,origin_log.read_text()[-2500:]
        finally:
            if peer.poll() is None:
                peer.terminate()
                try:
                    peer.wait(7)
                except subprocess.TimeoutExpired:
                    peer.kill()
                    peer.wait(5)
    observed=instrumentation_fields(instrument)
    origin=json.loads(origin_log.read_text().splitlines()[-1])
    assert "INSTRUMENTATION_CODE: -1" in instrument and observed["result"]=="PASS" and observed["uid"]==uid,instrument
    for field in ("udp_up","udp_down","udp_datagrams","tcp_up","tcp_down","tcp_eof"):
        assert observed[field]==origin[field],(field,observed,origin)
    return {"ordinary_android_uid":int(uid),"android":observed,"origin":origin}


@contextmanager
def rst(family):
    # Exact fixture-owned collision guard for the two controlled TCP endpoints.
    tool="iptables" if family==4 else "ip6tables"
    server,client=(SERVER4,CLIENT4) if family==4 else (SERVER6,CLIENT6)
    # Explicit host-only listener uses the fixture's scoped rule; the
    # Android product owns its own exact tuple. No competing guest mutation.
    cfg=["OUTPUT","-o","wan0","-s",server,"-d",client,"-p","tcp","--sport",str(PORT),
         "--tcp-flags","RST","RST","-j","DROP"]
    ns(SERVER,tool,"-I",*cfg)
    try:
        yield
    finally:
        ns(SERVER,tool,"-D",*cfg)


def detach_flags(profile):
    family,mode=PROFILES[profile]
    selected=["--mode",mode]
    if mode=="game2":
        selected += ["--game-fec","fixed6"]
    return family,mode,selected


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


def qualified_service(out,linux,android_client,android_library,dev,profile,net):
    family,mode,flags=detach_flags(profile)
    qos=["--client-priority","high","--packet-scheduler","small-strict"] if profile=="normal6" else []
    src,dst=(CLIENT4,SERVER4) if family==4 else (CLIENT6,SERVER6)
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
        guest("chmod","700",guest_dir+"/wbd-v4-client")
        guest("chmod","600",*[guest_dir+"/"+n for n in ("route-key.hex","password","cert.pem")])
        with rst(family), (out/"linux-server.log").open("w") as lf, (out/"android-root-client.log").open("w") as af:
            common=["--server-name",TLS_NAME]
            server=subprocess.Popen(["sudo","-n","ip","netns","exec",SERVER,
                "env","LD_LIBRARY_PATH="+str(linux),str(linux/"wbd-v4-server"),
                "--raw-interface","wan0","--local-ip",dst,"--local-port",str(PORT),
                "--tun-name",SERVER_TUN,"--tun-ipv4","10.66.0.1/24","--lease-pool",LEASES,
                "--route-key-hex-file",str(private/"route-key.hex"),"--users-file",str(private/"users.json"),
                "--tls-cert",str(private/"cert.pem"),"--tls-key",str(private/"key.pem"),*common,*flags],
                stdout=lf,stderr=subprocess.STDOUT)
            owners.callback(terminate,server)
            listening="V4_PUBLIC_GAME_MULTI_SERVER_READY" if mode=="game2" else "V4_PUBLIC_MULTI_SERVER_READY"
            wait_for(lambda:listening in (out/"linux-server.log").read_text(),18,"native Linux server never ready")
            command=["env",f"LD_LIBRARY_PATH={guest_dir}",f"{guest_dir}/wbd-v4-client",
                "--raw-interface",dev,"--local-ip",src,"--local-port","44100","--peer-ip",dst,"--peer-port",str(PORT),
                "--tun-name",TUN,"--auto-ip","--username","bench","--password-file",guest_dir+"/password",
                "--route-key-hex-file",guest_dir+"/route-key.hex","--installation-id-file",guest_dir+"/install",
                "--tls-verify-server","--tls-ca-pem",guest_dir+"/cert.pem",
                "--android-network-handle",net["network_handle"],"--android-route-uid",net["uid"],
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
            owners.callback(stop_client)
            ready="V4_ORIGINAL_GO_GAME_NATIVE_READY role=client" if mode=="game2" else "V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client"
            wait_for(lambda:ready in (out/"android-root-client.log").read_text(),25,"Android protected original client not ready")
            attach=f"peer_ip={dst} peer_port={PORT}"
            assert attach in (out/"android-root-client.log").read_text(),"real peer tuple not observed"
            alink=guest("ip","-o","link","show","dev",TUN)
            addr=guest("ip","-4","-o","addr","show","dev",TUN)
            lease,=re.findall(r"\binet (\d+\.\d+\.\d+\.\d+)/32",addr)
            assert ip_address(lease) in ip_network(LEASES),lease
            client_mtu,=map(int,re.findall(r"\bmtu (\d+)",alink))
            slink,=json.loads(ns(SERVER,"ip","-j","link","show","dev",SERVER_TUN))
            inner=min(client_mtu,slink["mtu"])
            running=(out/"android-root-client.log").read_text()
            assert "V4_PUBLIC_ANDROID_UID_ROUTE_INSTALLED" in running,running[-3200:]
            owned_route=next(l for l in running.splitlines() if "V4_PUBLIC_ANDROID_UID_ROUTE_INSTALLED" in l)
            outcome=app_exchange(out,lease,inner-28,net)
            stop_client()
            terminate(server)
            cls=(out/"android-root-client.log").read_text()
            sls=(out/"linux-server.log").read_text()
            assert client.returncode==server.returncode==0,(client.returncode,server.returncode,cls[-1000:],sls[-1000:])
            assert TUN not in guest("ip","-o","link","show") and SERVER_TUN not in ns(SERVER,"ip","-o","link","show")
            marker=f"carrier={mode} backend="
            android_applied,=re.findall(r"WBD_CLIENT_QOS_APPLIED server=false [^\n]*"+marker+r"(raw|l4)",cls)
            linux_applied,=re.findall(r"WBD_CLIENT_QOS_APPLIED server=true [^\n]*"+marker+r"(raw|l4)",sls)
            if qos:
                assert "WBD_CLIENT_QOS_APPLIED server=false priority=2 small=true carrier=normal" in cls
                assert "WBD_CLIENT_QOS_APPLIED server=true priority=2 small=true carrier=normal" in sls
            if mode=="game2":
                assert "V4_PUBLIC_GAME_FEC_APPLIED role=server lanes=2 mode=fixed profile=6" in sls
            return {"profile":profile,"family":family,"mode":mode,"android_lease":lease,"inner_mtu":inner,
                    "carriers":{"android":android_applied,"linux":linux_applied},"qos_flags":qos,
                    "origin_fixture_nat":False,"tcp_udp":outcome,
                    "stock_android_network":net,"production_selected_app_route":owned_route,
                    "production_route_stop":next(l for l in cls.splitlines() if "V4_PUBLIC_ANDROID_UID_ROUTE_REMOVED" in l),
                    "stop":{"android":stop_counts(cls),"linux":stop_counts(sls),"owned_tuns_removed":True}}


if __name__=="__main__":
    role,salt,mtu=sys.argv[1:]
    assert role=="origin"
    origin_endpoint(int(salt),int(mtu))
