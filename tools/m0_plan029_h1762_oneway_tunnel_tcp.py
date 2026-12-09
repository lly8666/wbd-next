#!/usr/bin/env python3
"""H1762: real non-CN Windows -> Linux TUN TCP, scoped separately from 028 inbound."""
import hashlib,json,pathlib,socket,sys,threading,time
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
role,local,remote=sys.argv[1:4]
# Only the explicit Game-padding signed native scene adds a TLS-record-shaped
# application prefix. This is real kernel TCP, not a claimed TLS handshake.
extra=sys.argv[4:]
normal_mixed=len(extra)==5 and ((extra[0] in ("normal-routed-origin","normal-routed-origin-ge-first") and
    extra[2:4]==["bulk-down","mixed-down"]) or (extra[0]=="normal-routed-origin-ge-first" and extra[2:4]==["bulk-up","mixed-up"]))
normal_mixed_ge_first=normal_mixed and extra[0]=="normal-routed-origin-ge-first"
mixed_gate=pathlib.Path(extra[4]) if (normal_mixed or (len(extra)==5 and extra[0]=="game2-native-origin" and
            extra[2:4] in (["bulk-down","mixed-down"],["bulk-up","mixed-up"]))) else None
game_tcp300=(len(extra)==4 and extra[0]=="game2-native-origin" and
             extra[2] in ("bulk-up","bulk-down") and extra[3]=="tcp300")
native_origin=game_tcp300 or (len(extra) in (2,3) and extra[0]=="game2-native-origin" and
               (len(extra)==2 or extra[2] in ("bulk-down","bulk-up"))) or mixed_gate is not None
bulk_dir=extra[2][5:] if native_origin and len(extra)>=3 else ""
mixed_udp_sender=role==("client" if bulk_dir=="up" else "server")
if bulk_dir:
    from m0_winxdp_pressure_tcp import active,exchange
if not native_origin and extra not in ([],["tls-startup"]):
    raise RuntimeError("invalid signed TCP scenario selector")
if role not in ("server","client") or local==remote:
    raise RuntimeError("invalid physical TUN TCP role")
if normal_mixed:
    origin,lease="192.0.2.2","10.66.0.2"
    if (local,remote)!=((origin,lease) if role=="server" else (lease,origin)):
        raise RuntimeError("invalid Normal routed origin/lease")
tcp_port=5402 if normal_mixed else 45902
marker=b"WBD-NORMAL-ROUTED-MIXED-TCP" if normal_mixed else b"WBD-PLAN029-H1762-WINDOWS-TUNNEL-TCP"
if native_origin:
    marker+=b"-"+extra[1].encode("ascii")
elif extra:
    marker=bytes([22,3,3,0,len(marker)])+marker
proof={"role":role,"local":local,"remote":remote,"tls_record_prefix":extra==["tls-startup"]}
def normal_tcp_buffers(tcp):
    if normal_mixed:
        # Identical application socket buffer requests as the original Normal batch.
        tcp.setsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF,67108864)
        tcp.setsockopt(socket.SOL_SOCKET,socket.SO_SNDBUF,16777216)

def udp_endpoint(stack):
    if mixed_gate is None:return None
    from m0_udp_up_capacity import PORT
    udp=stack.enter_context(socket.socket(socket.AF_INET,socket.SOCK_DGRAM))
    if mixed_udp_sender:udp.setsockopt(socket.SOL_SOCKET,socket.SO_SNDBUF,1024*1024)
    else:udp.setsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF,4*1024*1024)
    if role=="server":udp.bind((local,PORT))
    else:udp.bind((local,0));udp.connect((remote,PORT))
    udp.settimeout(8)
    return udp

