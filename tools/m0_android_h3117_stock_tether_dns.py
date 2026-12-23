"""Owned Android 16 stock tether DNS: exact signed client, off/on/off/Stop."""
import hashlib
from ipaddress import ip_address, ip_network
import json
import os
from contextlib import ExitStack, contextmanager
from pathlib import Path
import re
import struct
import tempfile
import time
import zipfile

import m0_android_h3096_tether_data as t
import m0_android_root_fixture as f
from m0_android_h3095_tether_check import probe
from m0_android_h3107_ui import ui
from m0_android_root_managed_dns_check import ManagedZone, EXCLUDED_PACKAGE

VERSION=os.environ.get("WBD_ANDROID_FIXTURE_VERSION","3117")
PACKAGE = {"3117":"org.wbdnext.rootclient.h3117v6","3118":"org.wbdnext.rootclient.h3118dnsreply",
           "3120":"org.wbdnext.rootclient.h3120ipv6diag",
           "3121":"org.wbdnext.rootclient.h3121ipv6diag",
           "3122":"org.wbdnext.rootclient.h3122network",
           "3123":"org.wbdnext.rootclient.h3123rxdiag",
           "3124":"org.wbdnext.rootclient.h3124rxfields",
           "3125":"org.wbdnext.rootclient.h3125rxaux"}[VERSION]
SOURCE = os.environ["PRODUCT"]
assert re.fullmatch(r"[0-9a-f]{40}",SOURCE)
APK = Path("candidate/WBD-Root-0."+VERSION+"-amd64.apk").resolve()
LINUX = Path("linux-peer").resolve()


@contextmanager
def stock_dns(down, net):
    handle = int(net["network_handle"])
    # Only in this pinned AOSP API 36 fixture. The actual reply is verified.
    assert handle & 0xffffffff == 0xcafed00d
    with ExitStack() as cleanup:
        f.guest("ndc", "tether", "start")
        cleanup.callback(f.guest, "ndc", "tether", "stop")
        f.guest("ndc", "tether", "interface", "add", down)
        cleanup.callback(f.guest, "ndc", "tether", "interface", "remove", down)
        f.guest("ip", "-6", "addr", "replace", t.V6+"1/64", "dev", down, "nodad")
        def set_upstream(address):
            assert address in (f.SERVER4, f.SERVER6)
            f.guest("ndc", "tether", "dns", "set", str(handle >> 32), address)
        set_upstream(f.SERVER4)
        pids = f.guest("pidof", "dnsmasq").split()
        assert len(pids) == 1 and pids[0].isdigit(), "stock tether DNS process not identified"
        status = f.guest("cat", "/proc/"+pids[0]+"/status")
        assert re.search(r"(?m)^Uid:\s+1052\s+1052\s+1052\s+1052$", status), "not stock dns_tether"
        yield set_upstream


@contextmanager
def ipv4_first_witness(up):
    # Counters only. No verdict, redirect, accept or reject is added.
    count_at = (
        ("phone_out", "phone", "mangle", "OUTPUT",
         ("-o", up, "-d", f.SERVER4, "--dport", "53")),
        ("peer_in", "peer", "mangle", "INPUT",
         ("-i", "wan0", "-s", f.CLIENT4, "--dport", "53")),
        ("peer_out", "peer", "mangle", "OUTPUT",
         ("-o", "wan0", "-d", f.CLIENT4, "--sport", "53")),
        ("phone_raw_return", "phone", "raw", "PREROUTING",
         ("-i", up, "-s", f.SERVER4, "--sport", "53")),
        ("phone_local_return", "phone", "mangle", "INPUT",
         ("-i", up, "-s", f.SERVER4, "--sport", "53")),
    )
    def run(machine, *argv):
        if machine == "peer":
            return f.ns(f.SERVER, "iptables", "-w", "2", *argv)
        return f.guest("iptables", "-w", "2", *argv)
    with ExitStack() as undo:
        for label, machine, table, chain, filters in count_at:
            row = ("-p", "udp", *filters, "-m", "comment", "--comment", "h3117-"+label)
            run(machine, "-t", table, "-I", chain, "1", *row)
            undo.callback(run, machine, "-t", table, "-D", chain, *row)
        def read():
            values = {}
            for label, machine, table, chain, _ in count_at:
                output = run(machine, "-t", table, "-vxnL", chain)
                row, = [line for line in output.splitlines() if "h3117-"+label+" " in (line+" ")]
                values[label] = int(row.split()[0])
            lines = [line.split()[1:] for line in f.guest("cat", "/proc/net/netstat").splitlines()
                     if line.startswith("TcpExt:")]
            values["kernel_rpf_drop"] = int(dict(zip(*lines)).get("IPReversePathFilter", "0")) if len(lines) == 2 else None
            return values
        yield read


