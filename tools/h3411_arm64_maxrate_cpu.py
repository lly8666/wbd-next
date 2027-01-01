#!/usr/bin/env python3
"""H3411: 0-loss Normal/off ARM64 Linux max-rate CPU observation.

Runs inside the existing two-netns original Go TLS + Rust fixture after the
real wbd-v4-client / wbd-v4-server pair is authenticated and the 3+3 ICMP
round trips already passed. Adds ONLY real iperf3 traffic over the owned
TUN addresses (UDP unlimited bidirectional + TCP bidirectional) and reads
/proc/<pid>/stat CPU deltas of the two genuine product processes.

The record cipher is the one actually negotiated by the fixture; the
caller-selected cipher is cross-checked against the authenticated
V4_PUBLIC_RECORD_CIPHER log line emitted by both product binaries.
"""
import json
import os
import pathlib
import platform
import subprocess
import sys
import time

CLIENT_TUN_IP = "10.188.18.1"
SERVER_TUN_IP = "10.188.18.2"
DURATION = int(os.environ.get("H3411_DURATION", "12"))
CIPHER_CODE = {
    "chacha20-poly1305": 1,
    "aes-128-gcm": 2,
    "aes-256-gcm": 3,
    "xor-obfs": 4,
}


def run(args, capture=False):
    return subprocess.run(args, text=True, capture_output=capture, check=True)


def ns_pid(ns, comm):
    pids = run(["sudo", "-n", "ip", "netns", "pids", ns], capture=True).stdout.split()
    found = []
    for pid in pids:
        try:
            name = pathlib.Path(f"/proc/{pid}/comm").read_text().strip()
        except OSError:
            continue
        if name == comm:
            found.append(int(pid))
    if len(found) != 1:
        raise RuntimeError(f"netns {ns}: expected exactly one {comm}, got {found}")
    return found[0]


def cpu_ticks(pid):
    stat = pathlib.Path(f"/proc/{pid}/stat").read_text()
    fields = stat[stat.rfind(")") + 2:].split()
    utime = int(fields[11])
    stime = int(fields[12])
    threads = int(fields[17])
    return utime + stime, threads


def link_stats(ns, dev):
    out = run(["sudo", "-n", "ip", "-j", "-s", "-n", ns, "link", "show", "dev", dev],
              capture=True).stdout
    row = json.loads(out)[0]
    stats = row.get("stats64") or row.get("stats") or {}
    result = {}
    for direction in ("rx", "tx"):
        part = stats.get(direction) or {}
        result[direction + "_bytes"] = int(part.get("bytes", 0))
        result[direction + "_packets"] = int(part.get("packets", 0))
        result[direction + "_errors"] = int(part.get("errors", 0))
        result[direction + "_dropped"] = int(part.get("dropped", 0))
    return result


def iperf_totals(doc):
    end = doc.get("end") or {}
    delivered = 0
    sent = 0
    lost = 0.0
    retransmits = 0
    for key, value in end.items():
        if not isinstance(value, dict):
            continue
        if key.startswith("sum_received"):
            delivered += int(value.get("bytes", 0) or 0)
        if key.startswith("sum_sent"):
            sent += int(value.get("bytes", 0) or 0)
        if "lost_percent" in value:
            lost = max(lost, float(value.get("lost_percent") or 0.0))
        if "retransmits" in value:
            retransmits += int(value.get("retransmits") or 0)
    if delivered == 0:
        sr = end.get("sum_received") or {}
        delivered = int(float(sr.get("bits_per_second", 0) or 0)
                        * float(sr.get("seconds", 0) or 0) / 8)
    return {
        "delivered_bytes": delivered,
        "sent_bytes": sent,
        "lost_percent": lost,
        "retransmits": retransmits,
    }


