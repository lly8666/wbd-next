#!/usr/bin/env python3
"""Observe ordinary TCP on two private IPv6 links; never change the wire bytes."""
import array
import concurrent.futures
import ctypes
import fcntl
import json
import mmap
import os
import select
import socket
import struct
import subprocess
import threading

IP6 = 0x86DD
SOL_PACKET, AUX, VERSION, RX_RING, TPACKET_V2 = 263, 8, 10, 5, 1
FRAME, BLOCK, PAGES = 2048, 4096, 16
HOST, NOT_READY, VERIFIED = 0, 1 << 3, 1 << 7
REQUEST, REPLY = b"lab request", b"lab reply"
LEFT, RIGHT = "fd15:3123::1", "fd15:3123::2"


def ip(*args):
    return subprocess.check_output(["ip", *args], text=True)


def listener(addr):
    srv = socket.socket(socket.AF_INET6, socket.SOCK_STREAM)
    srv.settimeout(8)
    srv.bind((addr, 0))
    srv.listen(1)
    return srv


def serve(srv):
    with srv:
        peer, _ = srv.accept()
        with peer:
            peer.settimeout(5)
            assert peer.makefile("rb").read(len(REQUEST)) == REQUEST
            peer.sendall(REPLY)


def checksum_ok(src, dst, tcp):
    # Validate the original observed bytes. Do not write a checksum field.
    b = src + dst + struct.pack("!I3xB", len(tcp), 6) + tcp
    b += b"\0" * (len(b) % 2)
    s = sum(struct.unpack(f"!{len(b)//2}H", b))
    while s > 0xffff:
        s = (s & 0xffff) + (s >> 16)
    return s == 0xffff


def segment(ip6):
    if len(ip6) < 60 or ip6[0] >> 4 != 6 or ip6[6] != 6:
        return
    n, = struct.unpack_from("!H", ip6, 4)
    if n >= 20 and len(ip6) >= 40 + n:
        return ip6[8:24], ip6[24:40], ip6[40:40+n]


def packet_sock(iface, kind):
    s = socket.socket(socket.AF_PACKET, kind, socket.htons(IP6))
    s.bind((iface, IP6))
    s.setblocking(False)
    return s


def packet_messages(s, ethernet):
    while True:
        try:
            b, anc, flags, address = s.recvmsg(65535, 128)
        except BlockingIOError:
            return
        if address[2] != HOST:
            continue
        assert not flags & (socket.MSG_TRUNC | socket.MSG_CTRUNC)
        if ethernet:
            assert b[12:14] == b"\x86\xdd"
            b = b[14:]
        data = segment(b)
        if data:
            (aux,) = [raw for level, kind, raw in anc if (level, kind) == (SOL_PACKET, AUX)]
            yield data, struct.unpack_from("=I", aux)[0]


def ring_messages(mem):
    for start in range(0, len(mem), FRAME):
        status, wire, size, mac, net = struct.unpack_from("=IIIHH", mem, start)
        if not status & 1:
            continue
        # Aligned TPACKET_V2 fixed header followed by sockaddr_ll.
        if mem[start + 32 + 10] == HOST:
            assert wire == size and mac == net and net + size <= FRAME
            data = segment(mem[start + net:start + net + size])
            if data:
                yield data, status


def raw6_messages(raw6):
    while True:
        try:
            tcp, anc, flags, address = raw6.recvmsg(65535, 128)
        except BlockingIOError:
            return
        assert not flags & (socket.MSG_TRUNC | socket.MSG_CTRUNC)
        (info,) = [b for level, kind, b in anc
                   if (level, kind) == (socket.IPPROTO_IPV6, socket.IPV6_PKTINFO)]
        yield (socket.inet_pton(socket.AF_INET6, address[0]), info[:16], tcp), None


def match(iterator, src, dst, sport, dport):
    result = {}
    for (seen_src, seen_dst, tcp), aux in iterator:
        if (seen_src, seen_dst) != (src, dst) or len(tcp) < 20:
            continue
        if struct.unpack_from("!HH", tcp) != (sport, dport):
            continue
        hlen = (tcp[12] >> 4) * 4
        assert 20 <= hlen <= len(tcp)
        if tcp[13] & 0x12 == 0x12:
            name = "synack"
        elif len(tcp) > hlen:
            assert tcp[hlen:] == REPLY
            name = "server_data"
        else:
            continue
        assert name not in result, (name, "multiple observations")
        result[name] = (tcp, aux)
    assert result.keys() == {"synack", "server_data"}, result.keys()
    return result


