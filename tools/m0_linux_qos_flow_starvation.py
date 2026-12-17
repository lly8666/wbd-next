"""Hosted original Linux same-client FIFO/fairness probe; never a product benchmark."""
from array import array
from contextlib import ExitStack
import hashlib
import json
import math
import os
from pathlib import Path
import platform
import secrets
import socket
import struct
import subprocess
import sys
import time

PRODUCT = "c4f7990c429b475e98ee18b0cc2570fdafa8ff4b"
PAIR = ("flow-fair", "small-strict")
PRE, PRESSURE, POST, TAIL = 8, 64, 8, 8
END_PRESSURE, TOTAL, NS = PRE + PRESSURE, PRE + PRESSURE + POST, 1_000_000_000
TCP_MBPS, BULK_SIZE, BULK_PPS = 80, 1200, 25_000
SMALL_SIZE = 96
PORTS = {"tcp": 46033, "bulk": 46032, "small": 46031}
ORIGIN, NAT = "198.18.77.2", "198.18.77.1"
HDR = struct.Struct("!IQ")


def hosted():
    assert os.environ.get("GITHUB_ACTIONS") == "true"
    assert os.environ.get("RUNNER_ENVIRONMENT") == "github-hosted"
    assert platform.machine() == "x86_64"


def small_pps():
    requested = int(os.environ.get("WBD_QOS_FLOW_SMALL_PPS", "48000"))
    assert 16_000 <= requested <= 96_000
    return requested


def put(path, value):
    path.write_text(json.dumps(value, indent=2) + "\n")


def wait_for(path, deadline):
    while not path.is_file():
        if time.monotonic_ns() >= deadline:
            raise TimeoutError("shared monotonic start gate")
        time.sleep(.01)
    return int(path.read_text())


def sleep_to(epoch):
    while (remaining := epoch - time.monotonic_ns()) > 0:
        time.sleep(remaining / NS)


def percentile(values, percent):
    if not values:
        return None
    ordered = sorted(values)
    return ordered[math.ceil(len(ordered)*percent/100)-1]/1_000_000


class Progress:
    def __init__(self, epoch, gaps=True):
        self.epoch = epoch
        self.bins = [0]*TOTAL
        self.tail = 0
        self.first = self.last = None
        self.gaps = array("Q") if gaps else None
        self.max_inner = 0

    def mark(self, at, n):
        at -= self.epoch
        assert at >= 0, at
        sec = at//NS
        if sec >= TOTAL:
            self.tail += n
            return
        self.bins[sec] += n
        if self.gaps is not None and PRE <= sec < END_PRESSURE:
            if self.last is not None:
                gap = at - self.last
                self.gaps.append(gap)
                self.max_inner = max(self.max_inner, gap)
            else:
                self.first = at
            self.last = at

    def read(self):
        pressure = self.bins[PRE:END_PRESSURE]
        result = {"by_s": self.bins, "tail": self.tail, "pre_units": sum(self.bins[:PRE]),
                  "pressure_units": sum(pressure), "post_units": sum(self.bins[END_PRESSURE:]),
                  "pressure_zero_seconds": [PRE+i for i,n in enumerate(pressure) if not n]}
        if self.gaps is not None:
            initial = self.first-PRE*NS if self.first is not None else PRESSURE*NS
            final = END_PRESSURE*NS-self.last if self.last is not None else PRESSURE*NS
            result.update(pressure_interdelivery_p99_ms=percentile(self.gaps,99),
                          pressure_interdelivery_samples=len(self.gaps),
                          pressure_longest_silence_ms=max(initial,final,self.max_inner)/1_000_000,
                          pressure_initial_silence_ms=initial/1_000_000,
                          pressure_final_silence_ms=final/1_000_000,
                          pressure_internal_gaps_ge_1s=sum(n>=NS for n in self.gaps))
        return result


