"""Verify original Linux steady TX CPU choice against live kernel task state."""
import os
from pathlib import Path
import re
import time


CPU = re.compile(
    r"\bWBD_LINUX_SERVER_CPU phase=(start|work|stop) lease=(\d+(?:\.\d+){3})/32 "
    r"generation=(\d+) carrier=(\S+) worker=tx tid=(\d+) allowed=(\d+) chosen_cpu=(-?\d+) "
    r"actual_cpu=(-?\d+) status=(\S+) errno=(-?\d+)"
)


def observations(raw):
    for phase, lease, gen, carrier, tid, allowed, chosen, actual, result, errno in CPU.findall(raw):
        yield {
            "phase": phase, "lease": lease, "generation": int(gen), "carrier": carrier,
            "tid": int(tid), "allowed": int(allowed), "chosen_cpu": int(chosen),
            "actual_cpu": int(actual), "status": result, "errno": int(errno),
        }


def keyed(process, phase, leases):
    rows = [r for r in observations(process.fixture_log.read_text(errors="replace")) if r["phase"] == phase]
    unique = {r["lease"]: r for r in rows}
    assert len(rows) == len(unique) and set(unique) == set(leases), (phase, rows)
    return unique


def verify_live(process, leases, original_mask, requested):
    assert original_mask and requested in ("single", "split")
    assert requested != "single" or len(original_mask) == 1
    placement = "pinned" if len(original_mask) >= 2 else "single"
    deadline = time.monotonic()+6
    # These are emitted by the TX threads on first genuinely copied work.
    while time.monotonic() < deadline and process.poll() is None:
        if sum(r["phase"] == "work" for r in observations(process.fixture_log.read_text(errors="replace"))) >= len(leases):
            break
        time.sleep(.05)
    starts = keyed(process, "start", leases)
    worked = keyed(process, "work", leases)
    assert sorted(os.sched_getaffinity(process.pid)) == original_mask, "server main thread was narrowed"
    for ip, r in worked.items():
        r0 = starts[ip]
        assert r0["tid"] == r["tid"] and r0["generation"] == r["generation"]
        assert r0["chosen_cpu"] == r0["actual_cpu"] == r["chosen_cpu"] == r["actual_cpu"]
        assert r0["status"] == r["status"] == placement and r["errno"] == 0 and r["allowed"] == len(original_mask)
        assert r["chosen_cpu"] in original_mask
        tid = r["tid"]
        task_path = Path(f"/proc/{process.pid}/task/{tid}/stat")
        fields = task_path.read_text().rsplit(")", 1)[1].split()
        actual_proc = int(fields[36])  # /proc field 39: most recently executed CPU
        allowed_proc = sorted(os.sched_getaffinity(tid))
        assert actual_proc == r["actual_cpu"] and allowed_proc == [actual_proc], (r, actual_proc, allowed_proc)
        r.update(proc_last_cpu=actual_proc, proc_thread_affinity=allowed_proc)
    assert len({r["tid"] for r in worked.values()}) == len(leases)
    assert len({r["actual_cpu"] for r in worked.values()}) == min(len(leases), len(original_mask))
    status = ("DISTINCT_LOGICAL_CPUS_VERIFIED" if placement == "pinned" else
              "SINGLE_CPU_FALLBACK_VERIFIED" if requested == "single" else
              "CAPACITY_SINGLE_ALLOWED_CPU_FALLBACK_VERIFIED")
    return {"status": status, "requested": requested, "parent_cpus": original_mask,
            "worker_at_start": starts, "worker_on_real_copy": worked}


def verify_stopped(process, state):
    worked = state["worker_on_real_copy"]
    stopped = keyed(process, "stop", worked)
    for ip, end in stopped.items():
        first = worked[ip]
        assert all(end[k]==first[k] for k in ("tid", "generation", "chosen_cpu", "actual_cpu", "carrier")), (first, end)
        assert end["status"] == first["status"] and end["errno"] == 0, end
    state["worker_joined"] = stopped
