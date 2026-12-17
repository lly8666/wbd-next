"""A single, local, AAAA-only test authority, never a system resolver."""
from contextlib import contextmanager
from ipaddress import ip_address
import json
from pathlib import Path
import socket
import struct
import subprocess
import sys
import time

NAME = "v6.outer.example.test"


def serve(local, client, endpoint):
    name = b"".join(bytes([len(x)]) + x.encode("ascii") for x in NAME.split(".")) + b"\0"
    qend = 12+len(name)
    address = ip_address(endpoint)
    assert address.version == 6
    with socket.socket(socket.AF_INET6 if ":" in local else socket.AF_INET, socket.SOCK_DGRAM) as udp:
        udp.bind((local, 53))
        udp.settimeout(90)
        print("OUTER_AUTHORITY_BOUND", flush=True)
        for _ in range(8):
            packet, peer = udp.recvfrom(4096)
            print("OUTER_AUTHORITY_RX", json.dumps({"source": peer[0], "bytes": len(packet),
                  "expected_peer": peer[0] == client, "expected_name": packet[12:qend].lower() == name}), flush=True)
            if peer[0] != client or packet[12:qend].lower() != name:
                continue
            qtype, qclass = struct.unpack_from("!HH", packet, qend)
            assert qtype in (1, 28) and qclass == 1 and packet[4:6] == b"\x00\x01"
            answer = (b"\xc0\x0c" + struct.pack("!HHIH", 28, 1, 30, 16) + address.packed) if qtype == 28 else b""
            header = packet[:2] + struct.pack("!5H", 0x8580, 1, int(bool(answer)), 0, 0)
            udp.sendto(header+packet[12:qend+4]+answer, peer)
            print(json.dumps({"resolver": local, "source": peer[0], "host": NAME,
                              "qtype": qtype, "answer": endpoint if answer else None}), flush=True)
            if answer:
                return
        raise RuntimeError("no AAAA question from the product")


@contextmanager
def authority(out, prefix, local, client, endpoint):
    path = out / "outer-dns.log"
    with path.open("w") as f:
        proc = subprocess.Popen([*prefix, sys.executable, "-u", str(Path(__file__).resolve()),
                                 local, client, endpoint], stdout=f, stderr=subprocess.STDOUT)
        try:
            for _ in range(100):
                if proc.poll() is not None:
                    raise RuntimeError(path.read_text()[-500:])
                if "OUTER_AUTHORITY_BOUND" in path.read_text():
                    break
                time.sleep(.05)
            else:
                raise TimeoutError("DNS authority bind")
            yield
            assert proc.wait(timeout=3) == 0
            row = json.loads(path.read_text().splitlines()[-1])
            assert row["qtype"] == 28 and row["answer"] == endpoint
        finally:
            if proc.poll() is None:
                proc.terminate()
                proc.wait(timeout=5)


if __name__ == "__main__":
    serve(*sys.argv[1:])
