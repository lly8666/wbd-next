"""Verify REDIRECT ownership ends in an isolated IPv4 kernel namespace."""
import json
import os
from pathlib import Path
import re
import socket
import subprocess
import threading

OUT=Path("fec-dns-kernel-receipt.json")
MANAGED="198.18.53.53"
FOREIGN="198.18.53.54"


def run(*argv,ok=True):
    result=subprocess.run(argv,text=True,capture_output=True,timeout=12)
    if ok and result.returncode:
        raise RuntimeError(f"fixture kernel operation failed: {argv[0]} {result.stderr.strip()}")
    return result.stdout.strip()


def rule(action,addr,port):
    run("iptables","-w","3","-t","nat",action,"OUTPUT","-o","wbdlifetime0","-p","udp","-d",addr,
        "--dport","53","-j","REDIRECT","--to-ports",str(port))


class Relay:
    def __init__(self,data):
        self.sock=socket.socket(socket.AF_INET,socket.SOCK_DGRAM)
        self.sock.bind(("127.0.0.1",0))
        self.sock.settimeout(.10)
        self.port=self.sock.getsockname()[1]
        self.stop=threading.Event()
        def serve():
            while not self.stop.is_set():
                try:
                    value,peer=self.sock.recvfrom(128)
                except TimeoutError:
                    continue
                self.sock.sendto(data+value,peer)
        self.worker=threading.Thread(target=serve,daemon=True)
        self.worker.start()

    def close(self):
        self.stop.set()
        self.worker.join(1)
        assert not self.worker.is_alive()
        self.sock.close()


def socket_to(addr):
    sock=socket.socket(socket.AF_INET,socket.SOCK_DGRAM)
    sock.connect((addr,53))
    sock.settimeout(.5)
    return sock


def probe(sock,witness):
    try:
        sock.send(witness)
        return sock.recv(128).decode("ascii")
    except ConnectionRefusedError:
        return "REFUSED"
    except TimeoutError:
        return "TIMEOUT"


def tuple_args(sock,remote):
    local,port=sock.getsockname()
    return ("-f","ipv4","-p","udp","--orig-src",local,"--orig-dst",remote,
            "--sport",str(port),"--dport","53")


def main():
    r={"schema":"M0_OWNED_IPV4_DNS_NAT_LIFETIME_V1","status":"INCOMPLETE"}
    relay=[]
    try:
        assert os.geteuid()==0 and os.readlink("/proc/self/ns/net")!=os.readlink("/proc/1/ns/net")
        assert re.findall(r"(?m)^\d+: ([^:]+):",run("ip","-o","link","show"))==["lo"]
        run("ip","link","set","lo","up")
        run("ip","link","add","wbdlifetime0","type","dummy")
        run("ip","addr","add","198.18.53.1/24","dev","wbdlifetime0")
        run("ip","link","set","wbdlifetime0","up")
        relay.extend(Relay(data) for data in (b"old:",b"new:",b"unrelated:"))
        a,b,other=relay
        assert len({x.port for x in relay})==3
        rule("-A",MANAGED,a.port)
        rule("-A",FOREIGN,other.port)
        with socket_to(MANAGED) as held, socket_to(FOREIGN) as unrelated:
            assert probe(held,b"a")=="old:a" and probe(unrelated,b"b")=="unrelated:b"
            rule("-D",MANAGED,a.port)
            a.close()
            rule("-A",MANAGED,b.port)
            old_rows=run("conntrack","-L",*tuple_args(held,MANAGED))
            r["stale_literal_loopback_tuple"]=all(x in old_rows for x in ("src=127.0.0.1","sport="+str(a.port)+" "))
            r["retained_same_socket_before_cleanup"]=probe(held,b"c")
            with socket_to(MANAGED) as fresh:
                r["fresh_socket_before_cleanup"]=probe(fresh,b"d")
                r["different_nat_tuple_before_cleanup"]=probe(unrelated,b"e")
                assert r["stale_literal_loopback_tuple"] and r["retained_same_socket_before_cleanup"] in ("TIMEOUT","REFUSED","UNREACHABLE")
                assert r["fresh_socket_before_cleanup"]=="new:d" and r["different_nat_tuple_before_cleanup"]=="unrelated:e"
                # One exact fixture UDP tuple only; never flush or rewrite any table.
                run("conntrack","-D",*tuple_args(held,MANAGED))
                r["same_retained_socket_after_exact_cleanup"]=probe(held,b"f")
                r["preserved_new_listener_mapping"]=probe(fresh,b"g")
                r["preserved_unrelated_mapping"]=probe(unrelated,b"h")
            assert r["same_retained_socket_after_exact_cleanup"]=="new:f"
            assert r["preserved_new_listener_mapping"]=="new:g" and r["preserved_unrelated_mapping"]=="unrelated:h"
        r["status"]="PROVEN"
    finally:
        for x in relay:
            if not x.stop.is_set():x.close()
        OUT.write_text(json.dumps(r,indent=2)+"\n")
        print(json.dumps(r),flush=True)


if __name__=="__main__":
    main()
