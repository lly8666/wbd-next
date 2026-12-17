"""Test-only command selection and real kernel evidence for IPv4 Full Cone."""
from pathlib import Path
from ipaddress import ip_interface, ip_network
import json
import re
import shutil
import subprocess

from m0_dual_outer_lifecycle import S, SERVER_TUN, SUBNET, cmd
from m0_dual_tcp_lane_smoke import ns, run

BACKENDS = ("nft-preferred", "iptables-nft", "iptables-legacy")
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
        self.xt = selected in BACKENDS[1:]
        self.iptables = tool(selected if self.xt else "iptables")

    def ipt(self, *args):
        return ns(S, self.iptables, "-w", "3", *args)

    def service_path(self, secret, without_nfqueue=False):
        if not self.xt:
            assert not without_nfqueue
            return [], ({"nft_present":True,"nft":str(tool("nft"))}
                        if self.selected else {})
        name = "service-tools-no-nfqueue" if without_nfqueue else "service-tools"
        path = secret / name
        path.mkdir(exist_ok=True)
        targets = {k: tool(k) for k in ("ip", "tc", "sysctl")}
        suffix = self.selected.removeprefix("iptables")
        for family in ("iptables", "ip6tables"):
            for postfix in ("", "-save", "-restore"):
                command = family + suffix + postfix
                targets[family+postfix] = targets[command] = tool(command)
        for name, target in targets.items():
            link = path/name
            if not link.exists():
                link.symlink_to(target)
        assert shutil.which("nft", path=str(path)) is None
        other = "iptables-legacy" if self.selected == "iptables-nft" else "iptables-nft"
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
        return env, {"nft_present":False,"iptables":str(self.iptables),
                     "iptables_version":alias,"alternative_iptables_present":False,
                     "nfqueue_plugin_excluded":without_nfqueue}

    def version(self):
        version = ns(S,self.iptables,"--version").strip()
        if self.xt:
            expected = "(nf_tables)" if self.selected == "iptables-nft" else "(legacy)"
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
        if self.xt:
            assert fields.get("backend")==self.selected,line
        elif self.selected == "nft-preferred":
            assert fields.get("backend") in ("nft","nftables"),line
        return fields
