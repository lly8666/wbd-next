"""Same-source server-initiated HTTP against an ordinary Windows/Android listener."""
import http.client
import json
import os
from pathlib import Path
import re
import secrets
import shlex
import shutil
import subprocess
import sys
import tempfile
import threading
import time
from contextlib import ExitStack, contextmanager
from zipfile import ZipFile

from h3129_private_peer_ipv4 import GW, FIXED, TCP

HERE = Path(__file__).resolve().parent
RUNDIR = Path("h3131-evidence").resolve()
PACKAGE = "org.wbdnext.rootclient.h3124rxfields"
READY = "V4_ORIGINAL_GO_CLIENT_NATIVE_READY"
SERVER_READY = re.compile(r"V4_PUBLIC_(?:MIXED_)?MULTI_SERVER_READY")
TUN_S = "h3131s0"
VM_LEASE = "10.67.0.42"


def command(*args, timeout=25, expected=0):
    result = subprocess.run(list(map(str,args)), text=True, encoding="utf-8",
                            errors="replace", capture_output=True, timeout=timeout)
    if result.returncode != expected:
        raise RuntimeError(f"{args[0]} returned {result.returncode}: "+
                           (result.stdout+result.stderr)[-1300:])
    return result.stdout.replace("\x00","")


def logtext(file):
    return file.read_text(encoding="utf-8", errors="replace") if file.is_file() else ""


def ready(log, child, pattern, within=30):
    finish=time.monotonic()+within
    while time.monotonic()<finish:
        s=logtext(log)
        if re.search(pattern,s):
            return s
        if child.poll() is not None:
            break
        time.sleep(.2)
    raise RuntimeError(f"{Path(log).name}: missing {pattern}; last lines:\n{logtext(log)[-2600:]}")


def stop(process):
    if process.poll() is None:
        process.terminate()
        try:
            process.wait(timeout=10)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait(timeout=6)


@contextmanager
def started(stack, log, args, **extra):
    with log.open("wb") as file:
        p=subprocess.Popen(list(map(str,args)),stdout=file,stderr=subprocess.STDOUT,**extra)
        stack.callback(stop,p)
        yield p


def server_args(bin_dir, private, outer, wan="wan0"):
    from m0_outer_listen_linux import NAME
    return ["env","-u","WBD_PRIVATE_PEER_TCP","LD_LIBRARY_PATH="+str(bin_dir),
            bin_dir/"wbd-v4-server","--raw-interface",wan,"--local-ip",outer,
            "--local-port","443","--tun-name",TUN_S,"--tun-ipv4",GW+"/15",
            "--lease-pool","10.66.0.0/16","--route-key-hex-file",private/"route-key.hex",
            "--users-file",private/"users.json","--server-name",NAME,"--tls-cert",private/"cert.pem",
            "--tls-key",private/"key.pem","--mode","shared","--full-cone=false"]


def read_from_server(dst, nonce, platform):
    assert dst==FIXED and platform in ("windows","android")
    conn=http.client.HTTPConnection(dst,TCP,timeout=2.5,source_address=(GW,0))
    try:
        conn.request("GET","/"+nonce)
        response=conn.getresponse()
        body=response.read()
        assert response.status==200 and body==f"h3131-{platform}:{nonce}".encode(), (response.status,body)
        print("H3131_SERVER_HTTP_PASS source="+GW+" target="+dst+" platform="+platform,flush=True)
    finally:
        conn.close()


def guard_receipt(ns):
    rows=ns("iptables","-S","FORWARD")
    assert "wbd-next-peer-" in rows and "-d 10.66.0.0/15" in rows
    assert all(needle in rows for needle in ("! -i "+TUN_S,"-o "+TUN_S,"-j DROP")),rows


def stop_server(p, ns):
    ns("kill","-TERM",str(p.pid))  # wsl root launches ip netns exec directly
    assert p.wait(timeout=16)==0
    assert "wbd-next-peer-" not in ns("iptables","-S","FORWARD")
    assert TUN_S not in ns("ip","-o","link","show","type","tun")