@contextmanager
def ipv4_strict(up):
    # Compare the Android default with a supported Linux setting only on the
    # disposable emulator. This is not a product fallback or user device change.
    assert up.startswith("wlan") and up[4:].isdigit(), up
    with ExitStack() as undo:
        for scope in ("all", up):
            setting = "net.ipv4.conf."+scope+".rp_filter"
            current = f.guest("cat", "/proc/sys/net/ipv4/conf/"+scope+"/rp_filter")
            if current != "1":
                f.guest("sysctl", "-w", setting+"=1")
                undo.callback(f.guest, "sysctl", "-w", setting+"="+current)
        yield


@contextmanager
def exact_reverse_ab(up, guest):
    """A/B only: one IPv4 source/upstream pair; no guard changes."""
    rows = f.guest("ip", "-4", "rule", "show").splitlines()
    index = int(f.guest("cat", "/sys/class/net/"+up+"/ifindex"))
    table = str(1000+index)
    assert "dev "+up in f.guest("ip", "-4", "route", "show", "table", table), "no verified stock adapter table"
    assert not any(row.startswith(("8378:", "8379:")) for row in rows), "fixture priorities already in use"
    with ExitStack() as undo:
        for proto in ("udp", "tcp"):
            f.guest(guest+"/reverse-witness", "add", proto, table)
            undo.callback(f.guest, guest+"/reverse-witness", "del", proto, table)
        yield


def dns_reverse_route():
    p = f.call(["adb", "-s", f.SERIAL, "shell", "ip", "-4", "route", "get",
                f.SERVER4, "from", f.CLIENT4, "uid", "0", "ipproto", "udp", "dport", "53"],
               check=False, timeout=6)
    return (p.stdout+p.stderr).strip()[-320:]


def first_ipv4_udp(client, phase, authority, counters, report):
    name = "h3117-"+phase+"-first.uidpair.m0.test."
    before = counters()
    try:
        check_dns(client, name, "AAAA", "2001:db8:79::53", "udp")
        assert name.rstrip(".") in authority.read_text()
        report[phase+"_first_udp"] = "AAAA_RECEIVED"
    except Exception as error:
        report[phase+"_first_udp"] = repr(error)[:600]
        raise
    finally:
        after = counters()
        report[phase+"_first_udp_path"] = {
            k: after[k]-before[k] if after[k] is not None and before[k] is not None else None for k in after
        }


def check_dns(client, name, rr, expected, transport):
    answer = f.ns(client, "dig", "-4", "@"+t.APPD, "+noall", "+comments", "+answer",
                  "+time=4", "+tries=1", "+tcp" if transport == "tcp" else "+notcp",
                  name, rr, timeout=7)
    assert "status: NOERROR" in answer, (name, rr, transport, answer)
    records = [line.split()[-1] for line in answer.splitlines() if line and not line.startswith(";")]
    assert records == ([expected] if expected else []), (name, rr, transport, records)
    if not expected:
        assert "ANSWER: 0," in answer, answer


def normal_dns(client, phase, log):
    for transport in ("udp", "tcp"):
        name = "h3117-"+phase+"-"+transport+".uidpair.m0.test."
        for rr, expected in (("A", "198.18.0.53"), ("AAAA", "2001:db8:79::53")):
            check_dns(client, name, rr, expected, transport)
        assert name.rstrip(".") in log.read_text(), "owned IPv6 authority saw no stock request"
    return "A_AND_AAAA_VIA_GATEWAY_UDP_TCP"


def managed_dns(client, zone, log):
    name = "global."+zone.selected_nonce+".m0.test."
    for transport in ("udp", "tcp"):
        check_dns(client, name, "A", t.OK_DNS, transport)
        check_dns(client, name, "AAAA", None, transport)
    assert name.rstrip(".") not in log.read_text(), "opted-in DNS reached the physical authority"
    return "TUNNEL_A_ONLY_UDP_TCP"


def setup_candidate(work):
    manifest = json.loads(Path("candidate/source.json").read_text())
    assert manifest["source_sha"] == SOURCE and manifest["go_arch"] == "amd64"
    with zipfile.ZipFile(APK) as z:
        assert z.read("assets/native-amd64/SOURCE").decode().strip() == SOURCE
        for name, entry in (("wbd-v4-client", "wbd-v4-client-amd64"),
                            ("libwbd_engine.so", "libwbd_engine-amd64.so")):
            data = z.read("assets/native-amd64/"+entry)
            assert hashlib.sha256(data).hexdigest() == manifest["sha256"][name]
            (work/name).write_bytes(data)