def tcp_stream(sock, sending, epoch, token):
    sock.settimeout(.075)
    meter, digest = Progress(epoch, not sending), hashlib.sha256()
    deadline, drain = epoch+TOTAL*NS, epoch+(TOTAL+35)*NS
    count = 0
    attempts, blocks = [0]*TOTAL, [0]*TOTAL
    if sending:
        content = memoryview(hashlib.shake_256(token+b"tcp").digest(65536))
        while (at := time.monotonic_ns()) < deadline:
            due = epoch + count*8*NS//(TCP_MBPS*1_000_000)
            if at < due:
                sleep_to(min(due,deadline))
                continue
            sec = (at-epoch)//NS
            attempts[sec] += 1
            try:
                n = sock.send(content[count%len(content):])
            except socket.timeout:
                blocks[sec] += 1
                continue
            assert n > 0
            digest.update(content[count%len(content):count%len(content)+n])
            count += n
            meter.mark(time.monotonic_ns(),n)
        sock.shutdown(socket.SHUT_WR)
        end = "deadline"
        # Receiver's EOF receipt proves the write half shut down through the carrier.
        while time.monotonic_ns() < drain:
            try:
                assert sock.recv(1) == b""
                end = "peer-eof"
                break
            except socket.timeout:
                continue
    else:
        content = memoryview(bytearray(262144))
        end = "timeout"
        while time.monotonic_ns() < drain:
            try:
                n = sock.recv_into(content)
            except socket.timeout:
                continue
            if n == 0:
                sock.shutdown(socket.SHUT_WR)
                end = "eof"
                break
            meter.mark(time.monotonic_ns(),n)
            digest.update(content[:n])
            count += n
    return {"bytes": count, "sha256": digest.hexdigest(), "end": end, "progress": meter.read(),
            **({"attempts_by_s": attempts, "blocked_sends_by_s": blocks} if sending else {})}


def udp_drops(sock):
    target = os.readlink(f"/proc/self/fd/{sock.fileno()}")[8:-1]
    rows = Path("/proc/net/udp").read_text().splitlines()[1:]
    return next((int(f[-1]) for l in rows if (f := l.split())[9] == target), None)