def run_workload(ns_c, ns_s, out, name, port, iperf_args,
                 client_pid, server_pid, ticks):
    server_log = out / f"iperf-{name}-server.log"
    before_c = link_stats(ns_c, "v4ac")
    before_s = link_stats(ns_s, "v4as")
    with server_log.open("w") as handle:
        server = subprocess.Popen(
            ["sudo", "-n", "ip", "netns", "exec", ns_s,
             "iperf3", "-s", "-1", "-B", SERVER_TUN_IP, "-p", str(port)],
            stdout=handle, stderr=subprocess.STDOUT)
    time.sleep(1.0)
    c0, threads_c = cpu_ticks(client_pid)
    s0, threads_s = cpu_ticks(server_pid)
    t0 = time.monotonic()
    result = subprocess.run(
        ["sudo", "-n", "ip", "netns", "exec", ns_c,
         "iperf3", "-c", SERVER_TUN_IP, "-p", str(port), *iperf_args, "-J"],
        text=True, capture_output=True)
    elapsed = time.monotonic() - t0
    c1, _ = cpu_ticks(client_pid)
    s1, _ = cpu_ticks(server_pid)
    try:
        server.wait(timeout=20)
    except subprocess.TimeoutExpired:
        server.kill()
        server.wait()
    if result.returncode != 0:
        raise RuntimeError(f"iperf3 {name} rc={result.returncode}: {result.stderr[:500]}")
    doc = json.loads(result.stdout)
    if "error" in doc:
        raise RuntimeError(f"iperf3 {name} error: {doc['error']}")
    after_c = link_stats(ns_c, "v4ac")
    after_s = link_stats(ns_s, "v4as")
    totals = iperf_totals(doc)
    c_cpu = (c1 - c0) / ticks
    s_cpu = (s1 - s0) / ticks
    total_cpu = c_cpu + s_cpu
    gb = totals["delivered_bytes"] / 1e9
    veth = {}
    for side, before, after in (("client", before_c, after_c), ("server", before_s, after_s)):
        veth[side] = {
            "rx_dropped": after["rx_dropped"] - before["rx_dropped"],
            "tx_dropped": after["tx_dropped"] - before["tx_dropped"],
            "rx_errors": after["rx_errors"] - before["rx_errors"],
            "tx_errors": after["tx_errors"] - before["tx_errors"],
            "rx_packets": after["rx_packets"] - before["rx_packets"],
            "tx_packets": after["tx_packets"] - before["tx_packets"],
        }
    return {
        "workload": name,
        "elapsed_seconds": round(elapsed, 3),
        "client_cpu_seconds": round(c_cpu, 3),
        "server_cpu_seconds": round(s_cpu, 3),
        "client_one_core_percent": round(100.0 * c_cpu / elapsed, 2),
        "server_one_core_percent": round(100.0 * s_cpu / elapsed, 2),
        "total_one_core_percent": round(100.0 * total_cpu / elapsed, 2),
        "delivered_bytes": totals["delivered_bytes"],
        "delivered_gbit": round(totals["delivered_bytes"] * 8 / 1e9, 3),
        "goodput_gbps": round(totals["delivered_bytes"] * 8 / 1e9 / elapsed, 3),
        "client_cpu_seconds_per_gb": round(c_cpu / gb, 4) if gb > 0 else None,
        "server_cpu_seconds_per_gb": round(s_cpu / gb, 4) if gb > 0 else None,
        "total_cpu_seconds_per_gb": round(total_cpu / gb, 4) if gb > 0 else None,
        "lost_percent": totals["lost_percent"],
        "retransmits": totals["retransmits"],
        "threads_client": threads_c,
        "threads_server": threads_s,
        "veth_delta": veth,
    }


def main():
    if len(sys.argv) != 5:
        raise SystemExit("usage: h3411_arm64_maxrate_cpu.py CLIENT_NS SERVER_NS OUT_DIR CIPHER")
    ns_c, ns_s, out, cipher = sys.argv[1], sys.argv[2], pathlib.Path(sys.argv[3]), sys.argv[4]
    if cipher not in CIPHER_CODE:
        raise SystemExit(f"unsupported cipher token: {cipher}")
    expected = CIPHER_CODE[cipher]
    for role in ("client", "server"):
        log = (out / f"{role}.log").read_text(errors="replace")
        marker = f"V4_PUBLIC_RECORD_CIPHER role={role} cipher={expected} suite={cipher}"
        if marker not in log:
            raise RuntimeError(f"negotiated cipher evidence missing in {role}.log: {marker}")
    ticks = os.sysconf("SC_CLK_TCK")
    client_pid = ns_pid(ns_c, "wbd-v4-client")
    server_pid = ns_pid(ns_s, "wbd-v4-server")
    workloads = [
        run_workload(ns_c, ns_s, out, "udp_max", 5201,
                     ["-u", "-b", "0", "-l", "1200", "--bidir", "-t", str(DURATION)],
                     client_pid, server_pid, ticks),
        run_workload(ns_c, ns_s, out, "tcp_max", 5202,
                     ["--bidir", "-P", "1", "-t", str(DURATION)],
                     client_pid, server_pid, ticks),
    ]
    record = {
        "cipher": cipher,
        "cipher_code": expected,
        "client_pid": client_pid,
        "server_pid": server_pid,
        "duration_seconds": DURATION,
        "clock_ticks": ticks,
        "host": {
            "machine": platform.machine(),
            "kernel": platform.release(),
            "cpus": os.cpu_count(),
        },
        "workloads": workloads,
    }
    (out / "cpu-ab.json").write_text(json.dumps(record, indent=2) + "\n")
    udp = workloads[0]
    tcp = workloads[1]
    print("H3411_ARM64_MAXRATE_CPU_AB_RECORDED "
          f"cipher={cipher} cipher_code={expected} "
          f"udp_gbps={udp['goodput_gbps']} udp_total_cpu_pct={udp['total_one_core_percent']} "
          f"udp_cpu_s_per_gb={udp['total_cpu_seconds_per_gb']} "
          f"tcp_gbps={tcp['goodput_gbps']} tcp_total_cpu_pct={tcp['total_one_core_percent']} "
          f"tcp_cpu_s_per_gb={tcp['total_cpu_seconds_per_gb']}", flush=True)


if __name__ == "__main__":
    main()
