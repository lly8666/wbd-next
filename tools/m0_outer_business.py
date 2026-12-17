"""Small ordinary IPv4 socket exchange over the actual native tunnel.

The two applications have no product handles. The orchestrator compares
independently recorded bytes and hashes in both directions, after TCP EOF.
"""
import hashlib
import json
import secrets
import socket
import subprocess
import sys
import time
from pathlib import Path

UDP_PORT, TCP_PORT = 45911, 45912
REQUEST, REPLY = 65573, 131101


def receipt(data):
    return {"bytes": len(data), "sha256": hashlib.sha256(data).hexdigest()}


def first_ms(start):
    return round((time.monotonic() - start) * 1000, 3)


def tcp_exchange(conn, server, token):
    conn.settimeout(12)
    tx = hashlib.shake_256(token + (b"reply" if server else b"request")).digest(REPLY if server else REQUEST)
    rx = bytearray()
    started = time.monotonic()
    if not server:
        conn.sendall(tx)
        conn.shutdown(socket.SHUT_WR)
    while True:
        chunk = conn.recv(32768)
        if not chunk:
            break
        if not rx:
            first = first_ms(started)
        rx.extend(chunk)
        assert len(rx) <= (REQUEST if server else REPLY)
    assert len(rx) == (REQUEST if server else REPLY)
    if server:
        conn.sendall(tx)
        conn.shutdown(socket.SHUT_WR)
    return {"tx": receipt(tx), "rx": receipt(rx), "eof": True, "first_rx_ms": first}


def endpoint(role, local, remote, token_hex, size):
    server = role == "server"
    token = bytes.fromhex(token_hex)
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as udp, socket.socket() as tcp:
        udp.settimeout(12)
        tcp.settimeout(12)
        udp.bind((local, UDP_PORT))
        if server:
            tcp.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
            tcp.bind((local, TCP_PORT))
            tcp.listen(1)
            print("OUTER_APP_BOUND", flush=True)
        else:
            tcp.bind((local, 0))
        sent, received = bytearray(), bytearray()
        start = time.monotonic()
        for index, n in enumerate((47, 512, 987, int(size))):
            seed = token + bytes([index])
            request = hashlib.shake_256(seed + b"udp-up").digest(n)
            reply = hashlib.shake_256(seed + b"udp-down").digest(n)
            if server:
                data, peer = udp.recvfrom(2048)
                assert data == request and peer[0] == remote, peer
                assert udp.sendto(reply, peer) == len(reply)
                sent.extend(reply)
            else:
                assert udp.sendto(request, (remote, UDP_PORT)) == len(request)
                sent.extend(request)
                data, peer = udp.recvfrom(2048)
                assert data == reply and peer == (remote, UDP_PORT), peer
            if not index:
                first = first_ms(start)
            received.extend(data)
        result = {"role": role, "local": local, "udp": {"peer": peer, "datagrams": 4,
                  "tx": receipt(sent), "rx": receipt(received), "first_rx_ms": first}}
        if server:
            accepted, peer = tcp.accept()
            with accepted:
                # The Rust server terminates the outside leg locally.
                assert peer[0] == ("10.66.0.1" if local == "10.66.0.1" else remote), peer
                result["tcp"] = tcp_exchange(accepted, True, token)
        else:
            tcp.connect((remote, TCP_PORT))
            peer = tcp.getpeername()
            assert peer == (remote, TCP_PORT) and tcp.getsockname()[0] == local
            result["tcp"] = tcp_exchange(tcp, False, token)
        result["tcp"]["peer"] = peer
        print(json.dumps(result), flush=True)


def exchange(out, server_cmd, client_cmd, guest_path, client_ip, origin, origin_peer, inner):
    """Use a per-run nonce and a near-MTU UDP datagram, with no data retries."""
    token = secrets.token_hex(16)
    app = Path(__file__).resolve()
    extra = [token, str(inner - 28)]
    paths = {role: out / ("outer-" + role + "-app.log") for role in ("client", "server")}
    with paths["server"].open("w") as log:
        peer = subprocess.Popen(server_cmd("python3", "-u", guest_path(app), "server",
                                origin, origin_peer, *extra), stdout=log, stderr=subprocess.STDOUT)
        try:
            for _ in range(150):
                if "OUTER_APP_BOUND" in paths["server"].read_text():
                    break
                if peer.poll() is not None:
                    raise RuntimeError(paths["server"].read_text()[-500:])
                time.sleep(.05)
            else:
                raise TimeoutError("origin socket bind")
            with paths["client"].open("w") as cl:
                subprocess.run(client_cmd(sys.executable, "-u", str(app), "client",
                               client_ip, origin, *extra), stdout=cl, stderr=subprocess.STDOUT,
                               timeout=35, check=True)
            assert peer.wait(timeout=10) == 0
        finally:
            if peer.poll() is None:
                peer.terminate()
                peer.wait(timeout=5)
    result = {role: json.loads(p.read_text().splitlines()[-1]) for role, p in paths.items()}
    for proto in ("udp", "tcp"):
        c, s = (result[r][proto] for r in ("client", "server"))
        assert c["tx"] == s["rx"] and s["tx"] == c["rx"]
        if proto == "tcp":
            assert c["eof"] and s["eof"] and c["tx"]["bytes"] == REQUEST and s["tx"]["bytes"] == REPLY
        else:
            assert c["datagrams"] == s["datagrams"] == 4 and c["tx"]["bytes"] == s["tx"]["bytes"] == 47+512+987+inner-28
    print("OUTER_EXACT_APP " + json.dumps(result), flush=True)
    return result


if __name__ == "__main__":
    endpoint(*sys.argv[1:])
