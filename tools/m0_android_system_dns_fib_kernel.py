"""Kernel witness only: no route edits outside a disposable, no-uplink namespace."""
import ipaddress
import os
import socket
import struct
import subprocess
import sys
import threading

FAMILY=os.environ.get("DNS_FAMILY", "all")
PREFSRC=os.environ.get("DNS_PREFSRC", "lo")
BIND_LO=os.environ.get("DNS_BIND_LO", "1")=="1"
OLD=os.environ.get("DNS_OLD", "1")=="1"
KEEP_EXPLICIT=os.environ.get("DNS_EXPLICIT", "0")=="1"
REPLY_ROUTE=os.environ.get("DNS_REPLY_ROUTE", "0")=="1"
REPLY_TAG=0x08000000

OWNED_TABLE = "19847"
TAG = 0x10000000
ROUTE_FENCE = "wdtest0"
JOURNAL_PROTO = "186"
PEERS = {socket.AF_INET: "192.0.2.53", socket.AF_INET6: "2001:db8:79::53"}

def ip(*args, text=False, check=True):
    return subprocess.run(["ip",*args],check=check,
                          text=True,stdout=subprocess.PIPE,stderr=subprocess.PIPE)

def opt(family):
    return (socket.IPPROTO_IP, 19, 8, 8) if family==socket.AF_INET else (
        socket.IPPROTO_IPV6,75,49,50)

def listener(family, st):
    s = socket.socket(family, st)
    if family==socket.AF_INET6:s.setsockopt(socket.IPPROTO_IPV6,socket.IPV6_V6ONLY,1)
    level,transparent,rxinfo,_=opt(family)
    s.setsockopt(level,transparent,1)
    if BIND_LO:s.setsockopt(socket.SOL_SOCKET,socket.SO_BINDTODEVICE,b"lo\0")
    if REPLY_ROUTE:s.setsockopt(socket.SOL_SOCKET,socket.SO_MARK,REPLY_TAG)
    if st==socket.SOCK_DGRAM:s.setsockopt(level,rxinfo,1)
    s.bind(("0.0.0.0" if family==socket.AF_INET else "::",53))
    if st==socket.SOCK_STREAM:s.listen(5)
    s.settimeout(4)
    return s

def echo(family, udp, tcp, barrier, receipts):
    peer=PEERS[family]
    level,_,_,ctype=opt(family)
    expected=ipaddress.ip_address(peer).packed
    barrier.wait()
    data,cmsg,_,src=udp.recvmsg(1024,128)
    msg=next(d for lev,t,d in cmsg if lev==level and t==ctype)
    dst=msg[8:12] if family==socket.AF_INET else msg[:16]
    assert dst==expected and data==b"owned-old-udp", (msg,src)
    # Reply with the original DNS address, but solely over the lo-bound
    # socket to the app's local socket. No packet touches a real underlay.
    control=struct.pack("=I",0)+dst+b"\0"*4 if family==socket.AF_INET else dst+struct.pack("=I",0)
    assert udp.sendmsg([b"udp-ok"],[(level,ctype,control)],0,src)==6
    conn,_=tcp.accept()
    with conn:
        assert conn.getsockname()[0]==peer,(conn.getsockname(),peer)
        assert conn.recv(128)==b"owned-tcp"
        conn.sendall(b"tcp-ok")
    receipts[family]="UDP_AND_TCP_ORIGINAL_DEST_AND_REPLY_SOURCE"

def dispatch(family, s):
    print("dispatch",family, flush=True)
    # This client should behave like netd or an ordinary application; only
    # these known fixture IDs exist inside the no-uplink namespace.
    s.settimeout(2)
    assert s.send(b"owned-old-udp")==13
    assert s.recv(128)==b"udp-ok"
    with socket.socket(family,socket.SOCK_STREAM) as t:
        t.settimeout(2)
        fam="-4" if family==socket.AF_INET else "-6"
        print("routes", ip(fam,"route","get",PEERS[family],"ipproto","tcp","dport","53",check=False), "udp_src",s.getsockname(),flush=True)
        try: t.connect((PEERS[family],53))
        except OSError:
            if not KEEP_EXPLICIT:raise
            t.bind((s.getsockname()[0],0))
            print("retry TCP source explicit",t.getsockname(),flush=True)
            t.connect((PEERS[family],53))
        t.sendall(b"owned-tcp")
        assert t.recv(128)==b"tcp-ok"

