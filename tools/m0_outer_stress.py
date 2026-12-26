"""One same-host IPv4 application pressure window over the authentic outer carrier."""
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack, contextmanager
from ipaddress import ip_address
import json
import math
import os
from pathlib import Path
import secrets
import socket
import struct
import subprocess
import sys
import threading
import time

from m0_dual_tcp_lane_stress_udp import expand, paced_wait, ranges
from m0_h2228_three_runner_relay import ge_params
from m0_winxdp_pressure_tcp import exchange

SECONDS, RATE_MBPS = 60, 80
PPS, UDP_BYTES, UDP_TAIL_S = 100, 256, 8
UDP_PORT, TCP_PORT = 45911, 45912  # fresh sockets after the short business smoke
WINDOW_TIMEOUT = SECONDS + 95


def save(out, row):
    (out / "outer-stress.json").write_text(json.dumps(row, indent=2) + "\n")


def ready(proc, path, marker):
    until = time.monotonic() + 30
    while time.monotonic() < until and proc.poll() is None:
        if marker in path.read_text(errors="replace"):
            return
        time.sleep(.05)
    raise RuntimeError(f"{marker} not reached rc={proc.poll()}: {path.read_text(errors='replace')[-450:]}")


def gate_start(path):
    deadline = time.monotonic() + 45
    while not path.is_file():
        if time.monotonic() >= deadline:
            raise TimeoutError("pressure gate not released")
        time.sleep(.01)
    epoch_ns = int(path.read_text())
    time.sleep(max(0., (epoch_ns - time.time_ns()) / 1e9))
    return {"epoch_ns": epoch_ns, "release_skew_ms": (time.time_ns() - epoch_ns) / 1e6}


def udp_exchange(sock, client, nonce, udp_bytes=UDP_BYTES):
    """All latency samples are genuine echo RTT on one monotonic clock."""
    # Windows Python's monotonic_ns can be the 64 Hz GetTickCount64.
    # The high-resolution waitable timer needs the matching QPC timebase.
    tick = time.perf_counter_ns
    clock = time.get_clock_info("perf_counter")
    sent, seen, echoed = {}, {}, set()
    duplicates, invalid = 0, 0
    end = threading.Event()
    put = struct.Struct("!I")
    body = (nonce * udp_bytes)[:udp_bytes - put.size]

    def receive():
        nonlocal duplicates, invalid
        deadline = time.monotonic() + SECONDS + UDP_TAIL_S
        while not end.is_set() and time.monotonic() < deadline:
            try:
                packet = sock.recv(2048)
            except socket.timeout:
                continue
            now = tick()
            if len(packet) != udp_bytes or packet[put.size:] != body:
                invalid += 1
                continue
            seq, = put.unpack_from(packet)
            if not 0 <= seq < PPS*SECONDS:
                invalid += 1
                continue
            if seq in seen:
                duplicates += 1
            else:
                seen[seq] = now
                if not client:
                    if sock.send(packet) != udp_bytes:
                        raise RuntimeError("short UDP echo send")
                    echoed.add(seq)

    sock.settimeout(.1)
    if client:
        with paced_wait() as wait, ThreadPoolExecutor(max_workers=1) as pool:
            receiver = pool.submit(receive)
            start = tick()
            period = 1_000_000_000 // PPS
            slot = 0
            try:
                while slot < PPS*SECONDS:
                    due = start + slot*period
                    current = tick()
                    if current < due:
                        wait((due-current)/1e9)
                        continue
                    # No late-slot catch-up burst. The planned and actual
                    # offered counts remain separately visible in the result.
                    slot = (current-start)//period
                    if slot >= PPS*SECONDS:
                        break
                    if sock.send(put.pack(slot)+body) != udp_bytes:
                        raise RuntimeError("short UDP probe send")
                    sent[slot] = current
                    slot += 1
                time.sleep(max(0., (start+(SECONDS+UDP_TAIL_S)*1_000_000_000-tick())/1e9))
            finally:
                end.set()
            receiver.result(timeout=1)
    else:
        receive()
    return {"sent": ranges(sent), "seen": ranges(seen), "echoed": ranges(echoed),
            "invalid": invalid, "duplicates": duplicates,
            "clock": {"implementation": clock.implementation, "resolution_s": clock.resolution},
            "rtt_us": [round((seen[i]-sent[i])/1000) for i in sorted(seen.keys() & sent.keys())] if client else []}


