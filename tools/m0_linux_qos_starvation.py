"""H3025 sustained same-host three-real-lease Linux downlink starvation witness.

Normal IPv4, independent namespaces and authenticated leases, 64 seconds of TCP + UDP offers
per peer, then bounded drain. Rank-swap plus all-normal control;
RAW uses actual 60 Mbps TBF/fq; L4 uses actual shared 16-slot XSK TX/CQ.
This is not a physical NIC or a global fairness guarantee.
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

import m0_linux_live_qos as live
import m0_outer_stress as work
import m0_udp_up_capacity as bulk
from m0_linux_live_qos import (
    APP_GATEWAY, DEV_CLIENT, DEV_SERVER, DST, IFACE, POOL, PORT, PRIORITY, R, ROOT,
    S, SNI, T, TUN_ADDRESS, XSK_SLOTS, address, cpu_sample, last_json, log, ns,
    real_raw_ipv4_tx, run, save, secrets_for, shape, spawn, stop, stop_receipt, tunnel,
    until, veth,
)
SECONDS = 64
TCP_OFFER_MBPS = 20
UDP_OFFER = {"raw": 110_000_000, "l4": 440_000_000}
C = (*live.C, "qos-client-c")
SRC = (*live.SRC, "10.248.84.2")
GW = (*live.GW, "10.248.84.1")
APP = (*live.APP, "198.18.77.4")
RANKS = (("high", "low", "low"), ("normal", "normal", "normal"), ("low", "low", "high"))
THRESHOLDS = (1, 5, 10)


def offered(profile, carrier, heavy=False):
    assert profile == "contention"
    if carrier == "l4":
        rate = int(os.environ.get("WBD_STARVATION_L4_OFFER_MBPS", "440"))
        assert 360 <= rate <= 550
        return TCP_OFFER_MBPS, rate * 1_000_000, 128
    return 4, UDP_OFFER[carrier] if heavy else 8_000_000, 128


class ReceiveGaps:
    """Capture only >=1s TCP application receive gaps; no per-packet storage."""
    def __init__(self, sock, seconds):
        self.sock = sock
        self.seconds = seconds
        self.episodes = []

    def start_window(self, start):
        self.start = self.last = start
        self.end = start+self.seconds

    def __getattr__(self, name):
        return getattr(self.sock, name)

    def recv_into(self, *args):
        n = self.sock.recv_into(*args)
        if n:
            now = time.monotonic()
            if now < self.end:
                self.mark(now, False)
        return n

    def mark(self, now, end_censored):
        duration = now-self.last
        if duration >= 1:
            self.episodes.append({"start_s": self.last-self.start, "end_s": now-self.start,
                                  "duration_s": duration, "window_end_censored": end_censored})
        self.last = now

    def receipt(self):
        self.mark(self.end, True)
        return {"counts": {str(sec): sum(e["duration_s"] >= sec for e in self.episodes)
                           for sec in THRESHOLDS}, "episodes_ge_1s": self.episodes}


def traced_exchange(sock, seconds, rate, sending, receiving, windows, **kwargs):
    if not receiving:
        return EXCHANGE(sock, seconds, rate, sending, receiving, windows, **kwargs)
    trace = ReceiveGaps(sock, seconds)
    callback = kwargs.pop("on_window_start", None)
    def start_window(start):
        trace.start_window(start)
        if callback is not None:
            callback(start)
    receipt = EXCHANGE(trace, seconds, rate, sending, receiving, windows,
                       on_window_start=start_window, **kwargs)
    receipt["starvation_tcp_rx"] = trace.receipt()
    return receipt


EXCHANGE = work.exchange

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

def child(role, kind, local, remote, gate, token, carrier, profile, heavy):
    tcp_mbps, udp_bps, probe_bytes = offered(profile, carrier, heavy == "1")
    if kind == "mix":
        work.SECONDS, work.RATE_MBPS = SECONDS, tcp_mbps
        work.exchange = traced_exchange
        work.endpoint(role, "down", local, remote, APP_GATEWAY, gate, token, str(probe_bytes))
        return
    assert kind == "load"
    # A separate socket/process gives the UDP bulk generator and small
    # kernel probes separate queues and permits independent loss accounting.
    bulk.PORT = live.BULK_PORT
    bulk.PADDING = hashlib.shake_256(bytes.fromhex(token)).digest(bulk.SIZE-8)
    tx = role == "server"
    report = bulk.routed_upload("sender" if tx else "receiver", local, APP_GATEWAY if tx else remote,
                                token, lambda: work.gate_start(Path(gate)),
                                seconds=SECONDS, rate_bps=udp_bps, tail_s=8, down=True)
    print(json.dumps(report), flush=True)


def run_apps(out, carrier, leases, before, row, profile="contention", clients=tuple(zip(C, APP)), origin=T, server_space=S):
    assert len(leases) == len(clients) == len(row["ranks"])
    heavy_slot = row["heavy_slot"]
    offers = [offered(profile, carrier, i == heavy_slot) for i in range(len(leases))]
    work.SECONDS, work.RATE_MBPS = SECONDS, offers[0][0]
    row["offer"] = {"profile": profile, "seconds": SECONDS, "tcp_mbps_each": offers[0][0],
                    "udp_bulk_mbps_by_slot": [r[1]/1e6 for r in offers],
                    "ipv4_udp_probe_bytes_including_headers": 20+8+offers[0][2],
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
                  role, kind, local, peer, gate, tokens[i,kind], carrier, profile, str(int(i == heavy_slot)))
        actors[i, role, kind] = p
        return p

    try:
        for i in range(len(leases)):
            for kind, marker in (("mix", "OUTER_STRESS_BOUND"), ("load", "UDP_ROUTED_SENDER_BOUND")):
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
            limit = time.monotonic()+SECONDS+90
            if carrier == "raw":
                # Sparse read-only evidence of queue pressure during rather than
                # before/after the transfer. No packet-level instrumentation.
                row["raw_in_window_qdisc"] = []
                for second in (8, 20, 32, 44, 56):
                    remaining = (epoch-time.time_ns())/1e9+second
                    if remaining > 0:
                        time.sleep(remaining)
                    qdiscs = json.loads(ns(server_space, "tc", "-s", "-j", "qdisc", "show", "dev", IFACE))
                    row["raw_in_window_qdisc"].append({"gate_offset_s":(time.time_ns()-epoch)/1e9,
                                                       "snapshot":qdiscs})
            for p in actors.values():
                p.wait(timeout=max(1, limit-time.monotonic()))
            row["cpu_after"] = before()
        assert all(p.returncode == 0 for p in actors.values()), {str(k): p.returncode for k,p in actors.items()}
        row["clients"] = []
        endpoints = {k: last_json(p) for k,p in actors.items()}
        for i in range(len(leases)):
            c, s = (endpoints[i,role,"mix"] for role in ("client","server"))
            assert all(w["gate"]["epoch_ns"] == epoch and abs(w["gate"]["release_skew_ms"]) <= 500 for w in (c,s))
            mix = {"direction": "down", "profile": "clean"}
            work.summarize(mix,c,s)
            bins = c["tcp"]["mixed_tcp_rx_window_bins"]
            mix["tcp"].update(receive_bytes_by_second=bins, **c["tcp"]["starvation_tcp_rx"])
            source, sink = (endpoints[i,role,"load"] for role in ("server","client"))
            assert 0 <= sink["received"] <= source["sent"] and sink["max_seq"] < source["sent"]
            assert not any(sink[k] for k in ("bad","outside","duplicates")), sink
            assert source["locator"]["peer"][0] == APP_GATEWAY and sink["locator"]["peer"][0] == clients[i][1]
            row["clients"].append({"slot": i, "rank": row["ranks"][i], "lease": leases[i],
                                    "tcp": mix["tcp"], "udp_rtt": mix["udp"],
                                    "bulk": {"sent": source["sent"], "received": sink["received"],
                                             "sent_mbps": round(source["offer_mbps"],3),
                                             "delivered_window_mbps": 8*bulk.SIZE*sink["rx_within_local_window"]/SECONDS/1e6,
                                             "loss_pct": 100*(source["sent"]-sink["received"])/source["sent"] if source["sent"] else None,
                                             "offer_qualified": source["offer_qualified"],
                                             "sender_error": source["error"],
                                             "offered_by_second": source["completed_bursts_packet_counts_by_local_s"],
                                             "offered_tail": source["completed_bursts_tail_packets"],
                                             "arrival_by_second": sink["rx_unique_by_local_s"],
                                             "arrival_tail": sink["tail_received"],
                                             "arrival_tail_budget_s": sink["tail_budget_s"],
                                             "last_arrival_offset_s": sink["last_rx_local_offset_s"],
                                             "zero_delivery_seconds": sum(n == 0 for n in sink["rx_unique_by_local_s"]),
                                             "kernel_receiver_drops": sink["socket_drops"]}})
        start = [v["tcp"]["window_start_unix"] for (i,role,kind),v in endpoints.items() if kind=="mix"]
        row["overlap_s"] = SECONDS - (max(start)-min(start))
        assert row["overlap_s"] > SECONDS-1
        if carrier == "raw" and profile == "contention":
            assert row["qdisc"]["raw_tbf"]["packets"] > 0
        a,b = row["cpu_before"],row["cpu_after"]
        assert [x["pid"] for x in a] == [x["pid"] for x in b]
        assert [x["start_ticks"] for x in a] == [x["start_ticks"] for x in b]
        for role,x,y in zip(("server","client_a","client_b","client_c"),a,b):
            row.setdefault("endpoint_cpu_s",{})[role] = (y["cpu_ticks"]-x["cpu_ticks"])/os.sysconf("SC_CLK_TCK")
        delivered = sum(c["tcp"]["delivered_bytes"]+bulk.SIZE*c["bulk"]["received"] for c in row["clients"])
        row["cpu_cost"] = {"delivered_application_bytes": delivered,
                           "basis": "combined product CPU divided by delivered TCP and UDP bulk payload, including tail",
                           "endpoint_cpu_s_per_gib": {role: s*2**30/delivered for role,s in row["endpoint_cpu_s"].items()} if delivered else {},
                           "combined_cpu_s_per_gib": sum(row["endpoint_cpu_s"].values())*2**30/delivered if delivered else None}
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
    assert len({gen for _,gen,_ in opens})==len(C) and sorted((backend,int(rank)) for backend,_,rank in opens)==sorted(
        (carrier,PRIORITY[k]) for k in ranks), opens
    return {"applied":actual,"authenticated_lease_bindings":protected,"native_carrier":opens}


def stats_l4(server, slots):
    text=log(server)
    opened = [l for l in text.splitlines() if l.startswith("WBD_M0_L4_RING_OPEN ")]
    owners = [l for l in text.splitlines() if l.startswith("WBD_M0_ARCH_L4 active=1 ")]
    stopped = re.findall(r"WBD_M0_ARCH_L4_STOP published=(\d+) completed=(\d+) full=(\d+) kicks=(\d+) pending=(\d+)",text)
    assert len(opened)==len(stopped)==1 and f"slots={slots} " in opened[0], (opened,stopped)
    assert len(owners)==len(C) and all(any(f" peer={ip} " in l for l in owners) for ip in SRC), owners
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
        secret = secrets.token_hex(16)
        (path/"bench7").write_text(secret+"\n")
        (path/"bench7").chmod(0o600)
        existing = json.loads((path/"users.json").read_text())
        (path/"users.json").write_text(json.dumps({**existing, "bench7": secret})+"\n")
        common = ["--raw-interface",IFACE,"--server-name",SNI,"--route-key-hex-file",path/"route-key.hex"]
        env=["env","LD_LIBRARY_PATH="+str(ROOT)]
        slots = XSK_SLOTS
        # Same original default ACK policy; opt in to existing low-rate ACK
        # diagnostics in both RAW control and mixed arms, not in L4 pressure.
        client_env = env + (["WBD_M0_QOS_FIXTURE_RAW=1", "WBD_M0_ACK_PROBE=2",
                             "WBD_M0_ACK_PROBE_PORT=45912"] if carrier == "raw" else [])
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
            user=f"bench{(4,6,7)[i]}"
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
        assert "active_normal=3" in log(server)
        iface=[tunnel(n,DEV_CLIENT) for n in C]
        row["tun"]={"server":tunnel(S,DEV_SERVER),"clients":iface}
        leases=[v["ip"] for v in iface]
        assert len(set(leases))==len(C) and all(ip_address(ip) in ip_network(POOL) for ip in leases)
        row["authenticated"] = ranks_witness(server,clients,carrier,ranks,leases)
        for i,n in enumerate(C):
            ns(n,"ip","route","replace",APP[i]+"/32","dev",DEV_CLIENT)
        if carrier=="raw":
            row["server_owned_raw_tx_socket_inodes"]=real_raw_ipv4_tx(server)
            assert len(row["server_owned_raw_tx_socket_inodes"])>=len(C), row
            assert "WBD_M0_L4_RING_OPEN" not in log(server)
        run_apps(out,carrier,leases,lambda:[cpu_sample(p) for p in (server,*clients)],row,profile)
        row["stop"]={f"client_{i}":stop_receipt("ipv4",p) for i,p in enumerate(clients)}
        row["stop"]["server"]=stop_receipt("server",server)
        for n,dev in ((S,DEV_SERVER), *( (n,DEV_CLIENT) for n in C )):
            assert dev not in {v["ifname"] for v in json.loads(ns(n,"ip","-j","link","show"))}
        if carrier=="l4":
            row["l4"]=stats_l4(server,slots)
            row["l4"]["grants_vs_application"] = grant_receipts(row["l4"]["policy"], row["clients"])
        row["status"]="MEASURED"


def longest_empty_run(bins):
    longest = count = 0
    for observed in bins:
        count = 0 if observed else count+1
        longest = max(count, longest)
    return longest


def classify(row, carrier):
    clients = row["clients"]
    tcp_exact = all(c["tcp"]["exact_hash_and_eof"] for c in clients)
    steady_slice = slice(5, SECONDS-5)
    offer_ok = True
    for c in clients:
        t, b = c["tcp"], c["bulk"]
        offer_min = row["offer"]["udp_bulk_mbps_by_slot"][c["slot"]] * 1e6 / (8*bulk.SIZE)
        assert len(b["arrival_by_second"]) == len(b["offered_by_second"]) == SECONDS
        assert sum(b["arrival_by_second"])+b["arrival_tail"] == b["received"]
        assert sum(b["offered_by_second"])+b["offered_tail"] == b["sent"]
        b["steady_under_offer_seconds"] = sum(n < .90*offer_min for n in b["offered_by_second"][steady_slice])
        b["steady_longest_zero_delivery_run_s"] = longest_empty_run(b["arrival_by_second"][steady_slice])
        t["steady_longest_zero_receive_run_s"] = longest_empty_run(t["receive_bytes_by_second"][steady_slice])
        offer_ok &= (b["offer_qualified"] and not b["sender_error"]
                     and b["steady_under_offer_seconds"] <= 5 and c["udp_rtt"]["offer_qualified"])
    recv_ok = all(c["bulk"]["kernel_receiver_drops"] == 0 for c in clients)
    mixed = "high" in row["ranks"]
    if carrier == "raw":
        q = row["qdisc"]["raw_tbf"]
        row["contention_witness"] = {"kind":"real 60 Mbps TBF plus fq, in private server namespace",
                                     "overlimits":q["overlimits"], "packets":q["packets"],
                                     "shaper_drops":q["drops"]}
        snapshots = [next(d for d in tick["snapshot"] if d["kind"] == "tbf" and d["handle"] == "1:")
                     for tick in row["raw_in_window_qdisc"]]
        growing = sum(b["overlimits"] > a["overlimits"] and b["packets"] > a["packets"]
                      for a,b in zip(snapshots,snapshots[1:]))
        row["contention_witness"]["in_window_pressure_intervals"] = growing
        contended = q["overlimits"] > 0 and q["drops"] > 0 and growing == len(snapshots)-1
    else:
        ring, policy = (row["l4"][k] for k in ("ring", "policy"))
        row["contention_witness"] = {"kind":"shared authentic 16-slot XSK TX/CQ; no shaper",
                                     "physical_full_calls":ring["full"],
                                     "mixed_ready_decisions":policy["contended_ready_decisions"],
                                     "unserved_offer":any(c["bulk"]["loss_pct"] is not None and
                                                          c["bulk"]["loss_pct"] > 1 for c in clients)}
        window_deficits = [sum(r < .98*s for r,s in zip(
                              c["bulk"]["arrival_by_second"][steady_slice],
                              c["bulk"]["offered_by_second"][steady_slice]))
                           for c in clients]
        row["contention_witness"]["steady_seconds_with_over_2pct_arrivals_deficit_by_slot"] = window_deficits
        contended = ((ring["full"] > 0 or (mixed and policy["contended_ready_decisions"] > 0))
                     and row["contention_witness"]["unserved_offer"] and max(window_deficits) >= 8)
        if not mixed:
            assert policy["contended_ready_decisions"] == 0, policy
    row["qualification"] = {"app_offer":bool(offer_ok), "receiver_capacity":recv_ok,
                            "actual_contention":contended, "exact_tcp":tcp_exact}
    # Completion and transient no-service are independent: exact bytes/EOF
    # after the drain do not clear an in-window pause. A 1s observation is
    # reported, not silently converted to a preset release pass/fail threshold.
    reference = [c for c in clients if c["rank"] == ("low" if mixed else "normal")]
    row["observed"] = {
        "tcp_flow_slots_with_ge_1s": [c["slot"] for c in reference if c["tcp"]["counts"]["1"]],
        "tcp_flow_slots_with_ge_5s": [c["slot"] for c in reference if c["tcp"]["counts"]["5"]],
        "tcp_flow_slots_with_ge_10s": [c["slot"] for c in reference if c["tcp"]["counts"]["10"]],
        "udp_bulk_slots_with_steady_empty_bin": [c["slot"] for c in reference
            if c["bulk"]["steady_longest_zero_delivery_run_s"]],
        "udp_bulk_slots_with_zero_total": [c["slot"] for c in reference if c["bulk"]["received"] == 0],
    }
    if not (offer_ok and recv_ok and contended):
        row["status"] = "MEASURED_PRESSURE_NOT_QUALIFIED"
    elif not tcp_exact:
        row["status"] = "MEASURED_TCP_INCOMPLETE"
    else:
        row["status"] = "MEASURED_UNDER_CONTENTION"


def main(carrier, sequence="rotation"):
    assert carrier in UDP_OFFER and platform.machine() == "x86_64"
    assert os.environ.get("GITHUB_ACTIONS") == "true"
    assert os.environ.get("RUNNER_ENVIRONMENT") == "github-hosted"
    product = os.environ.get("WBD_PRODUCT_SOURCE",os.environ["GITHUB_SHA"])
    manifest = json.loads((ROOT/"manifest.json").read_text())
    assert manifest["architecture"] == platform.machine() and manifest["source_sha"] == product
    for name in ("wbd-v4-client","wbd-v4-server","libwbd_engine.so"):
        assert hashlib.sha256((ROOT/name).read_bytes()).hexdigest() == manifest["sha256"][name]
    cases = [(0, 0), (1, 0), (2, 2)]
    if carrier == "raw":
        cases.append((1, 2))  # same offered placement as the opposite mixed arm
    order = {"rotation": cases, "reverse": cases[::-1], "hll": [(0, 0)],
             "nnn": [(1, 0)], "nnn-last": [(1, 2)], "llh": [(2, 2)]}[sequence]
    out = Path(os.environ.get("WBD_LIVE_QOS_OUT","qos-result")).resolve()
    out.mkdir(parents=True, exist_ok=True)
    result = {"source":product, "harness":os.environ["GITHUB_SHA"], "run":os.environ["GITHUB_RUN_ID"],
              "carrier":carrier, "sequence":sequence, "same_runner_rank_swap":len(order)>=3,
              "scope":"three authenticated Normal IPv4 clients, same-host; per-flow TCP and UDP down",
              "interpretation":"TCP app gaps are not disconnects or direct congestion backoff measurements; "
              "TBF/fq aggregate counters cannot attribute a specific TCP gap; P99 is successful UDP probe RTT only",
              "status":"INCOMPLETE","arms":[]}
    try:
        for case, (rank_index, slot) in enumerate(order):
            ranks = RANKS[rank_index]
            d = out/(str(case)+"-"+"-".join(ranks))
            d.mkdir()
            row = {"ranks":ranks, "heavy_slot":slot if carrier == "raw" else None, "status":"INCOMPLETE"}
            result["arms"].append(row)
            try:
                with tempfile.TemporaryDirectory() as keydir:
                    arm(d,carrier,ranks,Path(keydir),row)
                classify(row, carrier)
            except Exception as e:
                row.update(status="FIXTURE_FAILURE",error=repr(e)[-1000:])
                if isinstance(e,subprocess.CalledProcessError) and e.stdout:
                    row["command_output"] = str(e.stdout)[-1000:]
            finally:
                save(d/"arm.json",row)
        statuses = {r["status"] for r in result["arms"]}
        result["status"] = ("MEASURED_UNDER_CONTENTION" if statuses == {"MEASURED_UNDER_CONTENTION"}
                            else "SEE_ARM_QUALIFICATION")
        assert "FIXTURE_FAILURE" not in statuses, "one or more fixture failures; see arm artifacts"
    finally:
        save(out/"result.json",result)
        print("NATIVE_LINUX_QOS_STARVATION",json.dumps(result),flush=True)


if __name__ == "__main__":
    if sys.argv[1] == "endpoint":
        child(*sys.argv[2:])
    else:
        main(*sys.argv[1:])
