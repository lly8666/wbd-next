"""H3035 same-host Full Cone load generator; no network configuration here.

Each invocation uses the existing authenticated IPv4 tunnel and origin; bulk
UDP and optional TCP travel client→origin, while small UDP echoes are roundtrip.
Every workload is an offer target, not a capacity or physical NIC claim.
"""
import hashlib
import json
import math
import os
from pathlib import Path
import secrets
import socket
import sys
import time

import m0_outer_stress as traffic
import m0_udp_up_capacity as bulk
from m0_dual_tcp_lane_smoke import spawn

SECONDS = 24
TAIL_SECONDS = 8
PROBE_BYTES = 128
PROBE_PPS = 100
TCP_PORT = 46133
PROBE_PORT = 46132
BULK_PORT = 46131
WORKLOADS = {
    "mixed": {"tcp_mbps": 20, "udp_bps": 25_000_000, "udp_bytes": 1200},
    "udp-rate": {"tcp_mbps": 0, "udp_bps": 120_000_000, "udp_bytes": 256},
}
CPU_KEYS = ("user","nice","system","idle","iowait","irq","softirq","steal")


def probe(role, local, remote, egress, gate, nonce):
    is_client = role == "client"
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as s:
        s.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, 1024*1024)
        s.settimeout(15)
        s.bind((local, PROBE_PORT))
        if is_client:
            s.connect((remote, PROBE_PORT))
            assert s.send(nonce) == len(nonce) and s.recv(64) == nonce
        else:
            print("PERF_PROBE_BOUND",flush=True)
            data, peer = s.recvfrom(64)
            assert data == nonce and peer[0] == egress, (peer,egress)
            s.connect(peer)
            assert s.send(nonce) == len(nonce)
        print("OUTER_STRESS_GATED",flush=True)
        stamp = traffic.gate_start(Path(gate))
        return {"role":role,"gate":stamp,"probe_peer":s.getpeername(),
                "udp":traffic.udp_exchange(s,is_client,nonce,PROBE_BYTES)}


def receive_bulk(s, *args, **kwargs):
    # The stock helper's SO_RCVBUF can be clamped by the runner. Apply a
    # larger buffer only to this disposable app socket (never a host sysctl)
    # so a full receive queue is not mistaken for a NAT loss.
    requested = 4 * 1024 * 1024
    policy = "standard"
    if s.getsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF) < requested:
        try:
            s.setsockopt(socket.SOL_SOCKET, getattr(socket, "SO_RCVBUFFORCE", 33), requested)
            policy = "per_socket_force"
        except PermissionError:
            policy = "kernel_clamped"
    report = bulk.receive_bound(s, *args, **kwargs)
    report["receive_buffer_policy"] = policy
    return report


def actor(role, kind, local, remote, egress, gate, workload, token):
    w = WORKLOADS[workload]
    traffic.SECONDS = SECONDS
    traffic.RATE_MBPS = w["tcp_mbps"]
    traffic.UDP_PORT,traffic.TCP_PORT = PROBE_PORT,TCP_PORT
    traffic.PPS,traffic.UDP_TAIL_S = PROBE_PPS,TAIL_SECONDS
    if kind == "measure":
        if w["tcp_mbps"]:
            return traffic.endpoint(role,"up",local,remote,egress,gate,token,str(PROBE_BYTES))
        report = probe(role,local,remote,egress,gate,bytes.fromhex(token))
    else:
        assert kind == "bulk"
        bulk.SIZE = w["udp_bytes"]
        bulk.PORT = BULK_PORT
        bulk.PADDING = hashlib.shake_256(bytes.fromhex(token)).digest(bulk.SIZE-8)
        stamp = {}
        def await_gate():
            stamp.update(traffic.gate_start(Path(gate)))
        report = bulk.routed_upload("sender" if role=="client" else "receiver",
                                    local,remote if role=="client" else egress,token,await_gate,
                                    seconds=SECONDS,rate_bps=w["udp_bps"],tail_s=TAIL_SECONDS,down=False,
                                    recv_fn=receive_bulk)
        report["gate"] = stamp
    print(json.dumps(report),flush=True)


def proc_ticks(pid):
    # comm may include spaces or parentheses; starttime prevents PID reuse.
    f = Path(f"/proc/{pid}/stat").read_text().rsplit(")",1)[1].split()
    return {"pid":pid,"start_ticks":int(f[19]),"user":int(f[11]),"system":int(f[12])}


def snapshot(pids):
    start = time.time_ns()
    with open("/proc/stat",encoding="ascii") as f:
        line = f.readline().split()
    assert line[0] == "cpu"
    softirq = {x[0].rstrip(":"):sum(map(int,x[1:])) for row in
               Path("/proc/softirqs").read_text().splitlines() if (x:=row.split()) and x[0] in ("NET_RX:","NET_TX:")}
    assert set(softirq)=={"NET_RX","NET_TX"}
    procs = {r:proc_ticks(pid) for r,pid in pids.items()}
    end = time.time_ns()
    return {"epoch_ns":(start+end)//2,"snapshot_cost_ms":(end-start)/1e6,
            "processes":procs,"cpu":dict(zip(CPU_KEYS,map(int,line[1:]))),"net_softirq":softirq}


