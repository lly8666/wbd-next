"""First real two-lease Linux QoS contention acceptance. Hosted Actions only.

The L4 arm uses a real, reduced XSK UMEM/TX/CQ ring in the original product;
it never installs a WAN qdisc or stands in for a competing native owner.
The separate RAW arm reproduces the old, actual scoped TBF + fq bottleneck.
"""
from contextlib import ExitStack, contextmanager
import hashlib
from ipaddress import ip_address, ip_network
import json
import os
from pathlib import Path
import platform
import re
import secrets
import subprocess
import sys
import tempfile
import time
import threading

import m0_outer_stress as work
import m0_udp_up_capacity as bulk
from m0_dual_tcp_lane_smoke import ROOT, ns, run, spawn, stop, until
from m0_dual_outer_matrix import (
    APP_GATEWAY, DEV_CLIENT, DEV_SERVER, IFACE, POOL, PORT, SNI, TUN_ADDRESS,
    address, save, secrets_for, stop_receipt, tunnel, veth,
)

C = ("qos-client-a", "qos-client-b")
R, S, T = "qos-router", "qos-server", "qos-origin"
SRC = ("10.248.81.2", "10.248.83.2")
DST = "10.248.82.2"
GW = ("10.248.81.1", "10.248.83.1")
APP = ("198.18.77.2", "198.18.77.3")
RANKS = (("high", "low"), ("normal", "normal"), ("low", "high"))
PRIORITY = {"normal": 0, "low": 1, "high": 2}
SECONDS = 24
DIRECTION = os.environ.get('H3287_QOS_DIRECTION','down')
assert DIRECTION in ('up','down')
TCP_OFFER_MBPS = 20
UDP_OFFER = {"raw": 80_000_000, "l4": 360_000_000}
BULK_PORT = 45931
XSK_SLOTS, RAW_RATE_MBPS = 16, 60
DEFAULT_XSK_SLOTS = 256


def offered(profile, carrier):
    if profile == "contention":
        udp_bps = UDP_OFFER[carrier]
        if carrier == "l4" and (requested := os.environ.get("WBD_LIVE_QOS_L4_OFFER_MBPS")):
            rate = int(requested)
            assert 360 <= rate <= 700, "bounded hosted L4 UDP offer is 360..700 Mbps per lease"
            udp_bps = rate*1_000_000
        return TCP_OFFER_MBPS, udp_bps, 256
    if profile == "no-contest":
        return 4, 8_000_000, 128
    assert profile == "scheduler"
    return int(os.environ.get('H3287_SCHED_TCP_MBPS','40')), int(os.environ.get('H3287_SCHED_UDP_MBPS','120'))*1_000_000, 128


@contextmanager
def topology():
    spaces = (*C, R, S, T)
    assert not {s.split()[0] for s in run("ip", "netns", "list").splitlines() if s} & set(spaces)
    with ExitStack() as cleanup:
        for n in spaces:
            run("ip", "netns", "add", n)
            cleanup.callback(run, "ip", "netns", "del", n)
            ns(n, "ip", "link", "set", "lo", "up")
            ns(n, "sysctl", "-qw", "net.core.rmem_max=16777216", "net.core.wmem_max=16777216")
        veth((S, IFACE), (R, "rs0"))
        veth((S, "exit0"), (T, "app0"))
        for n, dev, ip in ((S, IFACE, DST), (R, "rs0", "10.248.82.1"), (S, "exit0", APP_GATEWAY)):
            address(n, dev, 4, ip)
        for ip in APP:
            address(T, "app0", 4, ip)
        for n in (R, S):
            ns(n, "sysctl", "-qw", "net.ipv4.ip_forward=1")
        ns(S, "iptables", "-t", "nat", "-A", "POSTROUTING", "-o", "exit0", "-s", "10.66.0.0/24",
           "-d", "198.18.77.0/24", "-m", "comment", "--comment", "wbd-qos-fixture-origin", "-j", "MASQUERADE")
        for i, client in enumerate(C):
            dev = "rc"+str(i)
            veth((client, IFACE), (R, dev))
            address(client, IFACE, 4, SRC[i])
            address(R, dev, 4, GW[i])
            ns(client, "ip", "-4", "route", "add", DST+"/32", "via", GW[i])
            ns(S, "ip", "-4", "route", "add", SRC[i]+"/32", "via", "10.248.82.1")
            ns(client, "iptables", "-A", "OUTPUT", "-o", IFACE, "-s", SRC[i], "-d", DST, "-p", "tcp",
               "--dport", PORT, "--tcp-flags", "RST", "RST", "-j", "DROP")
            ns(client, "ping", "-4", "-c", "1", "-W", "3", DST)
        yield