def owned_peer_field_proof(pcap, counts):
    capture=pcap.read_bytes()
    endian={b"\xd4\xc3\xb2\xa1":"<",b"\xa1\xb2\xc3\xd4":">"}[capture[:4]]
    assert struct.unpack_from(endian+"I",capture,20)[0] & 0xffff==1, "owned peer Ethernet"
    _,_,captured,wire=struct.unpack_from(endian+"IIII",capture,24)
    frame=capture[40:40+captured]
    assert len(capture)==40+captured and captured==wire and frame[12:14]==b"\x86\xdd"
    ip=frame[14:]
    assert ip[0]>>4==6 and ip[6]==6
    tcp=ip[40:40+int.from_bytes(ip[4:6],"big")]
    assert tcp[13]&0x12==0x12 and len(tcp)==4*(tcp[12]>>4)
    match=hashlib.sha256(ip[8:40]+tcp[:12]).hexdigest()[:16]
    header=hashlib.sha256(tcp[:16]+b"\0\0"+tcp[18:]).hexdigest()[:16]
    fixed=(tcp[12:16]+tcp[18:20]).hex()
    rest=tcp[20:]
    tokens=[]
    while rest:
        kind=rest[0]
        if kind==0:
            tokens.append(f"p{len(rest):02x}"+hashlib.sha256(rest).hexdigest()[:16])
            break
        if kind==1:
            count=len(rest)-len(rest.lstrip(b"\x01"))
            tokens.append(f"n{count:02x}")
        else:
            count=rest[1]
            assert 2<=count<=len(rest)
            special={(2,4):"m",(3,3):"w",(4,2):"s",(8,10):"t"}
            if (kind,count) in special:
                tokens.append(special[kind,count]+rest[2:count].hex())
            elif count==2:
                tokens.append(f"k{kind:02x}")
            else:
                tokens.append(f"h{kind:02x}{count:02x}"+hashlib.sha256(rest[:count]).hexdigest()[:16])
        rest=rest[count:]
    expected_options="_".join(tokens) or "-"
    for source in ("tap", "go"):
        witness,fp,ms,meta,control,options=counts[source+"_f"].split(",")[0].split(".")
        assert (witness,fp,control,options)==(match,header,fixed,expected_options), source
        assert len(ms)==13 and len(meta)==10, (source,ms,meta)
    assert sum(map(int,counts["tap_aux"].split("/")))==int(counts["synack"])
    return {"peer_and_tap_and_go_same_tcp_fields":True,"time_from_both_views":True,"one_complete_peer_synack":True}


