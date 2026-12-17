"""Test-only command selection and real kernel evidence for IPv4 Full Cone."""
import ctypes
import errno
from pathlib import Path
from ipaddress import ip_interface, ip_network
import json
import os
import platform
import re
import shutil
import socket
import subprocess
import sys

from m0_dual_outer_lifecycle import S, SERVER_TUN, SUBNET, cmd
from m0_dual_tcp_lane_smoke import ns, run

XT_BACKENDS = ("iptables-nft", "iptables-legacy")
NETLINK_ARMS = {
    "nft-netlink": ("nft-netlink", False, None),
    "nft-cli-fallback": ("nftables", True, "direct"),
    "iptables-nft-fallback": ("iptables-nft", False, "direct"),
    "iptables-legacy-fallback": ("iptables-legacy", False, "direct"),
}
BACKENDS = ("nft-preferred", *XT_BACKENDS, *NETLINK_ARMS)
NFQUEUE_PROC = "/proc/net/netfilter/nfnetlink_queue"
# Linux audit architecture and syscall(__NR_socket) for the two native runners.
NATIVE_SECCOMP = {"x86_64":(0xC000003E,41), "aarch64":(0xC00000B7,198)}
NETLINK_NETFILTER = 12
SOCK_TYPE_MASK = 0xf|socket.SOCK_CLOEXEC|socket.SOCK_NONBLOCK
PROFILE_BITS = {
    "direct": (SOCK_TYPE_MASK,socket.SOCK_DGRAM|socket.SOCK_CLOEXEC|socket.SOCK_NONBLOCK),
    "nfqueue": (SOCK_TYPE_MASK,socket.SOCK_RAW|socket.SOCK_CLOEXEC|socket.SOCK_NONBLOCK),
}


class SockFilter(ctypes.Structure):
    _fields_ = [("code",ctypes.c_uint16),("jt",ctypes.c_uint8),("jf",ctypes.c_uint8),("k",ctypes.c_uint32)]


class SockFProg(ctypes.Structure):
    _fields_ = [("len",ctypes.c_uint16),("filter",ctypes.POINTER(SockFilter))]


def socket_filter(profile):
    # Only this fixture subprocess and its children inherit the filter. No
    # host settings, removed executables, or alternate product switches. The
    # nft CLI and iptables use RAW netlink; the product's direct nft API uses
    # DGRAM. NFQUEUE is opt-in RAW|NONBLOCK and can be denied independently.
    arch,sysno=NATIVE_SECCOMP[platform.machine()]
    mask,bits=PROFILE_BITS[profile]
    ld,jeq,band,ret=0x20,0x15,0x54,0x06
    allow,unavailable=0x7FFF0000,0x00050000|errno.EPROTONOSUPPORT
    rules=[
        (ld,0,0,4),      # seccomp_data.arch
        (jeq,0,9,arch),
        (ld,0,0,0),      # seccomp_data.nr
        (jeq,0,7,sysno),
        (ld,0,0,16),     # args[0] AF_NETLINK, lower LE word
        (jeq,0,5,socket.AF_NETLINK),
        (ld,0,0,32),     # args[2] NETLINK_NETFILTER
        (jeq,0,3,NETLINK_NETFILTER),
        (ld,0,0,24),     # args[1] socket type and flags
        (band,0,0,mask),
        (jeq,1,0,bits),
        (ret,0,0,allow),
        (ret,0,0,unavailable),
    ]
    prog=(SockFilter*len(rules))(*(SockFilter(*x) for x in rules))
    f=SockFProg(len(prog),prog)
    libc=ctypes.CDLL(None,use_errno=True)
    libc.prctl.argtypes=(ctypes.c_int,ctypes.c_ulong,ctypes.c_ulong,ctypes.c_ulong,ctypes.c_ulong)
    libc.prctl.restype=ctypes.c_int
    if libc.prctl(38,1,0,0,0) or libc.prctl(22,2,ctypes.addressof(f),0,0):
        e=ctypes.get_errno()
        raise OSError(e,os.strerror(e))


