#!/usr/bin/env python3
"""H3412: genuine Normal WBD end-to-end same-runner cipher ABBA.

Production bundle only; real application sockets, client/router/server/origin
namespaces. No product probe exports, protocol or algorithm changes.
"""
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import secrets
import select
import socket
import struct
import subprocess
import sys
import tempfile
import time
import statistics

import m0_dual_tcp_lane_smoke as h
from m0_outer_business import exchange
from m0_wl_business_latency import summarize_rtt

O = Path(os.environ.get("H3412_OUT", "h3412-evidence")).resolve()
ROOT = Path("linux-plan029-public-bundle").resolve()
ORIGIN = "198.18.77.2"
PORT = 46100
SECONDS = int(os.environ.get("H3412_SECONDS", "12"))
PROFILES = {
    "healthy-normal": ("normal", 0, 0, 300),
    "weak-normal": ("normal", 100, 2, 100),
    "weak-fixed6": ("fec-fixed", 100, 2, 100),
    "weak-auto": ("fec-auto", 100, 2, 100),
}
CIPHERS = {"A": "chacha20-poly1305", "B": "xor-obfs"}
SOURCES = {"A": 1, "B": 4}
ORDER = "ABBA"
HZ = os.sysconf("SC_CLK_TCK")


def save(path, value):
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n")


def nsargs(name, *args):
    return ["ip", "netns", "exec", name, *map(str, args)]


def log(p):
    return p.fixture_log.read_text(errors="replace")


def ticks(p):
    assert p.poll() is None, (p.pid, p.returncode)
    a = Path("/proc", str(p.pid), "stat").read_text().rsplit(")", 1)[1].split()
    return (int(a[11]) + int(a[12])) / HZ


def host_ticks():
    a = [int(x) for x in Path("/proc/stat").read_text().splitlines()[0].split()[1:]]
    return {"busy": sum(a[:8])-a[3]-a[4], "total": sum(a[:8])}


def link_state(name, dev):
    return json.loads(h.ns(name, "ip", "-s", "-j", "link", "show", "dev", dev))[0]


def qdiscs():
    return {d: json.loads(h.ns(h.R, "tc", "-s", "-j", "qdisc", "show", "dev", d))
            for d in ("rc0", "rs0")}


def make_topology():
    # Same four-namespace routed/NAT fixture used by m0_dual_tcp_lane_smoke.
    # Use Linux's ordinary CUBIC app-facing TCP; no extra kernel module.
    for n in h.N:
        h.run("ip","netns","add",n)
        h.ns(n,"ip","link","set","lo","up")
        for key in ("net.ipv4.conf.all.rp_filter=0","net.ipv4.conf.default.rp_filter=0",
                    "net.ipv4.tcp_congestion_control=cubic","net.ipv4.tcp_rmem=4096 87380 67108864",
                    "net.ipv4.tcp_wmem=4096 65536 67108864",
                    "net.core.rmem_max=67108864","net.core.wmem_max=67108864"):
            h.ns(n,"sysctl","-qw",key)
    links=((h.C,"wan0","10.248.81.2/24",h.R,"rc0","10.248.81.1/24"),
           (h.S,"wan0","10.248.82.2/24",h.R,"rs0","10.248.82.1/24"),
           (h.S,"exit0","198.18.77.1/24",h.T,"app0","198.18.77.2/24"))
    for n,a,ip,m,b,jp in links:
        h.run("ip","link","add","h21v1","type","veth","peer","name","h21v2")
        for dev,name,space,addr in (("h21v1",a,n,ip),("h21v2",b,m,jp)):
            h.run("ip","link","set",dev,"netns",space)
            h.ns(space,"ip","link","set",dev,"name",name)
            h.ns(space,"ip","addr","add",addr,"dev",name)
            h.ns(space,"ip","link","set",name,"mtu","1500","up")
            h.ns(space,"sysctl","-qw","net.ipv4.conf."+name+".rp_filter=0")
            h.ns(space,"ethtool","-K",name,"gro","off","gso","off","tso","off")
    h.ns(h.C,"ip","route","add","10.248.82.0/24","via","10.248.81.1")
    h.ns(h.S,"ip","route","add","10.248.81.0/24","via","10.248.82.1")
    h.ns(h.T,"ip","route","add","10.66.0.0/24","via","198.18.77.1")
    for n in (h.R,h.S):
        h.ns(n,"sysctl","-qw","net.ipv4.ip_forward=1")
    for n,flag in ((h.C,"--dport"),(h.S,"--sport")):
        h.ns(n,"iptables","-A","OUTPUT","-o","wan0","-p","tcp",flag,"443","--tcp-flags","RST","RST","-j","DROP")
    h.ns(h.S,"iptables","-t","nat","-A","POSTROUTING","-o","exit0","-s","10.66.0.0/24","-j","MASQUERADE")
    for n in (h.C,h.S):
        h.ns(n,"tc","qdisc","replace","dev","wan0","root","fq")
    save(h.O/"topology.json",{n:{"routes":h.ns(n,"ip","route"),
         "links":json.loads(h.ns(n,"ip","-j","link")),"cc":h.ns(n,"sysctl","-n","net.ipv4.tcp_congestion_control")} for n in h.N})


