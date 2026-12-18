"""H3052 restricted routed/attached IPv6 network for the official stock AVD fixture."""
from contextlib import ExitStack, contextmanager
from ipaddress import ip_address
import json
from pathlib import Path
import re
import secrets
import shlex
import signal
import socket
import subprocess
import sys
import time

from m0_android_root_fixture import BRIDGE, CLIENT6, SERVER, SERVER6, SERIAL, adb, call, guest, host, ns, wait_for

ROUTER="wbd-h3052-v6-router"
ROUTER_BRIDGE_PORT="m0h3052r0"
ROUTER_LAN="g6lan"
ROUTER_WAN="g6wan"
SERVER_WAN="r6wan"
ROUTED_PREFIX="fd42:b0d:80::/64"
ROUTED_PEER="fd42:b0d:80::2"
LAN_LL="fe80::3052:1"
WAN_LL="fe80::3052:2"
ECHO_PORT=38197
SYN_PORT=443
CLIENT_PORT=44100
TABLE=re.compile(r"(?:[1-9][0-9]{0,9}|[A-Za-z][A-Za-z0-9_.-]{0,30})")
UNSCOPED={"main","local","default","unspec","0","253","254","255"}


def terminate_owned(proc):
    if proc.poll() is None:
        proc.send_signal(signal.SIGINT)
        try:
            proc.wait(5)
        except subprocess.TimeoutExpired:
            proc.terminate()
            proc.wait(5)


@contextmanager
def routed_wire():
    assert ROUTER not in {row.split()[0] for row in host("ip","netns","list").splitlines() if row}
    with ExitStack() as cleanup:
        host("ip","netns","add",ROUTER)
        cleanup.callback(host,"ip","netns","del",ROUTER)
        ns(ROUTER,"ip","link","set","lo","up")
        host("ip","link","add",ROUTER_BRIDGE_PORT,"type","veth","peer","name",ROUTER_LAN,"netns",ROUTER)
        cleanup.callback(host,"ip","link","del",ROUTER_BRIDGE_PORT)
        host("ip","link","set",ROUTER_BRIDGE_PORT,"master",BRIDGE,"up")
        ns(SERVER,"ip","link","add",SERVER_WAN,"type","veth","peer","name",ROUTER_WAN,"netns",ROUTER)
        cleanup.callback(ns,SERVER,"ip","link","del",SERVER_WAN)
        for net,dev in ((ROUTER,ROUTER_LAN),(ROUTER,ROUTER_WAN),(SERVER,SERVER_WAN)):
            ns(net,"ip","link","set",dev,"mtu","1500","up")
        for net,dev,addr in (
            (ROUTER,ROUTER_LAN,"fd42:b0d:79::52/64"),(ROUTER,ROUTER_LAN,LAN_LL+"/64"),
            (ROUTER,ROUTER_WAN,"fd42:b0d:80::1/64"),(ROUTER,ROUTER_WAN,WAN_LL+"/64"),
            (SERVER,SERVER_WAN,ROUTED_PEER+"/64"),
        ):
            ns(net,"ip","-6","addr","add",addr,"dev",dev,"nodad")
        # A host-specific path overrides this namespace's original .79/64
        # test/control interface only for the exact stock guest.
        ns(SERVER,"ip","-6","route","add",CLIENT6+"/128","via",WAN_LL,"dev",SERVER_WAN,"src",ROUTED_PEER)
        assert not ns(ROUTER,"ip","-6","route","show","default").strip()
        assert not ns(ROUTER,"ip","-4","route","show","default").strip()
        ns(ROUTER,"sysctl","-qw","net.ipv6.conf.all.forwarding=1")
        assert ns(ROUTER,"cat","/proc/sys/net/ipv6/conf/all/forwarding").strip()=="1"
        yield


def mark_command(probe,handle):
    text=guest(probe,handle)
    m=re.fullmatch(r"MARK=(0x[0-9a-f]+)",text)
    assert m and int(m[1],16)>0,"stock Bionic selected Network returned no owned socket mark"
    return m[1]


