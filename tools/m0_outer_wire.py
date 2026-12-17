"""Read the real router Ethernet frames. Never publish the private capture."""
from collections import defaultdict
from contextlib import contextmanager
from ipaddress import ip_address
import json
import os
import signal
import struct
import subprocess
import sys
import tempfile
import time

from m0_plan028_tls_wire_audit import audit_streams


def inner_mtu(mode, version, outer=1460):
    if mode.startswith("game"):
        overhead = 62 if mode.endswith("-fec") else 47
    else:
        overhead = 31 if mode == "normal" else 45
    return outer - (60 if version == 6 else 40) - overhead


def syn_mss(options):
    offset = 0
    while offset < len(options):
        kind = options[offset]
        if kind == 0:
            break
        if kind == 1:
            offset += 1
            continue
        length = options[offset+1]
        assert length >= 2 and offset+length <= len(options)
        if kind == 2:
            assert length == 4
            return int.from_bytes(options[offset+2:offset+4], "big")
        offset += length
    raise ValueError("SYN without MSS")


def audit(raw, client, server, lanes, outer):
    version = ip_address(server).version
    expected_mss = outer - (60 if version == 6 else 40)
    endian = {b"\xd4\xc3\xb2\xa1": "<", b"\xa1\xb2\xc3\xd4": ">"}[raw[:4]]
    assert struct.unpack_from(endian+"I", raw, 20)[0] == 1, "Ethernet required"
    headers, streams = defaultdict(set), defaultdict(list)
    directions = {"client": [], "server": []}
    complete_records = defaultdict(list)
    at = 24
    while at < len(raw):
        sec, sub, cap, length = struct.unpack_from(endian+"IIII", raw, at)
        at += 16
        assert cap == length and at+cap <= len(raw), "truncated pcap"
        eth = raw[at:at+cap]
        at += cap
        ip = eth[14:]
        if eth[12:14] == b"\x86\xdd":
            assert version == 6 and ip[0] >> 4 == 6 and ip[6] != 44, "unexpected IPv6 fragment or family"
            if ip[6] != 6:
                continue
            start, end = 40, 40 + int.from_bytes(ip[4:6], "big")
            src, dst = str(ip_address(ip[8:24])), str(ip_address(ip[24:40]))
        elif eth[12:14] == b"\x08\x00":
            assert version == 4 and ip[0] >> 4 == 4 and not (int.from_bytes(ip[6:8], "big") & 0x3fff)
            if ip[9] != 6:
                continue
            start, end = (ip[0] & 15)*4, int.from_bytes(ip[2:4], "big")
            src, dst = str(ip_address(ip[12:16])), str(ip_address(ip[16:20]))
        else:
            continue
        assert start+20 <= end <= len(ip)
        tcp = ip[start:end]
        sp, dp, seq = struct.unpack_from("!HHI", tcp)
        if 443 not in (sp, dp):
            continue
        assert end <= outer, (src, dst, end, outer)
        if dp == 443:
            assert (src, dst) == (client, server)
            side, port = "client", sp
        else:
            assert (src, dst) == (server, client)
            side, port = "server", dp
        hlen = (tcp[12] >> 4)*4
        assert 20 <= hlen <= len(tcp)
        directions[side].append(end)
        if tcp[13] & 2:
            assert bool(tcp[13] & 16) == (side == "server")
            headers[port, side].add(syn_mss(tcp[20:hlen]))
        if len(tcp) > hlen:
            payload = tcp[hlen:]
            streams[port].append((sec, sub, src, dst, sp, dp, seq, payload))
            if os.environ.get("WBD_OUTER_PADDING_MODE") and len(payload) >= 5:
                if payload[:3] == b"\x17\x03\x03" and int.from_bytes(payload[3:5], "big")+5 == len(payload):
                    complete_records[side].append(len(payload))
    assert len(streams) == lanes, ("TLS flow count", sorted(streams), lanes)
    result = {"version": version, "client": client, "server": server, "configured_outer": outer,
              "syn_and_synack_mss": expected_mss, "lanes": {}, "raw_capture_retained": False}
    for port, records in streams.items():
        assert headers[port, "client"] == headers[port, "server"] == {expected_mss}, dict(headers)
        result["lanes"][port] = audit_streams(records, server, version)
    for side, lengths in directions.items():
        assert lengths and max(lengths) > 1000, side
        result[side+"_wire"] = {"captured": len(lengths), "max_ip_bytes": max(lengths)}
        if os.environ.get("WBD_OUTER_PADDING_MODE"):
            # Encrypted records cannot identify a padding byte by themselves.
            # Retain only aggregate wire corroboration, not packet data.
            records = complete_records[side]
            assert records and max(records) <= expected_mss
            result[side+"_wire"].update(complete_records=len(records), record_bytes=sum(records),
                smallest_record=min(records), largest_record=max(records))
    return result


@contextmanager
def capture(out, prefix, device, client, server, lanes, outer=1460):
    """Observe both directions outside the endpoint's AF_XDP transmit path."""
    # No named capture on the artifact volume and no directory access
    # required after tcpdump drops privileges. Flush short smoke bursts
    # immediately rather than stopping with unconsumed AF_PACKET blocks.
    log = out / "outer-capture.log"
    with tempfile.TemporaryFile() as raw, log.open("w") as f:
        proc = subprocess.Popen([*prefix, "tcpdump", "-n", "-p", "-U", "--immediate-mode", "-i", device,
                                 "-B", "4096", "-s", "0", "-w", "-", f"host {client} and host {server}"],
                                 stdout=raw, stderr=f)
        try:
            for _ in range(100):
                if proc.poll() is not None:
                    raise RuntimeError(log.read_text()[-500:])
                if "listening on" in log.read_text():
                    break
                time.sleep(.05)
            else:
                raise TimeoutError("outer capture start")
            yield
        finally:
            earlier_failure = sys.exc_info()[0] is not None
            try:
                if proc.poll() is None:
                    proc.send_signal(signal.SIGINT)
                assert proc.wait(timeout=8) == 0, log.read_text()[-500:]
                raw.seek(0)
                summary = audit(raw.read(), client, server, lanes, outer)
                (out / "outer-wire.json").write_text(json.dumps(summary, indent=2)+"\n")
                print("OUTER_WIRE_TLS_PASS " + json.dumps(summary), flush=True)
            except Exception as exc:
                if not earlier_failure:
                    raise
                print("OUTER_CAPTURE_INCOMPLETE", repr(exc), flush=True)
            finally:
                if proc.poll() is None:
                    proc.kill()
                    proc.wait()