def endpoint(role, direction, local, remote, udp_peer, path, token, datagram_bytes=str(UDP_BYTES)):
    datagram_bytes = int(datagram_bytes)
    assert datagram_bytes in (128, UDP_BYTES)
    client = role == "client"
    nonce = bytes.fromhex(token)
    sending = (direction == "up") == client
    with ExitStack() as owned:
        udp, tcp = (owned.enter_context(socket.socket(socket.AF_INET, typ))
                    for typ in (socket.SOCK_DGRAM, socket.SOCK_STREAM))
        udp.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, 1024*1024)
        udp.settimeout(20)
        udp.bind((local, UDP_PORT))
        tcp.settimeout(20)
        if client:
            tcp.bind((local, 0))
            tcp.connect((remote, TCP_PORT))
            udp.connect((remote, UDP_PORT))
            assert udp.send(nonce) == len(nonce) and udp.recv(64) == nonce
        else:
            tcp.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
            tcp.bind((local, TCP_PORT))
            tcp.listen(1)
            print("OUTER_STRESS_BOUND", flush=True)
            conn, peer = tcp.accept()
            tcp = owned.enter_context(conn)
            assert peer[0] == ("10.66.0.1" if local == "10.66.0.1" else udp_peer), peer
            marker, peer = udp.recvfrom(64)
            assert marker == nonce and peer[0] == udp_peer, peer
            udp.connect(peer)
            assert udp.send(nonce) == len(nonce)
        for opt in (socket.SO_SNDBUF, socket.SO_RCVBUF):
            tcp.setsockopt(socket.SOL_SOCKET, opt, 8*1024*1024)
        peers = {"tcp": tcp.getpeername(), "udp": udp.getpeername()}
        print("OUTER_STRESS_GATED", flush=True)
        stamp = gate_start(Path(path))
        # Existing exact-transfer app and bounded EOF drain. Metrics use
        # real accepted/received bytes, not the nominal 80 Mb/s offer.
        with ThreadPoolExecutor(max_workers=1) as pool:
            result = pool.submit(udp_exchange, udp, client, nonce, datagram_bytes)
            os.environ["WBD_W3_WEAK_MATRIX"] = "1"  # application-only receive-time traces
            t = exchange(tcp, SECONDS, RATE_MBPS, sending, not sending, os.name == "nt",
                         app_pacing=True, on_window_start=lambda _: None)
            u = result.result(timeout=UDP_TAIL_S+10)
        measure_clock = time.get_clock_info("monotonic")
        print(json.dumps({"role": role, "direction": direction, "gate": stamp,
                          "clock": {"tcp": {"implementation": measure_clock.implementation,
                                            "resolution_s": measure_clock.resolution}},
                          "peers": peers, "udp_datagram_bytes": datagram_bytes,
                          "tcp": t, "udp": u}), flush=True)


