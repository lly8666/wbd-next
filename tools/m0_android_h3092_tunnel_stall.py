"""Isolated H3090 Range traffic + literal inner ICMP during Normal Fixed6/Off."""
from contextlib import ExitStack, contextmanager
import hashlib
import json
import os
from pathlib import Path
import re
import shlex
import socketserver
import subprocess
import sys
import tempfile
import time
import zipfile

import m0_android_root_fixture as f
from m0_android_dns_socket_owner import own_advertised_dns
from m0_android_h3090_system_tun_check import PKG, TUN, route, system_rows
from m0_android_root_business import PORT, SERVER_TUN, TRAFFIC_CLASS, android_network, instrumentation_fields
from m0_android_root_fec_switch import ready, start
from m0_android_root_managed_dns_check import EXCLUDED_PACKAGE, ManagedZone, managed_wire
from m0_android_root_route_qualification import stock_identity
from m0_android_system_dns_qualify import carrier_reset, kernel_owner
from m0_outer_listen_linux import NAME as TLS_NAME, keys

PEER="10.66.0.1"
BYTES=512*1024
SEGMENT=b"Z"*16384
RANGE_PORT=45936
RECORD=Path("h3092-android-tunnel-stall.json")

class RangeOrigin(socketserver.StreamRequestHandler):
    def handle(self):
        self.connection.settimeout(5)
        try:
            if self.rfile.readline(160)!=b"GET /owned-media HTTP/1.1\r\n":return
            ran=None
            for _ in range(16):
                line=self.rfile.readline(160)
                if line in (b"",b"\r\n"):break
                hit=re.fullmatch(br"Range: bytes=(\d+)-(\d+)\r\n",line)
                if hit:ran=tuple(map(int,hit.groups()))
            if ran is None or ran[1]-ran[0]+1!=BYTES or not 0<=ran[0]<ran[1]<2097152:return
            self.wfile.write((f"HTTP/1.1 206 Partial Content\r\nContent-Length: {BYTES}\r\n"
                f"Content-Range: bytes {ran[0]}-{ran[1]}/2097152\r\nConnection: close\r\n\r\n").encode())
            for _ in range(BYTES//len(SEGMENT)):
                self.wfile.write(SEGMENT)
                time.sleep(.023)
            print("RANGE_COMPLETE",flush=True)
        except OSError:
            print("RANGE_INTERRUPTED",flush=True)

def origin():
    class Owned(socketserver.ThreadingTCPServer):
        allow_reuse_address=True
        daemon_threads=True
    with Owned((f.ORIGIN4,RANGE_PORT),RangeOrigin) as service:
        print("OWNED_RANGE_READY",flush=True)
        service.serve_forever(.3)

def ping(count):
    # The stock Android IPv4-only ping binary lacks iputils host's -4 switch.
    # The fixed numeric IPv4 address and -n guarantee no hostname lookup.
    p=f.call(["adb","-s",f.SERIAL,"shell","ping","-n","-D","-c",str(count),"-i","1","-W","1",PEER],
             check=False,timeout=count+12)
    text=p.stdout+p.stderr
    m=re.search(r"(?m)^(\d+) packets transmitted, (\d+)(?: packets)? received",text)
    assert m and int(m[1])==count, ("not a complete IPv4 ICMP probe",text[-380:])
    seq=sorted({int(x) for x in re.findall(r"(?m)bytes from 10\.66\.0\.1: icmp_seq[= ](\d+)",text)})
    assert len(seq)==int(m[2]),(seq,text[-420:])
    # Toybox/iputils start at seq 1; healthy control also checks this.
    assert not seq or 1<=seq[0]<=seq[-1]<=count,(seq,count)
    best=gap=0
    for i in range(1,count+1):
        gap=0 if i in seq else gap+1
        best=max(best,gap)
    return {"sent":count,"received":len(seq),"longest_gap":best,"missing":[i for i in range(1,count+1) if i not in seq]}

@contextmanager
def test_client(work,guest,net,keysdir,zone,mode):
    args=["env","LD_LIBRARY_PATH="+guest,guest+"/wbd-v4-client","--raw-interface",net["network_ifname"],
          "--local-ip",f.CLIENT4,"--local-port","44631","--peer-ip",f.SERVER4,"--peer-port",str(PORT),
          "--outer-mtu","1350","--tun-name",TUN,"--auto-ip","--username","bench",
          "--password-file",guest+"/password","--route-key-hex-file",guest+"/route-key.hex",
          "--installation-id-file",guest+"/install","--tls-verify-server","--tls-ca-pem",guest+"/cert.pem",
          "--server-name",TLS_NAME,"--android-network-handle",net["network_handle"],
          "--android-route-all-apps","--android-route-exclude-appids",net["exclusions"],"--android-root-system-tun",
          "--android-system-dns-managed","--outer-repair","on","--mode","fec-fixed" if mode=="fixed6" else "normal",*zone.flags(guest)]
    if mode=="fixed6":args+=["--fec-profile","6"]
    log=work/"client.log"
    pid=guest+"/pid"
    with log.open("w") as out:
        proc=subprocess.Popen(["adb","-s",f.SERIAL,"shell",f"echo $$ > {pid}; exec "+shlex.join(args)],
                              stdout=out,stderr=subprocess.STDOUT)
        try:
            ready(proc,log,"V4_ORIGINAL_GO_CLIENT_NATIVE_READY",seconds=45)
            kernel_owner(True)
            system_rows(True)
            assert "V4_PUBLIC_ANDROID_SYSTEM_TUN_READY" in log.read_text()
            ip=f.guest("ip","-4","-o","addr","show","dev",TUN)
            lease=re.search(r"\binet (10\.66\.0\.\d+)/32",ip)
            assert lease,"authenticated lease missing"
            yield proc,log,lease[1]
        finally:
            if proc.poll() is None:
                owner=f.guest("cat",pid)
                assert owner.isdecimal()
                f.guest("kill","-TERM",owner)
                proc.wait(timeout=25)
        assert proc.returncode==0
        kernel_owner(False)
        system_rows(False)

def main():
    product=os.environ["PRODUCT"]
    mode=os.environ["H3092_MODE"]
    assert mode in ("fixed6","off")
    work=Path(os.environ["RUNNER_TEMP"])/"h3092-stall"
    work.mkdir(mode=0o700)
    apk=Path("candidate/WBD-Root-0.3090-amd64.apk").resolve(strict=True)
    peer=Path("linux-peer").resolve(strict=True)
    row={"result":"INVALID_TEST","stage":"EXACT_SIGNED_APK","product":product,"mode":mode,
         "scope":"AOSP36_OWNED_WIFI_ROOT_SYSTEM_TUN_IPV4_STOCK","field_sim_phone_cdn":"NOT_RUN"}
    try:
        f.hosted()
        manifest=json.loads(Path("candidate/source.json").read_text())
        assert manifest["source_sha"]==product and manifest["go_arch"]=="amd64"
        with zipfile.ZipFile(apk) as z:
            prefix="assets/native-amd64/"
            assert z.read(prefix+"SOURCE").decode().strip()==product
            for n,archive in (("wbd-v4-client","wbd-v4-client-amd64"),("libwbd_engine.so","libwbd_engine-amd64.so")):
                data=z.read(prefix+archive)
                assert hashlib.sha256(data).hexdigest()==manifest["sha256"][n]
                (work/n).write_bytes(data)
        k=work/"keys";k.mkdir(mode=0o700);keys(k)
        row["stage"]="STOCK_AND_OWNED_TOPOLOGY"
        with managed_wire(),own_advertised_dns(work,managed_fixture=True) as (dhcp,_),f.emulator(work,"wifi",True,api=36):
            f.adb("install","-r",apk,timeout=65)
            f.guest("wm","dismiss-keyguard")
            keeper=stock_identity(PKG)
            with f.root_guest() as enforcing,ExitStack() as live,carrier_reset(4):
                assert enforcing=="Enforcing"
                f.guest("settings","put","global","private_dns_mode","off")
                link=f.witness_links({},dhcp,require_ipv6=True,medium="wifi")
                with tempfile.TemporaryDirectory() as td:
                    tmp=Path(td)
                    b=tmp/"excluded";b.mkdir()
                    net=android_network(work,tmp,link["guest_iface"],"wifi")
                    exclude=android_network(work,b,link["guest_iface"],"wifi",EXCLUDED_PACKAGE)
                    assert len({keeper,int(net["uid"]),int(exclude["uid"])})==3
                    net["exclusions"]=",".join(map(str,sorted((keeper,int(exclude["uid"])))))
                guest="/data/local/tmp/wbd-h3092-test"
                f.guest("mkdir","-m","700",guest)
                live.callback(f.guest,"rm","-rf",guest)
                for n in ("wbd-v4-client","libwbd_engine.so","password","route-key.hex","cert.pem"):
                    f.adb("push",work/n if (work/n).is_file() else k/n,guest+"/"+n,timeout=25)
                    f.guest("chmod","700" if n=="wbd-v4-client" else "600",guest+"/"+n)
                a=work/"origin.log"
                origin_process=start(live,["sudo","-n","ip","netns","exec",f.ORIGIN,sys.executable,"-u",
                       str(Path(__file__).resolve()),"--owned-range"],a)
                ready(origin_process,a,"OWNED_RANGE_READY")
                slog=work/"server.log"
                server=start(live,["sudo","-n","ip","netns","exec",f.SERVER,"env","LD_LIBRARY_PATH="+str(peer),
                    str(peer/"wbd-v4-server"),"--raw-interface","wan0","--local-ip",f.SERVER4,"--local-port",str(PORT),
                    "--tun-name",SERVER_TUN,"--tun-ipv4",PEER+"/24","--lease-pool","10.66.0.128/25",
                    "--route-key-hex-file",str(k/"route-key.hex"),"--users-file",str(k/"users.json"),
                    "--tls-cert",str(k/"cert.pem"),"--tls-key",str(k/"key.pem"),"--server-name",TLS_NAME,"--mode","shared"],slog)
                ready(server,slog,"V4_PUBLIC_MIXED_MULTI_SERVER_READY")
                zone_dir=work/"dns";zone_dir.mkdir()
                zone=ManagedZone(zone_dir,"tunnel")
                row["stage"]="BASELINE_INNER_ICMP"
                with zone.authorities(),test_client(work,guest,net,k,zone,mode) as (owner,clog,lease):
                    rc,path,_=route(net,"-4",PEER)
                    assert rc==0 and f"dev {TUN} " in (path+" "),path
                    row["confirmed_ipv4_endpoint_route"]="OWNED_DEFAULT_TUN"
                    row["idle_ping"]=ping(5)
                    assert row["idle_ping"]["received"]>=4,row["idle_ping"]
                    taplog=work/"server-inner-icmp.log"
                    tap=start(live,["sudo","-n","ip","netns","exec",f.SERVER,"tcpdump","-i",SERVER_TUN,
                       "-n","-tt","-l","-s","96","icmp and host "+PEER+" and host "+lease],taplog)
                    ready(tap,taplog,"listening on",seconds=8)
                    row["stage"]="ORDINARY_APP_RANGE_AND_ICMP"
                    log=work/"fixture-app.log"
                    load=start(live,["adb","-s",f.SERIAL,"shell","am","instrument","-w","-r","-e","phase","h3092-stall-load",
                       "-e","lease",lease,TRAFFIC_CLASS],log)
                    ready(load,log,"INSTRUMENTATION_STATUS: h3092_load=ACTIVE",seconds=18)
                    t0=time.time()
                    row["during_ping"]=ping(40)
                    t1=time.time()
                    assert load.wait(18)==0
                    io=instrumentation_fields(log.read_text())
                    assert io.get("result")=="PASS" and io.get("uid")==net["uid"],log.read_text()[-650:]
                    row["ordinary_uid_load"]={k:int(io[k]) for k in ("load_bytes","load_ranges","load_errors","load_max_range_ms")}
                    row["ordinary_uid_load"]["first_errors_at_ms"]=io["load_first_error"]
                    row["ordinary_uid_load"]["origin_ranges_complete"]=a.read_text().count("RANGE_COMPLETE")
                    row["ordinary_uid_load"]["origin_ranges_interrupted"]=a.read_text().count("RANGE_INTERRUPTED")
                    assert row["ordinary_uid_load"]["load_bytes"]>=512*1024 or row["ordinary_uid_load"]["load_errors"]>=6
                    window=[l for l in taplog.read_text().splitlines()
                            if re.match(r"^\d+\.\d+ ",l) and t0-.1<=float(l.split()[0])<=t1+.1]
                    row["server_tun_icmp"]={"requests":sum("echo request" in l for l in window),
                       "replies":sum("echo reply" in l for l in window)}
                    assert row["server_tun_icmp"]["requests"]>=row["during_ping"]["received"],row["server_tun_icmp"]
                    row["client_native_liveness"]={"samples":clog.read_text().count("V4_PUBLIC_ANDROID_LIVE"),
                         "handoffs":clog.read_text().count("V4_PUBLIC_GO_RX_HANDOFF role=client"),
                         "old_terminal":clog.read_text().count("V4_PUBLIC_PATH_OLD_TERMINATED"),
                         "process_alive":owner.poll() is None}
                    row["recovery_ping"]=ping(4)
                row["owned_rules_removed_after_stop"]=True
                long_gap=row["during_ping"]["longest_gap"]>=3
                io_errors=row["ordinary_uid_load"]["load_errors"]
                row["result"]=("ICMP_AND_APP_STALL_CANDIDATE" if long_gap and io_errors else
                    "ICMP_GAP_ONLY" if long_gap else "APP_ERRORS_WITHOUT_PROLONGED_ICMP_GAP" if io_errors else "NOT_REPRODUCED")
                row["stage"]="PROOF_COMPLETE"
    except Exception as e:
        row["error"]=str(e)[:1100]
    finally:
        RECORD.write_text(json.dumps(row,indent=2)+"\n")
        print("H3092_ANDROID_STALL",json.dumps(row),flush=True)
    return int(row["result"]=="INVALID_TEST")

if __name__=="__main__":
    if len(sys.argv)==2 and sys.argv[1]=="--owned-range":origin()
    else:raise SystemExit(main())
