"""One hosted Windows W1Q held-contention pilot, using the original native owner."""
from contextlib import ExitStack
from hashlib import sha256
import csv
import json
import os
from pathlib import Path
import re
import secrets
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import time

from m0_dual_tcp_lane_stress_udp import paced_wait
from m0_outer_stress import gate_start, ready
from m0_winxdp_pressure_tcp import exchange
from m0_wl_mode_evidence import redact

PRODUCT = "3f55da5a1a6f9b73e65ae6e6cf38f9aefeec72f1"
PEER = "65176c94c210ff2d84b5d3f2abd466d057c00465"
BRANCH = "refs/heads/experiment/h3289-game-rx-win-pair"
SECONDS, UDP_DRAIN, TCP_RATE, TCP_PORT = 75, 5, 0, 45923
PRE, POST = 15,10
TOTAL=PRE+SECONDS+POST
TCP_FLOWS=("tcp0","tcp1","tcp2","tcp3")
VOICE={"voice50":(45931,50),"voice100":(45932,100),"direct":(45933,5)}
# Distinct, test-owned application flow tuples. IPv4 header plus UDP header
# takes 28 bytes, so 128/1152 payload straddle the actual 256-byte IP policy.
# Bursts put already-ready packets in each path; there is no catch-up backlog.
UDP = {"small": (45921, 128, 44000, 64), "bulk": (45922, 1152, 12000, 16)}
POLICIES = ("small-strict",)
RX_ARMS=("0","1")
def configure_rates(mode):
    global UDP,TCP_RATE
    assert mode in ("game2","game2-fec","game4","game4-fec"),mode
    fixed=mode.endswith("-fec")
    UDP={"small":(45921,128,12000 if fixed else 24000,32 if fixed else 64),"bulk":(45922,1152,2000,8)}
    TCP_RATE=0

SECOND = 1_000_000_000
SCOPE = "exact original small-strict Windows Game uplink underlay-controlled voice pilot; no cross-OS one-way clock assertion"
EMPTY_HASH = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"


def dump(path, data):
    path.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")


def comparable_offers(a, b):
    return max(a, b) > 0 and min(a, b) >= .93 * max(a, b)


def digest(path):
    h=sha256()
    with path.open("rb") as f:
        for blob in iter(lambda: f.read(1024*1024), b""):
            h.update(blob)
    return h.hexdigest()


def fixture_guard(env, *, paired=False):
    assert os.name == "nt" and env.get("GITHUB_ACTIONS") == "true"
    assert env.get("RUNNER_ENVIRONMENT") == "github-hosted" and env.get("GITHUB_REF") == BRANCH
    expected = {
        "WBD_OUTER_WIN_STARVATION": "1", "WBD_OUTER_QOS_REPLAY": "51958589726",
        "WBD_WL_NATIVE_OUTER_FAMILY": "6",
        "WBD_WL_NATIVE_OUTER_MTU_REQUEST": "default1460", "WBD_H2881_UNIFIED_SHARED": "1",
        "WBD_CLIENT_PRIORITY": "high", "WBD_OUTER_STRESS": "clean",
        "WBD_OUTER_STRESS_DIRECTION": "up", "WIN_PRODUCT_SOURCE": PRODUCT,
        "LINUX_BINARY_SRC": PEER, "WBD_WL_BINARY_SOURCE": PRODUCT,
        "WBD_OUTER_PRODUCT_SOURCE": PRODUCT,
    }
    assert all(env.get(k) == v for k, v in expected.items()), {k: env.get(k) for k in expected}
    assert env.get("WBD_WL_PUBLIC_MODE") == "game4-fec"
    assert env.get("WBD_M0_RX_PACKET_STATS")=="1" and env.get("WBD_H3289_GAME_RX_BATCH") in RX_ARMS
    assert env.get("WBD_PACKET_SCHEDULER") in POLICIES
    assert not any(env.get(k) for k in ("WBD_M0_ACK_PROBE","WBD_M0_STAGE_PROBE","WBD_M0_ARCH_UDP_TRACE"))
    assert not any(env.get(k) == "1" for k in ("WBD_OUTER_MIXED_QOS", "WBD_M0_OUTER_GUI_LIVE"))
    assert not any(env.get(k) for k in ("WBD_OUTER_PADDING_MODE", "WBD_OUTER_STRESS_QOS_UDP_BYTES"))
    if paired:
        assert env["WBD_PACKET_SCHEDULER"] == POLICIES[0] and env["WBD_H3289_GAME_RX_BATCH"]==RX_ARMS[0]


def win_affinity(pid=None,mask=None):
    import ctypes as c
    from ctypes import wintypes as w
    k=c.WinDLL("kernel32",use_last_error=True)
    k.OpenProcess.argtypes=(w.DWORD,w.BOOL,w.DWORD);k.OpenProcess.restype=w.HANDLE
    k.CloseHandle.argtypes=(w.HANDLE,)
    k.GetProcessAffinityMask.argtypes=(w.HANDLE,c.POINTER(c.c_size_t),c.POINTER(c.c_size_t))
    k.SetProcessAffinityMask.argtypes=(w.HANDLE,c.c_size_t)
    p=k.OpenProcess(0x1200,False,pid or os.getpid())
    if not p:raise c.WinError(c.get_last_error())
    try:
        a,b=c.c_size_t(),c.c_size_t()
        if mask is not None and not k.SetProcessAffinityMask(p,mask):raise c.WinError(c.get_last_error())
        if not k.GetProcessAffinityMask(p,c.byref(a),c.byref(b)):raise c.WinError(c.get_last_error())
        return a.value,b.value
    finally:k.CloseHandle(p)