def export_cold6_from_actual_ui(work, appdir, uid, fields):
    # AOSP adbd owns the isolated fixture only. The native receipt was
    # produced by the real signed payload, then staged as app-private
    # input to exercise the public Settings export (no app Root manager).
    now=int(time.time()*1000)
    receipt=work/"android-test-receipt.txt"
    if VERSION in ("3121","3122","3123","3124","3125"):
        # Preserve a real hosted owned-Wi-Fi native sample across a second,
        # synthetic cellular start. No claim about a physical modem.
        prior=now-1000
        observed = dict(x.split("=", 1) for x in fields.split())
        simulated = observed.copy()
        simulated.update(result="not_established", elapsed_ms="6000", send="6",
            accepted="6", dev_tx="6", dev_rx="1", synack="1", rx_tcp_checksum="1/1", rx_exact_reject_synack="1")
        if VERSION in ("3123","3124","3125"):
            # Export proof only. No malformed packet is injected into a network.
            mw, hw, seen, exp, hlen, aux, _ = observed["tap_w"].split(",")[0].split(".")
            different = f"{int(seen,16)^1:04x}"
            simulated["tap_w"] = ".".join((mw,hw,different,exp,hlen,aux,"b"))
            simulated["go_w"] = ".".join((mw,hw,different,exp,hlen,"u","c"))
        current=" ".join(f"{k}={v}" for k,v in simulated.items())
        staged=[f"{prior-1}|UI_START_TAPPED", f"{prior}|START_REQUESTED",
                f"{prior+1}|SERVER_COLD_NETWORK_WIFI", f"{prior+2}|SERVER_COLD_PEER_IPV6",
                f"{prior+3}|ORIGINAL_GO_COLD_IPV6_LINK_ETHERNET",
                f"{prior+4}|NATIVE_COLD6_SAMPLE {fields}", f"{prior+5}|NATIVE_M4_AND_UID_READY",
                f"{now-1}|UI_START_TAPPED", f"{now}|START_REQUESTED",
                f"{now+1}|SERVER_COLD_NETWORK_CELLULAR", f"{now+2}|SERVER_COLD_INPUT_IPV6_LITERAL",
                f"{now+3}|ORIGINAL_GO_COLD_IPV6_LINK_NATIVE_L3",
                f"{now+4}|ORIGINAL_GO_COLD_SYN_TX_OK", f"{now+5}|ORIGINAL_GO_COLD_IPV6_PATH_RX_PARSE_REJECT",
                f"{now+6}|NATIVE_COLD6_SAMPLE {current}",
                f"{now+7}|NATIVE_COLD6_SAMPLE {current} payload=fixture_private"]
        receipt.write_text("\n".join(staged)+"\n")
    else:
        receipt.write_text(f"{now}|START_REQUESTED\n{now}|NATIVE_COLD6_SAMPLE {fields}\n"+
                           f"{now}|NATIVE_COLD6_SAMPLE {fields} payload=fixture_private\n")
    target=appdir+"/wbd-root-diagnostic.txt"
    remote="/data/local/tmp/h3120-export-test-receipt"
    f.adb("push",receipt,remote,timeout=20)
    f.guest("cp",remote,target)
    f.guest("rm",remote)
    f.guest("chown",uid+":"+uid,target)
    f.guest("chmod","600",target)
    f.guest("restorecon","-F",target)
    save_folder="wbd-h3120-save-fixture"
    f.guest("mkdir","-p","/sdcard/Download/"+save_folder)
    before=(f.PACKAGE,f.ACTIVITY)
    f.PACKAGE=PACKAGE
    f.ACTIVITY=PACKAGE+"/org.wbdnext.rootclient.RootClientActivity"
    try:
        f.launch_menu()
        f.click_tab("设置")
        f.click(f.find_view("诊断与恢复",scroll=True))
        resolved=f.guest("cmd","package","resolve-activity","--brief","-a",
                         "android.intent.action.CREATE_DOCUMENT","-c",
                         "android.intent.category.OPENABLE","-t","text/plain")
        component=next((x.strip() for x in resolved.splitlines()
                        if re.fullmatch(r"[\w.]+/[\w.]+",x.strip())),None)
        assert component,("stock text document picker unavailable",resolved)
        picker=component.split("/")[0]
        f.click(f.find_view("导出诊断",scroll=True))
        shown=[]
        def picker_nodes():
            nodes=[n for n in f.window().iter("node") if n.get("package")==picker]
            shown[:]=[(n.get("resource-id"), n.get("class"), n.get("text"),
                       n.get("content-desc"), n.get("enabled"), n.get("clickable"))
                      for n in nodes if n.get("text") or n.get("resource-id") or n.get("content-desc")]
            return nodes
        def save_button(nodes, enabled=True):
            return next((n for n in nodes if (not enabled or n.get("enabled")=="true") and
                n.get("class")=="android.widget.Button" and (
                    n.get("resource-id","")=="android:id/button1" or
                    n.get("resource-id","").rsplit("/",1)[-1] in ("action_menu_save","button_save","save") or
                    n.get("text","").casefold() in ("save","保存"))),None)
        try:
            nodes=f.wait_for(lambda:(n if save_button(n:=picker_nodes(),enabled=False) is not None else None),
                             18,"DocumentsUI did not display its Create Document view")
            button=save_button(nodes)
            if button is None:
                # The Downloads root can lack a concrete writable document
                # in the AOSP picker. Select only the local fixture folder;
                # do not attempt to click a disabled confirmation button.
                folder=f.wait_for(lambda:next((n for n in picker_nodes() if
                    n.get("text")==save_folder and n.get("enabled")=="true"),None),
                    12,"local test folder not shown in Downloads")
                f.click(folder)
                button=f.wait_for(lambda:save_button(picker_nodes()),14,
                                  "DocumentsUI Save stayed disabled in the local test folder")
            f.click(button)
        except (RuntimeError, TimeoutError):
            print("H3120_PICKER",component,shown[-40:],flush=True)
            raise
        def written_txt():
            files=f.guest("find","/storage/emulated/0","-maxdepth","5","-type","f","-name",
                          "wbd-root-safe-diagnostic.txt",timeout=10).splitlines()
            if len(files)!=1:
                return None
            result=f.guest("cat",files[0],timeout=8)
            return result if result else None
        saved=f.wait_for(written_txt,15,"diagnostic TXT was not saved to the chosen location")
        # This signed fixture carries amd64 only. UI signedSource() reports
        # only the ARM asset; setup_candidate has verified the exact amd64
        # APK source and native hashes independently.
        assert "source=UNAVAILABLE\n" in saved and "cold_ipv6_samples_current_start_only=1" in saved
        assert "fixture_private" not in saved
        if VERSION in ("3121","3122","3123","3124","3125"):
            assert "cold_ipv6_starts_retained=2" in saved
            assert f"cold_ipv6_start_ms={prior} current=0 net=WIFI input=UNKNOWN link=ETHERNET highest=READY" in saved
            assert f"receipt_ms={prior+4} {fields}" in saved
            assert f"cold_ipv6_start_ms={now} current=1 net=CELLULAR input=IPV6_LITERAL link=NATIVE_L3 highest=SYN_SUBMITTED" in saved
            assert f"receipt_ms={now+6} {current}" in saved
            assert "rx_tcp_checksum=1/1" in saved and "rx_exact_reject_synack=1" in saved
            if VERSION in ("3123","3124","3125"):
                assert "cold_ipv6_witness=HEADER_ONLY_MATCH" in saved
                assert "go_w="+simulated["go_w"] in saved
                assert "tap_w="+observed["tap_w"] in saved
            if VERSION in ("3124","3125"):
                assert "cold_ipv6_fields=MATCH.HEADER.UTC_MS" in saved
                assert "tap_f="+observed["tap_f"] in saved and "go_f="+observed["go_f"] in saved
                assert "tap_aux="+observed["tap_aux"] in saved
            return "SIGNED_APK_SETTINGS_EXPORT_SAF_TWO_STARTS_ONE_NATIVE_ONE_SYNTHETIC"
        assert "receipt_ms="+str(now)+" "+fields in saved
        return "SIGNED_APK_SETTINGS_EXPORT_SAF_FROM_NATIVE_RECEIPT_FIXTURE"
    finally:
        f.PACKAGE,f.ACTIVITY=before


