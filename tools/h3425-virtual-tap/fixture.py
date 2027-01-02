#!/usr/bin/env python3
"""H3425 TAP fixture; run only inside a new isolated Linux net namespace."""
import fcntl
import json
import os
import pathlib
import selectors
import socket
import struct
import subprocess
import sys
import time

IFACE="h3425tap"
TUNSETIFF=0x400454ca
IFF_TAP=0x0002
IFF_NO_PI=0x1000

def run(*a):
    return subprocess.check_output(a,text=True)
def csum(data):
    data=data+(b"\0" if len(data)%2 else b"")
    total=sum(struct.unpack("!"+"H"*(len(data)//2),data))
    while total>>16: total=(total&65535)+(total>>16)
    return (~total)&65535
def frame(src,dst,payload):
    udp=struct.pack("!HHHH",34324,34325,8+len(payload),0)+payload
    head=struct.pack("!BBHHHBBH4s4s",0x45,0,20+len(udp),0,0,64,17,0,
                     socket.inet_aton("192.0.2.1"),socket.inet_aton("192.0.2.2"))
    head=head[:10]+struct.pack("!H",csum(head))+head[12:]
    return dst+src+b"\x08\x00"+head+udp

def evidence():
    assert os.geteuid()==0
    # Refuse to use the host namespace. The intended unshare --net fixture
    # starts with only lo and no IPv4 routes.
    ifaces=[x["ifname"] for x in json.loads(run("ip","-j","link","show"))]
    assert ifaces==["lo"], ifaces
    assert json.loads(run("ip","-j","route","show"))==[]
    fd=os.open("/dev/net/tun",os.O_RDWR|os.O_CLOEXEC)
    packet=None
    actor=None
    try:
        result=fcntl.ioctl(fd,TUNSETIFF,struct.pack("16sH22x",IFACE.encode(),IFF_TAP|IFF_NO_PI))
        assert result[:16].split(b"\0",1)[0]==IFACE.encode()
        subprocess.run(["ip","link","set","dev",IFACE,"mtu","2000","up"],check=True)
        link=json.loads(run("ip","-j","link","show","dev",IFACE))[0]
        mac=bytes.fromhex(link["address"].replace(":",""))
        guest=b"\x02\x34\x25\x00\x00\x02"
        # Root test peer only, bound to the unique owned test TAP inside the
        # isolated namespace. No route, external interface or Internet peer.
        packet=socket.socket(socket.AF_PACKET,socket.SOCK_RAW,socket.htons(3))
        packet.bind((IFACE,0))
        packet.settimeout(.5)
        env=os.environ.copy()
        env["H3425_FD"]=str(fd)
        actor=subprocess.Popen(
            ["setpriv","--reuid=65534","--regid=65534","--clear-groups","--bounding-set=-all",
             "--inh-caps=-all","--ambient-caps=-all","--no-new-privs",
             str(pathlib.Path(sys.argv[1]).resolve()),"--exact","h3425_owned_tap_actor","--ignored","--nocapture"],
            pass_fds=(fd,),env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,
            bufsize=0)
        os.close(fd);fd=-1
        sel=selectors.DefaultSelector();sel.register(actor.stdout,selectors.EVENT_READ)
        stdout=b""
        deadline=time.monotonic()+10
        while b"ACTOR_READY" not in stdout:
            assert time.monotonic()<deadline,stdout.decode(errors="replace")
            for key,_ in sel.select(.25):
                data=os.read(key.fileobj.fileno(),4096)
                if not data: raise RuntimeError(stdout.decode(errors="replace"))
                stdout+=data
        # Actual oversized legal kernel Ethernet/IP frame (>1500 consumer
        # budget, below the test device's 2000 MTU).
        data=frame(mac,guest,b"X"*1600)
        assert packet.send(data)==len(data)
        for i in range(3):
            data=frame(mac,guest,f"H3425-IN-{i}".encode())
            assert packet.send(data)==len(data)
        seen=[]
        deadline=time.monotonic()+10
        while len(seen)<3 and time.monotonic()<deadline:
            try: data=packet.recv(4096)
            except TimeoutError: continue
            if len(data)<42 or data[12:14]!=b"\x08\x00": continue
            if data[:6]!=mac or data[6:12]!=guest or data[26:30]!=socket.inet_aton("192.0.2.2"):
                continue
            total=struct.unpack("!H",data[16:18])[0]
            body=data[42:14+total]
            if body.startswith(b"H3425-OUT-"):
                seen.append(body.decode())
        tail,_=actor.communicate(timeout=10);stdout+=tail
        print(stdout.decode(errors="replace"),end="")
        assert actor.returncode==0,actor.returncode
        assert seen==[f"H3425-OUT-{i}" for i in range(3)],seen
        assert b"OVERSIZE_NOT_DELIVERED" in stdout and b"ACTOR_STOP_CLOSED" in stdout
        packet.close();packet=None
        deadline=time.monotonic()+3
        while time.monotonic()<deadline:
            ifaces=[x["ifname"] for x in json.loads(run("ip","-j","link","show"))]
            if ifaces==["lo"]: break
            time.sleep(.1)
        assert ifaces==["lo"],ifaces
        assert json.loads(run("ip","-j","route","show"))==[]
        print(json.dumps({"verdict":"H3425_REAL_TAP_PASS","fixture_uid":0,"actor_uid":65534,
                          "actor_cap_eff":0,"actual_frames_sent":4,"replies_received":seen,
                          "oversized_frame_not_delivered":True,"tap_removed":True,"isolated_netns":True}))
    finally:
        if actor is not None and actor.poll() is None:
            actor.kill();actor.wait()
        if packet is not None:packet.close()
        if fd>=0:os.close(fd)

if __name__=="__main__":
    evidence()
