"""H3053 real stock Android L3 TUN fixture. No cellular Network/App routing claim."""
import argparse
from contextlib import ExitStack, contextmanager
import fcntl
from ipaddress import ip_address, ip_network
import json
import os
from pathlib import Path
import re
import secrets
import selectors
import shlex
import signal
import socket
import struct
import subprocess
import sys
import tempfile
import zipfile

from m0_android_root_business import LEASES, PORT, SERVER_TUN, TLS_NAME, TUN, data, keys, stop_counts
from m0_android_root_dns_policy_check import witnessed_stock_root
from m0_android_root_fixture import (
    ORIGIN4, SERIAL, SERVER, adb, build_identity, emulator, guest, hosted, native_products, ns, owned_dhcp, wait_for, wire,
)
from m0_android_root_ipv6_routed_fixture import (
    ROUTER, ROUTER_WAN, ROUTED_PEER, SERVER_WAN, WAN_LL, phase_witness, routed_wire, terminate_owned,
)
from m0_android_root_managed_dns_check import source_locked_owner

OWNER_PACKAGE="org.wbdnext.rootclient.h3053"
CLIENT6="fd42:b0d:81::3"
ROUTER6="fd42:b0d:81::1"
GW_TUN="m0l3h"
CLIENT_DEV="m0l3"
SERVER_APP4="198.19.79.1"
ECHO=38197
TCP=38198
UDP=38199
CLIENT_PORT=44100
SOURCE6=ip_address(CLIENT6).packed
TARGET6=ip_address(ROUTED_PEER).packed


def rx_exact(stream,n):
    buf=bytearray()
    while len(buf)<n:
        part=stream.read(n-len(buf))
        if not part:
            raise EOFError
        buf.extend(part)
    return bytes(buf)


def stream_write(stream,packet):
    stream.write(struct.pack("!H",len(packet))+packet)
    stream.flush()


def packet_kind(packet,guest_to_host):
    if len(packet)<48 or packet[0]>>4!=6 or len(packet)!=40+int.from_bytes(packet[4:6],"big"):
        return None
    src,dst=(SOURCE6,TARGET6) if guest_to_host else (TARGET6,SOURCE6)
    if packet[8:24]!=src or packet[24:40]!=dst:
        return None
    sport,dport=struct.unpack_from("!HH",packet,40)
    if packet[6]==17 and (dport if guest_to_host else sport)==ECHO:
        return "udp"
    a,b=(CLIENT_PORT,PORT) if guest_to_host else (PORT,CLIENT_PORT)
    if packet[6]==6 and len(packet)>=60 and (sport,dport)==(a,b):
        flags=packet[53]
        if flags&2:
            return "syn_ack" if flags&16 else "syn"
        if flags&4:
            return "rst"
        return "tcp"
    return None


def relay():
    dev=os.open("/dev/net/tun",os.O_RDWR|os.O_CLOEXEC|os.O_NOFOLLOW)
    try:
        fcntl.ioctl(dev,0x400454CA,struct.pack("16sH22x",GW_TUN.encode(),0x9001))
        flow={leg:{kind:0 for kind in ("udp","syn","syn_ack","tcp","rst")} for leg in ("up","down")}
        source=os.fdopen(0,"rb",buffering=0,closefd=False)
        sink=sys.stdout.buffer
        signal.signal(signal.SIGTERM,lambda *_:sys.exit(0))
        signal.signal(signal.SIGINT,lambda *_:sys.exit(0))
        print("OWNED_HOST_L3_READY",file=sys.stderr,flush=True)
        try:
            with selectors.DefaultSelector() as wait:
                wait.register(0,selectors.EVENT_READ,"up")
                wait.register(dev,selectors.EVENT_READ,"down")
                while True:
                    for key,_ in wait.select(timeout=3):
                        up=key.data=="up"
                        if up:
                            n,=struct.unpack("!H",rx_exact(source,2))
                            if not 40<=n<=2048:
                                raise ValueError("bounded owned L3 frame")
                            packet=rx_exact(source,n)
                        else:
                            packet=os.read(dev,2048)
                        kind=packet_kind(packet,up)
                        if not kind:
                            continue
                        if up:
                            if os.write(dev,packet)!=len(packet):
                                raise IOError("incomplete L3 injection")
                        else:
                            stream_write(sink,packet)
                        flow[key.data][kind]+=1
        except (EOFError,BrokenPipeError):
            pass
        finally:
            print(json.dumps({"l3_ipv6_byte_zero":flow}),file=sys.stderr,flush=True)
    finally:
        os.close(dev)