@contextmanager
def impairment(out, prefix, up, down, client, server, profile_override=None):
    """Classify only the authentic outer tuple, downstream of both raw owners."""
    seeded = os.environ.get("WBD_H3069_GET_SEEDED")=="1"
    tc_command=os.environ["WBD_H3069_TC_PATH"] if seeded else "tc"
    if seeded:
        assert os.environ["GITHUB_ACTIONS"]=="true" and os.environ["GITHUB_REF"]=="refs/heads/experiment/m0-browser-upload-h3058"
        assert tc_command=="/tmp/wbd-h3069-seeded-tc"
    def tc(*args):
        return subprocess.check_output([*prefix, tc_command, *args], stderr=subprocess.STDOUT,
                                       text=True, timeout=12)

    sides = {"up": (up, client, server, "dst_port"), "down": (down, server, client, "src_port")}
    family = ip_address(server).version
    proto, bits = ("ipv6", 128) if family == 6 else ("ip", 32)

    def qdisc(dev):
        return json.loads(tc("-s", "-j", "qdisc", "show", "dev", dev))

    def roots(dev):
        return {(q["kind"], q["handle"]) for q in qdisc(dev) if q.get("root")}

    def netem(dev):
        row, = [q for q in qdisc(dev) if q["kind"] == "netem" and q["handle"] == "42:"]
        return row

    def clear(dev, previous):
        assert ("prio", "41:") in roots(dev), "impairment ownership changed"
        tc("qdisc", "del", "dev", dev, "root", "handle", "41:")
        assert roots(dev) == previous, ("non-restored root qdisc", dev)

    profile = profile_override or os.environ["WBD_OUTER_STRESS"]
    row = {"profile": profile, "family": family, "scope": "independent_router_outer_tcp443",
           "nominal_added_rtt_ms": 400 if profile in ("delay400","ge20") else 0,
           "root_before": {d: sorted(roots(d)) for d, *_ in sides.values()}}
    if profile == "clean":
        assert all(not any(q["kind"] == "netem" for q in qdisc(dev)) for dev, *_ in sides.values())
        yield row
        return
    assert profile in ("ge20","delay400","h3219-up50-ge20","h3220-up50-ge5","h3245-unlimited-off","h3245-unlimited-fixed")
    if profile == "delay400":
        assert os.environ.get("WBD_H3058_BROWSER_UPLOAD")=="1"
        args=("delay","200ms")
        row.update(nominal_one_way_delay_ms=200,jitter_ms=0,configured_loss_pct=0)
    elif profile.startswith("h3245-unlimited-"):
        assert os.environ.get("WBD_H3245_UNLIMITED")=="1" and os.environ.get("GITHUB_ACTIONS")=="true" and family==4 and (up,down,server)==("l4router0","eth0","10.248.82.2") and not seeded
        loss=20 if profile.endswith("fixed") else 0
        row.update(nominal_added_rtt_ms=100,configured_loss_pct=loss,up_rate_mbit=None,down_rate_mbit=None)
        args=("delay","50ms")+(("loss","gemodel","7.10714%","25%","90%","0.1%") if loss else ())
    elif profile in ("h3219-up50-ge20","h3220-up50-ge5"):
        assert os.environ.get("WBD_H3219_ROUTE_UP")=="1" and os.environ.get("GITHUB_ACTIONS")=="true" and family==4 and (up,down,server)==("l4router0","eth0","10.248.82.2") and not seeded
        if profile=="h3220-up50-ge5":
            assert os.environ.get("WBD_H3220_WIRE_TEST")=="1"
            row.update(nominal_added_rtt_ms=100,configured_up_loss_pct=5,configured_down_loss_pct=0,up_rate_mbit=50,down_rate_mbit=250)
            args=("delay","50ms","loss","gemodel","1.441176%","25%","90%","0.1%")
        else:
            row.update(nominal_added_rtt_ms=100,configured_loss_pct=20,up_rate_mbit=50,down_rate_mbit=250)
            args=("delay","50ms","loss","gemodel","7.10714%","25%","90%","0.1%")
    else:
        ge = ge_params(20.)
        transition = ge["transition_good_bad_pct"]
        row.update(ge=ge, nominal_one_way_delay_ms=200, jitter_ms=20, jitter_correlation_pct=50,
                   distribution="paretonormal", random_draw="one native draw per arm; no seed selection")
        args=("delay","200ms","20ms","50%","distribution","paretonormal",
              "loss","gemodel",f"{transition:.6f}%","25%","90%","0.1%")
        if seeded:
            seed=int(os.environ["WBD_H3069_NETEM_SEED"])
            assert seed in (306901,306902)
            row.update(jitter_ms=0,jitter_correlation_pct=0,distribution="constant",random_draw="kernel_seed_readback",
                       direction_seed={"up":seed*2,"down":seed*2+1})
            args=("delay","200ms","loss","gemodel",f"{transition:.6f}%","25%","90%","0.1%")
    with ExitStack() as qdiscs:
        before, filters = {}, {}
        for side, (dev, src, dst, port) in sides.items():
            previous = roots(dev)
            assert all(handle == "0:" for _, handle in previous), ("refuse to replace owned qdisc", dev, previous)
            tc("qdisc", "replace", "dev", dev, "root", "handle", "41:", "prio", "bands", "2",
               "priomap", *(["0"]*16))
            qdiscs.callback(clear, dev, previous)
            exact_seed=row.get("direction_seed",{}).get(side)
            side_args=("delay","50ms") if profile=="h3220-up50-ge5" and side=="down" else args
            limited=profile in ("h3219-up50-ge20","h3220-up50-ge5")
            tc("qdisc", "add", "dev", dev, "parent", "41:2", "handle", "42:", "netem",
               *side_args, "limit", (("512" if side=="up" else "4096") if limited else "262144"), *(() if exact_seed is None else ("seed",str(exact_seed))), *(("rate", "50mbit" if side=="up" else "250mbit") if limited else ()))
            if exact_seed is not None:
                observed=netem(dev)["options"].get("seed")
                assert observed is not None and int(str(observed),0)==exact_seed, ("seed not acknowledged/read back",side,observed,exact_seed)
            tc("filter", "add", "dev", dev, "parent", "41:", "protocol", proto, "pref", "5",
               "flower", "skip_hw", "ip_proto", "tcp", "src_ip", f"{src}/{bits}", "dst_ip",
               f"{dst}/{bits}", port, "443", "classid", "41:2")
            filters[side] = tc("-s", "filter", "show", "dev", dev, "parent", "41:")
            assert all(f in filters[side] for f in ("41:2", "ip_proto tcp", port+" 443")), filters[side]
            before[side] = netem(dev)
            spec = before[side]["options"]
            if profile == "delay400":
                assert spec["delay"] == {"delay": .2, "jitter": 0, "correlation": 0}, spec
                assert spec["limit"]==262144 and not any(k.startswith("loss") for k in spec), spec
            elif profile.startswith("h3245-unlimited-"):
                assert spec["delay"]=={"delay":.05,"jitter":0,"correlation":0} and spec["limit"]==262144 and not spec.get("rate"),spec
                if profile.endswith("fixed"):
                    assert all(math.isclose(spec["loss-gemodel"][k],v,abs_tol=1e-6) for k,v in {"p":.0710714,"r":.25,"1-h":.9,"1-k":.001}.items()),spec
                else:assert not any(k.startswith("loss") for k in spec),spec
            elif profile in ("h3219-up50-ge20","h3220-up50-ge5"):
                assert spec["delay"]=={"delay":.05,"jitter":0,"correlation":0},spec
                assert spec["limit"]==(512 if side=="up" else 4096) and spec["rate"]["rate"]==(6250000 if side=="up" else 31250000),spec
                if profile=="h3220-up50-ge5" and side=="down":
                    assert not any(k.startswith("loss") for k in spec),spec
                else:
                    p=.0144117647 if profile=="h3220-up50-ge5" else .0710714
                    assert all(math.isclose(spec["loss-gemodel"][k],v,abs_tol=1e-6) for k,v in {"p":p,"r":.25,"1-h":.9,"1-k":.001}.items()),spec
            else:
                expected_jitter={"delay":.2,"jitter":0,"correlation":0} if seeded else {"delay":.2,"jitter":.02,"correlation":.5}
                assert spec["delay"]==expected_jitter,spec
                assert spec["limit"] == 262144 and all(
                    math.isclose(spec["loss-gemodel"][k], val, abs_tol=1e-6)
                    for k, val in {"p": transition/100, "r": .25, "1-h": .9, "1-k": .001}.items()), spec
        row.update(before=before, filters=filters)
        try:
            yield row
        finally:
            after = {side: netem(dev) for side, (dev, *_) in sides.items()}
            row["after"] = after
            row["filters_after"]={side:tc("-s","filter","show","dev",dev,"parent","41:") for side,(dev,*_) in sides.items()}
            row["observed"] = {}
            for side, q in after.items():
                d = {k: q[k]-before[side][k] for k in ("bytes", "packets", "drops")}
                offered = d["packets"] + d["drops"]
                d["drop_pct"] = 100*d["drops"]/offered if offered else None
                row["observed"][side] = d
    row["restored"] = True