def log(p):
    return p.fixture_log.read_text(errors="replace")


def last_json(p):
    return json.loads(log(p).splitlines()[-1])


def cpu_sample(p):
    stats = Path(f"/proc/{p.pid}/stat").read_text().rsplit(")", 1)[1].split()
    return {"pid": p.pid, "start_ticks": int(stats[19]), "cpu_ticks": int(stats[11])+int(stats[12])}


def real_raw_ipv4_tx(p):
    # IPPROTO_RAW TX sockets held by the actual server PID. AF_PACKET cold
    # Go and native RX fds cannot satisfy this independent kernel witness.
    sockets = set()
    for entry in Path(f"/proc/{p.pid}/fd").iterdir():
        try:
            if m := re.fullmatch(r"socket:\[(\d+)\]", os.readlink(entry)):
                sockets.add(m[1])
        except FileNotFoundError:
            pass
    return sorted(parts[9] for line in ns(S, "cat", "/proc/net/raw").splitlines()[1:]
                  if len(parts := line.split()) >= 10 and parts[1].upper().endswith(":00FF") and parts[9] in sockets)


@contextmanager
def shape(carrier, profile, server_space):
    def qdisc():
        return json.loads(ns(server_space, "tc", "-s", "-j", "qdisc", "show", "dev", IFACE))
    original = qdisc()
    assert all(x["kind"] not in ("tbf", "netem", "htb", "cake") for x in original), original
    row = {"namespace": server_space, "device": IFACE, "before_configure": original, "carrier": carrier}
    if carrier == "l4" or profile != "contention":
        yield row
        row["during_stop"] = qdisc()
        assert all(x["kind"] not in ("tbf", "netem", "htb", "cake") for x in row["during_stop"])
        return
    assert carrier == "raw" and all(x["handle"] == "0:" for x in original if x.get("root"))
    ns(server_space, "tc", "qdisc", "replace", "dev", IFACE, "root", "handle", "1:", "tbf",
       "rate", f"{RAW_RATE_MBPS}mbit", "burst", "64kb", "latency", "100ms")
    before = None
    try:
        ns(server_space, "tc", "qdisc", "replace", "dev", IFACE, "parent", "1:1", "handle", "10:",
           "fq", "limit", "4096", "flow_limit", "1024")
        before, = [x for x in qdisc() if x["kind"] == "tbf" and x["handle"] == "1:"]
        assert before["options"]["rate"] == RAW_RATE_MBPS*125000, before
        row["configured"] = qdisc()
        yield row
    finally:
        try:
            row["before_cleanup"] = qdisc()
            if before:
                after, = [x for x in row["before_cleanup"] if x["kind"] == "tbf" and x["handle"] == "1:"]
                row["raw_tbf"] = {k: after[k]-before[k] for k in ("packets", "bytes", "drops", "overlimits")}
        finally:
            ns(server_space, "tc", "qdisc", "del", "dev", IFACE, "root", "handle", "1:")
            row["after_cleanup"] = qdisc()


