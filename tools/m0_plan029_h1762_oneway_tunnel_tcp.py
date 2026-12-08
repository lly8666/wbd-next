#!/usr/bin/env python3
"""H1762: real non-CN Windows -> Linux TUN TCP, scoped separately from 028 inbound."""
import hashlib,json,socket,sys,time
role,local,remote=sys.argv[1:4]
# Only the explicit Game-padding signed native scene adds a TLS-record-shaped
# application prefix. This is real kernel TCP, not a claimed TLS handshake.
extra=sys.argv[4:]
native_origin=len(extra) in (2,3) and extra[0]=="game2-native-origin" and (len(extra)==2 or extra[2] in ("bulk-down","bulk-up"))
bulk_dir=extra[2][5:] if native_origin and len(extra)==3 else ""
if bulk_dir:
    from m0_winxdp_pressure_tcp import active,exchange
if not native_origin and extra not in ([],["tls-startup"]):
    raise RuntimeError("invalid signed TCP scenario selector")
if role not in ("server","client") or local==remote:
    raise RuntimeError("invalid physical TUN TCP role")
marker=b"WBD-PLAN029-H1762-WINDOWS-TUNNEL-TCP"
if native_origin:
    marker+=b"-"+extra[1].encode("ascii")
elif extra:
    marker=bytes([22,3,3,0,len(marker)])+marker
proof={"role":role,"local":local,"remote":remote,"tls_record_prefix":extra==["tls-startup"]}
if role=="server":
    with socket.socket(socket.AF_INET,socket.SOCK_STREAM) as listener:
        listener.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)
        listener.bind((local,45902));listener.listen(1);listener.settimeout(26)
        print("PLAN029_H1762_REAL_LINUX_TUN_TCP_READY",flush=True)
        accepted,peer=listener.accept()
        with accepted:
            accepted.settimeout(8)
            expected_peer="10.66.0.1" if native_origin else remote
            if peer[0]!=expected_peer:raise RuntimeError(f"foreign real TUN TCP source: accepted={peer!r} expected_ip={expected_peer!r}" if native_origin else "foreign real TUN TCP source")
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
                if accepted.recv(1)!=b"G":raise RuntimeError("Game2 downlink start marker mismatch")
                proof["bulk"]=exchange(accepted,30,0,*active(bulk_dir,False),False)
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
            with socket.socket(socket.AF_INET,socket.SOCK_STREAM) as client:
                client.bind((local,0));client.settimeout(3)
                client.connect((remote,45902))
                if client.getsockname()[0]!=local or client.getpeername()!=(remote,45902):
                    raise RuntimeError("Windows real TUN TCP source/peer mismatch")
                echo_start=time.perf_counter_ns() if bulk_dir else None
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
                    proof["marker_echo_rtt_ms"]=(time.perf_counter_ns()-echo_start)/1e6
                    client.sendall(b"G")
                    proof["bulk"]=exchange(client,30,0,*active(bulk_dir,True),True)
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
print("PLAN029_H1762_ONEWAY_TUN_TCP "+json.dumps(proof,sort_keys=True),flush=True)