def run():
    assert os.geteuid()==0
    assert os.readlink("/proc/self/ns/net")!=os.readlink("/proc/1/ns/net"),"namespace fence"
    ip("link","set","lo","up")
    ip("link","add",ROUTE_FENCE,"type","dummy")
    ip("link","set",ROUTE_FENCE,"up")
    ip("-4","addr","add","192.0.2.9/24","dev",ROUTE_FENCE)
    ip("-6","addr","add","2001:db8:79::9/64","dev",ROUTE_FENCE,"nodad")
    receipts={}
    for family,flag in [(socket.AF_INET,"-4"),(socket.AF_INET6,"-6")]:
        if FAMILY not in (flag,"all"):continue
        host=PEERS[family]
        before=ip(flag,"route","get",host,"ipproto","udp","dport","53").stdout
        assert f"dev {ROUTE_FENCE}" in before
        with socket.socket(family,socket.SOCK_DGRAM) as existing, \
             listener(family,socket.SOCK_DGRAM) as udp, listener(family,socket.SOCK_STREAM) as tcp:
            if OLD:existing.connect((host,53)) # use the same established UDP socket
            sources = {"lo":("127.0.0.1","::1"),"underlay":("192.0.2.9","2001:db8:79::9")}
            src = sources[PREFSRC][family==socket.AF_INET6] if PREFSRC in sources else None
            ip(flag,"route","add","local","default","dev","lo","proto",JOURNAL_PROTO,"table",OWNED_TABLE,*(() if src is None else ("src",src)))
            specs=[]
            if family==socket.AF_INET:
                specs.append(("8396","type","nop","protocol",JOURNAL_PROTO))
                specs.append(("8390","iif","lo","uidrange","0-0","fwmark",f"{TAG:#x}/{TAG:#x}",
                              "to",host+"/32","ipproto","udp","dport","53","goto","8396","protocol",JOURNAL_PROTO))
            if REPLY_ROUTE:specs.append(("8392","iif","lo","uidrange","0-0","fwmark",f"{REPLY_TAG:#x}/{REPLY_TAG:#x}","lookup",OWNED_TABLE,"protocol",JOURNAL_PROTO))
            for p,proto in [("8394","udp"),("8395","tcp")]:
                specs.append((p,"iif","lo","ipproto",proto,"dport","53",
                              "lookup",OWNED_TABLE,"protocol",JOURNAL_PROTO))
            for pref,*other in specs:ip(flag,"rule","add","pref",pref,*other)
            after=ip(flag,"route","get",host,"ipproto","udp","dport","53").stdout
            assert "local "+host in after and "dev lo" in after,after
            other=ip(flag,"route","get",host,"ipproto","tcp","dport","443").stdout
            assert f"dev {ROUTE_FENCE}" in other,other
            if family==socket.AF_INET:
                direct=ip(flag,"route","get",host,"mark",hex(TAG),"uid","0","ipproto","udp","dport","53").stdout
                assert f"dev {ROUTE_FENCE}" in direct,direct
                uid=ip(flag,"route","get",host,"mark",hex(TAG),"uid","10055","ipproto","udp","dport","53").stdout
                assert "local "+host in uid and "dev lo" in uid,uid
            if not OLD:existing.connect((host,53))
            b=threading.Barrier(2)
            worker=threading.Thread(target=echo,args=(family,udp,tcp,b,receipts))
            worker.start(); b.wait();dispatch(family,existing);worker.join(5)
            assert receipts.get(family)
            for pref,*other in reversed(specs):ip(flag,"rule","del","pref",pref,*other)
            ip(flag,"route","del","local","default","dev","lo","proto",JOURNAL_PROTO,"table",OWNED_TABLE)
            clean=ip(flag,"route","get",host,"ipproto","tcp","dport","53").stdout
            assert f"dev {ROUTE_FENCE}" in clean
    print("H3089_KERNEL_SYSTEM_DNS_V4_V6_LOOPBACK_ORIGINAL_PEER_NO_NAT_BYPASS_STOP_PASS",receipts)

if __name__=="__main__":run()