def probe_profiles(profile=None):
    if profile:
        socket_filter(profile)
    specs=(
        ("direct_nf_tables", socket.AF_NETLINK,socket.SOCK_DGRAM|socket.SOCK_CLOEXEC|socket.SOCK_NONBLOCK,NETLINK_NETFILTER),
        ("nfqueue", socket.AF_NETLINK,socket.SOCK_RAW|socket.SOCK_CLOEXEC|socket.SOCK_NONBLOCK,NETLINK_NETFILTER),
        ("real_cli_netfilter", socket.AF_NETLINK,socket.SOCK_RAW|socket.SOCK_CLOEXEC,NETLINK_NETFILTER),
        ("route_netlink", socket.AF_NETLINK,socket.SOCK_DGRAM|socket.SOCK_CLOEXEC,0),
        ("ordinary_udp", socket.AF_INET,socket.SOCK_DGRAM|socket.SOCK_CLOEXEC,0),
    )
    result={}
    for name,family,sock_type,protocol in specs:
        try:
            with socket.socket(family,sock_type,protocol):
                result[name]=0
        except OSError as e:
            result[name]=e.errno
    denied={"direct":"direct_nf_tables","nfqueue":"nfqueue"}.get(profile)
    assert all(result[k]==(errno.EPROTONOSUPPORT if k==denied else 0) for k,_,_,_ in specs), (profile,result)
    return {"profile":profile,"errno_by_socket_signature":result}


def queue_sample(pid, num):
    path=Path(f"/proc/{pid}/net")/"netfilter/nfnetlink_queue"
    cols=("queue_id","peer_portid","pending","copy_mode","copy_range","queue_dropped","user_dropped","id_sequence","reserved")
    values, = (list(map(int,l.split())) for l in path.read_text().splitlines() if int(l.split()[0])==num)
    assert len(values)==len(cols),values
    row=dict(zip(cols,values))
    # Header-only lazy learning on the nft dataplane, not per-packet copying.
    assert row["copy_mode"]==2 and row["copy_range"]==68,row
    return row

APPLIED = "V4_PUBLIC_SERVER_FULL_CONE_APPLIED"
STOP = "V4_PUBLIC_SERVER_FULL_CONE_STOP_DRAINED"
GUARD = "wbd-fixture-existing-forward-drop"
GUARD_PORT = 46437
LOCAL_PORT = 46438
XTABLES_HOOKS = {"raw": "PREROUTING", "security": "FORWARD"}


def tool(name):
    # xtables is a multi-call binary. Keep the executable name/symlink instead
    # of resolving into an unrecognized xtables-{nft,legacy}-multi dispatch.
    location = shutil.which(name)
    if location is None:
        raise RuntimeError(f"CAPABILITY_UNAVAILABLE missing runner executable: {name}")
    return Path(location).absolute()


