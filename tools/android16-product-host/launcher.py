"""Future actual H3452 package integration; no executable product in contract-only branch."""
import contextlib,hashlib,json,os,pathlib,re,secrets,subprocess,sys,tempfile,time,xml.etree.ElementTree as ET,zipfile
ROOT=pathlib.Path(__file__).resolve().parents[2]
for d in ("tools","tools/android16-original-peer-fixture","tools/android16-ordinary-business-harness"):sys.path.insert(0,str(ROOT/d))
from m0_android_root_fixture import adb,guest,wait_for
from peer_fixture import PRODUCT,Session
from harness import ClientReady,run_authenticated_business,install_app,PACKAGE as BUSINESS_PACKAGE
PACKAGE="org.wbdnext.android.lab.h3452"
ACTIVITY=PACKAGE+"/.FixtureActivity"
LABEL="H3452 Private WBD Fixture"
MANAGER="moe.shizuku.privileged.api"
DOCS={"com.android.documentsui","com.google.android.documentsui"}
VPN_UI={"com.android.vpndialogs","com.google.android.vpndialogs"}
def digest(path):return hashlib.sha256(pathlib.Path(path).read_bytes()).hexdigest()
def validate_real_artifact(apk,manifest):
    m=json.loads(pathlib.Path(manifest).read_text())
    assert m["native_abi_frozen"] is True and m["actual_product_entry"] is True and m["fixture_only"] is True
    assert m["product_base"]==PRODUCT and m["applicationId"]==PACKAGE and re.fullmatch(r"[0-9a-f]{40}",m["combined_source_sha"])
    assert m["legacy_pin"]=="a7a82db31fe736ffedee330795a3234d358f1984"
    assert set(m["component_source_pins"])=={"H3441","H3444","H3447","H3448","H3449"} and all(re.fullmatch(r"[0-9a-f]{40}",x) for x in m["component_source_pins"].values())
    assert m["apk_sha256"]==digest(apk) and m["normal_release_non_debuggable"] and m["engine_single_dso"] and m["same_engine_registry"] and m["native_exports_verified"] and m["go_engine_dependency_verified"]
    with zipfile.ZipFile(apk) as z:
        names=z.namelist()
        for lib in ("libwbd_engine.so","libwbd_go.so"):
            p="lib/x86_64/"+lib;assert names.count(p)==1 and hashlib.sha256(z.read(p)).hexdigest()==m["native_sha256"]["x86_64"][lib]
        assert not any(n.endswith("libh3431tap.so") or "fixture-profile" in n or "route-key.hex" in n or "password" in n for n in names)
    bt=pathlib.Path(os.environ["ANDROID_HOME"])/"build-tools/35.0.0"
    assert subprocess.run([str(bt/"apksigner"),"verify",str(apk)],capture_output=True).returncode==0
    raw=subprocess.check_output([str(bt/"aapt2"),"dump","xmltree",str(apk),"--file","AndroidManifest.xml"],text=True)
    assert not re.search(r"android:(?:debuggable|testOnly).*0xffffffff",raw)
    return m
def snapshot(out,name):
    adb("shell","uiautomator","dump","/sdcard/h3452-window.xml",timeout=15)
    s=adb("shell","cat","/sdcard/h3452-window.xml",timeout=10)
    root=ET.fromstring(s);(out/(name+".xml")).write_text(s);return list(root.iter("node"))