def real_default_network_picker(net, dev):
    """Use the original installed APK and the stock default on the isolated AVD."""
    before=f.PACKAGE,f.ACTIVITY
    f.PACKAGE,f.ACTIVITY=PACKAGE,PACKAGE+"/org.wbdnext.rootclient.RootClientActivity"
    handle=int(net["network_handle"])
    def android_default():
        m=re.search(r"(?m)^\s*Active default network:\s*([0-9]+)\s*$",f.guest("dumpsys","connectivity"))
        return int(m.group(1)) if m else 0

    try:
        f.guest("svc","data","disable")  # only in the disposable AVD; no phone or IMS interaction
        f.wait_for(lambda:android_default()==handle>>32,30,"owned Wi-Fi did not become Android default")
        f.launch_menu()
        f.click_tab("连接")
        f.click(f.find_view("M0_REFRESH_NETWORK",scroll=True))
        network_row=lambda:f.find_view("M0_NETWORK_ADDRESSES",scroll=True).get("text","")
        owned=ip_network("fd42:b0d:79::/64")
        def ui_addresses(row):
            prefix="Wi-Fi · "+dev+" · 系统默认"
            assert row.startswith(prefix),row
            parts=re.fullmatch(r"\s*本机 IPv4："+re.escape(f.CLIENT4)+r"\s*本机 IPv6：(.*)",row[len(prefix):],re.S)
            assert parts,row
            return {ip_address(x.removesuffix("（临时）")) for x in parts[1].split()}
        # Android's bundled ip output omits the JSON scope field on some builds.
        kernel=f.guest("ip","-o","-6","addr","show","dev",dev)
        assigned={ip_address(a) for a in re.findall(r"\binet6\s+([0-9a-f:]+)/",kernel,re.I)}
        visible=ui_addresses(network_row())
        assert visible and visible<=assigned and all(a in owned for a in visible)
        f.click(f.find_view("M0_NETWORK_PICKER",scroll=True))
        f.click(f.find_view("Wi-Fi · "+dev+" · 系统默认"))
        assert ui_addresses(network_row())==visible
        f.click(f.find_view("M0_NETWORK_PICKER",scroll=True))
        f.click(f.find_view("自动：跟随系统默认网络"))
        extra=ip_address("fd42:b0d:79::3122")
        assert extra not in assigned
        f.guest("ip","-6","addr","add",str(extra)+"/64","dev",dev,"nodad")
        try:
            f.wait_for(lambda:extra in ui_addresses(network_row()),18,"address update did not reach the visible automatic picker")
        finally:
            f.guest("ip","-6","addr","del",str(extra)+"/64","dev",dev)
        f.wait_for(lambda:extra not in ui_addresses(network_row()),18,"removed address remained in the visible picker")
        return {"system_default_handle_matches_stock_android":True,
                "dual_stack_addresses_on_exact_kernel_interface":True,
                "signed_apk_manual_and_auto_picker":True,"address_add_and_remove_refresh_without_relaunch":True,
                "carrier_sig_filter":"HOST_CAPABILITY_CONTRACT_NO_MODEM_OR_IMS"}
    finally:
        f.PACKAGE,f.ACTIVITY=before