def route_output(peer,mark=None):
    command=["ip","-o","-6","route","get",peer]
    if mark is not None:
        command+=["mark",mark]
    r=call(("adb","-s",SERIAL,"shell",shlex.join(command)),check=False,timeout=6)
    if r.returncode:
        return {"kind":"NO_ROUTE" if re.search(r"unreachable|no route",r.stderr,re.I) else "QUERY_FAILED"}
    tokens=r.stdout.split()
    out={"kind":"ROUTE"}
    if not tokens or tokens[0].removesuffix("/128")!=peer:
        return {"kind":"UNVERIFIED_DESTINATION"}
    for field in ("src","dev","via","table"):
        if tokens.count(field)>1:
            return {"kind":"UNVERIFIED_DUPLICATE"}
        if field in tokens and tokens.index(field)+1<len(tokens):
            out[field]=tokens[tokens.index(field)+1]
    return out


def matches(route,dev,next_hop):
    try:
        return (route["kind"]=="ROUTE" and route["dev"]==dev and ip_address(route["src"])==ip_address(CLIENT6)
                and (ip_address(route["via"])==ip_address(next_hop) if next_hop else "via" not in route))
    except (KeyError,ValueError,TypeError):
        return False


def attested_table(device,mark):
    actual=route_output(SERVER6,mark)
    assert matches(actual,device,None),"selected mark does not use the attached stock WLAN entry"
    table=actual.get("table","")
    if TABLE.fullmatch(table) and table not in UNSCOPED:
        return table
    candidates=set()
    for row in guest("ip","-6","-o","rule","show").splitlines():
        binding=re.search(r"\bfwmark (0x[0-9a-fA-F]+)(?:/(0x[0-9a-fA-F]+))?\s+lookup (\S+)",row)
        if not binding or "uidrange" in row or "iif " in row or "oif " in row:
            continue
        value,mask,which=binding.groups()
        if not TABLE.fullmatch(which) or which in UNSCOPED:
            continue
        if int(mark,16)&(int(mask,16) if mask else 0xffffffff)!=int(value,16):
            continue
        dump=guest("ip","-6","-o","route","show","table",which)
        if any(line.startswith("fd42:b0d:79::/64 ") and f" dev {device} " in f" {line} "
                for line in dump.splitlines()):
            candidates.add(which)
    assert len(candidates)==1,"could not uniquely witness the actual Bionic marked Network routing table"
    return candidates.pop()


@contextmanager
def selected_routed_prefix(device,mark,receipt):
    assert re.fullmatch(r"wlan[0-9]+",device)
    direct=route_output(ROUTED_PEER,mark)
    if matches(direct,device,LAN_LL):
        receipt["fixture_prefix_route"]="EXACT_KERNEL_ROUTE_ALREADY_PRESENT"
        yield
        return
    assert direct["kind"]=="NO_ROUTE","refusing to replace existing route to a different family/interface/next hop"
    table=attested_table(device,mark)
    args=[ROUTED_PREFIX,"via",LAN_LL,"dev",device,"src",CLIENT6,"table",table]
    guest("ip","-6","route","add",*args)
    try:
        assert matches(route_output(ROUTED_PEER,mark),device,LAN_LL),"added prefix not chosen by actual selected Network mark"
        receipt["fixture_prefix_route"]="INSTALLED_FOR_EXACT_SELECTED_TABLE"
        yield
    finally:
        guest("ip","-6","route","del",*args)
        residue=guest("ip","-6","-o","route","show","table",table)
        receipt["fixture_prefix_route_removed"]=not any(
            line.startswith(ROUTED_PREFIX+" ") and LAN_LL in line for line in residue.splitlines())
        assert receipt["fixture_prefix_route_removed"]


def serve(peer,token):
    assert peer in (SERVER6,ROUTED_PEER) and re.fullmatch(r"[a-f0-9]{16}",token)
    with socket.socket(socket.AF_INET6,socket.SOCK_DGRAM) as sock:
        sock.setsockopt(socket.IPPROTO_IPV6,socket.IPV6_V6ONLY,1)
        sock.bind((peer,ECHO_PORT))
        sock.settimeout(12)
        print("LISTENING",flush=True)
        body,source=sock.recvfrom(64)
        assert body==token.encode("ascii") and ip_address(source[0])==ip_address(CLIENT6)
        assert sock.sendto(body,source)==16
        print("OWNED_SOURCE_AND_BODY_PASS",flush=True)