def owned_endpoint(role,token=""):
    if role=="echo6":
        assert re.fullmatch(r"[a-f0-9]{16}",token)
        with socket.socket(socket.AF_INET6,socket.SOCK_DGRAM) as s:
            s.setsockopt(socket.IPPROTO_IPV6,socket.IPV6_V6ONLY,1)
            s.bind((ROUTED_PEER,ECHO))
            s.settimeout(15)
            print("READY",flush=True)
            body,peer=s.recvfrom(32)
            assert body==token.encode() and ip_address(peer[0])==ip_address(CLIENT6)
            assert s.sendto(body,peer)==16
        print("EXACT_ECHO6",flush=True)
        return
    assert role=="origin4"
    with socket.socket() as tcp,socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as udp:
        tcp.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)
        tcp.bind((ORIGIN4,TCP));tcp.listen(4);tcp.settimeout(18)
        udp.bind((ORIGIN4,UDP));udp.settimeout(7)
        print("READY",flush=True)
        conn,peer=tcp.accept()
        with conn:
            conn.settimeout(10)
            with conn.makefile("rb") as reader:
                up=reader.read(8194)
            assert peer[0]==SERVER_APP4 and up==data(8193,11)
            conn.sendall(data(4099,19));conn.shutdown(socket.SHUT_WR)
        for i,n in enumerate((61,1201)):
            packet,peer=udp.recvfrom(1400)
            assert peer[0]==SERVER_APP4 and packet==data(n,31+i)
            assert udp.sendto(bytes(x^0x5a for x in packet),peer)==n
        print("EXACT_TCP_EOF_AND_UDP",flush=True)


@contextmanager
def endpoint(out,label,opt,*args):
    path=out/(label+"-runner-only.log")
    with path.open("w",encoding="utf-8") as log:
        proc=subprocess.Popen(["sudo","-n","ip","netns","exec",opt,sys.executable,"-B","-u",
            str(Path(__file__).resolve()),label,*args],stdout=log,stderr=subprocess.STDOUT)
        try:
            wait_for(lambda:proc.poll() is None and "READY\n" in path.read_text(),8,"owned L3 endpoint not listening")
            yield proc,path
        finally:
            terminate_owned(proc)


@contextmanager
def rule(family,host_prefix,interface,address,table,pref,*,bound=False):
    add=["ip",family,"route","add",host_prefix,"dev",interface,"src",address,"table",table]
    selector=["pref",pref,"to",host_prefix,"uidrange","0-0"]
    if bound:
        selector+=["oif",interface]
    selector+=["lookup",table]
    guest(*add)
    try:
        guest("ip",family,"rule","add",*selector)
        try:
            yield
        finally:
            guest("ip",family,"rule","del",*selector)
    finally:
        guest("ip",family,"route","del",*add[4:])


@contextmanager
def l3_wire(out,helper,receipt):
    guest_log=out/"stock-l3-runner-only.log"
    host_log=out/"host-relay-runner-only.log"
    with guest_log.open("w") as stderr, host_log.open("w") as hstderr:
        a=subprocess.Popen(["adb","-s",SERIAL,"shell","-T",shlex.join((helper,"relay"))],
                           stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=stderr)
        host_proc=None
        try:
            wait_for(lambda:a.poll() is None and "OWNED_GUEST_L3_READY" in guest_log.read_text(),7,
                     "stock guest did not open its actual no-MAC test TUN")
            host_proc=subprocess.Popen(["sudo","-n","ip","netns","exec",ROUTER,sys.executable,
                "-B","-u",str(Path(__file__).resolve()),"relay"],stdin=a.stdout,stdout=a.stdin,stderr=hstderr)
            a.stdin.close();a.stdout.close()
            wait_for(lambda:host_proc.poll() is None and "OWNED_HOST_L3_READY" in host_log.read_text(),7,
                     "owned Linux relay did not open its actual L3 test TUN")
            g=guest("ip","-o","link","show","dev",CLIENT_DEV)
            host_link=ns(ROUTER,"ip","-o","link","show","dev",GW_TUN)
            stock=guest("cat",f"/sys/class/net/{CLIENT_DEV}/type")
            host_type=ns(ROUTER,"cat",f"/sys/class/net/{GW_TUN}/type").strip()
            receipt["link_types"]={"guest_arphrd_none":stock=="65534" and "link/none" in g,
                                   "host_arphrd_none":host_type=="65534" and "link/none" in host_link}
            assert all(receipt["link_types"].values()),"not a real ARPHRD_NONE path"
            guest("ip","link","set",CLIENT_DEV,"mtu","1500","up")
            guest("ip","-6","addr","add",CLIENT6+"/64","dev",CLIENT_DEV,"nodad")
            ns(ROUTER,"ip","link","set",GW_TUN,"mtu","1500","up")
            ns(ROUTER,"ip","-6","addr","add",ROUTER6+"/64","dev",GW_TUN,"nodad")
            ns(SERVER,"ip","-6","route","add",CLIENT6+"/128","via",WAN_LL,"dev",SERVER_WAN,"src",ROUTED_PEER)
            with rule("-6",ROUTED_PEER+"/128",CLIENT_DEV,CLIENT6,"19879","9570"):
                route=guest("ip","-o","-6","route","get",ROUTED_PEER)
                receipt["kernel_selected_real_l3_route"]=f"dev {CLIENT_DEV}" in route and f"src {CLIENT6}" in route
                assert receipt["kernel_selected_real_l3_route"]
                yield
        finally:
            if host_proc is not None:
                terminate_owned(host_proc)
            terminate_owned(a)
            for row in host_log.read_text(encoding="utf-8").splitlines():
                if row.startswith('{"l3_ipv6_byte_zero":'):
                    receipt["wire"]=json.loads(row)["l3_ipv6_byte_zero"]