def summarize(row, client, server):
    direction = row["direction"]
    tx, rx = ((client, server) if direction == "up" else (server, client))
    t, r = (p["tcp"] for p in (tx, rx))
    exact = (t["sent"] == r["received"] > 0 and r["sent"] == t["received"] == 0
             and t["tx_sha256"] == r["rx_sha256"] and r["tx_sha256"] == t["rx_sha256"]
             and t["rx_end"] == r["rx_end"] == "eof" and not t["errors"] and not r["errors"])
    bins = r["mixed_tcp_rx_window_bins"]
    assert len(bins) == SECONDS and sum(bins)+r["rx_after_business_bytes"] == r["received"]
    row["tcp"] = {"exact_hash_and_eof": exact, "source_target_mbps": RATE_MBPS,
                  "accepted_bytes": t["sent"], "delivered_bytes": r["received"], "sha256": r["rx_sha256"],
                  "source_accepted_mbps_over_offer_window": 8*t["sent"]/SECONDS/1e6,
                  "business_mbps": 8*sum(bins)/SECONDS/1e6, "post_window_bytes": r["rx_after_business_bytes"],
                  "max_gap_s": r["mixed_tcp_max_no_rx_s"],
                  "first_rx_s": r.get("first_rx_elapsed_s"), "zero_receive_seconds": sum(n == 0 for n in bins),
                   "drain_eof_elapsed_s": r["rx_eof_elapsed_s"], "send_timeouts": t["send_timeouts"],
                  "receiver_clock": rx["clock"]["tcp"]}
    c, s = client["udp"], server["udp"]
    sent, upstream, echoes, replies = (expand(p[k]) for p, k in
        ((c, "sent"), (s, "seen"), (s, "echoed"), (c, "seen")))
    assert replies <= echoes <= upstream <= sent and c["invalid"] == s["invalid"] == 0
    assert len(sent) <= PPS*SECONDS and len(upstream) == len(echoes)
    times = sorted(c["rtt_us"])
    assert len(times) == len(replies) and all(x >= 0 for x in times)
    receipt = len(replies)/len(sent) if sent else None
    row["udp"] = {"planned": PPS*SECONDS, "sent": len(sent), "forward_delivered": len(upstream),
                  "replies": len(replies), "forward_missing": len(sent-upstream),
                  "return_missing": len(echoes-replies), "roundtrip_delivery_fraction": receipt,
                  "rx_duplicates": {"client": c["duplicates"], "origin": s["duplicates"]},
                  "offer_qualified": len(sent) >= .95*PPS*SECONDS,
                  "rtt_ms": {str(p): times[math.ceil(len(times)*p/100)-1]/1000 if times else None
                             for p in (50, 95, 99)}, "latency_basis": "successful echoes; one high-resolution performance counter",
                  "client_clock": c["clock"]}
    if row["profile"] == "ge20":
        assert all(q["packets"] > 0 and q["drops"] > 0 for q in row["impairment"]["observed"].values())
        assert row["impairment"]["restored"]
    row["status"] = ("TCP_INTEGRITY_FAILURE" if not exact else
                     "MEASURED" if row["udp"]["offer_qualified"] else "MEASURED_GENERATOR_LIMITED")