def child(role, kind, local, remote, gate, token, carrier, profile):
    tcp_mbps, udp_bps, probe_bytes = offered(profile, carrier)
    if kind == "mix":
        work.SECONDS, work.RATE_MBPS = SECONDS, tcp_mbps
        work.endpoint(role, DIRECTION, local, remote, APP_GATEWAY, gate, token, str(probe_bytes))
        return
    assert kind == "load"
    # A separate socket/process gives the UDP bulk generator and small
    # kernel probes separate queues and permits independent loss accounting.
    bulk.PORT = BULK_PORT
    bulk.PADDING = hashlib.shake_256(bytes.fromhex(token)).digest(bulk.SIZE-8)
    tx = role == ("server" if DIRECTION=="down" else "client")
    other = APP_GATEWAY if role=="server" else remote
    report = bulk.routed_upload("sender" if tx else "receiver", local, other,
                                token, lambda: work.gate_start(Path(gate)),
                                seconds=SECONDS, rate_bps=udp_bps, tail_s=8, down=DIRECTION=="down")
    print(json.dumps(report), flush=True)


def run_apps(out, carrier, leases, before, row, profile="contention", clients=tuple(zip(C, APP)), origin=T, server_space=S):
    assert len(leases) == len(clients) == len(row["ranks"])
    tcp_mbps, udp_bps, udp_probe_bytes = offered(profile, carrier)
    work.SECONDS, work.RATE_MBPS = SECONDS, tcp_mbps
    row["offer"] = {"direction": DIRECTION, "profile": profile, "seconds": SECONDS, "tcp_mbps_each": tcp_mbps, "udp_bulk_mbps_each": udp_bps/1e6,
                    "ipv4_udp_probe_bytes_including_headers": 20+8+udp_probe_bytes,
                    "ipv4_udp_bulk_bytes_including_headers": 20+8+bulk.SIZE}
    gate = out/"go"
    assert not gate.exists()
    pending = gate.with_suffix(".pending")
    script = Path(__file__).resolve()
    actors = {}
    tokens = { (i, kind): secrets.token_hex(16) for i in range(len(leases)) for kind in ("mix", "load")}

    def launch(i, role, kind):
        client, app_ip = clients[i]
        n, local, peer = ((origin, app_ip, leases[i]) if role == "server" else (client, leases[i], app_ip))
        p = spawn(n, out/f"{i}-{role}-{kind}.log", sys.executable, "-u", script, "endpoint",
                  role, kind, local, peer, gate, tokens[i,kind], carrier, profile)
        actors[i, role, kind] = p
        return p

    try:
        for i in range(len(leases)):
            for kind, marker in (("mix", "OUTER_STRESS_BOUND"), ("load", "UDP_ROUTED_SENDER_BOUND" if DIRECTION=="down" else "UDP_ROUTED_RECEIVER_BOUND")):
                p = launch(i, "server", kind)
                work.ready(p, p.fixture_log, marker)
        for i in range(len(leases)):
            for kind in ("mix", "load"):
                launch(i, "client", kind)
        for (_, _, kind), p in actors.items():
            work.ready(p, p.fixture_log, "OUTER_STRESS_GATED" if kind == "mix" else "UDP_ROUTED_LOCATOR_READY")
        with shape(carrier, profile, server_space) as damage:
            row["qdisc"] = damage
            row["cpu_before"] = before()
            epoch = time.time_ns()+750_000_000
            pending.write_text(str(epoch))
            pending.replace(gate)
            # Observable CPU headroom without hot product probes. Monitor the
            # actual same-process endpoints and hosted per-core occupancy.
            monitor_stop=threading.Event();samples=[];start_mono=time.monotonic()
            def watch():
                while not monitor_stop.is_set():
                    try:
                        cores={v[0]:list(map(int,v[1:9])) for l in Path("/proc/stat").read_text().splitlines() if re.match(r"^cpu\d+ ",l) for v in [l.split()]}
                        samples.append(dict(t=time.monotonic()-start_mono,host=cores,product=before()))
                    except (FileNotFoundError,ProcessLookupError):pass
                    monitor_stop.wait(1)
            monitor=threading.Thread(target=watch,daemon=True);monitor.start()
            try:
                limit = time.monotonic()+SECONDS+90
                for p in actors.values():
                    p.wait(timeout=max(1, limit-time.monotonic()))
                row["cpu_after"] = before()
            finally:
                monitor_stop.set();monitor.join(3)
                save(out/"cpu-samples.json",samples)
        assert all(p.returncode == 0 for p in actors.values()), {str(k): p.returncode for k,p in actors.items()}
        row["clients"] = []
        endpoints = {k: last_json(p) for k,p in actors.items()}
        for i in range(len(leases)):
            c, s = (endpoints[i,role,"mix"] for role in ("client","server"))
            assert all(w["gate"]["epoch_ns"] == epoch and abs(w["gate"]["release_skew_ms"]) <= 500 for w in (c,s))
            mix = {"direction": DIRECTION, "profile": "clean"}
            work.summarize(mix,c,s)
            assert mix["tcp"]["exact_hash_and_eof"], mix
            source, sink = (endpoints[i,role,"load"] for role in (("server","client") if DIRECTION=="down" else ("client","server")))
            assert not source["error"] and 0 < sink["received"] <= source["sent"] and sink["max_seq"] < source["sent"]
            assert not any(sink[k] for k in ("bad","outside","duplicates")), sink
            assert (source["locator"]["peer"][0],sink["locator"]["peer"][0]) == ((APP_GATEWAY,clients[i][1]) if DIRECTION=="down" else (clients[i][1],APP_GATEWAY))
            row["clients"].append({"slot": i, "rank": row["ranks"][i], "lease": leases[i],
                                    "tcp": mix["tcp"], "udp_rtt": mix["udp"],
                                    "bulk": {"sent": source["sent"], "received": sink["received"],
                                             "sent_mbps": round(source["offer_mbps"],3),
                                             "delivered_window_mbps": 8*bulk.SIZE*sink["rx_within_local_window"]/SECONDS/1e6,
                                             "loss_pct": 100*(source["sent"]-sink["received"])/source["sent"],
                                             "offer_qualified": source["offer_qualified"],
                                             "kernel_receiver_drops": sink["socket_drops"]}})
        start = [v["tcp"]["window_start_unix"] for (i,role,kind),v in endpoints.items() if kind=="mix"]
        row["overlap_s"] = SECONDS - (max(start)-min(start))
        assert row["overlap_s"] > SECONDS-1
        if carrier == "raw" and profile == "contention":
            assert row["qdisc"]["raw_tbf"]["packets"] > 0 and row["qdisc"]["raw_tbf"]["overlimits"] > 0
        a,b = row["cpu_before"],row["cpu_after"]
        assert [x["pid"] for x in a] == [x["pid"] for x in b]
        assert [x["start_ticks"] for x in a] == [x["start_ticks"] for x in b]
        for role,x,y in zip(("server","client_a","client_b"),a,b):
            row.setdefault("endpoint_cpu_s",{})[role] = (y["cpu_ticks"]-x["cpu_ticks"])/os.sysconf("SC_CLK_TCK")
        delivered = sum(c["tcp"]["delivered_bytes"]+bulk.SIZE*c["bulk"]["received"] for c in row["clients"])
        row["cpu_cost"] = {"delivered_application_bytes": delivered,
                           "basis": "combined product CPU divided by delivered TCP and UDP bulk payload, including tail",
                           "endpoint_cpu_s_per_gib": {role: s*2**30/delivered for role,s in row["endpoint_cpu_s"].items()},
                           "combined_cpu_s_per_gib": sum(row["endpoint_cpu_s"].values())*2**30/delivered}
    finally:
        for p in actors.values():
            if p.poll() is None:
                p.kill()
                p.wait(timeout=5)
        pending.unlink(missing_ok=True)
        gate.unlink(missing_ok=True)