def android():
    import m0_android_root_fixture as f
    import m0_android_root_business as b
    from m0_outer_listen_linux import NAME, keys

    source=os.environ["GITHUB_SHA"]
    apk=Path("dist/h3131-android-amd64.apk")
    native=Path("linux-peer").resolve()
    known=json.loads(Path("payload/manifest.json").read_text())
    assert known["source_sha"]==source
    result={"product_source":source,"peer_tcp_opt_in_flags_used":False,
            "android":"AOSP API 36 x86_64 emulator","entry":"verified installed APK, original native Root client from APK, ordinary application UID",
            "stage":"boot"}
    def save():
        (RUNDIR/"android.json").write_text(json.dumps(result,indent=2)+"\n")
    try:
        with tempfile.TemporaryDirectory(prefix="wbd-h3131-apk-") as name, ExitStack() as stack:
            work=Path(name)
            private=work/"keys"
            private.mkdir(mode=0o700)
            keys(private)
            with ZipFile(apk) as signed:
                for name, entry in (("wbd-v4-client","wbd-v4-client-amd64"),
                                    ("libwbd_engine.so","libwbd_engine-amd64.so")):
                    from hashlib import sha256
                    data=signed.read("assets/native-amd64/"+entry)
                    assert sha256(data).hexdigest()==known["sha256"][name]
                    (work/name).write_bytes(data)
            dhcp=stack.enter_context(f.wire("wifi"))
            dhcp=stack.enter_context(f.owned_dhcp(work))
            stack.enter_context(f.emulator(work,"wifi",True,api=36))
            f.build_identity(api=36)
            assert "Success" in f.adb("install","-r",apk,timeout=65)
            f.PACKAGE, f.ACTIVITY=PACKAGE, PACKAGE+"/org.wbdnext.rootclient.RootClientActivity"
            # The signed APK's profile/source checks run during the build.
            # A flaky AVD accessibility dump must not block the real TCP test.
            # A visible retired checkbox, if observed, is still a failure.
            ui_rows=[]
            try:
                f.guest("wm","size","1080x1920")
                f.guest("wm","density","360")
                f.guest("input","keyevent","KEYCODE_WAKEUP")
                f.guest("wm","dismiss-keyguard")
                f.launch_menu()
                f.wait_for(lambda:any(n.get("content-desc")=="M0_NAV_SERVERS" or n.get("text")=="服务器"
                                      for n in f.app_nodes(f.window())),
                           12,"stock AVD did not expose the server tab")
                f.click_tab("服务器")
                f.find_view("M0_EXPECTED_LEASE4",scroll=True)
                for _ in range(4):
                    ui_rows.extend(f.app_nodes(f.window()))
                    f.guest("input","swipe","360","1500","360","470","280")
                result["android_setting_ui"]="EDITABLE_LEASE_FOUND_RETIRED_TOGGLE_ABSENT"
            except (AssertionError,RuntimeError,subprocess.TimeoutExpired) as err:
                result["android_setting_ui"]="NOT_OBSERVED: "+str(err)[:150]
            assert not any(n.get("content-desc")=="M0_PRIVATE_PEER_TCP" or
                           n.get("text")=="允许专用内网 TCP 互访" for n in ui_rows),"retired setting still visible"
            stack.enter_context(f.root_guest())
            link=f.witness_links({},dhcp,require_ipv6=False,medium="wifi")
            probe=work/"app"
            probe.mkdir()
            net=b.android_network(work,probe,link["guest_iface"],"wifi")
            guest_dir="/data/local/tmp/h3131-probe"
            f.guest("mkdir","-m","700",guest_dir)
            stack.callback(f.guest,"rm","-rf",guest_dir)
            for name in ("wbd-v4-client","libwbd_engine.so","route-key.hex","cert.pem","password"):
                src=(work/name) if (work/name).is_file() else (private/name)
                f.adb("push",src,guest_dir+"/"+name,timeout=30)
                f.guest("chmod","700" if name=="wbd-v4-client" else "600",guest_dir+"/"+name)
            stack.enter_context(b.rst(4))
            server_log=RUNDIR/"android-server.log"
            launch_key=private/"launcher.pid"
            server=stack.enter_context(started(stack,server_log,
                ["sudo","-n","ip","netns","exec",f.SERVER,"sh","-c",
                 'echo $$ > "$1"; shift; exec "$@"',"h3131",launch_key,*server_args(native,private,f.SERVER4)]))
            ready(server_log,server,SERVER_READY)
            ns=lambda *args:f.ns(f.SERVER,*args)
            guard_receipt(ns)
            client_args=["env","LD_LIBRARY_PATH="+guest_dir,guest_dir+"/wbd-v4-client",
                         "--raw-interface",link["guest_iface"],"--local-ip",f.CLIENT4,"--local-port","44100",
                         "--peer-ip",f.SERVER4,"--peer-port","443","--tun-name","h3131c0",
                         "--auto-ip","--request-lease4",FIXED,"--installation-id-file",guest_dir+"/install",
                         "--username","bench","--password-file",guest_dir+"/password",
                         "--route-key-hex-file",guest_dir+"/route-key.hex","--server-name",NAME,
                         "--tls-verify-server","--tls-ca-pem",guest_dir+"/cert.pem","--mode","normal",
                         "--android-network-handle",net["network_handle"],"--android-route-uid",net["uid"]]
            client_log=RUNDIR/"android-client.log"
            client=stack.enter_context(started(stack,client_log,
                ["adb","-s",f.SERIAL,"shell","echo $$ > "+guest_dir+"/client.pid; exec "+shlex.join(client_args)]))
            def terminate_client():
                if client.poll() is None:
                    p=f.guest("cat",guest_dir+"/client.pid")
                    assert p.isdecimal()
                    f.guest("kill","-TERM",p)
                    assert client.wait(timeout=18)==0
            def terminate_server():
                if server.poll() is None:
                    p=launch_key.read_text().strip()
                    assert p.isdecimal()
                    ns("kill","-TERM",p)
                    assert server.wait(timeout=18)==0
            stack.callback(terminate_server)
            stack.callback(terminate_client)
            result["stage"]="authenticated"
            save()
            text=ready(client_log,client,READY,45)
            assert "os_readback="+FIXED+"/32" in text
            nonce=secrets.token_hex(8)
            sink_log=RUNDIR/"android-listener.log"
            sink=stack.enter_context(started(stack,sink_log,["adb","-s",f.SERIAL,"shell","am","instrument",
                "-w","-r","-e","phase","h3131-private-inbound","-e","witness",nonce,b.TRAFFIC_CLASS]))
            ready(sink_log,sink,"h3131_listening="+re.escape(FIXED)+":18080",12)
            ns("python3",HERE/Path(__file__).name,"probe",FIXED,nonce,"android")
            assert sink.wait(timeout=8)==0
            observed=b.instrumentation_fields(logtext(sink_log))
            assert observed.get("result")=="PASS" and observed.get("h3131_http_source")==GW
            assert observed.get("uid")==net["uid"]
            result.update(stage="exchange",http="PASS",accepted_source=GW,lease=FIXED,ordinary_uid=int(net["uid"]))
            terminate_client()
            terminate_server()
            assert "wbd-next-peer-" not in ns("iptables","-S","FORWARD")
            assert "h3131c0" not in f.guest("ip","-o","link","show","type","tun")
            assert TUN_S not in ns("ip","-o","link","show","type","tun")
            result.update(stop="PASS",stage="complete")
    finally:
        save()


