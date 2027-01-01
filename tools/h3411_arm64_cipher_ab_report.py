#!/usr/bin/env python3
"""H3411: aggregate ARM64 Linux Normal/off 0-loss max-rate cipher A/B legs.

Each leg directory (leg-N-<cipher>/) was produced by one full run of the
original two-netns fixture with the authenticated client record cipher
named in its directory. This report only reads the recorded per-leg
cpu-ab.json files, verifies the authenticated cipher evidence in both
product logs, and prints the mean CPU / goodput difference between the
encrypted AEAD baseline and the negotiated XOR obfs mode.
"""
import json
import pathlib
import statistics
import sys

ENCRYPTED = {"chacha20-poly1305", "aes-128-gcm", "aes-256-gcm"}
CODE = {"chacha20-poly1305": 1, "aes-128-gcm": 2, "aes-256-gcm": 3, "xor-obfs": 4}
METRICS = (
    "client_one_core_percent",
    "server_one_core_percent",
    "total_one_core_percent",
    "goodput_gbps",
    "client_cpu_seconds_per_gb",
    "server_cpu_seconds_per_gb",
    "total_cpu_seconds_per_gb",
    "lost_percent",
    "retransmits",
)


def mean(values):
    values = [v for v in values if v is not None]
    return round(statistics.mean(values), 4) if values else None


def pct_saved(encrypted, obfs):
    if encrypted in (None, 0) or obfs is None:
        return None
    return round(100.0 * (encrypted - obfs) / encrypted, 2)


def main():
    if len(sys.argv) != 3:
        raise SystemExit("usage: h3411_arm64_cipher_ab_report.py ROOT_DIR SUMMARY_JSON")
    root = pathlib.Path(sys.argv[1])
    summary_path = pathlib.Path(sys.argv[2])
    legs = []
    for leg_dir in sorted(p for p in root.glob("leg-*") if p.is_dir()):
        record_path = leg_dir / "cpu-ab.json"
        if not record_path.is_file():
            raise SystemExit(f"missing {record_path}")
        record = json.loads(record_path.read_text())
        cipher = record["cipher"]
        expected = CODE[cipher]
        for role in ("client", "server"):
            log = (leg_dir / f"{role}.log").read_text(errors="replace")
            marker = f"V4_PUBLIC_RECORD_CIPHER role={role} cipher={expected} suite={cipher}"
            if marker not in log:
                raise SystemExit(f"{leg_dir}: missing authenticated cipher marker {marker}")
        legs.append({"leg": leg_dir.name, "cipher": cipher, **record})
    if len(legs) < 2:
        raise SystemExit("need at least two A/B legs")
    ciphers = sorted({leg["cipher"] for leg in legs})
    if "xor-obfs" not in ciphers:
        raise SystemExit(f"xor-obfs leg missing: {ciphers}")
    encrypted = [c for c in ciphers if c in ENCRYPTED]
    if len(encrypted) != 1:
        raise SystemExit(f"expected exactly one encrypted baseline cipher, got {ciphers}")
    baseline = encrypted[0]
    workloads = sorted({w["workload"] for leg in legs for w in leg["workloads"]})
    by_cipher = {}
    for cipher in ciphers:
        by_cipher[cipher] = {"legs": [leg["leg"] for leg in legs if leg["cipher"] == cipher],
                             "leg_count": sum(1 for leg in legs if leg["cipher"] == cipher),
                             "workloads": {}}
        for workload in workloads:
            rows = [w for leg in legs if leg["cipher"] == cipher
                    for w in leg["workloads"] if w["workload"] == workload]
            by_cipher[cipher]["workloads"][workload] = {
                metric: mean([row.get(metric) for row in rows]) for metric in METRICS
            }
            by_cipher[cipher]["workloads"][workload]["samples"] = len(rows)
    savings = {}
    for workload in workloads:
        enc = by_cipher[baseline]["workloads"][workload]
        obfs = by_cipher["xor-obfs"]["workloads"][workload]
        savings[workload] = {
            "total_one_core_percent_saved_pct": pct_saved(
                enc["total_one_core_percent"], obfs["total_one_core_percent"]),
            "client_one_core_percent_saved_pct": pct_saved(
                enc["client_one_core_percent"], obfs["client_one_core_percent"]),
            "server_one_core_percent_saved_pct": pct_saved(
                enc["server_one_core_percent"], obfs["server_one_core_percent"]),
            "total_cpu_seconds_per_gb_saved_pct": pct_saved(
                enc["total_cpu_seconds_per_gb"], obfs["total_cpu_seconds_per_gb"]),
            "goodput_gbps_change_pct": (
                round(100.0 * (obfs["goodput_gbps"] - enc["goodput_gbps"])
                      / enc["goodput_gbps"], 2)
                if enc["goodput_gbps"] else None),
            "baseline_cipher": baseline,
            "obfs_cipher": "xor-obfs",
        }
    summary = {
        "qualification": "H3411_ARM64_LINUX_NORMAL_OFF_ZERO_LOSS_MAXRATE_CPU_AB",
        "link": "two netns veth pair, no netem loss/delay (0-loss link)",
        "mode": "normal/off (original Go TLS V4 admission, authenticated record cipher)",
        "leg_order": [{"leg": leg["leg"], "cipher": leg["cipher"]} for leg in legs],
        "ciphers": by_cipher,
        "savings": savings,
        "host": legs[0]["host"],
    }
    summary_path.parent.mkdir(parents=True, exist_ok=True)
    summary_path.write_text(json.dumps(summary, indent=2) + "\n")
    print("H3411_ARM64_CIPHER_AB_MEANS")
    for workload in workloads:
        for cipher in ciphers:
            row = by_cipher[cipher]["workloads"][workload]
            print(f"  workload={workload} cipher={cipher} samples={row['samples']} "
                  f"goodput_gbps={row['goodput_gbps']} "
                  f"client_cpu_pct={row['client_one_core_percent']} "
                  f"server_cpu_pct={row['server_one_core_percent']} "
                  f"total_cpu_pct={row['total_one_core_percent']} "
                  f"total_cpu_s_per_gb={row['total_cpu_seconds_per_gb']} "
                  f"lost_pct={row['lost_percent']} retransmits={row['retransmits']}")
        s = savings[workload]
        print(f"  SAVINGS workload={workload} baseline={baseline} obfs=xor-obfs "
              f"total_cpu_pct_saved={s['total_one_core_percent_saved_pct']} "
              f"client_cpu_pct_saved={s['client_one_core_percent_saved_pct']} "
              f"server_cpu_pct_saved={s['server_one_core_percent_saved_pct']} "
              f"cpu_s_per_gb_saved={s['total_cpu_seconds_per_gb_saved_pct']} "
              f"goodput_change_pct={s['goodput_gbps_change_pct']}")
    print("H3411_ARM64_NORMALOFF_XOR_OBFS_VS_CHACHA_CPU_AB_PASS", flush=True)


if __name__ == "__main__":
    main()
