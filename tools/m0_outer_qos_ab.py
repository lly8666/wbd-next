"""One same-runner Linux A/B: original IPv6 Normal, mixed inner IPv4 traffic."""
import json
import os
from pathlib import Path
import subprocess
import sys

ORDER = ("flow-fair", "small-strict")


def compare(arms):
    assert len(arms) == 2 and tuple(a["qos"]["request"]["scheduler"] for a in arms) == ORDER
    for key in ("source", "harness", "run", "sha256", "architecture", "mode", "family"):
        assert arms[0][key] == arms[1][key], key
    data = {}
    for arm in arms:
        policy, work = arm["qos"], arm["qos_workload"]
        assert policy["request"]["priority"] == "high" and arm["status"] == "PASS"
        assert all(s["exit"] == 0 and s["joined_reader"] for s in arm["stop"].values())
        assert work["offer"]["ipv4_udp_probe_bytes_including_headers"] <= 256
        assert work["offer"]["ipv4_udp_bulk_bytes_including_headers"] > 256
        client, = work["clients"]
        assert client["tcp"]["exact_hash_and_eof"] and client["udp_rtt"]["replies"] > 0
        data[policy["request"]["scheduler"]] = {"owners": policy["owners"], "cpu_cost": work["cpu_cost"],
                                               "tcp": client["tcp"], "probe": client["udp_rtt"],
                                               "bulk": client["bulk"], "offer": work["offer"]}
    fair, strict = (data[mode] for mode in ORDER)
    assert fair["offer"] == strict["offer"]
    assert all(fair["owners"][role]["backend"] == strict["owners"][role]["backend"] for role in ("client","server"))
    offered = [d["bulk"]["sent"] for d in (fair, strict)]
    qualified = min(offered) >= .97*max(offered) and all(
        d["probe"]["offer_qualified"] and d["bulk"]["offer_qualified"] and d["bulk"]["kernel_receiver_drops"] == 0
        for d in (fair, strict))
    transmitter = "client" if strict["offer"].get("direction")=="up" else "server"
    observed = strict["owners"][transmitter]["reordered_turns"] > 0
    # Flow-fair itself legitimately reorders eligible heads by byte offset.
    assert all(not fair["owners"][role]["small"] and strict["owners"][role]["small"] for role in ("client","server"))
    return {"status": ("STRICT_REORDER_OBSERVED" if observed and qualified else
                       "MEASURED_OFFER_LIMITED" if not qualified else "MEASURED_NO_STRICT_REORDER"),
            "strict_reordered_real_transmitter_ready_turn": observed, "transmitter":transmitter, "comparable_offer": qualified,
            "scope": "one same-runner A/B, explicit real ready-source reordering and application receipts, no guaranteed latency/throughput ratio", "arms": data}


def main():
    assert os.environ.get("GITHUB_ACTIONS") == "true" and os.environ.get("RUNNER_ENVIRONMENT") == "github-hosted"
    out = Path(os.environ.get("WBD_QOS_AB_OUT", "qos-ab")).resolve()
    out.mkdir(parents=True, exist_ok=False)
    script = Path(__file__).with_name("m0_outer_linux.py").resolve()
    summary = {"source": os.environ.get("WBD_PRODUCT_SOURCE", os.environ["GITHUB_SHA"]),
               "harness": os.environ["GITHUB_SHA"], "run": os.environ["GITHUB_RUN_ID"],
               "order": ORDER, "status": "INCOMPLETE", "returncodes": {}}
    try:
        results = []
        for policy in ORDER:
            directory = out/policy
            directory.mkdir()
            env = dict(os.environ, DUAL_TCP_OUT=str(directory), DUAL_TCP_MODE_SMOKE=os.environ["H3287_MODE"],
                       WBD_CLIENT_PRIORITY="high", WBD_PACKET_SCHEDULER=policy, WBD_OUTER_QOS_WORKLOAD="1")
            with (directory/"job.log").open("w") as log:
                proc = subprocess.run([sys.executable, "-u", str(script), os.environ["H3287_MODE"], "6"],
                                      env=env, stdout=log, stderr=subprocess.STDOUT, timeout=270)
            summary["returncodes"][policy] = proc.returncode
            if (directory/"result.json").is_file():
                results.append(json.loads((directory/"result.json").read_text()))
        assert all(code == 0 for code in summary["returncodes"].values()), summary["returncodes"]
        summary.update(compare(results))
    finally:
        (out/"result.json").write_text(json.dumps(summary,indent=2)+"\n")
        print("NATIVE_LINUX_QOS_SCHEDULER_AB",json.dumps(summary),flush=True)


if __name__ == "__main__":
    main()