def exercise(label, iface, left, right, port):
    with packet_sock(iface, socket.SOCK_RAW) as l2, packet_sock(iface, socket.SOCK_DGRAM) as l3, \
         socket.socket(socket.AF_PACKET, socket.SOCK_DGRAM, socket.htons(IP6)) as ring, \
         socket.socket(socket.AF_INET6, socket.SOCK_RAW, socket.IPPROTO_TCP) as raw6, \
         socket.socket(socket.AF_INET6, socket.SOCK_STREAM) as cli:
        for peer in (l2, l3):
            peer.setsockopt(SOL_PACKET, AUX, 1)
        ring.setsockopt(SOL_PACKET, VERSION, TPACKET_V2)
        ring.setsockopt(SOL_PACKET, RX_RING, struct.pack("=IIII", BLOCK, PAGES, FRAME, BLOCK*PAGES//FRAME))
        ring.bind((iface, IP6))
        raw6.bind((left, 0))
        raw6.setsockopt(socket.IPPROTO_IPV6, socket.IPV6_RECVPKTINFO, 1)
        raw6.setblocking(False)
        with mmap.mmap(ring.fileno(), BLOCK*PAGES, mmap.MAP_SHARED,
                       mmap.PROT_READ | mmap.PROT_WRITE) as mem:
            cli.settimeout(5)
            cli.bind((left, 0))
            cli.connect((right, port))
            cli.sendall(REQUEST)
            assert cli.makefile("rb").read(len(REPLY)) == REPLY
            src, dst = (socket.inet_pton(socket.AF_INET6, x) for x in (right, left))
            cols = (src, dst, port, cli.getsockname()[1])
            observed = {
                "packet_raw": match(packet_messages(l2, True), *cols),
                "packet_datagram": match(packet_messages(l3, False), *cols),
                "packet_ring": match(ring_messages(mem), *cols),
                "ipv6_raw_tcp": match(raw6_messages(raw6), *cols),
            }
            baseline = observed["packet_datagram"]
            report = {}
            for view, records in observed.items():
                report[view] = {}
                for kind, (tcp, aux) in records.items():
                    assert tcp[:12] == baseline[kind][0][:12], "TCP identity mismatch"
                    report[view][kind] = {
                        "same_bytes": tcp == baseline[kind][0],
                        "byte_checksum_valid": checksum_ok(src, dst, tcp),
                        "metadata": (None if aux is None else "not_ready" if aux & NOT_READY
                                     else "validated" if aux & VERIFIED else "no_flag"),
                    }
            info = {"link": label, "kernel": os.uname().release, "system_tcp_roundtrip": True, "receive": report}
            print(json.dumps(info, sort_keys=True), flush=True)
            return info


def tap(addr, iface):
    fd = os.open("/dev/net/tun", os.O_RDWR | os.O_NONBLOCK)
    # The temporary lab uses ordinary Ethernet frames, like a wire.
    tunsetiff, tap_no_pi = 0x400454ca, 0x0002 | 0x1000
    fcntl.ioctl(fd, tunsetiff, struct.pack("=16sH22x", iface.encode(), tap_no_pi))
    ip("-6", "addr", "add", addr + "/64", "dev", iface, "nodad")
    ip("link", "set", iface, "up")
    return fd


def relay(a, b, stop):
    while not stop.is_set():
        for fd in select.select([a, b], [], [], .1)[0]:
            original = os.read(fd, 65535)
            assert os.write(b if fd == a else a, original) == len(original)


def wire_test():
    control, child = socket.socketpair()
    pid = os.fork()
    if pid == 0:
        control.close()
        try:
            libc = ctypes.CDLL(None, use_errno=True)
            if libc.unshare(0x40000000):
                raise OSError(ctypes.get_errno(), "unshare child netns")
            other = tap(RIGHT, "labright")
            srv = listener(RIGHT)
            child.sendmsg([struct.pack("!H", srv.getsockname()[1])],
                          [(socket.SOL_SOCKET, socket.SCM_RIGHTS, array.array("i", [other]))])
            child.close()
            serve(srv)
            os.close(other)
        except BaseException:
            import traceback
            traceback.print_exc()
            os._exit(1)
        os._exit(0)
    child.close()
    control.settimeout(7)
    pair_fd, stop, info = None, threading.Event(), None
    left_fd = tap(LEFT, "lableft")
    try:
        pair_fd = array.array("i")
        payload, anc, _, _ = control.recvmsg(2, socket.CMSG_SPACE(pair_fd.itemsize))
        for level, kind, data in anc:
            if (level, kind) == (socket.SOL_SOCKET, socket.SCM_RIGHTS):
                pair_fd.frombytes(data)
        (right_fd,) = pair_fd
        port, = struct.unpack("!H", payload)
        with concurrent.futures.ThreadPoolExecutor(max_workers=1) as pool:
            f = pool.submit(relay, left_fd, right_fd, stop)
            try:
                info = exercise("private_ethernet", "lableft", LEFT, RIGHT, port)
            finally:
                stop.set()
                f.result(timeout=2)
    finally:
        control.close()
        os.close(left_fd)
        for fd in pair_fd or ():
            os.close(fd)
        _, status = os.waitpid(pid, 0)
        assert os.waitstatus_to_exitcode(status) == 0
    return info


def main():
    assert [x["ifname"] for x in json.loads(ip("-j", "link", "show"))] == ["lo"], "not a fresh network namespace"
    ip("link", "set", "lo", "up")
    with concurrent.futures.ThreadPoolExecutor(max_workers=1) as pool:
        s = listener("::1")
        port = s.getsockname()[1]
        f = pool.submit(serve, s)
        exercise("private_loopback", "lo", "::1", "::1", port)
        f.result(timeout=8)
    full = wire_test()
    assert all(rec["byte_checksum_valid"] for view in full["receive"].values() for rec in view.values()), \
        "expected complete ordinary Ethernet positive control"


if __name__ == "__main__":
    main()