def run_case(out, server_cmd, client_cmd, guest_path, lease, origin, origin_peer, mode, shape):
    """Return a separate stress verdict; the parent always reaches owned Stop."""
    profile, direction = (os.environ[k] for k in ("WBD_OUTER_STRESS", "WBD_OUTER_STRESS_DIRECTION"))
    assert os.environ.get("GITHUB_ACTIONS") == "true" and direction in ("up", "down")
    raw_bytes = os.environ.get("WBD_OUTER_STRESS_QOS_UDP_BYTES") or str(UDP_BYTES)
    datagram_bytes = int(raw_bytes)
    assert datagram_bytes in (128, UDP_BYTES)
    qos_receive = datagram_bytes < UDP_BYTES
    assert not qos_receive or os.environ.get("WBD_PACKET_SCHEDULER")=="small-strict"
    assert (profile == "clean" and (mode == "normal" or qos_receive and mode == "game4-fec") or
            profile == "ge20" and mode in ("fixed", "game2-fec"))
    token = secrets.token_hex(16)
    gate = out / "outer-stress-go"
    paths = {role: out / f"outer-stress-{role}.log" for role in ("server", "client")}
    script = Path(__file__).resolve()
    row = {"status": "INCOMPLETE", "profile": profile, "mode": mode, "direction": direction,
           "harness": os.environ["GITHUB_SHA"], "source": os.environ["WBD_OUTER_PRODUCT_SOURCE"],
           "run": os.environ["GITHUB_RUN_ID"], "seconds": SECONDS, "udp_pps": PPS,
           "udp_datagram_bytes": datagram_bytes}

    def start(role, command, executable, path, local, remote, gate_path):
        with paths[role].open("w") as log:
            return subprocess.Popen(command(executable, "-u", path, "endpoint", role, direction,
                                    local, remote, origin_peer, gate_path, token, str(datagram_bytes)),
                                    stdout=log, stderr=subprocess.STDOUT)

    procs = []
    try:
        assert not gate.exists()
        procs.append(start("server", server_cmd, "python3", guest_path(script), origin, lease, guest_path(gate)))
        ready(procs[0], paths["server"], "OUTER_STRESS_BOUND")
        procs.append(start("client", client_cmd, sys.executable, str(script), lease, origin, str(gate)))
        for proc, path in zip(procs, paths.values()):
            ready(proc, path, "OUTER_STRESS_GATED")
        with shape() as damage:
            row["impairment"] = damage
            temporary = gate.with_suffix(".pending")
            temporary.write_text(str(time.time_ns() + 750_000_000))
            temporary.replace(gate)
            deadline = time.monotonic() + WINDOW_TIMEOUT
            for p in procs:
                p.wait(timeout=max(1, deadline-time.monotonic()))
        assert all(p.returncode == 0 for p in procs), {p.pid: p.returncode for p in procs}
        c, s = (json.loads(paths[role].read_text().splitlines()[-1]) for role in ("client", "server"))
        assert c["gate"]["epoch_ns"] == s["gate"]["epoch_ns"]
        assert all(abs(p["gate"]["release_skew_ms"]) <= 1500 for p in (c, s)), (c["gate"], s["gate"])
        assert c["udp_datagram_bytes"]==s["udp_datagram_bytes"]==datagram_bytes
        row["gate"] = {p["role"]: p["gate"] for p in (c, s)}
        summarize(row, c, s)
    except Exception as exc:
        row["error"] = str(exc)[-1000:] if str(exc) else type(exc).__name__
        if isinstance(exc, subprocess.CalledProcessError) and exc.stdout:
            row["command_output"] = str(exc.stdout)[-1000:]
    finally:
        for proc in procs:
            if proc.poll() is None:
                proc.kill()
                proc.wait(timeout=5)
        gate.unlink(missing_ok=True)
        save(out, row)
    print("OUTER_STRESS " + json.dumps({k: v for k, v in row.items() if k != "impairment"}), flush=True)
    return row


if __name__ == "__main__":
    assert sys.argv[1] == "endpoint"
    endpoint(*sys.argv[2:])