def win_core_sample():
    import ctypes as c
    class Perf(c.Structure):
        _fields_=[(x,c.c_longlong) for x in ("idle","kernel","user","dpc","interrupt")]+[("interrupt_count",c.c_ulong)]
    nt=c.WinDLL("ntdll");fn=nt.NtQuerySystemInformation
    fn.argtypes=(c.c_ulong,c.c_void_p,c.c_ulong,c.POINTER(c.c_ulong));fn.restype=c.c_long
    a=(Perf*256)();n=c.c_ulong()
    if fn(8,c.byref(a),c.sizeof(a),c.byref(n))!=0:return {"unavailable":True}
    return {str(i):{k:getattr(a[i],k) for k in ("idle","kernel","user","dpc","interrupt")} for i in range(n.value//c.sizeof(Perf))}

def affinity_setup(win_pid,wsl_base):
    available,_=win_affinity();owner=available&-available;apps=available^owner
    assert apps and win_affinity(win_pid,owner)[0]==owner
    gpids=subprocess.check_output([*wsl_base,"python3","-c","import os,json; print(json.dumps(sorted(os.sched_getaffinity(0))))"],text=True,timeout=10)
    gcores=json.loads(gpids);assert len(gcores)>=2
    rootpid=int(Path("result/wl-public/linux-server.pid").read_text().strip())
    result=subprocess.check_output([*wsl_base,"taskset","-apc",str(gcores[0]),str(rootpid)],text=True,timeout=10)
    os.environ["H3288_WIN_APP_MASK"]=str(apps)
    os.environ["H3288_WSL_APP_CORES"]=",".join(map(str,gcores[1:]))
    return dict(win_product_mask=owner,win_app_mask=apps,guest_product_cpu=gcores[0],guest_app_cpus=gcores[1:],guest_taskset_receipt=result,guest_host_physical_isolation=False)

def guest_samples(wsl_base,server_cmd):
    script="import pathlib,json; p=pathlib.Path; print(json.dumps({x:p(x).read_text() for x in ('/proc/stat','/proc/net/softnet_stat','/proc/net/snmp','/proc/net/dev')}))"
    out=json.loads(subprocess.check_output([*wsl_base,"python3","-c",script],text=True,timeout=10))
    out["server_netns"]=json.loads(subprocess.check_output(server_cmd("python3","-c",script),text=True,timeout=10))
    for name,cmd in (("router_qdisc",[*wsl_base,"tc","-s","-j","qdisc","show"]),("server_qdisc",server_cmd("tc","-s","-j","qdisc","show"))):
        out[name]=json.loads(subprocess.check_output(cmd,text=True,timeout=10))
    return out

def socket_drops(sock):
    # Final count from THIS Linux origin socket, in its own network namespace.
    # Do not attribute application receive queue overflow to the scheduler.
    inode = str(os.fstat(sock.fileno()).st_ino)
    rows = [line.split() for line in Path("/proc/net/udp").read_text().splitlines()[1:]]
    match, = [r for r in rows if r[9] == inode]
    return int(match[-1])


def count_once(bits, index):
    word, shift = divmod(index, 8)
    mask = 1 << shift
    if bits[word] & mask:
        return False
    bits[word] |= mask
    return True


def udp_endpoint(role, flow, lease, origin, gate, token, bitmap):
    port, size, rate, batch = UDP[flow]
    nonce = bytes.fromhex(token)
    header = struct.Struct("!I")
    packet = bytearray(nonce + bytes(size - len(nonce)))
    tail = bytes(packet[len(nonce)+header.size:])
    max_id = SECONDS * rate
    bits = bytearray((max_id + 7) // 8)
    bins = [0] * SECONDS
    sent_or_seen = blocked = late = first = last = longest = repeats = invalid = attempted = 0
    tx = role == "client"
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as sock:
        sock.setsockopt(socket.SOL_SOCKET, socket.SO_SNDBUF if tx else socket.SO_RCVBUF, 4*1024*1024)
        sock.bind((lease if tx else origin, 0 if tx else port))
        if tx:
            sock.connect((origin, port))
            sock.setblocking(False)
        else:
            sock.settimeout(.15)
        print("STARVE_ENDPOINT_READY", flush=True)
        stamp = gate_start(gate)
        time.sleep(PRE)
        start = time.perf_counter_ns()
        finish = start + SECONDS * SECOND
        if tx:
            i = 0
            with paced_wait() as wait:
                while i < max_id:
                    now = time.perf_counter_ns()
                    if now >= finish:
                        break
                    due = start + i * SECOND // rate
                    if now < due:
                        wait((due - now) / SECOND)
                        continue
                    # Start no more than one due burst. Skip missed burst
                    # slots rather than creating an artificial catch-up queue.
                    i = min(max_id, max(i, ((now-start)*rate//SECOND)//batch*batch))
                    stop = min(i+batch, max_id)
                    while i < stop:
                        now = time.perf_counter_ns()
                        if now >= finish:
                            break
                        header.pack_into(packet, len(nonce), i)
                        attempted += 1
                        try:
                            assert sock.send(packet) == size
                        except OSError as exc:
                            if not isinstance(exc, BlockingIOError) and getattr(exc, "winerror", None) != 10055:
                                raise
                            blocked += 1
                        else:
                            count_once(bits, i)
                            sent_or_seen += 1
                            bins[(now-start)//SECOND] += 1
                        i += 1
        else:
            while time.perf_counter_ns() < finish + UDP_DRAIN * SECOND:
                try:
                    data, source = sock.recvfrom(2048)
                except socket.timeout:
                    continue
                now = time.perf_counter_ns()
                if (source[0] != lease or len(data) != size or data[:len(nonce)] != nonce or
                    data[len(nonce)+header.size:] != tail):
                    invalid += 1
                    continue
                seq, = header.unpack_from(data, len(nonce))
                if seq >= max_id:
                    invalid += 1
                elif not count_once(bits, seq):
                    repeats += 1
                else:
                    sent_or_seen += 1
                    if now >= finish:
                        late += 1
                    else:
                        offset = now - start
                        if not first:
                            first = offset
                        longest = max(longest, offset-last)
                        last = offset
                        bins[offset//SECOND] += 1
            longest = max(longest, SECONDS*SECOND-last)
        buffer_bytes = sock.getsockopt(socket.SOL_SOCKET, socket.SO_SNDBUF if tx else socket.SO_RCVBUF)
        drops = None if tx else socket_drops(sock)
        address = sock.getsockname()
    # These private bitmaps contain only sequence presence, no packet data.
    bitmap.write_bytes(bits)
    return {"role": role, "flow": flow, "gate": stamp, "local": address, "port": port, "bytes_per_packet": size,
            "planned": max_id, "target_pps": rate, "burst_packets": batch, "packets": sent_or_seen,
            "per_second_packets": bins, "socket_buffer_bytes": buffer_bytes,
            "socket_receive_drops": drops, "blocked_sends": blocked, "attempted": attempted, "tail_packets": late,
            "invalid": invalid, "duplicates": repeats, "first_s": first / SECOND if first else None,
            "last_s": last / SECOND if last else None, "max_silence_s": None if tx else longest / SECOND}


def tcp_endpoint(role, flow, lease, origin, gate):
    port=TCP_PORT+int(flow[-1])
    tx = role == "client"
    with ExitStack() as owned:
        sock = owned.enter_context(socket.socket(socket.AF_INET, socket.SOCK_STREAM))
        sock.settimeout(20)
        if tx:
            sock.bind((lease, 0))
            sock.connect((origin, port))
            assert sock.getpeername() == (origin, port)
        else:
            sock.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
            sock.bind((origin, port))
            sock.listen(1)
            print("STARVE_TCP_BOUND", flush=True)
            sock, peer = sock.accept()
            owned.enter_context(sock)
            assert peer[0] == origin, peer   # Linux original Rust TCP origin leg
        for opt in (socket.SO_SNDBUF, socket.SO_RCVBUF):
            sock.setsockopt(socket.SOL_SOCKET, opt, 8*1024*1024)
        print("STARVE_ENDPOINT_READY", flush=True)
        stamp = gate_start(gate)
        time.sleep(PRE)
        os.environ["WBD_W3_WEAK_MATRIX"] = "1"
        data = exchange(sock, SECONDS, TCP_RATE, tx, not tx, os.name == "nt",
                        app_pacing=True, on_window_start=lambda _: None)
    return {"role": role, "flow": flow, "gate": stamp, "tcp": data}


def voice_endpoint(role,flow,lease,origin,gate,token):
    port,rate=VOICE[flow]; tx=role=="client"
    af=socket.AF_INET6 if flow=="direct" else socket.AF_INET
    tag=bytes.fromhex(token); hdr=struct.Struct("!16sI")
    n=TOTAL*rate; accepted=[]; arrivals={}; skipped=blocked=invalid=duplicate=echo_errors=0
    with socket.socket(af,socket.SOCK_DGRAM) as sock:
        sock.setsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF,4*1024*1024)
        sock.bind((lease if tx else origin,0 if tx else port))
        if tx:sock.connect((origin,port))
        sock.setblocking(False)
        print("STARVE_ENDPOINT_READY",flush=True)
        stamp=gate_start(gate);start=time.perf_counter_ns();end=start+TOTAL*SECOND
        sent_at={};next_id=0
        def packet(i):return hdr.pack(tag,i)+bytes(128-hdr.size)
        with paced_wait() as wait:
            while time.perf_counter_ns()<end+UDP_DRAIN*SECOND:
                now=time.perf_counter_ns()
                if tx and now<end and next_id<n:
                    due=(now-start)*rate//SECOND
                    if due>=next_id:
                        i=min(due,n-1);skipped+=i-next_id;next_id=i+1
                        try:
                            actual=time.perf_counter_ns(); assert sock.send(packet(i))==128
                        except OSError as e:
                            if not isinstance(e,BlockingIOError) and getattr(e,"winerror",None)!=10055:raise
                            blocked+=1
                        else:accepted.append(i);sent_at[i]=actual
                for _ in range(64):
                    try:data,peer=sock.recvfrom(2048)
                    except BlockingIOError:break
                    t=time.perf_counter_ns()
                    if peer[0]!=(origin if tx else lease) or len(data)!=128 or data[:16]!=tag:
                        invalid+=1;continue
                    _,i=hdr.unpack_from(data)
                    if i>=n or data!=packet(i) or (tx and i not in sent_at):
                        invalid+=1;continue
                    if i in arrivals:duplicate+=1;continue
                    arrivals[i]=(t-sent_at[i] if tx else t-start,t-start)
                    if not tx:
                        try:assert sock.sendto(data,peer)==128
                        except OSError:echo_errors+=1
                wait(.001)
        drops=None if tx else socket_drops(sock) if af==socket.AF_INET else socket_drops6(sock)
    return dict(role=role,flow=flow,gate=stamp,port=port,rate=rate,accepted=accepted,arrivals=arrivals,skipped=skipped,blocked=blocked,invalid=invalid,duplicate=duplicate,echo_errors=echo_errors,socket_drops=drops)

def socket_drops6(sock):
    inode=str(os.fstat(sock.fileno()).st_ino)
    rows=[l.split() for l in Path("/proc/net/udp6").read_text().splitlines()[1:]]
    match,=[r for r in rows if r[9]==inode]
    return int(match[-1])

def voice_merge(data):
    a,b=data["client"],data["server"];rate=a["rate"]
    accepted=set(a["accepted"]);arr={int(k):v for k,v in b["arrivals"].items()};echo={int(k):v for k,v in a["arrivals"].items()}
    assert not a["invalid"] and not b["invalid"] and set(echo)<=set(arr)<=accepted
    def per(v):
        v=sorted(v)
        return {k:round(v[min(len(v)-1,int((len(v)-1)*p))]/1e6,3) for k,p in (("p50_ms",.5),("p95_ms",.95),("p99_ms",.99),("max_ms",1.0))} if v else {}
    baseline=per([echo[i][0] for i in accepted if i<PRE*rate and i in echo]).get("p50_ms")
    phases={}
    for name,start,end in (("idle",0,PRE),("pressure",PRE,PRE+SECONDS),("recovery",PRE+SECONDS,TOTAL)):
        planned=set(range(start*rate,end*rate));offer=sorted(planned&accepted);rx=set(offer)&set(arr);reply=set(offer)&set(echo)
        longest=run=0
        for i in offer:
            run=run+1 if i not in rx else 0;longest=max(longest,run)
        gaps=sorted(arr[i][1] for i in rx)
        phases[name]=dict(planned=len(planned),accepted=len(offer),received=len(rx),echoed=len(reply),missing=len(offer)-len(rx),echo_missing=len(offer)-len(reply),
             generator_missing=len(planned)-len(offer),rtt=per([echo[i][0] for i in reply]),receiver_max_gap_ms=max((y-x for x,y in zip(gaps,gaps[1:])),default=0)/1e6,longest_consecutive_missing=longest,
             rtt_deadline_miss={str(ms):sum(i not in reply or (baseline is not None and echo[i][0]/1e6>baseline+ms) for i in offer) for ms in (50,100,150)})
    return dict(rate=rate,phases=phases,socket_drops=b["socket_drops"],echo_errors=b["echo_errors"],blocked=a["blocked"],generator_skipped=a["skipped"],rtt_idle_median_ms=baseline,clock_scope="Windows sender perf_counter RTT only; Linux receiver relative sequence gaps, no cross-OS one-way")

def endpoint(args):
    role, flow, lease, origin, gate, token, bitmap, mode = args
    configure_rates(mode)
    if role=="client":assert win_affinity(mask=int(os.environ["H3288_WIN_APP_MASK"]))[0]==int(os.environ["H3288_WIN_APP_MASK"])
    assert role in ("client", "server") and (role == "client") == (os.name == "nt")
    assert (lease, origin) == (("fd42:b0d:81::1","fd42:b0d:82::2") if flow=="direct" else ("10.66.0.2", "10.66.0.1"))
    gate = Path(gate)
    assert gate.name == "outer-starve-gate" and gate.parent.name == "wl-public"
    if flow in TCP_FLOWS:
        data = tcp_endpoint(role, flow, lease, origin, gate)
    elif flow in VOICE:
        data = voice_endpoint(role,flow,lease,origin,gate,token)
    else:
        data = udp_endpoint(role, flow, lease, origin, gate, token, Path(bitmap))
    print(json.dumps(data, separators=(",", ":")), flush=True)


def solo_tcp(data):
    t, r = (data[k]["tcp"] for k in ("client", "server"))
    # Sender and receiver each observe EOF and the other endpoint's actual
    # stream hash. The preliminary original app smoke exercises both ways.
    exact = (t["sent"] == r["received"] > 0 and t["received"] == r["sent"] == 0
             and t["tx_sha256"] == r["rx_sha256"] and r["tx_sha256"] == t["rx_sha256"] == EMPTY_HASH
             and t["rx_end"] == r["rx_end"] == "eof" and not t["errors"] and not r["errors"])
    bins = r["mixed_tcp_rx_window_bins"]
    assert len(bins) == SECONDS and sum(bins) + r["rx_after_business_bytes"] == r["received"]
    return {"exact_hash_and_eof": exact, "source_target_mbps": TCP_RATE, "accepted_bytes": t["sent"],
            "delivered_bytes": r["received"], "sha256": r["rx_sha256"],
            "business_bytes": sum(bins), "business_mbps": 8*sum(bins)/SECONDS/1e6,
            "received_per_second_bytes": bins, "zero_receive_seconds": sum(not n for n in bins),
            "max_silence_s": r["mixed_tcp_max_no_rx_s"], "first_s": r["first_rx_elapsed_s"],
            "last_s": r["last_rx_elapsed_s"], "tail_bytes": r["rx_after_business_bytes"],
            "eof_s": r["rx_eof_elapsed_s"], "send_timeouts": t["send_timeouts"]}


def solo_udp(flow, data, bitmap):
    sender, sink = data["client"], data["server"]
    port, size, rate, _ = UDP[flow]
    assert sender["port"] == sink["port"] == port and sender["bytes_per_packet"] == sink["bytes_per_packet"] == size
    assert sender["target_pps"] == sink["target_pps"] == rate
    sent, seen = (bitmap[role].read_bytes() for role in ("client", "server"))
    assert len(sent) == len(seen) == (SECONDS*rate+7)//8
    assert all(not (b & ~a) for a, b in zip(sent, seen)), "unknown UDP sequence at receiver"
    tx, rx = sender["per_second_packets"], sink["per_second_packets"]
    assert len(tx) == len(rx) == SECONDS
    assert sum(tx) == sender["packets"] == sum(x.bit_count() for x in sent)
    assert sum(rx) + sink["tail_packets"] == sink["packets"] == sum(x.bit_count() for x in seen)
    assert sender["attempted"] == sum(tx) + sender["blocked_sends"] and sink["invalid"] == 0
    return {"inner_ipv4_bytes": size+28, "payload_bytes": size, "target_pps": rate,
            "target_datagrams": SECONDS*rate, "burst_packets": sender["burst_packets"],
            "accepted_packets": sum(tx), "accepted_pps": sum(tx)/SECONDS,
            "accepted_mbps": sum(tx)*size*8/SECONDS/1e6, "attempted_packets": sender["attempted"],
            "not_attempted_packets": SECONDS*rate-sender["attempted"], "send_blocked": sender["blocked_sends"],
            "accepted_per_second_packets": tx, "received_per_second_packets": rx,
            "first_s": sink["first_s"], "last_s": sink["last_s"], "max_silence_s": sink["max_silence_s"],
            "zero_receive_seconds": sum(not n for n in rx), "received_window_packets": sum(rx),
            "received_window_bytes": sum(rx)*size, "received_window_mbps": sum(rx)*size*8/SECONDS/1e6,
            "received_total_packets": sink["packets"], "tail_packets": sink["tail_packets"],
            "missing_packets": sum(tx)-sink["packets"], "duplicates": sink["duplicates"],
            "origin_socket_drops": sink["socket_receive_drops"], "origin_receive_buffer_bytes":sink["socket_buffer_bytes"],
            "sustained_offer_70pct": min(tx[5:-5]) >= .70*rate,
            "nonce_sequence_accounting": True}


def run_case(out, server_cmd, unix, lease, origin, clean_path, sample_resources=None, win_pid=None,wsl_base=None):
    fixture_guard(os.environ)
    mode=os.environ["WBD_WL_PUBLIC_MODE"]
    configure_rates(mode)
    assert (lease, origin) == ("10.66.0.2", "10.66.0.1")
    gate = out/"outer-starve-gate"
    result = out/"outer-starvation.json"
    app = Path(__file__).resolve()
    row = {"status": "INCOMPLETE", "seconds": SECONDS, "source": PRODUCT, "harness": os.environ["GITHUB_SHA"],
           "run": os.environ["GITHUB_RUN_ID"], "scheduler": os.environ["WBD_PACKET_SCHEDULER"],
           "direction": "up", "family": 6, "mode": mode, "scope": SCOPE}
    logs = {(f,r): out/f"outer-starve-{f}-{r}.log" for f in (*TCP_FLOWS,*UDP,*VOICE) for r in ("client","server")}
    private = {(f,r): out/f".outer-starve-{f}-{r}.bits" for f in UDP for r in ("client","server")}
    procs = {}

    def start(flow, role, token):
        bitmap = private.get((flow,role), out/".outer-starve-no-bitmap")
        paths = (str(app), str(gate), str(bitmap)) if role=="client" else tuple(map(unix,(app,gate,bitmap)))
        a,b=("fd42:b0d:81::1","fd42:b0d:82::2") if flow=="direct" else (lease,origin)
        argv = ("-u",paths[0],"endpoint",role,flow,a,b,paths[1],token,paths[2],mode)
        args = [sys.executable,*argv] if role=="client" else server_cmd("taskset","-c",os.environ["H3288_WSL_APP_CORES"],"python3",*argv)
        with logs[flow,role].open("w",encoding="utf-8") as log:
            procs[flow,role] = subprocess.Popen(args,stdout=log,stderr=subprocess.STDOUT)

    try:
        assert not gate.exists()
        row["affinity"]=affinity_setup(win_pid,wsl_base)
        row["guest_before"]=guest_samples(wsl_base,server_cmd)
        for flow in (*TCP_FLOWS,*UDP,*VOICE):
            token=secrets.token_hex(16)
            start(flow,"server",token)
            ready(procs[flow,"server"],logs[flow,"server"],"STARVE_TCP_BOUND" if flow in TCP_FLOWS else "STARVE_ENDPOINT_READY")
            start(flow,"client",token)
        for key, proc in procs.items():
            ready(proc,logs[key],"STARVE_ENDPOINT_READY")
        with clean_path() as readback:
            row["clean_underlay"] = readback
            row["cpu_samples"]=[]
            def sample():
                if sample_resources is not None:
                    try: row["cpu_samples"].append({"monotonic_s":time.monotonic(),**sample_resources(),"windows_cores":win_core_sample()})
                    except (OSError,subprocess.SubprocessError) as exc:
                        row.setdefault("cpu_sample_errors",[]).append(type(exc).__name__)
            sample()
            stage = gate.with_suffix(".pending")
            stage.write_text(str(time.time_ns()+900_000_000),encoding="ascii")
            stage.replace(gate)
            deadline = time.monotonic()+TOTAL+110
            end_active=time.monotonic()+TOTAL
            while time.monotonic()<end_active and any(proc.poll() is None for proc in procs.values()):
                time.sleep(min(5,max(0,end_active-time.monotonic())))
                sample()
            for proc in procs.values():
                proc.wait(timeout=max(1,deadline-time.monotonic()))
        row["guest_after"]=guest_samples(wsl_base,server_cmd)
        row["final_win_product_affinity"]=win_affinity(win_pid)[0]
        assert row["final_win_product_affinity"]==row["affinity"]["win_product_mask"]
        assert all(proc.returncode == 0 for proc in procs.values()), {str(k):v.returncode for k,v in procs.items()}
        all_data = {k:json.loads(log.read_text(encoding="utf-8").splitlines()[-1]) for k,log in logs.items()}
        row["gates"] = {f+"-"+r:data["gate"] for (f,r),data in all_data.items()}
        assert len({g["epoch_ns"] for g in row["gates"].values()}) == 1
        assert all(abs(g["release_skew_ms"]) <= 1000 for g in row["gates"].values()), row["gates"]
        for flow in (*TCP_FLOWS,*UDP,*VOICE):
            data={role:all_data[flow,role] for role in ("client","server")}
            assert all(data[role]["role"]==role and data[role]["flow"]==flow for role in data)
            row[flow]=solo_tcp(data) if flow in TCP_FLOWS else voice_merge(data) if flow in VOICE else solo_udp(flow,data,{r:private[flow,r] for r in data})
        row["flows"]={f:row[f] for f in TCP_FLOWS}
        row["tcp"]={"exact_hash_and_eof":all(row[f]["exact_hash_and_eof"] for f in TCP_FLOWS),"business_bytes":sum(row[f]["business_bytes"] for f in TCP_FLOWS),"business_mbps":sum(row[f]["business_mbps"] for f in TCP_FLOWS),"received_per_second_bytes":[sum(row[f]["received_per_second_bytes"][i] for f in TCP_FLOWS) for i in range(SECONDS)],"max_silence_s":max(row[f]["max_silence_s"] for f in TCP_FLOWS)}
        samples=row["cpu_samples"]
        if len(samples)>=2:
            first,last=samples[0],samples[-1]
            span=last["monotonic_s"]-first["monotonic_s"]
            gib=(row["tcp"]["business_bytes"]+sum(row[f]["received_window_bytes"] for f in UDP))/2**30
            row["resources"]={"window_s":span,"sample_count":len(samples),"delivery_GiB":gib,"planes":{}}
            for name in ("windows_host","linux_guest"):
                a,b=first[name],last[name]
                busy=b["busy_s"]-a["busy_s"]; total=b["total_s"]-a["total_s"]
                p=b["processes"][0]["cpu_s"]-a["processes"][0]["cpu_s"]
                pct=[]
                for prev,cur in zip(samples,samples[1:]):
                    x,y=prev[name],cur[name];d=y["total_s"]-x["total_s"]
                    if d>0:pct.append(100*(y["busy_s"]-x["busy_s"])/d)
                row["resources"]["planes"][name]={"process_cpu_s":p,"cpu_core_equivalent":p/span,"cpu_s_per_gib":p/gib if gib else None,
                    "whole_runner_busy_pct":100*busy/total if total else None,"interval_busy_pct":pct,
                    "busy_intervals_ge95":sum(v>=95 for v in pct),"peak_rss_kib":b["processes"][0]["peak_rss_kib"]}
        row["status"] = "MEASURED" if row["tcp"]["exact_hash_and_eof"] and all(row[f]["phases"]["pressure"]["accepted"]>0 and row[f]["phases"]["pressure"]["received"]>0 for f in VOICE) else "BUSINESS_INTEGRITY_FAILURE"
    except Exception as exc:
        # Child argv contains a nonce. Preserve exception class only plus
        # dedicated allowlisted endpoint logs, never dump argv or credentials.
        row["error_class"] = type(exc).__name__
        print("STARVE_PRESSURE_FAILED "+type(exc).__name__,flush=True)
    finally:
        for proc in procs.values():
            if proc.poll() is None:
                proc.kill()
                proc.wait(timeout=5)
        gate.unlink(missing_ok=True)
        gate.with_suffix(".pending").unlink(missing_ok=True)
        for path in private.values():
            path.unlink(missing_ok=True)
        dump(result,row)
    print("WBD_WINDOWS_STARVATION_WORKLOAD "+json.dumps({
        "scheduler":row["scheduler"],"status":row["status"],
        "udp_pps":{f:row.get(f,{}).get("accepted_pps") for f in UDP},
        "tcp_mbps":row.get("tcp",{}).get("business_mbps")}),flush=True)
    return row


def zero_ranges(bins):
    spans, at = [], None
    for sec, count in enumerate([*bins, 1]):
        if not count and at is None:
            at = sec
        elif count and at is not None:
            spans.append([at,sec])
            at = None
    return spans


def archive(src, dest, child_log):
    # This allowlist never includes TLS keys, profiles, package payloads,
    # app payloads, nonce bitsets, or the unfiltered Windows step log.
    files=("current-dll-manifest.json","timer-go-manifest.json","h3285-abi-closure.json","outer-qos.json","outer-wire.json",
           "outer-starvation.json",*(f"outer-starve-{f}-{r}.log" for f in (*TCP_FLOWS,*UDP,*VOICE) for r in ("client","server")))
    for name in files:
        a=src/name
        if a.is_file():
            if name.endswith(".log"):
                content=redact(a.read_text(encoding="utf-8",errors="replace"))
                # Voice receipt contains only sequence ids and local timing, no payload bytes or token.
                (dest/name).write_text(content if any("-"+f+"-" in name for f in VOICE) else content[-16000:],encoding="utf-8")
            else:
                shutil.copyfile(a,dest/name)
    # The actual e2e report previously was not retained when the outer
    # verifier failed. Keep only the known test-owned proof fields.
    mode=os.environ["WBD_WL_PUBLIC_MODE"]
    report=src/(mode+"-report.json")
    if not report.is_file():report=src/"mode-results"/mode/(mode+"-report.json")
    if report.is_file():
        raw=json.loads(report.read_text())
        keys=("source","fixture_source","product_binary_source","linux_binary_source","mode_public","windows_ready","stop","app_duplex","tcp_duplex","plan027a_windows_os_inner_mtu_verified","plan027a_linux_actual_inner_os_mtu","windows_client_qos","outer_app")
        dump(dest/"mode-report-receipt.json",{k:raw[k] for k in keys if k in raw})
    # Keep only allowlisted lifecycle/owner/error lines even when an arm fails.
    for role in ("client","server","outer-router"):
        p=src/(role+".log")
        if not p.is_file():p=src/"mode-results"/mode/(role+".log")
        if p.is_file():
            keys=("WBD_M0_WORK_","WBD_M0_ARCH_WIN","WBD_WINDOWS_NATIVE_SOURCE","WBD_WINDOWS_NATIVE_PACKET_SCHEDULER","WBD_CLIENT_QOS_APPLIED","WBD_M0_ARCH_WIN","WBD_XDP_TX_STOP","WBD_XDP_RX_STOP","WBD_M0_ARCH_L4_STOP","WBD_WINDOWS_NATIVE_DISCONNECTED","WBD_WINDOWS_GAME_NATIVE_DISCONNECTED","WBD_DUAL_RUST_TCP_OWNER_","OUTER_WSL_ROUTE_", "WBD_GAME_FEC_PIPELINE_START","WBD_GAME_FEC_PIPELINE_STOP","WBD_FEC_PRODUCT_RX","WBD_PLAN029_GAME_PADDING_COLD_EFFECTIVE","M0_PLAN027_GAME_NATIVE_STOP_JOIN","M0_GAME_M4_TX_REJECT_BREAKDOWN","M0_GAME_M4_RX_STAGE_BOUNDARY","V4_PUBLIC_GAME_FEC_COUNTERS","WBD_M0_GAME_TCP_INGRESS","H3289_GAME_RAW_RX_PACKET_STATS","H3289_GAME_RX_BATCH_STOP","H3288_SPARSE_ISOLATION","H3288_BULK_PRESSURE_STOP","WBD_LINUX_RAW_RX_RCVBUF","H3285_HEALTH_RX_STOP")
            (dest/(role+"-lifecycle.log")).write_text("\n".join(redact(l) for l in p.read_text(errors="replace").splitlines() if l.startswith(keys) )+"\n",encoding="utf-8")
    keep=("WL_PUBLIC_REAL_MODE_","STARVE_PRESSURE_FAILED","WBD_WINDOWS_STARVATION_WORKLOAD",
          "Traceback","RuntimeError:","AssertionError")
    lines=child_log.read_text(encoding="utf-8",errors="replace").splitlines()
    (dest/"fixture.log").write_text("\n".join(redact(l)[:450] for l in lines if l.startswith(keep))+"\n",encoding="utf-8")


def manifests(out):
    return {k:json.loads((out/f).read_text(encoding="utf-8-sig"))
            for k,f in (("dll","current-dll-manifest.json"),("go","timer-go-manifest.json"))}


def observed(out,dest,policy,pinned,rx_batch):
    def read(f): return json.loads((out/f).read_text())
    mode=os.environ["WBD_WL_PUBLIC_MODE"]
    report=read(mode+"-report.json")
    qos=read("outer-qos.json")
    wire=read("outer-wire.json")
    work=read("outer-starvation.json")
    c=(out/f"mode-results/{mode}/client.log").read_text(encoding="utf-8",errors="replace")
    s=(out/f"mode-results/{mode}/server.log").read_text(encoding="utf-8",errors="replace")
    assert report["mode_public"]=="PASS_ACTUAL_WINDOWS_LINUX_NATIVE_"+mode and work["status"]=="MEASURED"
    assert work["tcp"]["exact_hash_and_eof"] and work["seconds"]==SECONDS and work["scheduler"]==policy
    assert len(work["flows"])==4 and work["direct"]["phases"]["idle"]["received"]>0
    assert work["final_win_product_affinity"]==work["affinity"]["win_product_mask"]
    assert work["source"]==report["product_binary_source"]==qos["source"]==PRODUCT
    assert report["linux_binary_source"]==PEER
    assert work==report["outer_starvation"] and report["source"]==work["harness"]==os.environ["GITHUB_SHA"]
    work["linux_binary_source"]=PEER;work["rx_batch"]=int(rx_batch)
    assert qos["stop"]==report["stop"]=="PASS_BOTH_OWNED" and manifests(out)==pinned
    lanes=int(mode[4]); fixed=mode.endswith("-fec")
    assert f"WBD_M0_ARCH_WIN_GAME_OWNER mode=w1q lanes={lanes} single_bidirectional_worker=1" in c
    assert f"WBD_WINDOWS_GAME_NATIVE_DISCONNECTED lanes={lanes} wal_restored=1 rust_stopped=1" in c
    assert "M0_PLAN027_GAME_NATIVE_STOP_JOIN" in c
    assert report["windows_client_qos"]["server_native_backends"]==["l4"]
    assert report["windows_client_qos"]["packet_scheduler"]==policy and report["windows_client_qos"]["client_priority"]=="high"
    assert report["windows_client_qos"]["entry"]=="ORIGINAL_CLI_ARGV"
    assert re.search(rf"WBD_PLAN029_GAME_PADDING_COLD_EFFECTIVE mode=\S+ lanes={lanes} fec={int(fixed)} original_authenticated_game_owner=1",c)
    assert f"V4_PUBLIC_GAME_FEC_APPLIED role=server lanes={lanes} mode={'fixed' if fixed else 'off'} profile={6 if fixed else 0} auth_original_tls=1 original_M4=1" in s
    fec_rows={}
    for role,log in (("windows",c),("linux",s)):
        starts=re.findall(r"WBD_GAME_FEC_PIPELINE_START depth=(\d+) lanes=(\d+) pressure=graded",log)
        stops=[tuple(map(int,row)) for row in re.findall(
            r"WBD_GAME_FEC_PIPELINE_STOP depth=(\d+) lanes=(\d+) peak_flights=(\d+) source_offered=(\d+) repair_copied=(\d+) pressure_turns=(\d+) pressure_reserved_sources=(\d+)",log)]
        if fixed:
            assert len(starts)==len(stops)==1 and list(map(int,starts[0]))==list(stops[0][:2]) and stops[0][1]==lanes, (role,starts,stops)
            assert stops[0][3]>0
            if role=="windows": assert stops[0][4]>0, "actual Win Game repair copies required"
            fec_rows[role]=dict(zip(("depth","lanes","peak_flights","source_offered","repair_copied","pressure_turns","pressure_reserved_sources"),stops[0]))
        else:
            assert not starts and not stops,(role,starts,stops)
    assert wire["version"]==6 and len(wire["lanes"])==lanes and wire["configured_outer"]==1460
    (turns,moved),=qos["actual_ready"]
    turns,moved=int(turns),int(moved)
    assert moved>=2*turns and bool(moved)==bool(turns)
    xdp=[tuple(map(int,row)) for row in re.findall(
        r"WBD_XDP_TX_STOP published=(\d+) completed_before_close=(\d+)[^\r\n]*?credit_limited=(\d+) completion_waits=(\d+)",c)]
    l4=[tuple(map(int,row)) for row in re.findall(r"WBD_M0_ARCH_L4_STOP published=(\d+) completed=(\d+) [^\r\n]*pending=(\d+)",s)]
    assert xdp and l4 and all(a==b for a,b,_,_ in xdp) and all(a==b and pending==0 for a,b,pending in l4)
    p,n,limited,waits=map(sum,zip(*xdp))
    lp,lc,pending=map(sum,zip(*l4))
    assert p and lp
    assert "WBD_M0_TCP_PROBE_COST" not in c+s and "WBD_M0_TCP_INFO " not in c+s
    work["owned_runtime"]={"preseal_reordered_turns":turns,"preseal_moved_sources":moved,
          "winxdp_tx_published":p,"winxdp_tx_completed":n,"winxdp_credit_limited":limited,
          "winxdp_completion_waits":waits,"windows_native_owner":"w1q","lanes":lanes,"game_fixed6":fixed,"actual_fec":fec_rows,"xdp_ring_count":len(xdp),"linux_l4_published":int(lp),"linux_l4_ring_count":len(l4),"linux_l4_pending":0,"stop":report["stop"]}
    # Actual Linux receive socket accounting is per FD incarnation; parse
    # all retired and final owned FDs, never synthesize dropped app packets.
    sockets=[dict(zip(("generation","lane","incarnation","reason","packets","drops"),
        (int(g),int(l),int(i),reason,int(p),int(d)))) for g,l,i,reason,p,d in re.findall(
        r"H3289_GAME_RAW_RX_PACKET_STATS generation=(\d+) role=server lane=(\d+) incarnation=(\d+) reason=(retire|stop) packets=(\d+) drops=(\d+)",s)]
    assert not re.search(r"H3289_GAME_RAW_RX_PACKET_STATS [^\r\n]*unavailable=",s)
    assert len(sockets)>=lanes and {r["lane"] for r in sockets if r["reason"]=="stop"}==set(range(1,lanes+1))
    assert all(r["drops"]<=r["packets"] for r in sockets)
    assert len({(r["generation"],r["lane"],r["incarnation"]) for r in sockets})==len(sockets)
    names=("generation","lane","enabled","slots","calls","observed","data","acks","rejected","truncated","skipped_acks","empty","peak","terminal_unprocessed","cpu_ns","wall_ns")
    batches=[dict(zip(names,map(int,row))) for row in re.findall(
        r"H3289_GAME_RX_BATCH_STOP generation=(\d+) role=server lane=(\d+) enabled=(\d+) slots=(\d+) calls=(\d+) observed=(\d+) data=(\d+) acks=(\d+) rejected=(\d+) truncated=(\d+) skipped_acks=(\d+) empty=(\d+) peak=(\d+) terminal_unprocessed=(\d+) cpu_ns=(\d+) wall_ns=(\d+)",s)]
    assert len(batches)==lanes and {r["lane"] for r in batches}==set(range(1,lanes+1))
    assert all(r["enabled"]==int(rx_batch) and r["slots"]==8*int(rx_batch) and r["cpu_ns"]>0 and r["wall_ns"]>0 for r in batches)
    if rx_batch=="1":
        assert all(r["calls"]>0 and r["observed"]>0 and r["data"]>0 and 1<=r["peak"]<=8 and r["terminal_unprocessed"]<=8 for r in batches)
        for r in batches:
            classified=r["data"]+r["acks"]+r["rejected"]+r["truncated"]+r["skipped_acks"]
            assert 0<=r["observed"]-classified<=r["terminal_unprocessed"]
    else:
        assert all(not any(r[k] for k in ("calls","observed","data","acks","rejected","truncated","skipped_acks","empty","peak","terminal_unprocessed")) for r in batches)
    work["linux_game_rx"]={"sockets":sockets,"batch":batches,
        "socket_packets":sum(r["packets"] for r in sockets),"socket_drops":sum(r["drops"] for r in sockets),
        "lane_cpu_ns":sum(r["cpu_ns"] for r in batches),"batch_data":sum(r["data"] for r in batches),"batch_observed":sum(r["observed"] for r in batches)}
    work["short_business"]=report["outer_app"]
    prefixes=("WBD_M0_WORK_","WBD_M0_ARCH_WIN","WBD_WINDOWS_NATIVE_SOURCE","WBD_WINDOWS_NATIVE_PACKET_SCHEDULER","WBD_XDP_TX_STOP","WBD_XDP_RX_STOP",
              "WBD_WINDOWS_NATIVE_DISCONNECTED_V1","WBD_CLIENT_QOS_APPLIED","WBD_M0_ARCH_L4_STOP",
              "WBD_M0_ARCH_WIN_OWNER","WBD_M0_ARCH_WIN_GAME_OWNER","WBD_CLIENT_QOS_READY_STOP","WBD_DUAL_RUST_TCP_OWNER_START","WBD_DUAL_RUST_TCP_OWNER_STOP","WBD_WINDOWS_GAME_NATIVE_DISCONNECTED","WBD_GAME_FEC_PIPELINE_START","WBD_GAME_FEC_PIPELINE_STOP","WBD_PLAN029_GAME_PADDING_COLD_EFFECTIVE","M0_PLAN027_GAME_NATIVE_STOP_JOIN","M0_GAME_M4_TX_REJECT_BREAKDOWN","M0_GAME_M4_RX_STAGE_BOUNDARY","M0_GAME_M4_HEALTH","V4_PUBLIC_GAME_FEC_COUNTERS","WBD_M0_GAME_TCP_INGRESS","H3289_GAME_RAW_RX_PACKET_STATS","H3289_GAME_RX_BATCH_STOP","H3288_SPARSE_ISOLATION","H3288_BULK_PRESSURE_STOP","WBD_LINUX_RAW_RX_RCVBUF","H3285_HEALTH_RX_STOP")
    (dest/"runtime.log").write_text("\n".join(redact(line) for log in (c,s)
         for line in log.splitlines() if line.startswith(prefixes))+"\n",encoding="utf-8")
    for f in UDP:
        work[f]["zero_receive_ranges_s"]=zero_ranges(work[f]["received_per_second_packets"])
    work["tcp"]["zero_receive_ranges_s"]=zero_ranges(work["tcp"]["received_per_second_bytes"])
    dump(dest/"arm.json",work)
    return work


def compare(arms, out):
    a,b=arms
    assert tuple(r["scheduler"] for r in arms)==POLICIES
    assert all(a[k]==b[k] for k in ("source","harness","run","seconds","direction","family","mode"))
    equal={f:comparable_offers(a[f]["accepted_packets"],b[f]["accepted_packets"]) for f in UDP}
    sustained={f:all(r[f]["sustained_offer_70pct"] for r in arms) for f in UDP}
    sink=all(r[f]["origin_socket_drops"]==0 for r in arms for f in UDP)
    spread=max(max(g["release_skew_ms"] for g in r["gates"].values())-
               min(g["release_skew_ms"] for g in r["gates"].values()) for r in arms)
    reordered=b["owned_runtime"]["preseal_reordered_turns"]>0
    qualified=all(equal.values()) and all(sustained.values()) and sink and spread<=100 and reordered
    with (out/"paired-per-second.csv").open("w",newline="",encoding="ascii") as f:
        writer=csv.writer(f)
        writer.writerow(("policy","second","tcp_received_bytes","large_udp_offered_packets","large_udp_received_packets",
                         "large_udp_received_bytes","small_udp_offered_packets","small_udp_received_packets","small_udp_received_bytes"))
        for r in arms:
            for i in range(SECONDS):
                sm,lg=r["small"],r["bulk"]
                x,y=lg["received_per_second_packets"][i],sm["received_per_second_packets"][i]
                writer.writerow((r["scheduler"],i,r["tcp"]["received_per_second_bytes"][i],
                                 lg["accepted_per_second_packets"][i],x,x*lg["payload_bytes"],
                                 sm["accepted_per_second_packets"][i],y,y*sm["payload_bytes"]))
    return {"status":"MEASURED_HELD_COMPETITION" if qualified else "MEASURED_PRESSURE_LIMITED",
            "scope":SCOPE,"checks":{"comparable_udp_accepted_totals_within_7pct":equal,
            "sustained_udp_middle_50s_min_70pct_target":sustained,"origin_receive_queue_drops_zero":sink,
            "pair_max_gate_spread_ms":spread,"strict_real_preseal_reorder":reordered},
            "qualification_note":"actual offers and scheduler reorder; no claim that descriptor service stayed saturated","arms":arms}


def compare_rx(arms,out):
    a,b=arms
    assert [r["rx_batch"] for r in arms]==[0,1]
    assert all(a[k]==b[k] for k in ("source","harness","run","seconds","direction","family","mode","scheduler","linux_binary_source"))
    equal={f:comparable_offers(a[f]["accepted_packets"],b[f]["accepted_packets"]) for f in UDP}
    sustained={f:all(r[f]["sustained_offer_70pct"] for r in arms) for f in UDP}
    sink=all(r[f]["origin_socket_drops"]==0 for r in arms for f in UDP)
    spread=max(max(g["release_skew_ms"] for g in r["gates"].values())-
               min(g["release_skew_ms"] for g in r["gates"].values()) for r in arms)
    return {"status":"MEASURED_HELD_COMPETITION" if all(equal.values()) and all(sustained.values()) and sink and spread<=100 else "MEASURED_PRESSURE_LIMITED",
            "comparable_udp_accepted_totals_within_7pct":equal,"sustained_udp_middle_50s_min_70pct_target":sustained,
            "origin_receive_queue_drops_zero":sink,"pair_max_gate_spread_ms":spread,
            "socket_drops":[r["linux_game_rx"]["socket_drops"] for r in arms],
            "lane_cpu_ns":[r["linux_game_rx"]["lane_cpu_ns"] for r in arms]}

def paired():
    fixture_guard(os.environ,paired=True)
    configure_rates(os.environ["WBD_WL_PUBLIC_MODE"])
    out=Path("result/wl-public")
    evidence=Path("result/outer-win-starvation")
    evidence.mkdir(parents=True,exist_ok=False)
    candidate=manifests(out)
    assert candidate["dll"]["source_sha"]==candidate["go"]["source_sha"]==PRODUCT
    assert candidate["dll"]["lab"] is False and candidate["dll"]["probe_features"] is False and set(candidate["dll"]["features"].split(","))=={"m0_v4_embedded_go","fec2_product_record","native_fec_acceleration","winxdp_native_trial"}
    for name,value in (("wbd_engine.dll",candidate["dll"]["dll"]),("wbd-client.exe",candidate["go"]["exe"]),
                       ("wbd-client-embedded.exe",candidate["go"]["exe"])):
        assert digest(out/name)==value
    linux=json.loads(Path("linux-product/manifest.json").read_text())
    assert linux["source_sha"]==PEER and linux["architecture"]=="x86_64" and linux["production_release"] and linux["test_probe_exports"] is False
    result={"status":"INCOMPLETE","source":PRODUCT,"harness":os.environ["GITHUB_SHA"],"run":os.environ["GITHUB_RUN_ID"],
            "order":RX_ARMS,"windows_manifests":candidate,"linux_manifest":linux,"returncodes":{}}
    try:
        with tempfile.TemporaryDirectory(prefix=".held-starvation-",dir=out.parent) as private:
            tmp=Path(private)
            seed=tmp/"prepared"
            shutil.copytree(out,seed)
            arms=[]
            completed=[]
            for i,rx_batch in enumerate(RX_ARMS):
                policy=POLICIES[0]
                arm="rx-batch-"+rx_batch
                dest=evidence/arm
                dest.mkdir()
                local=tmp/(arm+".log")
                with local.open("w",encoding="utf-8") as log:
                    rc=subprocess.run(["pwsh","-NoProfile","-File","tools/m0_outer_windows.ps1"],
                         env=dict(os.environ,WBD_PACKET_SCHEDULER=policy,WBD_H3289_GAME_RX_BATCH=rx_batch),stdout=log,stderr=subprocess.STDOUT).returncode
                result["returncodes"][arm]=rc
                archive(out,dest,local)
                if rc!=0:
                    print((dest/"fixture.log").read_text(encoding="utf-8"),flush=True)
                    raise RuntimeError(f"original arm {arm} failed ({rc}); do not reuse a failed ownership/cleanup")
                if i+1<len(RX_ARMS):
                    # Preserve actual complete owned leg before resetting the
                    # package/fixture for the same-runner second leg.
                    archived=tmp/"first-arm"
                    out.rename(archived)
                    completed.append((archived,dest,policy,rx_batch))
                    shutil.copytree(seed,out)
                else:
                    completed.append((out,dest,policy,rx_batch))
            # Data-analysis predicates cannot prevent the second genuine
            # business leg. Hard source/business/Stop/owned teardown checks
            # already succeeded inside each original PS subprocess.
            result["analysis_errors"]={}
            for actual_out,dest,policy,rx_batch in completed:
                try:
                    row=observed(actual_out,dest,policy,candidate,rx_batch)
                    arms.append(row)
                    print("H3289_GAME_RX_ARM "+json.dumps({"rx_batch":rx_batch,"policy":policy,"small_pps":row["small"]["accepted_pps"],
                         "large_pps":row["bulk"]["accepted_pps"],"tcp_mbps":row["tcp"]["business_mbps"],
                         "tcp_gap_s":row["tcp"]["max_silence_s"],"large_udp_gap_s":row["bulk"]["max_silence_s"],
                         "turns":row["owned_runtime"]["preseal_reordered_turns"],
                         "tcp_exact":row["tcp"]["exact_hash_and_eof"],
                         "voice":{f:row[f]["phases"]["pressure"] for f in VOICE},
                         "udp":{f:{k:row[f][k] for k in ("accepted_packets","received_total_packets","missing_packets","origin_socket_drops","received_window_mbps")} for f in UDP},
                         "linux_game_rx":row["linux_game_rx"],"owned_runtime":row["owned_runtime"],
                         "process_cpu":row.get("resources",{}).get("planes",{})}),flush=True)
                    for line in (dest/"runtime.log").read_text(encoding="utf-8").splitlines():
                        if line.startswith(("M0_GAME_M4_RX_STAGE_BOUNDARY","M0_GAME_M4_TX_REJECT_BREAKDOWN","V4_PUBLIC_GAME_FEC_COUNTERS","WBD_M0_GAME_TCP_INGRESS")):
                            print("H3289_GAME_RX_RAW arm="+rx_batch+" "+line,flush=True)
                except Exception as exc:
                    import traceback
                    loc=traceback.extract_tb(exc.__traceback__)[-1]
                    result["analysis_errors"]["rx-batch-"+rx_batch]={"type":type(exc).__name__,"line":loc.lineno,"function":loc.name}
                    print("H3289_GAME_RX_ANALYSIS_ERROR "+json.dumps(result["analysis_errors"]["rx-batch-"+rx_batch]),flush=True)
            result["arms"]=arms
            if result["analysis_errors"]:
                result["status"]="MEASURED_WITH_ANALYSIS_ERROR"
                raise RuntimeError("both actual legs retained; one or more analysis gates failed")
            result.update(status="MEASURED",arms=arms,pair=compare_rx(arms,evidence))
    except Exception as exc:
        result["error_class"]=type(exc).__name__
        raise
    finally:
        dump(evidence/"result.json",result)
        print("H3289_GAME_RX_PAIR "+json.dumps({k:result[k] for k in ("run","status","returncodes")}),flush=True)


if __name__ == "__main__":
    if sys.argv[1:]==["paired"]:
        paired()
    elif len(sys.argv)==10 and sys.argv[1]=="endpoint":
        endpoint(sys.argv[2:])
    else:
        raise SystemExit("hosted Windows starvation harness: paired | endpoint")