@contextmanager
def scoped_server_rst():
    spec=["OUTPUT","-o",SERVER_WAN,"-s",ROUTED_PEER,"-d",CLIENT6,"-p","tcp",
          "--sport",str(PORT),"--tcp-flags","RST","RST","-j","DROP"]
    ns(SERVER,"ip6tables","-I",*spec)
    try:
        yield
    finally:
        ns(SERVER,"ip6tables","-D",*spec)


def prepare_ipv4_endpoint():
    # Actual server-side application route uses the same carrier NIC. The
    # original wire creates a Wi-Fi-side /32 solely for its normal fixtures.
    ns(SERVER,"ip","-4","addr","add",SERVER_APP4+"/24","dev",SERVER_WAN)
    ns(ROUTER,"ip","-4","addr","add",ORIGIN4+"/24","dev",ROUTER_WAN)
    assert "dev wan0" in ns(SERVER,"ip","-4","route","show",ORIGIN4+"/32")
    ns(SERVER,"ip","-4","route","del",ORIGIN4+"/32","dev","wan0")
    ns(SERVER,"ip","-4","route","add",ORIGIN4+"/32","dev",SERVER_WAN,"src",SERVER_APP4)
    route=ns(SERVER,"ip","-4","route","get",ORIGIN4)
    assert f"dev {SERVER_WAN}" in route and f"src {SERVER_APP4}" in route