def ranks_witness(server, clients, carrier, ranks, leases):
    pattern = (r"\bWBD_CLIENT_QOS_APPLIED server=(true|false) priority=(\d+) "
               r"small=false carrier=normal backend=(l4|raw)\b")
    def found(p):
        return [(a,int(n),b) for a,n,b in re.findall(pattern,log(p))]
    expected = sorted(("true",PRIORITY[k],carrier) for k in ranks)
    actual=sorted(found(server))
    assert actual==expected, (expected,actual)
    assert all(found(p)==[("false",PRIORITY[k],carrier)] for p,k in zip(clients,ranks))
    protected = re.findall(
        r"\bV4_PUBLIC_CLIENT_QOS_AUTHENTICATED role=server lease=(\S+) client_ip=(\S+) client_port=(\d+) "
        r"priority=(\d+) scheduler=0 carrier=normal\b", log(server))
    expected_leases = sorted((f"{leases[i]}/32",SRC[i],str(44100+i),str(PRIORITY[k]))
                             for i,k in enumerate(ranks))
    assert sorted(protected) == expected_leases, (protected,expected_leases)
    opens = re.findall(r"\bWBD_M0_QOS_CARRIER carrier=(l4|raw) generation=(\d+) priority=(\d+)",log(server))
    unique=set(opens)
    assert len(unique)==len({gen for _,gen,_ in unique})==2 and sorted((backend,int(rank)) for backend,_,rank in unique)==sorted(
        (carrier,PRIORITY[k]) for k in ranks), opens
    return {"applied":actual,"authenticated_lease_bindings":protected,"native_carrier":opens}