def echo_control(probe,handle,peer,mark,out):
    token=secrets.token_hex(8)
    path=out/"udp-control-runner-only.log"
    with path.open("w",encoding="utf-8") as log:
        p=subprocess.Popen(["sudo","-n","ip","netns","exec",SERVER,sys.executable,"-B","-u",
            str(Path(__file__).resolve()),"serve",peer,token],stdout=log,stderr=subprocess.STDOUT)
        try:
            wait_for(lambda:p.poll() is None and "LISTENING" in path.read_text(),6,"owned IPv6 UDP echo was not listening")
            text=guest(probe,handle,peer,token,timeout=8)
            seen=re.fullmatch(r"ECHO=PASS MARK=(0x[0-9a-f]+) SOURCE=([0-9a-fA-F:]+)",text)
            assert seen and seen[1]==mark and ip_address(seen[2])==ip_address(CLIENT6)
            assert p.wait(4)==0 and "OWNED_SOURCE_AND_BODY_PASS" in path.read_text()
            return True
        finally:
            terminate_owned(p)


def ns_mac(net,device):
    dev,=json.loads(ns(net,"ip","-j","link","show","dev",device))
    return dev["address"].lower()


def neighbor(records,ip,mac):
    for line in records.splitlines():
        row=line.split()
        if not row or "lladdr" not in row or row.index("lladdr")+1>=len(row):
            continue
        try:
            if (ip_address(row[0])==ip_address(ip) and row[row.index("lladdr")+1].lower()==mac and
                set(row)&{"REACHABLE","STALE","DELAY","PROBE"}):
                return True
        except ValueError:
            pass
    return False


def ndp_witness(device,guest_mac,routed):
    if not routed:
        return {"guest_peer_ndp":neighbor(guest("ip","-6","-o","neigh","show","dev",device),
                                          SERVER6,ns_mac(SERVER,"wan0"))}
    backwards=ns(SERVER,"ip","-o","-6","route","get",CLIENT6)
    return {
        "guest_router_linklocal_ndp":neighbor(guest("ip","-6","-o","neigh","show","dev",device),
                                               LAN_LL,ns_mac(ROUTER,ROUTER_LAN)),
        "router_guest_ndp":neighbor(ns(ROUTER,"ip","-6","-o","neigh","show","dev",ROUTER_LAN),
                                     CLIENT6,guest_mac.lower()),
        "router_server_ndp":neighbor(ns(ROUTER,"ip","-6","-o","neigh","show","dev",ROUTER_WAN),
                                      ROUTED_PEER,ns_mac(SERVER,SERVER_WAN)),
        "server_router_linklocal_ndp":neighbor(ns(SERVER,"ip","-6","-o","neigh","show","dev",SERVER_WAN),
                                                WAN_LL,ns_mac(ROUTER,ROUTER_WAN)),
        "server_return_path_uses_gateway":f"via {WAN_LL} dev {SERVER_WAN}" in backwards,
    }


@contextmanager
def capture_path(out,peer,routed,receipt):
    net_if=(("router_lan",ROUTER,ROUTER_LAN),("router_wan",ROUTER,ROUTER_WAN)) if routed else (
        ("direct_server",SERVER,"wan0"),)
    selector=(f"ip6 and tcp and ((src host {CLIENT6} and src port {CLIENT_PORT} and dst host {peer} and dst port {SYN_PORT}) "
              f"or (src host {peer} and src port {SYN_PORT} and dst host {CLIENT6} and dst port {CLIENT_PORT}))")
    captures={}
    with ExitStack() as stack:
        try:
            for label,net,dev in net_if:
                path=out/f"{label}-headers-runner-only.log"
                stream=stack.enter_context(path.open("w",encoding="utf-8"))
                proc=subprocess.Popen(["sudo","-n","ip","netns","exec",net,"tcpdump",
                    "-i",dev,"-n","-tt","-l","--immediate-mode","-s","96",selector],
                    stdout=stream,stderr=subprocess.STDOUT)
                stack.callback(terminate_owned,proc)
                captures[label]=(path,proc)
                wait_for(lambda:proc.poll() is None and f"listening on {dev}" in path.read_text(),5,
                         "owned IPv6 outer header monitor not ready")
            yield
        finally:
            time.sleep(.25)
            for label,(path,proc) in captures.items():
                terminate_owned(proc)
                text=path.read_text(encoding="utf-8")
                n=re.search(r"(?m)^(\d+) packets? dropped by kernel$",text)
                stat={"syn":0,"syn_ack":0,"reset":0,"headers":0,"kernel_drops":int(n[1]) if n else None}
                for flags in re.findall(r"\bFlags \[([A-Z.]+)\]",text):
                    stat["headers"]+=1
                    if "R" in flags:
                        stat["reset"]+=1
                    if "S" in flags:
                        stat["syn_ack" if "." in flags else "syn"]+=1
                receipt[label]=stat


