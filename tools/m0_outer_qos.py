"""Receipts for an explicitly requested policy on the original Linux owners."""
from ipaddress import ip_address
import os
import re

PRIORITIES = {"normal": 0, "low": 1, "high": 2}
SCHEDULERS = {"flow-fair": 0, "small-strict": 1}


def request():
    rank, scheduler = (os.environ.get(k) or None for k in ("WBD_CLIENT_PRIORITY", "WBD_PACKET_SCHEDULER"))
    if rank is None and scheduler is None:
        return None, []
    rank, scheduler = rank or "normal", scheduler or "flow-fair"
    assert rank in PRIORITIES and scheduler in SCHEDULERS, (rank, scheduler)
    return {"priority": rank, "scheduler": scheduler}, [
        "--client-priority", rank, "--packet-scheduler", scheduler]


def verify(choice, mode, lease, client_ip, cli, srv, stops):
    rank = PRIORITIES[choice["priority"]]
    scheduler = SCHEDULERS[choice["scheduler"]]
    small = ("false", "true")[scheduler]
    carrier = mode[:5] if mode.startswith("game") else "normal"
    receipt = {"request": choice, "rank": rank, "scheduler": scheduler, "owners": {}}
    for role, proc in (("client", cli), ("server", srv)):
        text = proc.fixture_log.read_text(errors="replace")
        side = "true" if role == "server" else "false"
        applied = re.findall(r"\bWBD_CLIENT_QOS_APPLIED server=(true|false) priority=(\d+) "
                             r"small=(true|false) carrier=(normal|game[24]) backend=(l4|raw)\b", text)
        assert len(applied) == 1 and applied[0][:4] == (side, str(rank), small, carrier), (role, applied)
        backend = applied[0][4]
        # An APPLIED line is only an attachment receipt. The same process
        # must also stop the real native owner; no application metric is inferred.
        ready = re.findall(r"\bWBD_CLIENT_QOS_READY_STOP server=(true|false) generation=(\d+) "
                           r"small=(true|false) reordered_turns=(\d+)(?: carrier=(game[24]))?\b", text)
        assert len(ready) <= 1 and (ready or not scheduler), (role, ready)
        if ready:
            rside, generation, rsmall, turns, rcarrier = ready[0]
            assert (rside, generation, rsmall, rcarrier or "normal") == (
                side, stops[role]["generation"], small, carrier), (role, ready, stops[role])
        else:
            turns = "0"  # Default owner emits READY_STOP only if it actually reordered a turn.
        assert backend != "l4" or stops[role]["l4_stop"], (role, backend, stops[role])
        receipt["owners"][role] = {"original_carrier": carrier, "backend": backend, "small": bool(scheduler),
                                   "generation": stops[role]["generation"], "reordered_turns": int(turns),
                                   "stop_counter_emitted": bool(ready)}
        if role == "server" and carrier == "normal":
            verified = re.findall(r"\bV4_PUBLIC_CLIENT_QOS_AUTHENTICATED role=server lease=(\S+) "
                                  r"client_ip=(\S+) client_port=(\d+) priority=(\d+) scheduler=(\d+) "
                                  r"carrier=normal\b", text)
            assert len(verified) == 1, verified
            protected_lease, peer_ip, port, peer_priority, peer_scheduler = verified[0]
            assert protected_lease == f"{lease}/32" and ip_address(peer_ip) == ip_address(client_ip)
            assert (port, peer_priority, peer_scheduler) == ("44100", str(rank), str(scheduler)), verified
            receipt["protected_peer"] = {"lease": protected_lease, "outer_ip": peer_ip, "outer_port": int(port)}
    return receipt