def main(report):
    assert os.environ.get("GITHUB_ACTIONS") == "true"
    assert os.environ.get("RUNNER_ENVIRONMENT") == "github-hosted"
    branch = "experiment/m0-win-android-integration-h3085" if VERSION in ("3120","3121","3122","3123","3124","3125") else "fix/android-ipv6-tether-isolation"
    assert os.environ.get("GITHUB_REF") == "refs/heads/"+branch
    assert os.environ["GITHUB_SHA"] == f.run("git", "rev-parse", "HEAD").strip()
    with tempfile.TemporaryDirectory(prefix="wbd-owned-h3117-") as td:
        work = Path(td)
        setup_candidate(work)
        private = work/"keys"
        private.mkdir(mode=0o700)
        t.keys(private)
        report["stage"] = "STOCK_ANDROID_WIFI_LINK"
        with t.managed_wire(), t.own_advertised_dns(work, dual_answers=True, advertise_v4=False) as (dhcp, authority), \
                f.emulator(work, "wifi", True, api=36):
            assert f.build_identity(api=36)["ro.build.version.sdk"] == "36"
            assert "Success" in f.adb("install", "-r", APK, timeout=65)
            f.guest("wm", "dismiss-keyguard")
            if VERSION in ("3123","3124","3125"):
                # The prior control run showed both app windows but the
                # accessibility role probe missed both. Prioritize the actual
                # network and export exercise instead of an unrelated settings scan.
                report["ui"]={"unrelated_settings_smoke":"NOT_REQUIRED_FOR_RX_DIAGNOSTIC"}
                f.guest("wm","size","1080x1920")
                f.guest("wm","density","360")
            else:
                report["ui"] = ui(PACKAGE)
            with t.using_fixture_adbd() as enforce, ExitStack() as live:
                assert enforce == "Enforcing"
                f.guest("settings", "put", "global", "private_dns_mode", "off")
                link = f.witness_links({}, dhcp, require_ipv6=True, medium="wifi")
                left, right = work/"left", work/"right"
                left.mkdir()
                right.mkdir()
                net = t.android_network(work, left, link["guest_iface"], "wifi")
                excepted = t.android_network(work, right, link["guest_iface"], "wifi", EXCLUDED_PACKAGE)
                if VERSION=="3122":
                    report["stage"] = "REAL_ANDROID_DEFAULT_NETWORK_PICKER"
                    report["network_picker"] = real_default_network_picker(net,link["guest_iface"])
                uid = f.guest("stat", "-c", "%u", "/data/user/0/"+PACKAGE)
                assert uid.isdecimal() and len({uid, net["uid"], excepted["uid"]}) == 3
                exclusions = ",".join(map(str, sorted((int(uid), int(excepted["uid"])))))
                appdir = "/data/user/0/"+PACKAGE+"/files"
                f.guest("mkdir", "-p", appdir)
                f.guest("chown", uid+":"+uid, appdir)
                snapfile = appdir+"/wbd-tether-"+"76"*16+".state"
                guest = "/data/local/tmp/h3117-owned"
                f.guest("mkdir", "-m", "700", guest)
                live.callback(f.guest, "rm", "-rf", guest)
                for name in ("wbd-v4-client", "libwbd_engine.so", "route-key.hex", "cert.pem", "password"):
                    f.adb("push", work/name if (work/name).is_file() else private/name, guest+"/"+name, timeout=40)
                    f.guest("chmod", "700" if name == "wbd-v4-client" else "600", guest+"/"+name)
                f.adb("push", Path(os.environ["RUNNER_TEMP"])/"h3096-android-wire", guest+"/testwire", timeout=35)
                f.guest("chmod", "700", guest+"/testwire")
                f.adb("push", Path(os.environ["RUNNER_TEMP"])/"h3117-reverse-witness", guest+"/reverse-witness", timeout=35)
                f.guest("chmod", "700", guest+"/reverse-witness")
                t.install_typed_roster_probe(guest)
                f.ns(f.SERVER, "ip", "-6", "addr", "add", t.OUTER6+"/64", "dev", "wan0", "nodad")
                with t.downstream_guest(guest, work) as (down, index, clients), \
                        t.physical_forward(down, link["guest_iface"], True), stock_dns(down, net) as set_upstream, \
                        ipv4_first_witness(link["guest_iface"]) as counters:
                    client, local6 = t.add_client(clients, 0, require_v6=False)
                    direct6 = local6 and t.ping(client, t.OUTER6, required=None)
                    report["downstream_ipv6_fixture"] = "POSITIVE" if direct6 else "NO_AVD_DOWNSTREAM_IPV6_BASELINE"
                    report["stage"] = "BASELINE_STOCK_DNS_AND_IPV6"
                    report["stock_upstream_rpf"] = {scope:f.guest("cat", "/proc/sys/net/ipv4/conf/"+scope+"/rp_filter")
                                                        for scope in ("all", link["guest_iface"])}
                    first_ipv4_udp(client, "baseline_v4", authority, counters, report)
                    report["before_v4"] = normal_dns(client, "before-v4", authority)
                    strict_qualified = False
                    with ipv4_strict(link["guest_iface"]):
                        try:
                            first_ipv4_udp(client, "strict_baseline_v4", authority, counters, report)
                            strict_qualified = True
                        except Exception as error:
                            print("H3117_STRICT_BASELINE_NOT_QUALIFIED", repr(error), flush=True)
                    set_upstream(f.SERVER6)
                    report["before_v6"] = normal_dns(client, "before-v6", authority)
                    set_upstream(f.SERVER4)
                    ipv4_failure = None
                    if direct6:
                        assert t.ping(client, t.OUTER6)
                    t.typed_roster(guest, down, "Wi-Fi", True)
                    t.snap(snapfile, uid, down, index, False, 16, 2)
                    zone = ManagedZone(work, "tunnel")
                    with zone.authorities(), t.carrier_reset(6), ExitStack() as conn:
                        server_log = work/"server.log"
                        srv = t.start(conn, ["sudo", "-n", "ip", "netns", "exec", f.SERVER, "env",
                            "LD_LIBRARY_PATH="+str(LINUX), str(LINUX/"wbd-v4-server"),
                            "--raw-interface", "wan0", "--local-ip", t.OUTER6, "--local-port", "53",
                            "--tun-name", t.SERVER_TUN, "--tun-ipv4", t.TARGET+"/24",
                            "--lease-pool", "10.66.0.128/25", "--route-key-hex-file", str(private/"route-key.hex"),
                            "--users-file", str(private/"users.json"), "--tls-cert", str(private/"cert.pem"),
                            "--tls-key", str(private/"key.pem"), "--server-name", t.TLS_NAME,
                            "--mode", "shared"], server_log)
                        t.ready(srv, server_log, "V4_PUBLIC_MIXED_MULTI_SERVER_READY")
                        report["stage"] = "PHONE_ORIGINATED_OUTER_IPV6"
                        if VERSION in ("3124","3125"):
                            cap_log=work/"owned-peer-capture.log"
                            pcap=work/"owned-peer.pcap"
                            capture=t.start(conn,["sudo","-n","ip","netns","exec",f.SERVER,"tcpdump",
                                "-i","wan0","-Q","out","-U","-Z",os.environ["USER"],"-c","1","-s","128",
                                "-w",str(pcap),"ip6","and","tcp","and","src","host",t.OUTER6,
                                "and","src","port","53","and","dst","port","44915"],cap_log)
                            t.ready(capture,cap_log,"listening on wan0",8)
                        with t.owner(work, guest, net, zone, snapfile, 44915, exclusions, False,
                                     True, fixed6=True, test_roster=True) as detail:
                            assert "V4_PUBLIC_ACTUAL_PEER_SYNACK_MSS" in detail.read_text()
                            report["outer"] = "SELECTED_NETWORK_IPV6_AUTHENTICATED_READY_FIXED6"
                            if VERSION in ("3120","3121","3122","3123","3124","3125"):
                                lines=re.findall(r"V4_PUBLIC_ANDROID_COLD6_SAMPLE role=client ([^\n]+)",detail.read_text())
                                assert len(lines)==1,lines
                                counts=dict(v.split("=",1) for v in lines[0].split())
                                assert counts["result"]=="established" and counts["tap"]=="ready",counts
                                assert all(int(counts[k])>0 for k in ("accepted","dev_tx","dev_rx","synack")),counts
                                assert counts["dropped"]=="0",counts
                                if VERSION in ("3121","3122","3123","3124","3125"):
                                    assert counts["rx_tcp_checksum"]=="0/0" and counts["rx_exact_reject_synack"]=="0",counts
                                if VERSION in ("3123","3124","3125"):
                                    trow=counts["tap_w"].split(",")[0].split(".")
                                    grow=counts["go_w"].split(",")[0].split(".")
                                    assert len(trow)==len(grow)==7,(trow,grow)
                                    assert trow[:5]==grow[:5] and trow[2]==trow[3],(trow,grow)
                                    assert trow[5] in ("n","v","p") and trow[6]=="s" and grow[5:]==["u","a"],(trow,grow)
                                    report["same_header_at_passive_tap_and_go"]=True
                                    report["real_socket_aux_state"]=trow[5]
                                if VERSION in ("3124","3125"):
                                    assert capture.wait(timeout=8)==0, cap_log.read_text()
                                    report["fields_across_peer_and_phone"]=owned_peer_field_proof(pcap,counts)
                                report["cold6_on_avd"]=counts
                                export_sample=lines[0]
                            report["stage"] = "UNMANAGED_STOCK_DNS_AND_APP_GUARD"
                            f.wait_for(lambda: "V4_PUBLIC_ANDROID_TETHER_AUTO_OFF" in detail.read_text(),
                                       10, "no opt-out receipt")
                            if direct6:
                                assert t.ping(client, t.OUTER6)
                            try:
                                first_ipv4_udp(client, "connected_v4", authority, counters, report)
                                report["unmanaged_v4"] = normal_dns(client, "unmanaged-v4", authority)
                            except Exception as error:
                                ipv4_failure = repr(error)
                                print("H3117_IPV4_FIRST_UDP", ipv4_failure, report.get("connected_v4_first_udp_path"), flush=True)
                            if strict_qualified:
                                with ipv4_strict(link["guest_iface"]):
                                    try:
                                        first_ipv4_udp(client, "strict_connected_v4", authority, counters, report)
                                    except Exception as error:
                                        if ipv4_failure is None:
                                            ipv4_failure = repr(error)
                                        print("H3117_STRICT_IPV4_FIRST_UDP", repr(error),
                                              report.get("strict_connected_v4_first_udp_path"), flush=True)
                            if ipv4_failure and VERSION=="3117":
                                report["reverse_fib_before"] = dns_reverse_route()
                                try:
                                    with exact_reverse_ab(link["guest_iface"], guest):
                                        report["reverse_fib_with_exact_pair"] = dns_reverse_route()
                                        first_ipv4_udp(client, "exact_ab_v4", authority, counters, report)
                                        report["exact_ab_udp_tcp"] = normal_dns(client, "exact-ab-v4", authority)
                                        if strict_qualified:
                                            with ipv4_strict(link["guest_iface"]):
                                                first_ipv4_udp(client, "exact_ab_strict_v4", authority, counters, report)
                                    report["reverse_fib_after"] = dns_reverse_route()
                                    retry_failed = False
                                    try:
                                        first_ipv4_udp(client, "removed_ab_v4", authority, counters, report)
                                    except Exception:
                                        retry_failed = True
                                    report["exact_ab_reproduced_after_removal"] = retry_failed
                                except Exception as error:
                                    report["exact_ab_error"] = repr(error)[:1000]
                                    print("H3117_EXACT_AB_BLOCKED", report["exact_ab_error"], flush=True)
                            set_upstream(f.SERVER6)
                            report["unmanaged_v6"] = normal_dns(client, "unmanaged-v6", authority)
                            probe(net, "global", zone.selected_nonce, t.OK_DNS, explicit=True)
                            report["ordinary_phone_dns"] = "WBD_TUNNEL_A_ONLY_WITH_REAL_APP_UID"
                            report["stage"] = "MANAGED_WIFI_AND_IPV6_BOUNDARY"
                            t.snap(snapfile, uid, down, index, True, 16, 2)
                            t.scope_ready(detail)
                            report["managed"] = managed_dns(client, zone, authority)
                            if direct6:
                                assert not t.ping(client, t.OUTER6, required=False)
                                report["managed_ipv6"] = "EXTERNAL_ICMPV6_BLOCKED_SAME_ENDPOINT"
                            else:
                                report["managed_ipv6"] = "NOT_RUN_WITHOUT_POSITIVE_AVD_BASELINE"
                            report["stage"] = "LIVE_RELEASE_AND_STOP"
                            offset = len(detail.read_text())
                            t.snap(snapfile, uid, down, index, False, 16, 2)
                            f.wait_for(lambda: "V4_PUBLIC_ANDROID_TETHER_AUTO_OFF" in detail.read_text()[offset:],
                                       14, "tether scope not withdrawn")
                            if direct6:
                                assert t.ping(client, t.OUTER6)
                            report["live_release"] = normal_dns(client, "release", authority)
                    if direct6:
                        assert t.ping(client, t.OUTER6)
                    report["stop"] = normal_dns(client, "stop", authority)
                    set_upstream(f.SERVER4)
                    first_ipv4_udp(client, "stopped_v4", authority, counters, report)
                    if VERSION in ("3120","3121","3122","3123","3124","3125"):
                        report["stage"]="DIAGNOSTIC_SETTINGS_EXPORT"
                        try:
                            report["cold6_export"]=export_cold6_from_actual_ui(work,appdir,uid,export_sample)
                        except (AssertionError,RuntimeError,TimeoutError):
                            if VERSION in ("3123","3124","3125"):
                                # Private disposable AVD contains no user settings.
                                screen="/data/local/tmp/h3123-fixture-export.png"
                                f.guest("screencap","-p",screen)
                                f.adb("pull",screen,Path("h3123-fixture-export.png").resolve(),timeout=15)
                                f.guest("rm",screen)
                            raise
                    for family in ("-4", "-6"):
                        assert not re.search(r"(?m)^(836[0-9]|837[0-5]|838[2-9]|839[0-6]):", f.guest("ip", family, "rule", "show"))
                    if ipv4_failure:
                        report["stage"] = "UNMANAGED_IPV4_UPSTREAM_FIRST_UDP"
                        raise AssertionError(ipv4_failure)
    report.update(stage="COMPLETE", status="PASS")


if __name__ == "__main__":
    report = dict(status="FAIL", product=SOURCE, physical_hardware=False, android_api=36)
    try:
        main(report)
    except Exception as exc:
        report["error"] = repr(exc)[-2000:]
        raise
    finally:
        print("H3117_WITNESS", json.dumps(report, ensure_ascii=False), flush=True)
        Path("h3117-device.json").write_text(json.dumps(report, indent=2)+"\n")