def native(out,linux,android,helper,case):
    with tempfile.TemporaryDirectory() as td, ExitStack() as hold:
        private=Path(td);keys(private)
        guest_dir="/data/local/tmp/h3053-native-"+secrets.token_hex(5)
        guest("mkdir","-m","700",guest_dir)
        assert re.fullmatch(r"/data/local/tmp/h3053-native-[a-f0-9]{10}",guest_dir)
        hold.callback(guest,"rm","-rf",guest_dir)
        for root,name in ((android,"wbd-v4-client"),(android,"libwbd_engine.so"),
                          (private,"route-key.hex"),(private,"password"),(private,"cert.pem")):
            adb("push",root/name,guest_dir+"/"+name,timeout=35)
        guest("chmod","700",guest_dir+"/wbd-v4-client")
        guest("chmod","600",*(guest_dir+"/"+n for n in ("route-key.hex","password","cert.pem")))
        hold.enter_context(scoped_server_rst())
        sl=hold.enter_context((out/"linux-server.log").open("w",encoding="utf-8"))
        server=subprocess.Popen(["sudo","-n","ip","netns","exec",SERVER,
            "env","LD_LIBRARY_PATH="+str(linux),str(linux/"wbd-v4-server"),
            "--raw-interface",SERVER_WAN,"--local-ip",ROUTED_PEER,"--local-port",str(PORT),
            "--tun-name",SERVER_TUN,"--tun-ipv4","10.66.0.1/24","--lease-pool",LEASES,
            "--route-key-hex-file",str(private/"route-key.hex"),"--users-file",str(private/"users.json"),
            "--tls-cert",str(private/"cert.pem"),"--tls-key",str(private/"key.pem"),
            "--server-name",TLS_NAME,"--mode","normal"],stdout=sl,stderr=subprocess.STDOUT)
        def stop_server():
            if server.poll() is None:
                server.send_signal(signal.SIGTERM)
                server.wait(20)
            case["linux_exit_code"]=server.returncode
        hold.callback(stop_server)
        wait_for(lambda:"V4_PUBLIC_MULTI_SERVER_READY" in (out/"linux-server.log").read_text(),20,
                 "exact Ethernet Linux peer did not open")
        af=hold.enter_context((out/"android-root-client.log").open("w",encoding="utf-8"))
        args=["env","LD_LIBRARY_PATH="+guest_dir,guest_dir+"/wbd-v4-client",
            "--raw-interface",CLIENT_DEV,"--local-port",str(CLIENT_PORT),"--peer-ip",ROUTED_PEER,
            "--peer-port",str(PORT),"--tun-name",TUN,"--auto-ip","--username","bench",
            "--password-file",guest_dir+"/password","--route-key-hex-file",guest_dir+"/route-key.hex",
            "--installation-id-file",guest_dir+"/install","--tls-verify-server",
            "--tls-ca-pem",guest_dir+"/cert.pem","--server-name",TLS_NAME,"--mode","normal"]
        # Standalone native only: never supply a manufactured ConnectivityManager
        # handle, and do not install the production selected-App guard here.
        child=subprocess.Popen(["adb","-s",SERIAL,"shell","echo $$ > "+guest_dir+"/pid; exec "+shlex.join(args)],
                               stdout=af,stderr=subprocess.STDOUT)
        def stop_client():
            if child.poll() is None:
                pid=guest("cat",guest_dir+"/pid")
                assert pid.isdecimal()
                guest("kill","-TERM",pid)
                child.wait(20)
            case["android_exit_code"]=child.returncode
        hold.callback(stop_client)
        def ready():
            if child.poll() is not None:
                case["cold_exit_before_ready"]=child.returncode
                raise RuntimeError("Android standalone native process exited before readiness")
            text=(out/"android-root-client.log").read_text()
            return "V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client Rust_owner=active real_raw_tun=1" in text
        try:
            wait_for(ready,28,"native stock L3 cold path did not reach readiness")
            cls=(out/"android-root-client.log").read_text()
            case["product_l3_marker"]="COLD_IPV6_LINK role=client class=NATIVE_L3" in cls
            case["product_cold_fd_open"]="COLD_IPV6_OPEN_READY role=client" in cls
            case["original_tls_lease_and_native_ready"]=True
            assert case["product_l3_marker"] and case["product_cold_fd_open"]
            lease,=re.findall(r"\binet (\d+\.\d+\.\d+\.\d+)/32",guest("ip","-4","-o","addr","show","dev",TUN))
            assert ip_address(lease) in ip_network(LEASES)
            assert "V4_PUBLIC_ANDROID_UID_ROUTE_INSTALLED" not in cls
            case["no_selected_app_route_claim"]=True
            with rule("-4",ORIGIN4+"/32",TUN,lease,"19878","9571",bound=True), endpoint(out,"origin4",ROUTER) as (app,log):
                # A single controlled IPv4 /32 for a rooted, device-bound
                # test socket is not the application's normal UID router.
                result=guest(helper,"business4",lease,timeout=30)
                case["ipv4_tcp_bytes_eof"]="OWNED_L3_V4_TCP_BYTES_EOF_PASS" in result
                case["ipv4_udp_two_sizes"]="OWNED_L3_V4_UDP_TWO_SIZES_PASS" in result
                case["ipv4_peer_app_bytes"]=app.wait(8)==0 and "EXACT_TCP_EOF_AND_UDP" in log.read_text()
                assert all(case[k] for k in ("ipv4_tcp_bytes_eof","ipv4_udp_two_sizes","ipv4_peer_app_bytes"))
            stop_client();stop_server()
            cls=(out/"android-root-client.log").read_text()
            sls=(out/"linux-server.log").read_text()
            case["owned_stop_joined"]=stop_counts(cls)["joined_reader"] and stop_counts(sls)["joined_reader"]
            case["linux_l4"]="backend=l4" in sls
            case["tuns_removed"]=TUN not in guest("ip","-o","link","show") and SERVER_TUN not in ns(SERVER,"ip","-o","link","show")
            assert case["android_exit_code"]==case["linux_exit_code"]==0 and case["owned_stop_joined"]
            assert case["linux_l4"] and case["tuns_removed"]
        finally:
            case["typed_startup"]=phase_witness(out)