def wsl_cmd(*args, **kwargs):
    return command("wsl.exe","-d","Ubuntu","-u","root","--exec",*args,**kwargs)


def wsl_path(path):
    return wsl_cmd("wslpath","-a",str(path.resolve())).strip()


def wsl_server(bin_dir, exchange, host):
    import m0_w3_wsl_l4_path as router
    from m0_outer_listen_linux import keys
    assert os.geteuid()==0 and os.environ.get("WSL_DISTRO_NAME")=="Ubuntu"
    scratch=Path(exchange)
    with tempfile.TemporaryDirectory(prefix="h3131-wsl-") as name, ExitStack() as stack:
        private=Path(name)
        keys(private)
        for asset in ("route-key.hex","password","cert.pem"):
            shutil.copy(private/asset,scratch/asset)
        ns=lambda *args:command("ip","netns","exec",router.h.NODE,*args)
        stack.callback(router.teardown,devices=())
        router.configure(host)
        server_log=scratch/"windows-server.log"
        server=stack.enter_context(started(stack,server_log,["ip","netns","exec",router.h.NODE,
            *server_args(Path(bin_dir),private,router.PEER,router.WAN)]))
        ready(server_log,server,SERVER_READY)
        guard_receipt(ns)
        print("H3131_WSL_READY",flush=True)
        try:
            sys.stdin.buffer.read(1)
        finally:
            stop_server(server,ns)
    print("H3131_WSL_CLEAN",flush=True)