def account_cpu(before, after, business_bytes):
    elapsed = (after["epoch_ns"]-before["epoch_ns"])/1e9
    tick = os.sysconf("SC_CLK_TCK")
    host = {k:(after["cpu"][k]-before["cpu"][k])/tick for k in CPU_KEYS}
    endpoint = {}
    for role,b in before["processes"].items():
        a = after["processes"][role]
        assert a["pid"]==b["pid"] and a["start_ticks"]==b["start_ticks"]
        user, system = ((a[k]-b[k])/tick for k in ("user","system"))
        assert user>=0 and system>=0
        endpoint[role] = {"user_s":user,"system_s":system,
                          "single_core_pct":100*(user+system)/elapsed,
                          "cpu_s_per_business_gib":((user+system)*2**30/business_bytes
                                                    if business_bytes else None)}
    return {"sampled_seconds":elapsed,"product":{r:v for r,v in endpoint.items() if r in ("server","client")},
            "generators":{r:v for r,v in endpoint.items() if r.startswith("generator-")},
            "host_cpu_s":host,"host_busy_pct":100*(sum(host.values())-host["idle"]-host["iowait"])/sum(host.values()),
            "host_net_softirq_events":{k:after["net_softirq"][k]-v for k,v in before["net_softirq"].items()},
            "scope":"product PID user/system; host aggregate includes runner and app generators"}


def read_result(p):
    return json.loads(p.fixture_log.read_text().splitlines()[-1])


def udp_summary(client, origin):
    c,s = client["udp"],origin["udp"]
    sent,forward,echo,replies = (traffic.expand(obj[key]) for obj,key in
        ((c,"sent"),(s,"seen"),(s,"echoed"),(c,"seen")))
    assert replies <= echo <= forward <= sent and c["invalid"]==s["invalid"]==0
    rtt=sorted(c["rtt_us"])
    assert len(rtt)==len(replies) and all(x>=0 for x in rtt)
    return {"planned":SECONDS*PROBE_PPS,"sent":len(sent),
            "forward_delivered":len(forward),"echo_sent":len(echo),"replies":len(replies),
            "forward_missing":len(sent-forward),"return_missing":len(echo-replies),
            "successful_rtt_samples":len(rtt),
            "rtt_ms":{str(p): rtt[math.ceil(p*len(rtt)/100)-1]/1000 if rtt else None for p in (50,95,99)},
            "basis":"successful roundtrip echoes; missing packets excluded from percentile",
            "offer_qualified":len(sent)>=.95*SECONDS*PROBE_PPS}