def stats_l4(server, slots):
    text=log(server)
    opened = [l for l in text.splitlines() if l.startswith("WBD_M0_L4_RING_OPEN ")]
    owners = [l for l in text.splitlines() if l.startswith("WBD_M0_ARCH_L4 active=1 ")]
    stopped = re.findall(r"WBD_M0_ARCH_L4_STOP published=(\d+) completed=(\d+) full=(\d+) kicks=(\d+) pending=(\d+)",text)
    assert len(opened)==len(stopped)==1 and f"slots={slots} " in opened[0], (opened,stopped)
    # Scoped route refresh can reattach the same generation/peer to the unique
    # shared physical ring. Reject an unexpected peer, not repeated readback.
    peers={re.search(r"\bpeer=([^\s]+)",line)[1] for line in owners}
    assert len(owners)>=2 and peers==set(SRC), owners
    ring = dict(zip(("published","completed","full","kicks","pending"),map(int,stopped[0])))
    assert ring["published"]==ring["completed"]>0 and ring["pending"]==0, ring
    lines = [l for l in text.splitlines() if l.startswith("WBD_M0_L4_QOS_STOP ")]
    assert len(lines)==1, lines
    tail=lines[0].split(" ",1)[1]
    policy = json.loads(tail) if tail.startswith("{") else {k:int(v) for k,v in re.findall(r"(\w+)=(\d+)",tail)}
    return {"ring":ring,"policy":policy,"ring_open":opened[0],"attached":owners}


def grant_receipts(policy, clients):
    by_rank = {}
    for rank in PRIORITY:
        selected, slots, submitted = (policy[k+"_"+rank] for k in ("selected","granted_slots","accepted"))
        by_rank[rank] = {"nonempty_grants": selected, "granted_slots": slots,
                         "mean_slots_per_nonempty_grant": slots/selected if selected else None,
                         "accepted_physical_descriptors_all_turns": submitted,
                         "application_receipts": [{"slot": c["slot"], "sent_udp_bulk": c["bulk"]["sent"],
                                                    "received_udp_bulk": c["bulk"]["received"],
                                                    "socket_drops": c["bulk"]["kernel_receiver_drops"]}
                                                   for c in clients if c["rank"] == rank]}
    return by_rank


