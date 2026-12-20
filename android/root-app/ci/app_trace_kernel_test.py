"""Run only inside a disposable Linux CI network namespace, against local TUN I/O."""
import fcntl
import inspect
import os
import select
import socket
import struct
import subprocess
import sys
import time
from pathlib import Path

TUN = "wbdv40"
LOCAL = "10.66.0.130"
ORIGIN = "192.0.2.4"
EXCLUDED = "192.0.2.5"

def client(ip, port, good):
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as s:
        s.settimeout(2)
        s.connect((ip, port))
        print("READY", flush=True)
        assert sys.stdin.read(1) == "s"
        data = b"D" * 1200
        s.send(data)
        try:
            assert s.recv(2048) == data and good
        except TimeoutError:
            assert not good
        time.sleep(.5)

def checksum(header):
    total = sum(struct.unpack(f"!{len(header)//2}H", header))
    while total >> 16:
        total = (total & 0xffff) + (total >> 16)
    return total ^ 0xffff

def reply(tun, data):
    ihl = (data[0] & 15) * 4
    req = data[ihl:]
    local, remote, udp_len, _ = struct.unpack("!HHHH", req[:8])
    msg = struct.pack("!HHHH", remote, local, udp_len, 0) + req[8:]
    ip = struct.pack("!BBHHHBBH4s4s", 0x45, 0, 20 + len(msg), 42, 0, 64,
                     socket.IPPROTO_UDP, 0, data[16:20], data[12:16])
    ip = ip[:10] + struct.pack("!H", checksum(ip)) + ip[12:]
    assert os.write(tun, ip + msg) == len(ip) + len(msg)

def main(observer):
    assert os.geteuid() == 0
    assert Path("/proc/self/ns/net").readlink() != Path("/proc/1/ns/net").readlink()
    tun = os.open("/dev/net/tun", os.O_RDWR | os.O_NONBLOCK | os.O_CLOEXEC)
    fcntl.ioctl(tun, 0x400454ca, struct.pack("16sH", TUN.encode(), 0x0001 | 0x1000))
    subprocess.run(["ip","link","set",TUN,"up"], check=True)
    subprocess.run(["ip","addr","add",LOCAL+"/24","dev",TUN], check=True)
    subprocess.run(["ip","route","add","192.0.2.0/24","dev",TUN,"src",LOCAL], check=True)
    witness = []
    trace = None
    try:
        for uid, ip, port, good in [
            (10042, ORIGIN, 443, True), (10042, ORIGIN, 444, False), (10043, EXCLUDED, 443, True)
        ]:
            def drop(u=uid):
                os.setgroups([]); os.setgid(u); os.setuid(u)
            code="import socket,sys,time\n"+inspect.getsource(client)+"\nclient(sys.argv[1],int(sys.argv[2]),bool(int(sys.argv[3])))"
            child = subprocess.Popen([sys.executable,"-c",code,ip,str(port),str(int(good))],stdin=subprocess.PIPE,
                                       stdout=subprocess.PIPE,text=True,preexec_fn=drop)
            witness.append(child)
            assert child.stdout.readline().strip() == "READY"
        boot = time.clock_gettime_ns(time.CLOCK_BOOTTIME)//1_000_000
        trace = subprocess.Popen([observer, str(boot), "10042"],stdin=subprocess.PIPE,
                                 stdout=subprocess.PIPE,text=True)
        head = [trace.stdout.readline(), trace.stdout.readline()]
        assert "HELPER_READY" in head[0] and "status=attached" in head[1],head
        time.sleep(.4)
        for child in witness:
            child.stdin.write("s"); child.stdin.flush()
        arrived = {}
        deadline = time.monotonic() + 4
        while len(arrived)<3 and time.monotonic()<deadline:
            if not select.select([tun],[],[],.3)[0]:
                continue
            got = os.read(tun, 2048)
            if got[0]>>4!=4 or got[9]!=17:
                continue
            ihl=(got[0]&15)*4
            peer=socket.inet_ntoa(got[16:20])
            _,port=struct.unpack("!HH",got[ihl:ihl+4])
            if peer in (ORIGIN,EXCLUDED):
                arrived[(peer,port)] = got
        assert sorted(arrived) == [(ORIGIN,443),(ORIGIN,444),(EXCLUDED,443)],sorted(arrived)
        time.sleep(.9)
        reply(tun,arrived[(ORIGIN,443)])
        reply(tun,arrived[(EXCLUDED,443)])
        for child in witness:
            assert child.wait(timeout=4)==0
        trace.stdin.close()
        text = "".join(head)+trace.stdout.read()
        assert trace.wait(timeout=4)==0 and "HELPER_END" in text,text
        assert EXCLUDED not in text and "\t10043\t" not in text,text
        fs = [line.split("\t") for line in text.splitlines() if "\tFLOW\t" in line]
        healthy=[f for f in fs if f[9:11]==[ORIGIN,"443"] and int(f[21])==1200]
        silent=[f for f in fs if f[9:11]==[ORIGIN,"444"] and int(f[20])==1200]
        assert healthy and silent,(fs,text)
        assert int(healthy[-1][14])-int(healthy[-1][11])>=700,healthy[-1]
        assert any(int(f[20])==1200 and f[6]=="exact_tuple" for f in healthy),healthy
        assert all(int(f[14])==0 and int(f[21])==0 for f in silent),silent
        assert "proc_missing_mask=0" in text and "packet_socket=1" in text,text
        assert all("interval_drops=0" in line for line in text.splitlines() if "\tCAPTURE\t" in line),text
        print("H3088_REAL_TUN_SELECTED_UID_DELAY_NO_REPLY_EXCLUDED_UID_PASS")
        Path("h3088-kernel-observer.tsv").write_text(text)
    finally:
        if trace is not None and trace.poll() is None: trace.kill()
        for child in witness:
            if child.poll() is None: child.kill()
        os.close(tun)

if __name__ == "__main__":
    if sys.argv[1]=="--client":client(sys.argv[2],int(sys.argv[3]),bool(int(sys.argv[4])))
    else:main(sys.argv[1])