def click(n):
    b=[int(v) for v in re.findall(r"\d+",n.attrib["bounds"])];assert len(b)==4
    adb("shell","input","tap",str((b[0]+b[2])//2),str((b[1]+b[3])//2))
def find(nodes,text=None,pkgs=None,res=None):
    return next((n for n in nodes if (text is None or n.get("text")==text) and (pkgs is None or n.get("package") in pkgs) and (res is None or n.get("resource-id")==res)),None)
def wait_node(out,name,text,pkgs,seconds=40):
    end=time.monotonic()+seconds
    while time.monotonic()<end:
        try:
            n=find(snapshot(out,name),text,pkgs)
            if n is not None and n.get("enabled")=="true":return n
        except (ET.ParseError,RuntimeError,subprocess.TimeoutExpired):pass
        time.sleep(1)
    raise RuntimeError("expected owned UI node unavailable: "+text)
@contextlib.contextmanager
def ephemeral_profile(session:Session):
    p=session.client_parameters();key=pathlib.Path(p["route_key_file"]).read_text().strip();pw=pathlib.Path(p["password_file"]).read_text().strip();ca=pathlib.Path(p["tls_ca_file"]).read_text()
    assert re.fullmatch(r"[0-9a-f]{64}",key) and re.fullmatch(r"[0-9a-f]{32}",pw) and "PRIVATE KEY" not in ca and "BEGIN CERTIFICATE" in ca
    assert p["peer_ip"]=="10.248.79.2" and p["peer_port"]==443 and p["tls_server_name"]=="wbd-listen.example.test" and p["username"]=="bench"
    token=secrets.token_hex(16);name="h3452-fixture-"+token+".json";remote="/sdcard/Download/"+name
    with tempfile.TemporaryDirectory(prefix="h3452-ephemeral-") as td:
        local=pathlib.Path(td)/name
        fd=os.open(local,os.O_WRONLY|os.O_CREAT|os.O_EXCL,0o600)
        with os.fdopen(fd,"w") as f:json.dump({"schema":1,"profile_id":token,"peer_ip":p["peer_ip"],"peer_port":p["peer_port"],"tls_server_name":p["tls_server_name"],"username":p["username"],"password":pw,"route_key_hex":key,"ca_pem":ca},f)
        pw=key=ca=None
        adb("shell","mkdir","-p","/sdcard/Download");adb("push",local,remote,timeout=20)
        try:yield token,name
        finally:adb("shell","rm","-f",remote)
SAFE_PREFIX=("H3452_NATIVE_TERMINAL_DETAIL ","H3452_NATIVE_RECEIPT_ERROR ","V4_PUBLIC_ANDROID_POSTAUTH_STAGE ","H3452_NATIVE_FAILURE_CODE ","H3452_OUTER_CLEANUP_EXCEPTION ","H3452_NATIVE_SESSION_RETURN ","H3452_NATIVE_SESSION_ERROR ","H3452_PROFILE_IMPORTED ","H3452_SHIZUKU_CONSENT_GRANTED ","H3452_VPN_CONSENT_GRANTED","H3452_OUTER_ACQUIRED ","WBD_ANDROID_VIRTUAL_AUTH_LEASE ","V4_ORIGINAL_GO_CLIENT_NATIVE_READY ","WBD_DUAL_RUST_TCP_SELECTED ","WBD_DUAL_RUST_TCP_OWNER_START ","WBD_DUAL_RUST_TCP_OWNER_STOP ","V4_PUBLIC_SHARED_TUN_STOP ","V4_PUBLIC_NATIVE_STOP_DRAINED ","H3452_OS_VPN_READBACK ","H3452_NATIVE_TERMINAL ","H3452_OUTER_CLEANUP ")
def actual_logs(out,attach_pattern=None):
    # Actual final wrapper routes only safe original native receipts into these tags.
    raw=adb("logcat","-v","raw","-d","-s","H3452Host:I","H3452Native:I","*:S",timeout=15)
    prefix=re.compile(r"^(?:\d{4}/\d{2}/\d{2} \d{2}:\d{2}:\d{2} )?")
    lines=[line for line in raw.splitlines() if any(prefix.sub("",line).startswith(x) for x in SAFE_PREFIX)]
    if attach_pattern:
        match=re.compile(attach_pattern)
        for line in raw.splitlines():
            if match.fullmatch(line) and line not in lines:lines.append(line)
    (out/"client-native.log").write_text("\n".join(lines)+"\n");return lines
def import_selected(out,token,name):
    click(wait_node(out,"import-button","Import fixture profile",{PACKAGE}))
    end=time.monotonic()+40
    while time.monotonic()<end:
        nodes=snapshot(out,"profile-picker")
        n=find(nodes,name,DOCS)
        if n is not None:click(n);break
        n=find(nodes,"Downloads",DOCS)
        if n is None:n=next((x for x in nodes if x.get("package") in DOCS and x.get("content-desc")=="Show roots"),None)
        if n is not None:click(n)
        time.sleep(1)
    else:raise RuntimeError("owned SAF profile file unavailable")
    wait_for(lambda:any("H3452_PROFILE_IMPORTED id="+token in l for l in actual_logs(out)),20,"actual import absent")
def consent_ui(out):
    click(wait_node(out,"start-button","Start private Normal Off",{PACKAGE}));seen=set();end=time.monotonic()+75
    while time.monotonic()<end:
        nodes=snapshot(out,"consent")
        for tag,pkgs in (("shizuku",{MANAGER}),("vpn",VPN_UI)):
            if tag in seen or not any(n.get("package") in pkgs and LABEL in n.get("text","") for n in nodes):continue
            n=find(nodes,pkgs=pkgs,res="android:id/button1")
            if n is not None and n.get("enabled")=="true":
                (out/(tag+"-consent-ui.txt")).write_text(str(n.attrib)+"\n");click(n);seen.add(tag)
        lines=actual_logs(out)
        if seen=={"shizuku","vpn"} and any("H3452_SHIZUKU_CONSENT_GRANTED uid=2000" in l for l in lines) and any("H3452_VPN_CONSENT_GRANTED" in l for l in lines):return
        time.sleep(1)
    raise RuntimeError("both actual ordinary user consents absent")
def actual_ready(out,source_sha,attach_pattern):
    assert isinstance(attach_pattern,str) and attach_pattern
    match=re.compile(attach_pattern);end=time.monotonic()+45
    while time.monotonic()<end:
        lines=actual_logs(out,attach_pattern)
        auth=[l for l in lines if "WBD_ANDROID_VIRTUAL_AUTH_LEASE " in l]
        ready=[l for l in lines if "V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client Rust_owner=active real_virtual_tun=1" in l]
        osvpn=[l for l in lines if "H3452_OS_VPN_READBACK " in l]
        paired=[l for l in lines if "WBD_DUAL_RUST_TCP_SELECTED role=client paired=1" in l]
        owner=[l for l in lines if "WBD_DUAL_RUST_TCP_OWNER_START generation=" in l]
        attached=[l for l in lines if match.fullmatch(l)]
        if auth and ready and osvpn and paired and owner and attached:
            a=re.search(r"lease=(10\.66\.0\.\d+)(?:/32)? tun=(tun\d+) mtu=(\d+)",auth[-1]);v=re.search(r"lease=(10\.66\.0\.\d+)/32 iface=(tun\d+) handle=(\d+) mtu=(\d+)",osvpn[-1])
            assert a and v and a.group(1,2)==v.group(1,2) and a.group(3)==v.group(4)
            return ClientReady(source_sha,out/"client-native.log",ready[-1],auth[-1],PACKAGE,a.group(1),a.group(2),int(v.group(3)))
        if any("H3452_NATIVE_TERMINAL " in l for l in lines):raise RuntimeError("native stopped before actual READY")
        time.sleep(.5)
    raise RuntimeError("actual native owner/auth/dual TCP/attach/OS VPN not proved")
def stop_owned(out):
    # A run may already have terminal and cleanup receipts before the UI Stop.
    # Never require a disabled Stop button if actual owner is already drained.
    before=actual_logs(out)
    already_terminal=any("H3452_NATIVE_TERMINAL state=DRAINED" in x for x in before)
    already_clean=any("H3452_OUTER_CLEANUP owner_cleanup=PASS tap_removed=true" in x for x in before)
    if not (already_terminal and already_clean):
        (out/"stop-activity-start.txt").write_text(adb("shell","am","start","-W","-n",ACTIVITY,timeout=15))
        if not already_terminal:click(wait_node(out,"stop-button","Stop session",{PACKAGE},20))
        else:
            # Terminal may have arrived before the Shell owner callback. Wait shortly,
            # then retry only the same active owner with an ordinary user Stop.
            time.sleep(1)
            now=actual_logs(out)
            if not any("H3452_OUTER_CLEANUP owner_cleanup=PASS tap_removed=true" in x for x in now):
                try:click(wait_node(out,"stop-retry-button","Stop session",{PACKAGE},8))
                except RuntimeError:pass
    end=time.monotonic()+30
    while time.monotonic()<end:
        lines=actual_logs(out);term=[l for l in lines if "H3452_NATIVE_TERMINAL " in l];outer=[l for l in lines if "H3452_OUTER_CLEANUP " in l]
        if term and "state=STOP_INCOMPLETE" in term[-1]:return False
        if term and outer and "state=DRAINED" in term[-1] and all(k+"=1" in term[-1] for k in ("worker_joined","outer_fd_closed","inner_owner_closed","registry_released")) and "owner_cleanup=PASS tap_removed=true" in outer[-1]:
            links=guest("ip","link",timeout=12);conn=guest("dumpsys","connectivity",timeout=20)
            (out/"after-links.txt").write_text(links);(out/"after-connectivity.txt").write_text(conn)
            taps=[re.search(r"iface=(testtap\d+)",l).group(1) for l in lines if "H3452_OUTER_ACQUIRED " in l]
            vpns=[re.search(r"iface=(tun\d+) handle=(\d+)",l) for l in lines if "H3452_OS_VPN_READBACK " in l]
            if not taps or any(re.search(r": "+re.escape(x)+r":",links) for x in taps):return False
            if any(re.search(r": "+re.escape(v.group(1))+r":",links) or "handle{"+v.group(2)+"}" in conn for v in vpns if v):return False
            return True
        time.sleep(.5)
    return False
def integrate_real_session(session:Session,apk:pathlib.Path,manifest:pathlib.Path,shizuku_apk:pathlib.Path,business_apk:pathlib.Path):
    m=validate_real_artifact(apk,manifest)
    out=session.out/"h3452-host";out.mkdir()
    adb("install",shizuku_apk,timeout=70);adb("install",apk,timeout=70);install_app(business_apk)
    adb("shell","monkey","-p",MANAGER,"-c","android.intent.category.LAUNCHER","1",timeout=15)
    # Official manager's existing H3447 documented ADB start, without guest root.
    cmd='apk_path=$(pm path moe.shizuku.privileged.api | sed -n "1s/^package://p") && $(dirname "$apk_path")/lib/*/libshizuku.so'
    (out/"manager-start.txt").write_text(adb("shell",cmd,timeout=60));adb("shell","am","start","-n",ACTIVITY,timeout=15)
    with ephemeral_profile(session) as (token,name):import_selected(out,token,name)
    primary=None
    try:
        consent_ui(out);ready=actual_ready(out,m["combined_source_sha"],m["actual_native_tcp_attach_receipt_pattern"])
        return run_authenticated_business(session,ready,session.out/"h3452-business",mtu=1200,weak=False)
    except Exception as e:
        primary=e
        (out/"primary-error.txt").write_text(type(e).__name__+": "+str(e)+"\n")
        raise
    finally:
        try:drained=stop_owned(out)
        except Exception as e:drained=False;(out/"host-stop-error.txt").write_text(type(e).__name__+"\n")
        (out/"host-stop-verdict.txt").write_text("DRAINED\n" if drained else "STOP_INCOMPLETE_OR_UNCONFIRMED\n")
        if drained:adb("uninstall",BUSINESS_PACKAGE);adb("uninstall",PACKAGE)
        elif primary is None:raise RuntimeError("actual host Stop incomplete or unconfirmed; isolated fixture disposed without claiming recovery")
        # Unconfirmed active owner: retain. Disposable lab destruction later
        # is not a successful product Stop.
if __name__=="__main__":
    print("H3452 contract-only; import integrate_real_session after real native ABI and APK. No session started.")