def udp_source(sock, epoch, low, high, size, pps, body, sample):
    seq, errors = 0, 0
    meter = Progress(epoch,False)
    packet = bytearray(bytes(HDR.size)+body)
    sock.settimeout(.05)
    for second in range(low,high):
        start = epoch + second*NS
        end = start+NS
        offered=0
        while offered<pps and time.monotonic_ns()<end:
            # Short socket batches reduce timer overhead. Never catch up across seconds.
            sleep_to(start+offered*NS//pps)
            for _ in range(min(16,pps-offered)):
                at=time.monotonic_ns()
                if at>=end:
                    offered=pps
                    break
                HDR.pack_into(packet,0,seq,at if sample and seq%128==0 else 0)
                offered+=1
                try:
                    assert sock.send(packet)==size
                except (TimeoutError,BlockingIOError):
                    errors+=1
                    continue
                meter.mark(time.monotonic_ns(),1)
                seq+=1
    return {"packets":seq,"blocked_sends":errors,"scheduled_pps":pps,"progress":meter.read()}


def udp_sink(sock, epoch, low, high, size, pps, body, sample):
    deadline=epoch+(TOTAL+TAIL)*NS
    count=0
    high_seq=-1
    seen=bytearray((high-low)*pps)
    invalid=duplicates=0
    meter=Progress(epoch,sample)
    latency=array("Q")
    sock.settimeout(.15)
    while time.monotonic_ns() < deadline:
        try:
            packet=sock.recv(size+1)
        except socket.timeout:
            continue
        at=time.monotonic_ns()
        if at>=deadline:
            break
        if len(packet)!=size or packet[HDR.size:]!=body:
            invalid+=1
            continue
        seq, sent_at=HDR.unpack_from(packet)
        if seq>=len(seen) or (sent_at and not (sample and seq%128==0 and epoch<=sent_at<=at)):
            invalid+=1
            continue
        if seen[seq]:
            duplicates+=1
            continue
        seen[seq]=1
        count+=1
        high_seq=max(high_seq,seq)
        meter.mark(at,1)
        if sent_at and epoch+PRE*NS<=sent_at<=at<epoch+END_PRESSURE*NS:
            latency.append(at-sent_at)
    return {"packets":count,"max_seq": high_seq,"invalid":invalid,"duplicates":duplicates,
            "socket_drops":udp_drops(sock),"progress":meter.read(),
            **({"one_way_p99_ms":percentile(latency,99),"one_way_samples":len(latency)} if sample else {})}


def endpoint(role, kind, address, peer, gate, token):
    hosted()
    sending=role=="origin"
    token=bytes.fromhex(token)
    bind_marker=token+kind.encode()
    tcp=kind=="tcp"
    typ=socket.SOCK_STREAM if tcp else socket.SOCK_DGRAM
    with ExitStack() as sockets:
        sock=sockets.enter_context(socket.socket(socket.AF_INET,typ))
        for opt in (socket.SO_SNDBUF,socket.SO_RCVBUF):
            sock.setsockopt(socket.SOL_SOCKET,opt,8*1024*1024)
        sock.settimeout(15)
        sock.bind((address,PORTS[kind] if sending else 0))
        if sending:
            if tcp:sock.listen(1)
            print("QOS_FLOW_BOUND",flush=True)
            if tcp:
                conn, addr=sock.accept()
                sock=sockets.enter_context(conn)
                assert addr[0]==peer
            else:
                data, addr=sock.recvfrom(64)
                assert data==bind_marker and addr[0]==peer
                sock.connect(addr)
                assert sock.send(bind_marker)==len(bind_marker)
        else:
            sock.connect((peer,PORTS[kind]))
            if not tcp:
                assert sock.send(bind_marker)==len(bind_marker) and sock.recv(64)==bind_marker
        print("QOS_FLOW_GATED",flush=True)
        epoch=wait_for(Path(gate),time.monotonic_ns()+40*NS)
        sleep_to(epoch)
        skew=time.monotonic_ns()-epoch
        if tcp:
            report=tcp_stream(sock,sending,epoch,token)
        else:
            small=kind=="small"
            size,pps= (SMALL_SIZE,small_pps()) if small else (BULK_SIZE,BULK_PPS)
            low,high= (PRE,END_PRESSURE) if small else (0,TOTAL)
            body=hashlib.shake_256(token+kind.encode()).digest(size-HDR.size)
            run=udp_source if sending else udp_sink
            report=run(sock,epoch,low,high,size,pps,body,not small)
            report["payload_bytes"]=size
        print(json.dumps(dict(role=role,kind=kind,epoch=epoch,skew_ns=skew,report=report)),flush=True)


def account(actors, epoch):
    read={k:json.loads(p.fixture_log.read_text().splitlines()[-1]) for k,p in actors.items()}
    assert all(v["epoch"]==epoch and 0<=v["skew_ns"]<=.25*NS for v in read.values())
    endpoints={}
    for kind in PORTS:
        a,b=(read[role,kind]["report"] for role in ("origin","client"))
        assert sum(a["progress"]["by_s"])+a["progress"]["tail"]==a["bytes" if kind=="tcp" else "packets"]
        assert sum(b["progress"]["by_s"])+b["progress"]["tail"]==b["bytes" if kind=="tcp" else "packets"]
        if kind=="tcp":
            exact=a["bytes"]==b["bytes"] and a["sha256"]==b["sha256"] and a["end"]=="peer-eof" and b["end"]=="eof"
        else:
            exact=b["packets"]<=a["packets"] and b["max_seq"]<a["packets"] and b["invalid"]==b["duplicates"]==0
        endpoints[kind]={"source":a,"sink":b,"integrity":exact}
    return endpoints


def run_apps(out, lease, row):
    """Called only by the existing native owner after real app/MTU/TLS smoke."""
    from m0_dual_tcp_lane_smoke import C, T, spawn, until
    actors={}
    gate=out/"starvation-go"
    script=Path(__file__).resolve()
    assert not gate.exists()
    tokens={kind:secrets.token_hex(16) for kind in PORTS}
    def launch(role,kind):
        origin=role=="origin"
        host, addr, peer=(T,ORIGIN,NAT) if origin else (C,lease,ORIGIN)
        p=spawn(host,out/f"starve-{role}-{kind}.log",sys.executable,"-u",script,"endpoint",
                role,kind,addr,peer,gate,tokens[kind])
        actors[role,kind]=p
        return p
    try:
        for kind in PORTS:
            proc=launch("origin",kind)
            until(proc,lambda p=proc:"QOS_FLOW_BOUND" in p.fixture_log.read_text())
        for kind in PORTS:
            launch("client",kind)
        for proc in actors.values():
            until(proc,lambda p=proc:"QOS_FLOW_GATED" in p.fixture_log.read_text())
        epoch=time.monotonic_ns()+750_000_000
        pending=gate.with_suffix(".pending")
        pending.write_text(str(epoch))
        pending.replace(gate)
        deadline=time.monotonic()+TOTAL+45
        for proc in actors.values():
            proc.wait(timeout=max(1,deadline-time.monotonic()))
        row["exit"]={f"{r}-{k}":p.returncode for (r,k),p in actors.items()}
        assert all(v==0 for v in row["exit"].values()),row["exit"]
        row.update(epoch=epoch, schedule={"pre_s":PRE,"pressure_s":PRESSURE,"post_s":POST,
                                         "tcp_mbps":TCP_MBPS,"bulk_pps":BULK_PPS,"small_pps":small_pps()},
                   flows=account(actors,epoch))
    finally:
        for proc in actors.values():
            if proc.poll() is None:
                proc.kill()
                proc.wait(timeout=5)
        gate.unlink(missing_ok=True)


def summarize(arms):
    assert len(arms)==2 and tuple(a["qos"]["request"]["scheduler"] for a in arms)==PAIR
    for key in ("source","sha256","harness","run","mode","family","architecture"):
        assert arms[0][key]==arms[1][key], key
    result={}
    for arm in arms:
        q,load=arm["qos"],arm["qos_workload"]
        policy=q["request"]["scheduler"]
        assert arm["status"]=="PASS" and arm["source"]==PRODUCT and q["request"]["priority"]=="high"
        assert arm["mode"] in ("normal","fixed") and arm["family"]==6 and arm["configured_outer"]==1460
        assert all(v["backend"]=="l4" for v in q["owners"].values())
        assert all(v["exit"]==0 and v["joined_reader"] and v["l4_stop"] for v in arm["stop"].values())
        flows=load["flows"]
        tcp_attempt=flows["tcp"]["source"]["attempts_by_s"]
        small,bulk=(flows[k]["source"]["progress"]["by_s"] for k in ("small","bulk"))
        common=[s for s in range(PRE,END_PRESSURE) if tcp_attempt[s]>0 and
                small[s]>=.9*load["schedule"]["small_pps"] and bulk[s]>=.9*BULK_PPS]
        udp_os={kind:flows[kind]["sink"]["socket_drops"] for kind in ("small","bulk")}
        tcp_small_live=[s for s in common if flows["small"]["sink"]["progress"]["by_s"][s]>0]
        result[policy]={"concurrent_offer_seconds":common,"small_delivery_during_offer_seconds":tcp_small_live,
                        "udp_socket_drops":udp_os,"original_ready_reorders":q["owners"]["server"]["reordered_turns"],
                        "integrity":{k:v["integrity"] for k,v in flows.items()},
                        "large_progress":{k:v["sink"]["progress"] for k,v in flows.items() if k!="small"},
                        "small_progress":flows["small"]["sink"]["progress"],
                        "all_large_tcp_delivered_bytes":flows["tcp"]["sink"]["bytes"],
                        "large_udp_missing_tail_inclusive":flows["bulk"]["source"]["packets"]-flows["bulk"]["sink"]["packets"],
                        "large_udp_one_way_p99_ms":flows["bulk"]["sink"]["one_way_p99_ms"],
                        "offered_pressure_udp":{k:flows[k]["source"]["progress"]["pressure_units"] for k in ("small","bulk")},
                        "stop":arm["stop"]}
    fair,strict=(result[k] for k in PAIR)
    offers=[(fair["offered_pressure_udp"][k],strict["offered_pressure_udp"][k]) for k in ("small","bulk")]
    matched=all(max(x,y)>0 and min(x,y)>=.97*max(x,y) for x,y in offers)
    live="small_delivery_during_offer_seconds"
    overlap=sorted(set(fair[live]) & set(strict[live]))
    qualified=(matched and len(overlap)>=60 and strict["original_ready_reorders"]>=PRESSURE
               and all(all(n==0 for n in v["udp_socket_drops"].values()) for v in result.values()))
    exact=all(all(v["integrity"].values()) for v in result.values())
    observed=any(v["pressure_longest_silence_ms"]>=1000 for v in strict["large_progress"].values())
    return {"status":("MEASURED_INTEGRITY_OR_EOF_FAILURE" if not exact else
                      "MEASURED_INSUFFICIENT_COMPETITION" if not qualified else
                      "LARGE_FLOW_GAP_GE_1S_OBSERVED" if observed else "NO_LARGE_FLOW_GAP_GE_1S_OBSERVED"),
            "same_runner_order":PAIR,"matched_udp_offers":matched,"same_sustained_offer_seconds":overlap,
            "comparison_qualified":qualified,"scope":"one original same-client hosted pair; no physical-NIC or general anti-starvation claim",
            "competition_basis":"at least 60 common per-second concurrent offers and delivered small traffic, no application UDP socket drops, "
                                "and at least 64 native strict reorders, an aggregate Stop count, not time-binned",
            "ready_cap_below_queued_depth":"NOT_IN_OBSERVABLE_RECEIPTS",
            "gap_basis":"per-successful application read/delivery; p99 excludes endpoint censoring, longest includes clock boundaries",
            "udp_one_way_basis":"one monotonic clock and sampled delivered datagrams sent and received during pressure",
            "arms":result}


def main(mode):
    hosted()
    assert mode in ("normal","fixed")
    out=Path(os.environ.get("WBD_QOS_FLOW_OUT","qos-starvation")).resolve()
    out.mkdir(parents=True,exist_ok=False)
    assert os.environ.get("WBD_PRODUCT_SOURCE",PRODUCT)==PRODUCT
    script=Path(__file__).with_name("m0_outer_linux.py").resolve()
    summary={"source":PRODUCT,"harness":os.environ["GITHUB_SHA"],"run":os.environ["GITHUB_RUN_ID"],
             "mode":mode,"status":"INCOMPLETE","returncodes":{}}
    try:
        results=[]
        for policy in PAIR:
            d=out/policy
            d.mkdir()
            env=dict(os.environ,WBD_PRODUCT_SOURCE=PRODUCT,DUAL_TCP_MODE_SMOKE=mode,DUAL_TCP_OUT=str(d),
                     WBD_CLIENT_PRIORITY="high",WBD_PACKET_SCHEDULER=policy,WBD_OUTER_QOS_WORKLOAD="starvation")
            for conflicting in ("WBD_OUTER_STRESS","WBD_OUTER_PADDING_MODE","WBD_OUTER_DEFAULT_SERVER"):
                env.pop(conflicting,None)
            with (d/"job.log").open("w") as log:
                p=subprocess.run([sys.executable,"-u",script,mode,"6"],stdout=log,stderr=subprocess.STDOUT,
                                 env=env,timeout=250)
            summary["returncodes"][policy]=p.returncode
            if (d/"result.json").is_file():results.append(json.loads((d/"result.json").read_text()))
        assert all(code==0 for code in summary["returncodes"].values()),summary["returncodes"]
        summary.update(summarize(results))
        assert summary["status"]!="MEASURED_INTEGRITY_OR_EOF_FAILURE"
    finally:
        put(out/"result.json",summary)
        print("NATIVE_LINUX_QOS_FLOW_STARVATION",json.dumps({k:v for k,v in summary.items() if k!="arms"}),flush=True)


if __name__=="__main__":
    if len(sys.argv)>1 and sys.argv[1]=="endpoint":
        endpoint(*sys.argv[2:])
    else:
        main(sys.argv[1] if len(sys.argv)==2 else "normal")
