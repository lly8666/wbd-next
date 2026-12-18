#!/usr/bin/env python3
"""H3048 owned SERVER namespace IPv6 application witness; no device setup."""
import argparse
import json
import re
import socket
from ipaddress import IPv6Address

from m0_android_root_fixture import CLIENT6, SERVER6

PORT = 38179
REPLY = b"WBD H3048 IPv6\n"
APP_RESULT = frozenset((
    "PASS", "NO_ROUTE", "CONNECT_TIMEOUT", "CONNECT_FAILED", "CONNECT_IO_ERROR",
    "OTHER_IPV6_PATH", "WIRE_MISMATCH", "HANDSHAKE_IO_ERROR",
    "PLATFORM_AAAA_UNAVAILABLE", "PLATFORM_AAAA_MISMATCH",
))


def readback(app, endpoint, *, dns_wire_aaaa, v4_authenticated):
    """No claim of IPv6 availability from DAD/NDP or a DNS AAAA alone."""
    typed = app.get("dns_audit_v6_app")
    aaaa = app.get("dns_audit_v6_platform_aaaa") == "true"
    seen = endpoint == "PASS"
    result = "UNVERIFIED"
    if dns_wire_aaaa and v4_authenticated:
        if aaaa and typed == "PASS" and seen:
            result = "DIRECT_WLAN_IPV6"
        elif endpoint == "NO_CONNECTION" and (typed in ("NO_ROUTE", "CONNECT_TIMEOUT", "CONNECT_FAILED",
                                    "CONNECT_IO_ERROR") and aaaa
                           or typed == "PLATFORM_AAAA_UNAVAILABLE" and not aaaa):
            result = "UNAVAILABLE"
    return {"status": result, "ipv4_authenticated_control": v4_authenticated,
            "aaaa_answer_on_wire": dns_wire_aaaa, "aaaa_exact_android_app": aaaa,
            "endpoint_exact_source_nonce_eof": seen,
            "app": typed if typed in APP_RESULT else "UNVERIFIED"}


def record(result):
    print(json.dumps({"ipv6_witness": result}), flush=True)


def serve(nonce, wait_seconds):
    if not re.fullmatch(r"[0-9a-f]{16}", nonce):
        raise ValueError("owned fixture nonce required")
    req = f"H3048 v6.{nonce}.m0.test\n".encode("ascii")
    with socket.socket(socket.AF_INET6, socket.SOCK_STREAM) as listener:
        listener.setsockopt(socket.IPPROTO_IPV6, socket.IPV6_V6ONLY, 1)
        listener.bind((SERVER6, PORT))
        listener.listen(1)
        listener.settimeout(wait_seconds)
        record("LISTENING")
        try:
            conn, peer = listener.accept()
        except TimeoutError:
            record("NO_CONNECTION")
            return
        with conn:
            conn.settimeout(6)
            try:
                with conn.makefile("rb") as incoming:
                    wire = incoming.read(len(req) + 1)
                if IPv6Address(peer[0]) != IPv6Address(CLIENT6) or wire != req:
                    record("SOURCE_OR_REQUEST_MISMATCH")
                    return
                conn.sendall(REPLY)
                conn.shutdown(socket.SHUT_WR)
                record("PASS")
            except OSError:
                record("HANDSHAKE_IO_ERROR")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--nonce", required=True)
    parser.add_argument("--wait-seconds", type=int, default=120, choices=range(5, 181))
    args = parser.parse_args()
    serve(args.nonce, args.wait_seconds)