class Backend:
    def __init__(self, selected):
        assert selected in (None, *BACKENDS)
        self.selected = selected
        self.netlink_arm = selected in NETLINK_ARMS
        self.expected,self.has_nft,self.fault = NETLINK_ARMS.get(selected,(selected,False,None))
        self.xt = self.expected in XT_BACKENDS
        # Preserve the historical explicit iptables fixtures on newer
        # products without changing their original pinned builds.
        if not self.netlink_arm and self.xt:
            self.fault = "direct"
        self.iptables = tool(self.expected if self.xt else "iptables-nft" if self.netlink_arm else "iptables")

    def launch(self, executable, deny_queue=False):
        profile="nfqueue" if deny_queue else self.fault
        if not profile:
            return [executable]
        return [sys.executable,Path(__file__).resolve(),"exec-socket-profile",profile,executable]

    def probe(self, deny_queue=False):
        profile="nfqueue" if deny_queue else self.fault
        return json.loads(ns(S,sys.executable,Path(__file__).resolve(),"probe-socket-profile",profile or "none"))

    def ipt(self, *args):
        return ns(S, self.iptables, "-w", "3", *args)

    def service_path(self, secret, without_nfqueue=False):
        if not self.xt and not self.netlink_arm:
            assert not without_nfqueue
            return [], ({"nft_present":True,"nft":str(tool("nft"))}
                        if self.selected else {})
        name = "service-tools-no-nfqueue" if without_nfqueue else "service-tools"
        path = secret / name
        path.mkdir(exist_ok=True)
        targets = {k: tool(k) for k in ("ip", "tc", "sysctl")}
        suffix = self.iptables.name.removeprefix("iptables")
        for family in ("iptables", "ip6tables"):
            for postfix in ("", "-save", "-restore"):
                command = family + suffix + postfix
                targets[family+postfix] = targets[command] = tool(command)
        for name, target in targets.items():
            link = path/name
            if not link.exists():
                link.symlink_to(target)
        if self.has_nft:
            link=path/"nft"
            if not link.exists():
                link.symlink_to(tool("nft"))
        nft=shutil.which("nft", path=str(path))
        assert bool(nft)==self.has_nft
        other = "iptables-legacy" if self.iptables.name == "iptables-nft" else "iptables-nft"
        assert shutil.which(other, path=str(path)) is None
        alias = ns(S,path/"iptables","--version").strip()
        assert alias == self.version(), (alias,self.version())
        env = ["PATH="+str(path)]
        if without_nfqueue:
            # Preserve real iptables + ordinary NAT/filter support, deny only
            # the actual distro's NFQUEUE target plugin to this process.
            pkg = run("dpkg-query","-L","iptables").splitlines()
            nfqueue, = (Path(p) for p in pkg if p.endswith("/libxt_NFQUEUE.so"))
            assert nfqueue.is_file(), nfqueue
            plugins = path/"xtables"
            plugins.mkdir(exist_ok=True)
            for source in nfqueue.parent.glob("*.so"):
                if source != nfqueue:
                    link = plugins/source.name
                    if not link.exists():
                        link.symlink_to(source)
            assert not (plugins/nfqueue.name).exists()
            env += ["XTABLES_LIBDIR="+str(plugins)]
        extra={"expected_backend":self.expected,"nft_path":nft,"socket_fault_profile":self.fault} if self.netlink_arm else {}
        return env, {"nft_present":bool(nft),"iptables":str(self.iptables),
                     "iptables_version":alias,"alternative_iptables_present":False,
                     "nfqueue_plugin_excluded":without_nfqueue,**extra}

    def version(self):
        version = ns(S,self.iptables,"--version").strip()
        if self.xt or self.netlink_arm:
            expected = "(nf_tables)" if self.iptables.name == "iptables-nft" else "(legacy)"
            assert version.endswith(expected),(self.selected,version)
        return version

    def capability(self):
        assert self.xt
        chain = "wbd_fixture_nfqueue_probe"
        target = ("-p","udp","-j","NFQUEUE","--queue-num","41970")
        result = {"kernel":run("uname","-r").strip(),"iptables":self.version(),"checks":{}}
        for table in XTABLES_HOOKS:
            try:
                # Unreferenced, fixture-owned chain; no packets can hit this
                # sentinel. Probe actual extension/kernel rule and readback.
                self.ipt("-t",table,"-N",chain)
                try:
                    self.ipt("-t",table,"-A",chain,*target)
                    try:
                        self.ipt("-t",table,"-C",chain,*target)
                        result["checks"][table] = self.ipt("-t",table,"-S",chain).splitlines()
                    finally:
                        self.ipt("-t",table,"-D",chain,*target)
                finally:
                    self.ipt("-t",table,"-X",chain)
            except subprocess.CalledProcessError as e:
                raise RuntimeError(f"CAPABILITY_UNAVAILABLE {self.selected}/{table}: {e.output}") from e
        return result

    def deny_capability(self, env):
        assert self.xt
        chain = "wbd_fixture_nfqueue_denial"
        target = ("-p","udp","-j","NFQUEUE","--queue-num","41970")
        self.ipt("-t","raw","-N",chain)
        try:
            probe = subprocess.run(cmd(S,"env",*env,"iptables","-w","3","-t","raw","-A",chain,*target),
                                   text=True,capture_output=True,timeout=12)
            if probe.returncode==0:
                self.ipt("-t","raw","-D",chain,*target)
            # xtables 1.8.10 reports the unavailable plugin's option rather
            # than its target name; the same exact rule passed with the full
            # distro plugin path in capability() immediately beforehand.
            output = probe.stdout + probe.stderr
            assert probe.returncode!=0 and ("NFQUEUE" in output or "--queue-num" in output), (probe.returncode,output)
            return {"rc":probe.returncode,"stderr":probe.stderr[-1200:]}
        finally:
            self.ipt("-t","raw","-X",chain)

    def snapshots(self):
        tables = ["nat","filter"]
        if self.xt:
            tables += list(XTABLES_HOOKS)
        return {t:self.ipt("-t",t,"-S").splitlines() for t in tables}

    def guard_spec(self, peer):
        return ("FORWARD","-i","wan0","-o",SERVER_TUN,"-s",peer,"-d",SUBNET,"-p","udp",
                "--sport",str(GUARD_PORT),"-m","comment","--comment",GUARD,"-j","DROP")

    def install_guard(self, peer):
        self.ipt("-t","filter","-I",*self.guard_spec(peer))
        self.ipt("-t","filter","-C",*self.guard_spec(peer))

    def guard_counter(self):
        lines = self.ipt("-t","filter","-L","FORWARD","-n","-v","-x").splitlines()
        line, = (l for l in lines if GUARD in l)
        return int(line.split()[0])

    def owned_iptables(self, live, table, public, mapped=None, expired=None):
        assert self.xt
        evidence = {}
        for table_name, hook in XTABLES_HOOKS.items():
            lines = live[table_name]
            chain, = (row.split()[1] for row in lines
                      if row.startswith("-N wbd_fc_"))
            assert chain==table, (chain,table)
            hooked, = (row for row in lines if row.startswith("-A "+hook+" ") and
                       re.search(r" -j "+re.escape(chain)+r"(?: |$)",row))
            queue_lines = [row for row in lines if row.startswith("-A "+chain+" ") and
                           re.search(r" -j NFQUEUE(?: |$)",row)]
            if table_name=="raw":
                assert "-i wan0 " in hooked and f"-d {public}/32 " in hooked and "-p udp " in hooked,hooked
                ports = {int(m) for r in queue_lines for m in re.findall(r" --dport (\d+)(?: |$)",r)}
                assert len(ports)==len(queue_lines),(ports,queue_lines)
                assert mapped is None or int(mapped[1]) in ports,(mapped,queue_lines)
                assert expired is None or int(expired[1]) not in ports,(expired,queue_lines)
            else:
                assert len(queue_lines)==1,(self.selected,table_name,chain,lines)
                # The lease pool is a subset of the actual WBD TUN prefix.
                # Existing nft and iptables NAT are both scoped to the TUN's
                # kernel network, not to the pool's narrower lease mask.
                links = json.loads(ns(S,"ip","-j","-4","addr","show","dev",SERVER_TUN))
                addr, = (addr for link in links for addr in link["addr_info"] if addr["family"]=="inet")
                tun_network = ip_interface(f"{addr['local']}/{addr['prefixlen']}").network
                assert ip_network(SUBNET).subnet_of(tun_network),(SUBNET,tun_network)
                scoped = hooked+" "+queue_lines[0]
                for term in (f"-i {SERVER_TUN} ", "-o wan0 ", "-p udp ", f"-s {tun_network} "):
                    assert term in scoped,(term,scoped)
            evidence[table_name]={"chain":chain,"hook":hooked,"queue_rules":queue_lines,
                                  "owned_rules":[r for r in lines if r.startswith("-A "+chain+" ")]}
        return evidence

    def expect_disabled(self, live):
        if self.xt:
            assert not any("wbd_fc_" in line or "-j NFQUEUE" in line
                           for t in XTABLES_HOOKS for line in live[t]),live

    def receipt(self, lines):
        line, = lines
        fields = dict(re.findall(r"([a-z_]+)=([^\s]+)",line))
        if self.xt or self.netlink_arm:
            assert fields.get("backend")==self.expected,line
        elif self.selected == "nft-preferred":
            assert fields.get("backend") in ("nft","nftables","nft-netlink"),line
        return fields


if __name__=="__main__":
    action,profile,*args=sys.argv[1:]
    if action=="probe-socket-profile":
        assert not args
        print(json.dumps(probe_profiles(None if profile=="none" else profile)))
    else:
        assert action=="exec-socket-profile" and args
        socket_filter(profile)
        os.execv(args[0],args)