def measure(out,client_namespace,client_lease,origin_namespace,origin_ip,workload,*,egress_ip,product_pids,sample=None):
    """Run one arm. product_pids has 'server'/'client' (pid or Popen).

    Optional sample(phase) runs before the gate opens ("warm") and after all
    children drain ("finish"). Its return values are included as witnesses.
    """
    out=Path(out).resolve()
    out.mkdir(parents=True,exist_ok=True)
    pid = {r:p if isinstance(p,int) else p.pid for r,p in product_pids.items()}
    assert set(pid)=={"client","server"} and len(set(pid.values()))==2
    w=WORKLOADS[workload]
    traffic.SECONDS,traffic.RATE_MBPS,traffic.PPS=SECONDS,w["tcp_mbps"],PROBE_PPS
    gate=out/"performance-gate"
    pending=gate.with_suffix(".pending")
    captured=gate.with_suffix(".cpu-captured")
    assert not any(p.exists() for p in (gate,pending,captured))
    script=Path(__file__).resolve()
    actors={}
    token={k:secrets.token_hex(16) for k in ("measure","bulk")}

    def launch(role,kind):
        ns,local,remote=((client_namespace,client_lease,origin_ip) if role=="client" else
                         (origin_namespace,origin_ip,client_lease))
        p=spawn(ns,out/f"perf-{role}-{kind}.log",sys.executable,"-u",script,role,kind,
                local,remote,egress_ip,gate,workload,token[kind])
        actors[role,kind]=p
        return p

    try:
        for kind,mark in (("measure","OUTER_STRESS_BOUND" if w["tcp_mbps"] else "PERF_PROBE_BOUND"),
                          ("bulk","UDP_ROUTED_RECEIVER_BOUND")):
            p=launch("origin",kind)
            traffic.ready(p,p.fixture_log,mark)
        for kind in ("measure","bulk"):
            launch("client",kind)
        for (_,kind),p in actors.items():
            traffic.ready(p,p.fixture_log,"OUTER_STRESS_GATED" if kind=="measure" else "UDP_ROUTED_LOCATOR_READY")
        witnesses={"warm":sample("warm")} if sample is not None else {}
        cpu_pids={**pid,**{f"generator-{r}-{k}":p.pid for (r,k),p in actors.items()}}
        epoch=time.time_ns()+500_000_000
        pending.write_text(str(epoch))
        pending.replace(gate)

        def at(when):
            time.sleep(max(0,(when-time.time_ns())/1e9))
            v=snapshot(cpu_pids)
            assert abs(v["epoch_ns"]-when)<500_000_000,v
            return v
        start=at(epoch)
        finish=at(epoch+SECONDS*1_000_000_000)
        captured.touch()
        limit=time.monotonic()+80
        for p in actors.values():
            p.wait(timeout=max(1,limit-time.monotonic()))
        assert all(p.returncode==0 for p in actors.values()), {str(k):p.returncode for k,p in actors.items()}
        if sample is not None:
            witnesses["finish"]=sample("finish")
        cc,oc=(read_result(actors[r,"measure"]) for r in ("client","origin"))
        sent,recv=(read_result(actors[r,"bulk"]) for r in ("client","origin"))
        assert all(e["gate"]["epoch_ns"]==epoch and abs(e["gate"]["release_skew_ms"])<500
                   for e in (cc,oc,sent,recv))
        assert recv["locator"]["peer"][0]==egress_ip
        assert sent["locator"]["peer"][0]==origin_ip
        assert 0<=recv["received"]<=sent["sent"] and recv["max_seq"]<sent["sent"]
        assert not any(recv[k] for k in ("bad","outside","duplicates"))
        sent_n,recv_n=sent["sent"],recv["received"]
        rx_window=recv["rx_within_local_window"]
        assert sum(recv["rx_unique_by_local_s"])==rx_window and rx_window+recv["tail_received"]==recv_n
        result={"workload":workload,"seconds":SECONDS,"direction":"client_to_origin / UDP RTT roundtrip",
                "target":w,"witnesses":witnesses,"udp_probe":udp_summary(cc,oc),
                "udp_bulk":{"sent_packets":sent_n,"received_packets":recv_n,"in_window_packets":rx_window,
                           "received_tail_packets":recv["tail_received"],"received_per_second":recv["rx_unique_by_local_s"],
                           "target_packets_per_second":w["udp_bps"]/(w["udp_bytes"]*8),
                           "offered_packets_per_second":sent_n/sent["elapsed_s"] if sent["elapsed_s"] else None,
                           "sender_elapsed_s":sent["elapsed_s"],"offered_by_second":sent["completed_bursts_packet_counts_by_local_s"],
                           "sender_process_cpu_s_reported":sent["app_cpu_s"],"sink_process_cpu_s_reported":recv["app_cpu_s"],
                           "delivered_packets_per_second":rx_window/SECONDS,
                           "window_mbps":8*w["udp_bytes"]*rx_window/SECONDS/1e6,
                           "loss_pct":100*(sent_n-recv_n)/sent_n if sent_n else None,
                           "kernel_receiver_drops":recv["socket_drops"],
                           "receiver_buffer_bytes":recv["rcvbuf"],
                           "receiver_buffer_policy":recv["receive_buffer_policy"],
                           "offer_qualified":sent["offer_qualified"] and not sent["error"],
                           "sender_error":sent["error"],
                           "locator":{"origin_observed_source":recv["locator"]["peer"],
                                      "client_local":sent["locator"]["local"]}}}
        if w["tcp_mbps"]:
            tcp={"direction":"up","profile":"clean"}
            traffic.summarize(tcp,cc,oc)
            result["tcp"]=tcp["tcp"]
            result["tcp"]["receive_bytes_per_second"]=oc["tcp"]["mixed_tcp_rx_window_bins"]
        delivered=w["udp_bytes"]*rx_window+sum(result.get("tcp",{}).get("receive_bytes_per_second",[]))
        result["business_application_bytes"]=delivered
        result["cpu"]=account_cpu(start,finish,delivered)
        result["cpu_samples"]={"before":start,"after":finish}
        result["qualification"]={
          "offered_bulk_and_probe":bool(result["udp_bulk"]["offer_qualified"] and result["udp_probe"]["offer_qualified"]),
          "no_kernel_sink_overflow":recv["socket_drops"]==0,
          "exact_tcp":result["tcp"]["exact_hash_and_eof"] if w["tcp_mbps"] else None}
        (out/"performance.json").write_text(json.dumps(result,indent=2)+"\n")
        return result
    finally:
        for p in actors.values():
            if p.poll() is None:
                p.kill()
                p.wait(timeout=5)
        pending.unlink(missing_ok=True)
        gate.unlink(missing_ok=True)
        captured.unlink(missing_ok=True)


if __name__=="__main__":
    actor(*sys.argv[1:])
    # A fully paced sender can exit just before the end-of-window sample.
    # Keep its PID observable without spinning or changing its offered load.
    captured=Path(sys.argv[6]).with_suffix(".cpu-captured")
    deadline=time.monotonic()+8
    while not captured.exists() and time.monotonic()<deadline:
        time.sleep(.01)
    assert captured.exists(),"missing end-of-window CPU sample"