def main(opts):
    hosted()
    source=os.environ["WBD_ANDROID_ARTIFACT_SOURCE"]
    assert opts.expected_source==source and re.fullmatch(r"[0-9a-f]{40}",source)
    opts.out.mkdir(parents=True,exist_ok=False)
    assert not opts.receipt.exists()
    report={"schema":"M0_ANDROID_STOCK_L3_IPV6_V1","source":source,"harness":os.environ["GITHUB_SHA"],
            "scope":"STOCK_ANDROID_36_STANDALONE_NO_MAC_NOT_CELLULAR_NETWORK",
            "physical_cellular_or_root_manager":"NOT_RUN","status":"FAIL"}
    stage="EXACT_PRODUCT_INPUTS"
    try:
        android=opts.android_native.resolve(strict=True)
        linux=opts.linux_native.resolve(strict=True)
        hashes=native_products(android,linux,source,replay_inputs=opts.replay_inputs)
        with wire("wifi"),routed_wire(),owned_dhcp(opts.out),emulator(opts.out,medium="wifi",classic_wifi=True,api=36):
            stage="SIGNED_OWNER_IDENTITY"
            build_identity(api=36)
            source_locked_owner(opts.owner_apk.resolve(strict=True),source,hashes,OWNER_PACKAGE)
            with witnessed_stock_root(report),ExitStack() as hold:
                stage="REAL_STOCK_NO_MAC_L3"
                helper="/data/local/tmp/h3053-l3-"+secrets.token_hex(5)
                hold.callback(guest,"rm","-f",helper)
                adb("push",opts.probe.resolve(strict=True),helper,timeout=25)
                guest("chmod","700",helper)
                report["l3"]={}
                with l3_wire(opts.out,helper,report["l3"]):
                    stage="ACTUAL_L3_V6_ECHO"
                    nonce=secrets.token_hex(8)
                    with endpoint(opts.out,"echo6",SERVER,nonce) as (p,echo):
                        assert guest(helper,"echo6",nonce,timeout=10)=="OWNED_L3_V6_ECHO_PASS"
                        assert p.wait(6)==0 and "EXACT_ECHO6" in echo.read_text()
                    report["l3"]["pre_cold_real_ip6_echo"]=True
                    stage="ORIGINAL_L3_COLD_AND_IPV4_BUSINESS"
                    prepare_ipv4_endpoint()
                    report["native"]={}
                    native(opts.out,linux,android,helper,report["native"])
                stage="ACTUAL_V6_WIRE_COUNTERS"
                witness=report["l3"]["wire"]
                assert witness["up"]["udp"]>0 and witness["down"]["udp"]>0
                assert witness["up"]["syn"]>0 and witness["down"]["syn_ack"]>0
                assert witness["up"]["tcp"]>0 and witness["down"]["tcp"]>0
                assert all(v["rst"]==0 for v in witness.values())
            assert guest("id","-u")=="2000" and guest("getenforce")=="Enforcing"
        report["adb_uid_after"]=2000
        report["status"]="PASS"
        stage="COMPLETE"
    except (AssertionError,KeyError,RuntimeError,TimeoutError,OSError,ValueError,zipfile.BadZipFile,
            subprocess.TimeoutExpired) as exc:
        (opts.out/"l3-private-failure.log").write_text(repr(exc),encoding="utf-8")
    finally:
        report["stage"]=stage
        opts.receipt.write_text(json.dumps(report,indent=2)+"\n",encoding="utf-8")
    print("M0_ANDROID_STOCK_L3",report["status"],stage)
    return 0 if report["status"]=="PASS" else 1


if __name__=="__main__":
    if sys.argv[1:]==["relay"]:
        relay()
    elif sys.argv[1:]==["origin4"]:
        owned_endpoint("origin4")
    elif len(sys.argv)==3 and sys.argv[1]=="echo6":
        owned_endpoint("echo6",sys.argv[2])
    else:
        p=argparse.ArgumentParser(description=__doc__)
        p.add_argument("--android-native",type=Path,required=True)
        p.add_argument("--linux-native",type=Path,required=True)
        p.add_argument("--owner-apk",type=Path,required=True)
        p.add_argument("--expected-source",required=True)
        p.add_argument("--replay-inputs",type=Path,required=True)
        p.add_argument("--probe",type=Path,required=True)
        p.add_argument("--out",type=Path,required=True)
        p.add_argument("--receipt",type=Path,required=True)
        raise SystemExit(main(p.parse_args()))