def prepare_mixed_socket(udp):
    if udp is None:return
    locator=(b"WBD-NORMAL-ROUTED-MIXED-" if normal_mixed else b"WBD-GAME4-MIXED-")+extra[1].encode("ascii")
    ack=locator+b"-ACK"
    if role=="server":
        request,peer=udp.recvfrom(96)
        # Linux real tunnel origin can present the authenticated client through
        # its owned local TUN address; the round trip uses the observed tuple.
        allowed=(remote,) if normal_mixed else (local,remote)
        if request!=locator or peer[0] not in allowed:
            raise RuntimeError("mixed UDP locator mismatch")
        udp.connect(peer)
        if udp.send(ack)!=len(ack):raise RuntimeError("mixed UDP locator short reply")
    else:
        if udp.send(locator)!=len(locator) or udp.recv(96)!=ack:
            raise RuntimeError("mixed UDP locator / actual reply mismatch")
    proof["mixed_udp_socket"]={"local":udp.getsockname(),"peer":udp.getpeername(),
                                "locator":"PRE_SHAPE_SAME_SOCKET"}
    ready="WBD_NORMAL_MIXED_UDP_LOCATOR_READY" if normal_mixed_ge_first else "WBD_NORMAL_MIXED_SOCKETS_READY" if normal_mixed else "H1762_MIXED_SOCKET_READY"
    print(ready,flush=True)
    deadline=time.monotonic()+35
    while not mixed_gate.exists() or mixed_gate.read_text(encoding="ascii").strip()!="GE20_APPLIED":
        if time.monotonic()>=deadline:raise TimeoutError("mixed GE20 shape gate not released")
        time.sleep(.02)
    udp.settimeout(2 if mixed_udp_sender else .5)

def bulk_exchange(tcp,udp):
    if game_tcp300:
        print(f"WBD_GAME4_TCP300_WINDOW_START role={role} direction={bulk_dir} seconds=300 rate_mbps=0",flush=True)
        return exchange(tcp,300,0,*active(bulk_dir,role=="client"),role=="client",long_tcp=True)
    if udp is None:return exchange(tcp,30,0,*active(bulk_dir,role=="client"),role=="client")
    from m0_udp_up_capacity import SIZE,receive_bound,send_connected
    started=threading.Event()
    rate=25_000_000
    seconds=20
    def launch(start):
        proof["mixed_tcp_window_start_s"]=start
        started.set()
    def udp_worker():
        if not started.wait(5):raise RuntimeError("mixed TCP business window did not start")
        start=proof["mixed_tcp_window_start_s"]
        if mixed_udp_sender:
            time.sleep(max(0,start+5-time.monotonic()))
            return send_connected(udp,local,seconds=seconds,rate_bps=rate,second_bins=normal_mixed)
        # This name in the existing helper predates uplink; start is always
        # the receive process's own TCP monotonic clock, not a remote value.
        return receive_bound(udp,remote,windows_tcp_start=start,count_limit=rate*seconds//(SIZE*8))
    with ThreadPoolExecutor(max_workers=1) as workers:
        future=workers.submit(udp_worker)
        bulk=exchange(tcp,30,0,*active(bulk_dir,role=="client"),role=="client",on_window_start=launch)
        proof["mixed_udp"]=future.result(timeout=max(1,proof["mixed_tcp_window_start_s"]+44-time.monotonic()))
        return bulk

if role=="server":
    with socket.socket(socket.AF_INET,socket.SOCK_STREAM) as listener, ExitStack() as stack:
        udp=udp_endpoint(stack)
        listener.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)
        listener.bind((local,tcp_port));listener.listen(1);listener.settimeout(60 if game_tcp300 else 26)
        print("WBD_NORMAL_MIXED_ORIGIN_BOUND" if normal_mixed else "PLAN029_H1762_REAL_LINUX_TUN_TCP_READY",flush=True)
        if normal_mixed_ge_first:prepare_mixed_socket(udp)
        accepted,peer=listener.accept()
        if normal_mixed_ge_first:proof["tcp_accepted_unix"]=time.time()
        with accepted:
            accepted.settimeout(30 if game_tcp300 else 8)
            normal_tcp_buffers(accepted)
            expected_peer="192.0.2.1" if normal_mixed else "10.66.0.1" if native_origin else remote
            if peer[0]!=expected_peer:raise RuntimeError(f"foreign real TUN TCP source: accepted={peer!r} expected_ip={expected_peer!r}" if native_origin else "foreign real TUN TCP source")
            if not normal_mixed:prepare_mixed_socket(udp)
            payload=b""
            while len(payload)<len(marker):
                chunk=accepted.recv(4096)
                if not chunk:break
                payload+=chunk
            if payload!=marker or (not bulk_dir and accepted.recv(1)!=b""):
                raise RuntimeError("real Linux TUN TCP request/FIN mismatch")
            reply=marker+b"-reply"
            accepted.sendall(reply)
            if bulk_dir:
                if accepted.recv(1)!=b"G":raise RuntimeError("bulk start marker mismatch" if normal_mixed else "Game2 downlink start marker mismatch")
                if normal_mixed and not normal_mixed_ge_first:prepare_mixed_socket(udp)
                proof["bulk"]=bulk_exchange(accepted,udp)
            else:
                accepted.shutdown(socket.SHUT_WR)
            proof["received_bytes"]=len(payload)
            proof["client_ip"]=peer[0]
            if native_origin:
                proof.update(origin_case=extra[1],accepted_peer=peer,rx_eof=proof["bulk"]["rx_end"]=="eof" if bulk_dir else True,
                             rx_sha256=hashlib.sha256(payload).hexdigest(),tx_sha256=hashlib.sha256(reply).hexdigest())