def arm(out, carrier, ranks, path, row, profile="contention"):
    with topology(), ExitStack() as owners:
        secrets_for(path)
        common = ["--raw-interface",IFACE,"--server-name",SNI,"--route-key-hex-file",path/"route-key.hex"]
        env=["env","LD_LIBRARY_PATH="+str(ROOT)]
        slots = XSK_SLOTS if profile == "contention" else DEFAULT_XSK_SLOTS
        client_env = env + (["WBD_M0_QOS_FIXTURE_RAW=1"] if carrier == "raw" else [])
        # Only the contender server has the bounded physical kernel ring.
        # For the independent low-load control both ends keep normal capacity.
        server_env = client_env + ([f"WBD_M0_ARCH_XSK_SLOTS={slots}"] if carrier == "l4" else [])
        server = spawn(S,out/"server.log",*server_env,ROOT/"wbd-v4-server",*common,"--local-port",PORT,
                       "--tun-name",DEV_SERVER,"--tun-ipv4",TUN_ADDRESS+"/24","--lease-pool",POOL,
                       "--users-file",path/"users.json","--tls-cert",path/"cert.pem","--tls-key",path/"key.pem")
        owners.callback(stop,server)
        until(server,lambda: "V4_PUBLIC_SERVER_OUTER_LISTENER_READY family=4 " in log(server))
        clients=[]
        for i,(client,rank) in enumerate(zip(C,ranks)):
            user=f"bench{(4,6)[i]}"
            p = spawn(client,out/f"client-{i}.log",*client_env,ROOT/"wbd-v4-client",*common,
                       "--local-ip",SRC[i],"--local-port",str(44100+i),"--peer-ip",DST,"--peer-port",PORT,
                       "--tun-name",DEV_CLIENT,"--username",user,"--password-file",path/user,"--auto-ip",
                       "--installation-id-file",path/f"install-{i}","--tls-ca-pem",path/"cert.pem","--tls-verify-server",
                       "--client-priority",rank,"--packet-scheduler","flow-fair")
            owners.callback(stop,p)
            clients.append(p)
        for i,p in enumerate(clients):
            until(p,lambda p=p:"V4_ORIGINAL_GO_CLIENT_NATIVE_READY" in log(p))
            until(server,lambda i=i:f"client_ipv4={SRC[i]} client_port={44100+i} " in log(server))
        assert "active_normal=2" in log(server)
        iface=[tunnel(n,DEV_CLIENT) for n in C]
        row["tun"]={"server":tunnel(S,DEV_SERVER),"clients":iface}
        leases=[v["ip"] for v in iface]
        assert len(set(leases))==2 and all(ip_address(ip) in ip_network(POOL) for ip in leases)
        row["authenticated"] = ranks_witness(server,clients,carrier,ranks,leases)
        for i,n in enumerate(C):
            ns(n,"ip","route","replace",APP[i]+"/32","dev",DEV_CLIENT)
        if carrier=="raw":
            row["server_owned_raw_tx_socket_inodes"]=real_raw_ipv4_tx(server)
            assert len(row["server_owned_raw_tx_socket_inodes"])>=2, row
            assert "WBD_M0_L4_RING_OPEN" not in log(server)
        run_apps(out,carrier,leases,lambda:[cpu_sample(p) for p in (server,*clients)],row,profile)
        row["stop"]={"a":stop_receipt("ipv4",clients[0]),"b":stop_receipt("ipv4",clients[1]),
                     "server":stop_receipt("server",server)}
        for n,dev in ((S,DEV_SERVER), *( (n,DEV_CLIENT) for n in C )):
            assert dev not in {v["ifname"] for v in json.loads(ns(n,"ip","-j","link","show"))}
        if carrier=="l4":
            row["l4"]=stats_l4(server,slots)
            row["l4"]["grants_vs_application"] = grant_receipts(row["l4"]["policy"], row["clients"])
        row["status"]="MEASURED"