def apply_path(delay, loss):
    seeds = {}
    if not delay and not loss:
        return seeds
    for i, dev in enumerate(("rc0", "rs0")):
        args = ["tc", "qdisc", "replace", "dev", dev, "root", "netem",
                "delay", f"{delay}ms", "loss", "random", f"{loss}%", "limit", "65536"]
        seed = 20270102 + i
        p = subprocess.run(nsargs(h.R, *args, "seed", seed), capture_output=True, text=True)
        if p.returncode:
            h.ns(h.R, *args)
            seeds[dev] = {"seed": None, "seed_unsupported": p.stderr[-300:]}
        else:
            seeds[dev] = {"seed": seed}
    return seeds


def clear_path():
    for dev in ("rc0", "rs0"):
        subprocess.run(nsargs(h.R, "tc", "qdisc", "del", "dev", dev, "root"),
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def voice_server(host, port):
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as s:
        s.bind((host, port))
        print("VOICE_READY", flush=True)
        while True:
            x, addr = s.recvfrom(2048)
            s.sendto(x, addr)


def voice_client(host, port, duration):
    interval = .02
    count = int(duration / interval)
    sent = {}
    rtts = []
    received = set()
    payload = b"v" * 72
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as s:
        s.connect((host, port))
        s.setblocking(False)
        start = time.monotonic()
        attempted = 0
        while time.monotonic() < start + duration + 2:
            now = time.monotonic()
            if attempted < count and now >= start + attempted * interval:
                try:
                    s.send(struct.pack("!Q", attempted) + payload)
                    sent[attempted] = time.monotonic()
                except BlockingIOError:
                    pass
                attempted += 1
            if attempted == count and len(received) == len(sent):
                break
            wait = max(0., min(.02, start + attempted * interval - time.monotonic())) if attempted < count else .02
            if select.select([s], [], [], wait)[0]:
                while True:
                    try:
                        data = s.recv(2048)
                    except BlockingIOError:
                        break
                    if len(data) != 80 or data[8:] != payload:
                        continue
                    seq = struct.unpack("!Q", data[:8])[0]
                    if seq in sent and seq not in received:
                        received.add(seq)
                        rtts.append((time.monotonic() - sent[seq]) * 1000)
        report = summarize_rtt(rtts, len(sent), minimum=200)
        report.update(attempted=count, payload_bytes=80, interval_ms=20,
                      p50_ms=round(statistics.median(rtts), 3) if rtts else None)
        print(json.dumps(report), flush=True)


def iperf_sum(doc, key):
    val = doc["end"].get(key)
    if isinstance(val, dict) and isinstance(val.get("bytes"), (int, float)):
        return val
    return None


def iperf_receipts(client_doc, server_doc, direction, udp):
    for doc in (client_doc, server_doc):
        assert not doc.get("error"), doc.get("error")
    receiver = server_doc if direction == "up" else client_doc
    sender = client_doc if direction == "up" else server_doc
    rx = iperf_sum(receiver, "sum_received") or iperf_sum(client_doc, "sum_received")
    tx = iperf_sum(sender, "sum_sent") or iperf_sum(client_doc, "sum_sent")
    if udp:
        rx = rx or iperf_sum(receiver, "sum")
        tx = tx or iperf_sum(sender, "sum")
    assert rx and tx and rx.get("seconds", 0) > 0 and tx.get("bytes", 0) > 0, (rx, tx)
    # UDP throughput is receiver's delivered bytes, not offered bytes.
    received = int(rx["bytes"])
    offered = int(tx["bytes"])
    assert received > 0, rx
    return {"received_bytes": received, "sent_bytes": offered,
            "goodput_mbps": round(8*received/rx["seconds"]/1e6, 4),
            "receiver_seconds": rx["seconds"], "sender_seconds": tx.get("seconds"),
            "udp_missing_pct": round(100*max(0, offered-received)/offered, 4) if udp else None,
            "udp_receiver_loss_pct": rx.get("lost_percent") if udp else None,
            "tcp_retransmits": tx.get("retransmits") if not udp else None,
            "rx_packets": rx.get("packets"), "tx_packets": tx.get("packets")}


def workload(d, client, server, protocol, direction, rate):
    d.mkdir()
    udp = protocol == "udp"
    procs = []
    iperf_port = 5201
    app = None
    probe = None
    voice = None
    try:
        app = h.spawn(h.T, d/"iperf-server.json", "iperf3", "-s", "-1", "-J",
                      "-B", ORIGIN, "-p", iperf_port)
        procs.append(app)
        h.until(app, lambda: f":{iperf_port} " in h.ns(h.T, "ss", "-ltn"))
        voice = h.spawn(h.T, d/"voice-server.log", sys.executable, Path(__file__).resolve(),
                        "voice-server", ORIGIN, PORT)
        procs.append(voice)
        h.until(voice, lambda: "VOICE_READY" in log(voice))
        args = ["iperf3", "-c", ORIGIN, "-p", str(iperf_port), "-t", str(SECONDS), "-J"]
        if udp:
            args += ["-u", "-l", "1200", "-b", f"{rate}M"]
        else:
            args += ["-P", "4"]
        if direction == "down":
            args += ["-R"]
        q0 = qdiscs()
        l0 = {r: link_state(n, "wan0") for r, n in (("client", h.C), ("server", h.S))}
        # Both actual product processes only; fixture/origin CPU excluded from
        # product CPU/GiB, whole-runner busy CPU recorded separately.
        c0, s0, host0 = ticks(client), ticks(server), host_ticks()
        start = time.monotonic()
        probe = h.spawn(h.C, d/"voice-client.json", sys.executable, Path(__file__).resolve(),
                        "voice-client", ORIGIN, PORT, SECONDS)
        procs.append(probe)
        bulk = h.spawn(h.C, d/"iperf-client.json", *args)
        procs.append(bulk)
        assert bulk.wait(SECONDS + 50) == 0, log(bulk)[-700:]
        assert probe.wait(7) == 0, log(probe)[-500:]
        assert app.wait(10) == 0, log(app)[-500:]
        elapsed = time.monotonic() - start
        c1, s1, host1 = ticks(client), ticks(server), host_ticks()
        row = iperf_receipts(json.loads(log(bulk)), json.loads(log(app)), direction, udp)
        gib = row["received_bytes"] / 2**30
        row.update(protocol=protocol, direction=direction, elapsed_s=round(elapsed, 4),
                   offer_mbps=rate if udp else None, tcp_flows=None if udp else 4,
                   cpu_client_s=round(c1-c0, 4), cpu_server_s=round(s1-s0, 4),
                   cpu_total_s=round(c1-c0+s1-s0, 4),
                   cpu_client_s_per_gib=round((c1-c0)/gib, 4),
                   cpu_server_s_per_gib=round((s1-s0)/gib, 4),
                   cpu_total_s_per_gib=round((c1-c0+s1-s0)/gib, 4),
                   cpu_client_one_core_pct=round(100*(c1-c0)/elapsed, 3),
                   cpu_server_one_core_pct=round(100*(s1-s0)/elapsed, 3),
                   host_busy_cpu_s=round((host1["busy"]-host0["busy"])/HZ, 4),
                   voice=json.loads(log(probe).splitlines()[-1]),
                   qdisc_before=q0, qdisc_after=qdiscs(), links_before=l0,
                   links_after={r: link_state(n, "wan0") for r, n in (("client", h.C), ("server", h.S))})
        save(d/"result.json", row)
        print("H3412_WORKLOAD " + json.dumps({k:v for k,v in row.items()
            if k not in ("qdisc_before","qdisc_after","links_before","links_after")}), flush=True)
        return row
    finally:
        for p in reversed(procs):
            if p.poll() is None:
                p.terminate()
                try:
                    p.wait(5)
                except subprocess.TimeoutExpired:
                    p.kill()
                    p.wait()


def cipher_receipts(p, role, arm):
    cipher = CIPHERS[arm]
    needle = f"V4_PUBLIC_RECORD_CIPHER role={role} cipher={SOURCES[arm]} suite={cipher} authenticated_TLS=1"
    h.until(p, lambda: needle in log(p))
    return needle


def stop_product(p, role, ns, dev):
    h.stop(p)
    t = log(p)
    assert p.returncode == 0 and "WBD_DUAL_RUST_TCP_OWNER_STOP" in t, (role, p.returncode)
    assert re.search(r"V4_PUBLIC_SHARED_TUN_STOP[^\n]*reader_joined=1", t), role
    assert not any(x["ifname"] == dev for x in json.loads(h.ns(ns, "ip", "-j", "link")))
    if role == "server":
        assert "V4_PUBLIC_SERVER_MASQUERADE_STOP_DRAINED" in t
    return {"exit": p.returncode, "owned_tun_removed": True, "reader_joined": True}


def run_leg(profile, idx, arm):
    mode, delay, loss, rate = PROFILES[profile]
    out = O/f"leg-{idx}-{arm}"
    out.mkdir()
    h.O = out
    client = server = None
    row = dict(profile=profile, leg=idx, arm=arm, cipher=CIPHERS[arm], mode=mode,
               one_way_delay_ms=delay, random_loss_pct_per_direction=loss,
               source=os.environ["GITHUB_SHA"], status="INCOMPLETE", workloads={})
    try:
        make_topology()
        # No application-side fixed throughput cap for maximum-rate TCP.
        h.ns(h.T, "tc", "qdisc", "replace", "dev", "app0", "root", "fq")
        row["origin_qdisc"] = json.loads(h.ns(h.T, "tc", "-s", "-j", "qdisc", "show", "dev", "app0"))
        with tempfile.TemporaryDirectory(prefix="h3412-keys-") as tmp:
            k = Path(tmp)
            password = secrets.token_hex(16)
            for name, value in (("password", password), ("users.json", json.dumps({"bench":password})),
                                ("route-key.hex", secrets.token_hex(32))):
                f = k/name
                f.write_text(value+"\n"); f.chmod(0o600)
            site = "h3412-iperf.example.test"
            h.run("openssl", "req", "-x509", "-newkey", "rsa:2048", "-sha256", "-days", "1", "-nodes",
                  "-keyout", str(k/"key.pem"), "-out", str(k/"cert.pem"), "-subj", "/CN="+site,
                  "-addext", "subjectAltName=DNS:"+site)
            (k/"key.pem").chmod(0o600)
            common = ["--raw-interface", "wan0", "--server-name", site, "--route-key-hex-file", k/"route-key.hex",
                      "--mode", mode, "--outer-mtu", "1460"]
            if mode == "fec-fixed":
                common += ["--fec-profile", "6"]
            env = ["env", "LD_LIBRARY_PATH="+str(ROOT)]
            server = h.spawn(h.S, out/"server.log", *env, ROOT/"wbd-v4-server", *common,
                             "--local-ip", "10.248.82.2", "--local-port", "443",
                             "--tun-name", "wbds0", "--tun-ipv4", "10.66.0.1/24",
                             "--lease-pool", "10.66.0.128/25", "--users-file", k/"users.json",
                             "--tls-cert", k/"cert.pem", "--tls-key", k/"key.pem")
            h.until(server, lambda: "V4_PUBLIC_MULTI_SERVER_READY role=server" in log(server))
            client = h.spawn(h.C, out/"client.log", *env, ROOT/"wbd-v4-client", *common,
                             "--local-ip", "10.248.81.2", "--local-port", "44100",
                             "--peer-ip", "10.248.82.2", "--peer-port", "443", "--tun-name", "wbdc0",
                             "--username", "bench", "--password-file", k/"password", "--auto-ip",
                             "--installation-id-file", k/"install", "--tls-ca-pem", k/"cert.pem",
                             "--tls-verify-server", "--record-cipher", CIPHERS[arm])
            h.until(client, lambda: "V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client" in log(client))
            h.until(server, lambda: "V4_PUBLIC_MULTI_SESSION_READY role=server" in log(server))
            row["cipher_receipts"] = {r: cipher_receipts(p, r, arm) for r,p in (("client",client),("server",server))}
            tun = json.loads(h.ns(h.C, "ip", "-j", "-4", "addr", "show", "dev", "wbdc0"))[0]
            lease = next(a["local"] for a in tun["addr_info"] if a["family"]=="inet")
            row["client_tun_mtu"] = tun["mtu"]
            h.ns(h.C, "ip", "route", "replace", ORIGIN+"/32", "dev", "wbdc0")
            route = h.ns(h.C, "ip", "route", "get", ORIGIN)
            assert "dev wbdc0" in route, route
            row["route"] = route
            # Exact genuine TCP/UDP payload/EOF and hash preflight, before
            # applying data-phase impairment. Never claim this as a weak test.
            row["preflight"] = exchange(out, lambda *a: nsargs(h.T,*a), lambda *a: nsargs(h.C,*a),
                                        str, lease, ORIGIN, "198.18.77.1", tun["mtu"])
            for proto,direction in (("tcp","down"),("tcp","up"),("udp","down"),("udp","up")):
                # Same configured impairment and seed for each cipher arm.
                # Fresh qdisc/PRNG and no other application run concurrently,
                # apart from the intended 50pps 80B voice echo.
                clear_path()
                row.setdefault("netem_seeds", {})[f"{proto}-{direction}"] = apply_path(delay,loss)
                time.sleep(.5)
                name=f"{proto}-{direction}"
                row["workloads"][name]=workload(out/name,client,server,proto,direction,rate)
                save(out/"result.json",row)
                time.sleep(1)
            clear_path()
            row["stop"] = {"client": stop_product(client,"client",h.C,"wbdc0"),
                           "server": stop_product(server,"server",h.S,"wbds0")}
            row["fec_receipts"] = {r:[line for line in log(p).splitlines() if any(
                token in line for token in ("V4_PUBLIC_FEC2_READBACK role=client",
                "V4_PUBLIC_MULTI_NATIVE_FEC_EFFECTIVE role=server",
                "V4_PUBLIC_PER_CLIENT_NORMAL_FEC_READY"))][-12:]
                for r,p in (("client",client),("server",server))}
            if mode != "normal":
                expected=mode.split("-",1)[1]
                client_re=rf"V4_PUBLIC_FEC2_READBACK role=client mode={expected} requested=[0-9]+ applied=[1-9][0-9]* profile=[0-9]+ pending=false"
                profile_re="6" if mode=="fec-fixed" else "[0-9]+"
                server_re=rf"V4_PUBLIC_PER_CLIENT_NORMAL_FEC_READY mode={expected} profile={profile_re} cipher={SOURCES[arm]} authenticated_TLS=1 original_Rust_M4=1"
                row["fec_applied"]={"client":bool(re.search(client_re,log(client))),
                                    "server":bool(re.search(server_re,log(server)))}
                assert all(row["fec_applied"].values()), row["fec_receipts"]
            row["status"] = "COMPLETE"
    except Exception as e:
        row["error"] = repr(e)
        print("H3412_LEG_ERROR", idx, arm, repr(e), flush=True)
    finally:
        for p in (client,server):
            if p and p.poll() is None:
                try:
                    h.stop(p)
                except Exception as e:
                    print("H3412_STOP_ERROR", repr(e), flush=True)
        for n in reversed(h.N):
            subprocess.run(["ip","netns","del",n], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        save(out/"result.json",row)
    return row


def summarize(profile, rows):
    out = {"profile": profile, "order": ORDER, "source":os.environ["GITHUB_SHA"],
           "complete_legs":sum(r["status"]=="COMPLETE" for r in rows), "workloads": {}}
    for name in ("tcp-down","tcp-up","udp-down","udp-up"):
        groups={}
        for a in "AB":
            xs=[r["workloads"][name] for r in rows if r["arm"]==a and r["status"]=="COMPLETE" and name in r["workloads"]]
            if len(xs)!=2:
                continue
            metrics=("goodput_mbps","cpu_total_s_per_gib","cpu_client_s_per_gib","cpu_server_s_per_gib",
                     "cpu_client_one_core_pct","cpu_server_one_core_pct","udp_missing_pct")
            g={k:round(statistics.mean(x[k] for x in xs),4) for k in metrics if all(x[k] is not None for x in xs)}
            g["voice_sent"]=sum(x["voice"]["real_sent"] for x in xs)
            g["voice_not_returned"]=sum(x["voice"]["not_returned"] for x in xs)
            g["voice_loss_pct"]=round(100*g["voice_not_returned"]/g["voice_sent"],4) if g["voice_sent"] else None
            p99=[x["voice"]["p99_ms"] for x in xs]
            g["voice_leg_p99_ms"]=p99
            g["voice_mean_leg_p99_ms"]=round(statistics.mean(p99),4) if all(isinstance(x,(int,float)) for x in p99) else None
            g["legs"]=[{k:x[k] for k in ("goodput_mbps","cpu_total_s_per_gib","cpu_client_s_per_gib","cpu_server_s_per_gib")} for x in xs]
            groups[a]=g
        if set(groups)=={"A","B"}:
            a,b=groups["A"],groups["B"]
            groups["xor_vs_chacha"]={
                "goodput_change_pct":round(100*(b["goodput_mbps"]/a["goodput_mbps"]-1),3),
                "cpu_per_gib_saved_pct":round(100*(1-b["cpu_total_s_per_gib"]/a["cpu_total_s_per_gib"]),3),
                "client_cpu_per_gib_saved_pct":round(100*(1-b["cpu_client_s_per_gib"]/a["cpu_client_s_per_gib"]),3) if a["cpu_client_s_per_gib"] else None,
                "server_cpu_per_gib_saved_pct":round(100*(1-b["cpu_server_s_per_gib"]/a["cpu_server_s_per_gib"]),3) if a["cpu_server_s_per_gib"] else None,
                "voice_loss_change_pct_points":round(b["voice_loss_pct"]-a["voice_loss_pct"],3)
                    if a["voice_loss_pct"] is not None and b["voice_loss_pct"] is not None else None,
            }
        out["workloads"][name]=groups
    return out


def main(profile):
    assert os.environ["GITHUB_ACTIONS"]=="true" and os.geteuid()==0
    assert 8 <= SECONDS <= 60 and profile in PROFILES
    O.mkdir(parents=True,exist_ok=True)
    manifest=json.loads((ROOT/"manifest.json").read_text())
    assert manifest["source_sha"]==os.environ["GITHUB_SHA"]
    assert manifest["architecture"]==platform.machine() and manifest["production_release"] is True
    assert manifest["test_probe_exports"] is False
    for name,digest in manifest["sha256"].items():
        assert hashlib.sha256((ROOT/name).read_bytes()).hexdigest()==digest,name
    save(O/"runner.json",dict(source=os.environ["GITHUB_SHA"],run=os.environ["GITHUB_RUN_ID"],
         runner=os.environ.get("RUNNER_NAME"),arch=platform.machine(),kernel=platform.release(),
         lscpu=h.run("lscpu"),affinity=sorted(os.sched_getaffinity(0)),
         cpu_max=Path("/sys/fs/cgroup/cpu.max").read_text().strip() if Path("/sys/fs/cgroup/cpu.max").exists() else None,
         boot=Path("/proc/sys/kernel/random/boot_id").read_text().strip(),iperf=h.run("iperf3","--version"),
         manifest=manifest, profile=profile, order=ORDER, seconds=SECONDS))
    print("H3412_RUNNER "+json.dumps({k:v for k,v in json.loads((O/"runner.json").read_text()).items() if k not in ("manifest",)}),flush=True)
    rows=[run_leg(profile,i,arm) for i,arm in enumerate(ORDER)]
    summary=summarize(profile,rows)
    save(O/"summary.json",summary)
    print("H3412_SUMMARY "+json.dumps(summary),flush=True)
    assert summary["complete_legs"]==4 and all("xor_vs_chacha" in r for r in summary["workloads"].values()), summary
    print("H3412_REAL_ABBA_COMPLETE",profile,platform.machine(),flush=True)


if __name__=="__main__":
    if sys.argv[1]=="voice-server":
        voice_server(sys.argv[2],int(sys.argv[3]))
    elif sys.argv[1]=="voice-client":
        voice_client(sys.argv[2],int(sys.argv[3]),int(sys.argv[4]))
    else:
        main(sys.argv[1])