else:
    first=None
    deadline=time.monotonic()+23
    while time.monotonic()<deadline:
        try:
            with socket.socket(socket.AF_INET,socket.SOCK_STREAM) as client, ExitStack() as stack:
                client.bind((local,0));client.settimeout(3)
                normal_tcp_buffers(client)
                if normal_mixed_ge_first:
                    udp=udp_endpoint(stack)
                    prepare_mixed_socket(udp)
                    # The original routed Normal dial budget, only for this shaped connect.
                    client.settimeout(35)
                    proof["tcp_connect_budget_s"]=35
                    proof["tcp_connect_attempt_unix"]=time.time()
                if game_tcp300:
                    client.settimeout(35)
                    proof["tcp_connect_attempt_unix"]=time.time()
                client.connect((remote,tcp_port))
                if normal_mixed_ge_first:client.settimeout(3)
                if client.getsockname()[0]!=local or client.getpeername()!=(remote,tcp_port):
                    raise RuntimeError("Windows real TUN TCP source/peer mismatch")
                if not normal_mixed_ge_first:udp=udp_endpoint(stack)
                if not normal_mixed:prepare_mixed_socket(udp)
                echo_start=time.perf_counter_ns() if bulk_dir and not normal_mixed else None
                client.sendall(marker)
                if not bulk_dir:client.shutdown(socket.SHUT_WR)
                reply=b""
                while len(reply)<len(marker)+6:
                    chunk=client.recv(4096)
                    if not chunk:break
                    reply+=chunk
                if reply!=marker+b"-reply" or (not bulk_dir and client.recv(1)!=b""):
                    raise RuntimeError("Windows TUN TCP echo/FIN mismatch")
                if bulk_dir:
                    if echo_start is not None:proof["marker_echo_rtt_ms"]=(time.perf_counter_ns()-echo_start)/1e6
                    client.sendall(b"G")
                    if normal_mixed and not normal_mixed_ge_first:prepare_mixed_socket(udp)
                    proof["bulk"]=bulk_exchange(client,udp)
                proof["echo_bytes"]=len(reply)
                proof["client_echo"]=True
                if native_origin:
                    proof.update(origin_case=extra[1],dial_local=client.getsockname(),dial_peer=client.getpeername(),rx_eof=proof["bulk"]["rx_end"]=="eof" if bulk_dir else True,
                                 tx_sha256=hashlib.sha256(marker).hexdigest(),rx_sha256=hashlib.sha256(reply).hexdigest())
            break
        except (OSError,TimeoutError) as exc:
            if bulk_dir:raise
            first=first or str(exc)
            time.sleep(.2)
    if not proof.get("client_echo"):
        raise RuntimeError("Windows->Linux nonCN TUN TCP delivery failed first="+str(first))
print(("WBD_NORMAL_MIXED_APP " if normal_mixed else "PLAN029_H1762_ONEWAY_TUN_TCP ")+json.dumps(proof,sort_keys=True),flush=True)