def qualify(summary):
    carrier=summary["carrier"]
    pairs=[]
    qualified=True
    saturation=[]
    for row in summary["arms"]:
        if row["offer"]["profile"] != "contention":
            continue
        clients=row["clients"]
        offers=[c["bulk"]["sent"] for c in clients]
        row["equal_offer"] = min(offers)>=.97*max(offers) and all(c["bulk"]["offer_qualified"] for c in clients)
        row["receiver_capacity"] = all(c["bulk"]["kernel_receiver_drops"] == 0 for c in clients)
        mixed = tuple(row["ranks"]) != ("normal","normal")
        if carrier=="l4":
            p=row["l4"]["policy"]
            row["real_kernel_contention"] = row["l4"]["ring"]["full"]>0 or p["contended_ready_decisions"]>0
            if mixed:
                row["policy_on_real_competition"] = (p["contended_ready_decisions"]>0 and p["eligible_high"]>0
                    and p["eligible_low"]>0 and p["accepted_high"]>0 and p["accepted_low"]>0)
            else:
                assert p["accepted_normal"]>0 and p["accepted_high"]==p["accepted_low"]==0, p
                row["policy_on_real_competition"] = None  # equal ranks bypass arbitration
        else:
            row["real_kernel_contention"] = row["qdisc"]["raw_tbf"]["overlimits"]>0
            row["policy_on_real_competition"] = None  # kernel fq has no product arbitration receipt
        ok = row["equal_offer"] and row["receiver_capacity"] and row["real_kernel_contention"]
        if mixed:
            high,low=(next(c for c in clients if c["rank"]==k) for k in ("high","low"))
            row["swap_receipt"] = {"high_slot":high["slot"],"low_slot":low["slot"],
                  "high_bulk_mbps":high["bulk"]["delivered_window_mbps"],
                  "low_bulk_mbps":low["bulk"]["delivered_window_mbps"],
                  "high_udp_rtt_p99_ms":high["udp_rtt"]["rtt_ms"]["99"],
                  "low_udp_rtt_p99_ms":low["udp_rtt"]["rtt_ms"]["99"]}
            if carrier=="l4":
                ok = ok and row["policy_on_real_competition"]
                # Separate a real short ready quantum from sustained, unmet
                # application demand after the exact offered window and tail.
                # >1% excludes pilot-scale spill; it does not measure line capacity.
                row["unserved_bulk_fraction"] = {
                    c["rank"]: 1-c["bulk"]["received"]/c["bulk"]["sent"] for c in clients}
                row["unserved_offer_observed"] = bool(ok and max(row["unserved_bulk_fraction"].values()) > .01)
                saturation.append(row["unserved_offer_observed"])
            pairs.append(row["swap_receipt"])
        qualified = qualified and ok
    assert {p["high_slot"] for p in pairs}=={0,1}
    if carrier == "l4" and summary["offered_udp_bulk_mbps_each"]>360:
        assert len(saturation)==2
        if qualified and not all(saturation):
            return "MEASURED_SUSTAINED_CONTENTION_UNPROVEN"
    return ("MEASURED_CAPACITY_LIMITED" if not qualified else
            "PRIORITY_DIRECTION_OBSERVED" if all(p["high_bulk_mbps"]>p["low_bulk_mbps"] for p in pairs)
            else "MEASURED_PRIORITY_DIRECTION_NOT_OBSERVED")


