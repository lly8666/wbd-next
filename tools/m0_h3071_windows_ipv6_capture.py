"""Owned IPv6 TCP/UDP echo only for the H3071 Windows/WSL fixture."""
import json
import os
from pathlib import Path
import selectors
import socket
import subprocess
import sys
import time

TARGET, PORT = "fd42:b0d:82::3", 47063

def listen(out):
    out = Path(out)
    poll = selectors.DefaultSelector()
    with socket.socket(socket.AF_INET6, socket.SOCK_STREAM) as tcp, socket.socket(socket.AF_INET6, socket.SOCK_DGRAM) as udp:
        tcp.bind((TARGET,PORT))
        tcp.listen(8)
        udp.bind((TARGET,PORT))
        poll.register(tcp,selectors.EVENT_READ)
        poll.register(udp,selectors.EVENT_READ)
        (out/"outer-ipv6-sink-ready").touch()
        with (out/"outer-ipv6-sink-peer.log").open("a",buffering=1) as log:
            while True:
                for ready,_ in poll.select():
                    if ready.fileobj is tcp:
                        child,addr=tcp.accept()
                        with child:
                            child.settimeout(1)
                            try: data=child.recv(64)
                            except TimeoutError: continue
                            if data:
                                log.write("tcp "+data.decode("ascii",errors="replace")+"\n")
                                child.sendall(data)
                    else:
                        data,addr=udp.recvfrom(64)
                        log.write("udp "+data.decode("ascii",errors="replace")+"\n")
                        udp.sendto(data,addr)

def run(out, phase):
    assert os.name=="nt" and os.environ.get("GITHUB_ACTIONS")=="true" and os.environ.get("WBD_H3071_IPV6_CAPTURE")=="1"
    assert phase in ("before","during","after")
    out=Path(out)
    ps=("$all=@(Get-NetRoute -AddressFamily IPv6 -PolicyStore ActiveStore | Where-Object "
        "{ $_.DestinationPrefix -in @('::/1','8000::/1') }); "
        "ConvertTo-Json -Compress -InputObject @($all|Select-Object DestinationPrefix,InterfaceIndex,NextHop,RouteMetric)")
    routes=json.loads(subprocess.check_output(["powershell.exe","-NoProfile","-Command",ps],text=True,timeout=10))
    payload=("h3071-"+phase).encode()
    verdict={}
    peer_log=out/"outer-ipv6-sink-peer.log"
    for typ,name in ((socket.SOCK_STREAM,"tcp"),(socket.SOCK_DGRAM,"udp")):
        with socket.socket(socket.AF_INET6,typ) as sock:
            sock.settimeout(1.5)
            try:
                sock.connect((TARGET,PORT))
                sock.sendall(payload)
                verdict[name]="ECHO" if sock.recv(64)==payload else "WRONG_PAYLOAD"
            except OSError as exc:
                verdict[name]=f"NO_ECHO_{getattr(exc,'winerror',None) or exc.errno or 'timeout'}"
    time.sleep(.10)
    lines=peer_log.read_text().splitlines()
    peer={name:lines.count(name+" "+payload.decode()) for name in ("tcp","udp")}
    report={"phase":phase,"routes":routes,"socket":verdict,"peer":peer}
    (out/f"outer-ipv6-sink-{phase}.json").write_text(json.dumps(report,indent=2)+"\n")
    if phase=="during":
        assert {r["DestinationPrefix"] for r in routes}=={"::/1","8000::/1"}
        assert len(routes)==2 and len({r["InterfaceIndex"] for r in routes})==1
        assert all(r["NextHop"]=="::" and r["RouteMetric"]==5 for r in routes)
        assert all(v.startswith("NO_ECHO_") for v in verdict.values()) and peer=={"tcp":0,"udp":0}, report
    else:
        assert routes==[] and verdict=={"tcp":"ECHO","udp":"ECHO"} and peer=={"tcp":1,"udp":1}, report

if __name__=="__main__":
    listen(sys.argv[1])