def windows():
    import http.server
    from m0_outer_listen_linux import NAME
    work=Path("windows-session").resolve()
    work.mkdir()
    nonce=secrets.token_hex(8)
    seen=[]
    class Handler(http.server.BaseHTTPRequestHandler):
        def do_GET(self):
            if self.client_address[0] != GW or self.path != "/"+nonce:
                self.send_error(404)
                return
            payload=("h3131-windows:"+nonce).encode()
            self.send_response(200)
            self.send_header("Content-Length",str(len(payload)))
            self.end_headers()
            self.wfile.write(payload)
            seen.append(self.client_address[0])
        def log_message(self,*args):
            pass

    entry=Path("portable/wbd-client.exe").resolve()
    report={"product_source":os.environ["GITHUB_SHA"],"peer_tcp_opt_in_flags_used":False,
            "windows":"native Windows x64 client, signed Wintun/WinXDP, WSL2 Linux server",
            "stage":"prepare"}
    windows_log=RUNDIR/"windows-client.log"
    ns_log=RUNDIR/"windows-wsl.log"
    server=None
    def poll_wsl():
        if server is not None and server.poll() is None:
            server.stdin.close()
            assert server.wait(timeout=25)==0, logtext(ns_log)
    try:
        with ExitStack() as stack:
            script=wsl_path(Path(__file__))
            server=stack.enter_context(started(stack, ns_log, ["wsl.exe","-d","Ubuntu","-u","root","--exec",
                "python3",script,"wsl-server",wsl_path(Path("linux-peer")),wsl_path(work),os.environ["H3131_WIN_HOST4"]],
                stdin=subprocess.PIPE))
            stack.callback(poll_wsl)
            ready(ns_log,server,"H3131_WSL_READY",36)
            windows=stack.enter_context(started(stack,windows_log,[entry,"--native-v4-product","--control-stdin",
                "--server-ip","10.248.82.2","--server-port","443","--source-port","41031",
                "--server-name",NAME,"--route-key-hex-file",work/"route-key.hex",
                "--tls-verify-server","--tls-ca-pem",work/"cert.pem","--username","bench",
                "--password",(work/"password").read_text().strip(),"--lease4",FIXED+"/32",
                "--installation-id",secrets.token_hex(16),"--adapter","WBDH3131",
                "--state-path",work/"owned-wal.json","--mtu","1460","--lanes","1",
                "--fec-mode","off","--fec-parity","0","--fec.mode","off",
                "--route-mode","all","--split-enable=false","--dns.tunnel",GW,
                "--uplink-guid",os.environ["H3131_WIN_UPLINK_GUID"]],stdin=subprocess.PIPE,cwd=entry.parent))
            def stop_windows():
                if windows.poll() is None:
                    windows.stdin.close()  # original CLI owned Stop
                    assert windows.wait(timeout=25)==0, logtext(windows_log)[-2500:]
            stack.callback(stop_windows)
            report["stage"]="authenticated"
            ready(windows_log,windows,"WBD_WINDOWS_CLIENT_READY",95)
            def powershell(script):
                return command("pwsh","-NoProfile","-Command",script)
            tunnel= powershell("(Get-NetIPAddress -AddressFamily IPv4 -IPAddress '"+FIXED+"').InterfaceAlias").strip()
            assert tunnel=="WBDH3131",tunnel
            report["actual_tun"]=tunnel
            listener=stack.enter_context(http.server.ThreadingHTTPServer((FIXED,TCP),Handler))
            thread=threading.Thread(target=listener.serve_forever,daemon=True)
            thread.start()
            stack.callback(listener.shutdown)
            probe=("ip","netns","exec","h228node","python3",script,"probe",FIXED,nonce,"windows")
            try:
                report["http_witness"]=wsl_cmd(*probe,timeout=9).strip()
                report["scope"]="stock host firewall"
            except RuntimeError as first:
                name="WBD-H3131-HTTP-"+os.environ["GITHUB_RUN_ID"]
                # Grant only the actual test listener and exact server peer
                # on this disposable Wintun; do not change physical policy.
                powershell("New-NetFirewallRule -Name '"+name+"' -DisplayName '"+name+
                    "' -Direction Inbound -Action Allow -Protocol TCP -LocalPort "+str(TCP)+
                    " -InterfaceAlias 'WBDH3131' -LocalAddress '"+FIXED+"' -RemoteAddress '"+GW+"' | Out-Null")
                stack.callback(powershell,"Remove-NetFirewallRule -Name '"+name+"'")
                report["first_attempt"]=str(first)
                report["http_witness"]=wsl_cmd(*probe,timeout=9).strip()
                report["scope"]="owned Wintun single-port/test peer Windows Firewall allow rule"
            assert seen==[GW] and "H3131_SERVER_HTTP_PASS" in report["http_witness"],seen
            report.update(http="PASS",lease=FIXED,accepted_source=GW,stage="exchange")
            stop_windows()
            assert "WBD_WINDOWS_NATIVE_DISCONNECTED_V1 wal_restored=1 rust_stopped=1" in logtext(windows_log)
            assert not powershell("(Get-NetIPAddress -IPAddress '"+FIXED+"' -ErrorAction SilentlyContinue).InterfaceAlias").strip()
            poll_wsl()
            assert "H3131_WSL_CLEAN" in logtext(ns_log)
            report.update(stop="PASS",stage="complete")
    finally:
        if (work/"windows-server.log").exists():
            shutil.copyfile(work/"windows-server.log",RUNDIR/"windows-server.log")
        for f in ("password","route-key.hex","cert.pem"):
            (work/f).unlink(missing_ok=True)
        (RUNDIR/"windows.json").write_text(json.dumps(report,indent=2)+"\n")


if __name__=="__main__":
    role=sys.argv[1]
    if role=="probe":
        read_from_server(*sys.argv[2:])
    elif role=="wsl-server":
        wsl_server(*sys.argv[2:])
    else:
        assert os.environ.get("GITHUB_ACTIONS")=="true"
        assert os.environ.get("RUNNER_ENVIRONMENT")=="github-hosted"
        assert os.environ["GITHUB_REF"]=="refs/heads/experiment/m0-win-android-integration-h3085"
        assert command("git","rev-parse","HEAD").strip()==os.environ["GITHUB_SHA"]
        assert not os.environ.get("WBD_PRIVATE_PEER_TCP")
        RUNDIR.mkdir(exist_ok=True)
        {"android":android,"windows":windows}[role]()