def main(carrier):
    assert carrier in UDP_OFFER and platform.machine() in ("x86_64","aarch64") and DIRECTION=="down"
    assert os.environ.get("GITHUB_ACTIONS")=="true" and os.environ.get("RUNNER_ENVIRONMENT")=="github-hosted"
    # The shared receipt oracle and its child actors must use the same
    # bounded work window, not the original H3010 60-second default.
    work.SECONDS = SECONDS
    work.RATE_MBPS = TCP_OFFER_MBPS
    product = os.environ.get("WBD_PRODUCT_SOURCE",os.environ["GITHUB_SHA"])
    manifest=json.loads((ROOT/"manifest.json").read_text())
    assert manifest["architecture"]==platform.machine() and manifest["source_sha"]==product
    for name in ("wbd-v4-client","wbd-v4-server","libwbd_engine.so"):
        assert hashlib.sha256((ROOT/name).read_bytes()).hexdigest()==manifest["sha256"][name]
    out=Path(os.environ.get("WBD_LIVE_QOS_OUT","qos-result")).resolve()
    out.mkdir(parents=True,exist_ok=True)
    summary={"source":product,"harness":os.environ["GITHUB_SHA"],"run":os.environ["GITHUB_RUN_ID"],
             "carrier":carrier,"offered_tcp_mbps_each":TCP_OFFER_MBPS,
             "offered_udp_bulk_mbps_each":offered("contention",carrier)[1]/1e6,"offer_seconds":SECONDS,
             "same_runner_paired":True,"status":"INCOMPLETE","arms":[]}
    only_control = os.environ.get("WBD_LIVE_QOS_CONTROL_ONLY") == "1"
    concepts = [] if only_control else [(r, "contention") for r in RANKS]
    control = os.environ.get("WBD_LIVE_QOS_NO_CONTEST") == "1"
    assert not only_control or control
    if control:
        if not only_control:concepts.append((("normal", "normal"), "no-contest"))
        concepts.append((("high", "low"), "no-contest"))
    try:
        for i,(ranks,profile) in enumerate(concepts):
            d=out/(str(i)+"-"+"-".join(ranks))
            d.mkdir()
            row={"ranks":ranks,"status":"INCOMPLETE"}
            summary["arms"].append(row)
            try:
                with tempfile.TemporaryDirectory() as keydir:
                    arm(d,carrier,ranks,Path(keydir),row,profile)
                if profile == "no-contest":
                    row["no_bottleneck_witness"] = (
                        row["l4"]["ring"]["full"] == row["l4"]["policy"]["contended_ready_decisions"] == 0
                        if carrier == "l4" else not any(q["kind"] in ("tbf", "htb", "netem", "cake")
                                                      for q in row["qdisc"]["during_stop"]))
                    row["control_status"] = ("NO_CONTENTION_OBSERVED" if row["no_bottleneck_witness"] and
                        all(c["bulk"]["offer_qualified"] and c["bulk"]["kernel_receiver_drops"] == 0
                            and c["bulk"]["loss_pct"] < 0.1 for c in row["clients"]) else "NOT_QUALIFIED")
                    summary["no_contest"] = row["control_status"]
            except Exception as e:
                row["status"]="FAIL"
                row["error"]=repr(e)[-1000:]
                if isinstance(e,subprocess.CalledProcessError) and e.stdout:
                    row["command_output"]=str(e.stdout)[-1000:]
            finally:
                save(d/"arm.json",row)
        if only_control:
            assert summary["arms"][0]["status"]=="MEASURED", "incomplete native no-contention control"
            summary["status"]=summary["no_contest"]
        else:
            assert all(r["status"]=="MEASURED" for r in summary["arms"][:3]), "one or more incomplete native contention arms"
            summary["status"]=qualify(summary)
        if control and summary["arms"][-1]["status"] != "MEASURED":
            summary["no_contest"] = "CONTROL_FAILURE"
        for i,row in enumerate(summary["arms"]):
            save(out/(str(i)+"-"+"-".join(row["ranks"]))/"arm.json",row)
    finally:
        save(out/"result.json",summary)
        print("NATIVE_LINUX_LIVE_QOS",json.dumps(summary),flush=True)


if __name__=="__main__":
    if sys.argv[1]=="endpoint":
        child(*sys.argv[2:])
    else:
        main(sys.argv[1])