MARKERS={
    "cli_go_entry":"V4_PUBLIC_ANDROID_GO_ENTRY role=client",
    "cli_args_accepted":"V4_PUBLIC_ANDROID_GO_ARGS_ACCEPTED role=client",
    "original_mode_selected":"WBD_DUAL_RUST_TCP_SELECTED role=client",
    "interface_found":"V4_PUBLIC_ANDROID_GO_INTERFACE_FOUND role=client",
    "android_marked_route_verified":"V4_PUBLIC_ANDROID_GO_MARKED_ROUTE_VERIFIED role=client",
    "marked_underlay_selected":"V4_PUBLIC_UNDERLAY_SELECTED role=client",
    "go_mtu_ready":"V4_PUBLIC_ANDROID_GO_MTU_READY role=client",
    "mtu_prepared":"V4_PUBLIC_MTU_PREPARE role=client",
    "tun_open_attempted":"V4_PUBLIC_ANDROID_GO_TUN_OPEN_ATTEMPTED role=client",
    "tun_opened":"V4_PUBLIC_ANDROID_GO_TUN_OPENED role=client",
    "raw_ready":"V4_PUBLIC_RAW_AF_PACKET_READY role=client",
    "tls_verified":"V4_PUBLIC_ANDROID_TLS_HANDSHAKE_VERIFIED role=client",
    "native_ready":"V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client",
    "uid_rules_applied":"V4_PUBLIC_ANDROID_UID_ROUTE_INSTALLED",
}
ERRORS=(
    ("ORIGINAL_PHYSICAL_ROUTE_LOOKUP","original physical route lookup:"),
    ("ORIGINAL_ROUTE_READBACK_PARSE","original physical route readback:"),
    ("MARKED_ROUTE_SOURCE_NOT_INSTALLED","physical route source not installed"),
    ("ANDROID_SELECTED_NETWORK_BIND","Android selected Network rejected socket binding"),
    ("ANDROID_SELECTED_SOCKET_MARK","Android selected Network socket lacks an OS route mark"),
    ("ANDROID_NO_USABLE_IPV6_SOURCE","Android selected Network has no usable routable IPv6 source"),
    ("REQUESTED_INTERFACE_OR_SOURCE_MISMATCH","Android selected Network path does not match requested physical interface/source"),
    ("AF_PACKET_OR_KERNEL_SETUP","AF_PACKET"),
    ("OWNED_NEIGHBOR_RESOLUTION","neighbor"),
)


def phase_witness(out):
    path=out/"android-root-client.log"
    if not path.is_file() or path.stat().st_size>2*1024*1024:
        return {"last_marker":"NO_NATIVE_LOG"}
    text=path.read_text(encoding="utf-8",errors="replace")
    phases={name:text.count(marker) for name,marker in MARKERS.items()}
    last=next((name for name in reversed(tuple(MARKERS)) if phases[name]),"NO_TYPED_NATIVE_MARKER")
    error_lines=[line for line in text.splitlines()[-18:] if re.search(r"\bwbd(?:-v4)?-client:\s|^error:",line,re.I)]
    err=next((label for label,needle in ERRORS if any(needle in line for line in error_lines)),"UNCLASSIFIED_OR_NONE")
    allowed={"FLAG_SYNTAX","ANDROID_NETWORK_SCOPE","PASSWORD_FILE","ROUTE_KEY_FILE","ROUTE_KEY_VALUE",
        "REQUIRED_COLD_SETTINGS","INSTALLATION_ID","TLS_CA_FILE","PEER_ADDRESS","MTU","OTHER",
        "ROOT_UID","MODE","NETWORK_INTERFACE","DNS","PEER","PEER_PATH","SCOPE_SOCKET","SCOPE_BIND","SCOPE_MARK",
        "MARKED_ROUTE_QUERY","MARKED_ROUTE_READBACK","MARKED_ROUTE_INTERFACE","MARKED_ROUTE_SOURCE",
        "TUN_OPEN","TUN_POLICY","TUN_SHARED"}
    typed=[]
    for cls in re.findall(r"V4_PUBLIC_ANDROID_(?:PRE_TUN_FAILED|GO_ARGS_REJECTED) role=client class=([A-Z_]+)(?:\s|$)",text):
        if cls in allowed and cls not in typed:
            typed.append(cls)
    return {"last_marker":last,"markers":phases,"error_category":err,"startup_fault_classes":typed}


if __name__=="__main__":
    assert len(sys.argv)==4 and sys.argv[1]=="serve"
    serve(sys.argv[2],sys.argv[3])
