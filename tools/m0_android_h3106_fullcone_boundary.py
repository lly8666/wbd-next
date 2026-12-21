"""Owned three-netns control: server-delivered UDP isn't automatically Android downlink NAT.

Nothing queries an external address. The second pass grants only one lab
source -> known fixture tuple, inside a temporary router namespace, and is
not a product Full Cone implementation.
"""
from contextlib import ExitStack
import json
import os
from pathlib import Path
import select
import subprocess as sp
import sys

PHONE="10.66.0.2"
FIRST="10.66.0.1"
SECOND="10.66.0.3"
CLIENT="192.168.49.2"
DOWN="192.168.49.1"
PORT=43104


def cmd(*a):
    return sp.check_output(a,text=True,timeout=10).strip()


def shell(ns,*a):
    return cmd("ip","netns","exec",ns,*a)


def reader(p):
    if not select.select([p.stdout],[],[],7)[0]:
        raise TimeoutError("owned UDP fixture child stopped responding")
    line=p.stdout.readline().strip()
    if not line:
        raise RuntimeError("owned UDP fixture child exited")
    return line


def poke(p):
    p.stdin.write("go\n")
    p.stdin.flush()


def proc(clean,ns,code):
    p=sp.Popen(["ip","netns","exec",ns,sys.executable,"-u","-c",code],
               text=True,stdin=sp.PIPE,stdout=sp.PIPE,stderr=None)
    def stop():
        if p.poll() is None:
            p.terminate()
            try:p.wait(2)
            except sp.TimeoutExpired:p.kill();p.wait(2)
        p.stdin.close();p.stdout.close()
    clean.callback(stop)
    return p


def main():
    assert os.environ.get("GITHUB_ACTIONS")=="true" and os.environ.get("RUNNER_ENVIRONMENT")=="github-hosted"
    assert os.geteuid()==0
    names=["wbd3106"+str(os.getpid())+v for v in "cps"]
    client,phone,server=names
    with ExitStack() as cleanup:
        for n in names:
            cmd("ip","netns","add",n)
            cleanup.callback(cmd,"ip","netns","delete",n)
            shell(n,"ip","link","set","lo","up")
        cmd("ip","link","add","lan0","netns",client,"type","veth","peer","name","down0","netns",phone)
        cmd("ip","link","add","up0","netns",phone,"type","veth","peer","name","tunmate","netns",server)
        for n,iface,address in ((client,"lan0",CLIENT+"/24"),(phone,"down0",DOWN+"/24"),
                               (phone,"up0",PHONE+"/24"),(server,"tunmate",FIRST+"/24")):
            shell(n,"ip","addr","add",address,"dev",iface)
            shell(n,"ip","link","set",iface,"up")
        shell(server,"ip","addr","add",SECOND+"/32","dev","tunmate")
        shell(client,"ip","route","add","default","via",DOWN)
        shell(phone,"sysctl","-qw","net.ipv4.ip_forward=1")
        def ipt(*args):
            return shell(phone,"iptables","-w","2",*args)
        ipt("-P","FORWARD","DROP")
        ipt("-A","FORWARD","-i","down0","-o","up0","-s",CLIENT,"-j","ACCEPT")
        ipt("-A","FORWARD","-i","up0","-o","down0","-m","conntrack","--ctstate","ESTABLISHED,RELATED","-j","ACCEPT")
        ipt("-t","nat","-A","POSTROUTING","-s",CLIENT,"-o","up0","-j","MASQUERADE")
        # An upstream source already crossed the server. Counting it at
        # INPUT proves it reached the phone but had no downstream destination.
        ipt("-A","INPUT","-i","up0","-s",SECOND,"-d",PHONE,"-p","udp","-j","ACCEPT")
        peers=proc(cleanup,server,f"""
import socket
a=socket.socket(socket.AF_INET,socket.SOCK_DGRAM)
b=socket.socket(socket.AF_INET,socket.SOCK_DGRAM)
b_positive=socket.socket(socket.AF_INET,socket.SOCK_DGRAM)
a.bind(('{FIRST}',{PORT})); b.bind(('{SECOND}',{PORT}))
b_positive.bind(('{SECOND}',{PORT+1}))
a.settimeout(6)
print('ready')
data,lease=a.recvfrom(256)
assert data==b'outbound'
print(lease[0],lease[1])
a.sendto(b'known-peer',lease)
b.sendto(b'new-peer',lease)
input()
b_positive.sendto(b'scoped-positive',lease)
""")
        assert reader(peers)=="ready"
        downstream=proc(cleanup,client,f"""
import socket,json
s=socket.socket(socket.AF_INET,socket.SOCK_DGRAM)
s.bind(('{CLIENT}',{PORT})); s.settimeout(1.2)
s.sendto(b'outbound',('{FIRST}',{PORT}))
result=[]
try:
    while len(result)<2: result.append(s.recvfrom(256)[0].decode())
except socket.timeout: pass
print(json.dumps(result))
s.settimeout(5)
data,src=s.recvfrom(256)
print(data.decode(),src[0])
""")
        lease,mapped=reader(peers).split()
        assert lease==PHONE and mapped.isdecimal()
        assert json.loads(reader(downstream))==["known-peer"]
        counters=ipt("-nvxL","INPUT","--line-numbers").splitlines()
        assert any(row.split()[:2]==["1","1"] and SECOND in row for row in counters),counters
        # Positive control: explicitly direct this one owned lab tuple to
        # the existing caller. Use a fresh source port, since conntrack
        # remembers the first negative-flow tuple's original NAT decision.
        ipt("-t","nat","-I","PREROUTING","-i","up0","-s",SECOND,"-d",PHONE,
            "-p","udp","--sport",str(PORT+1),"--dport",mapped,"-j","DNAT","--to-destination",f"{CLIENT}:{PORT}")
        ipt("-I","FORWARD","-i","up0","-o","down0","-s",SECOND,"-d",CLIENT,
            "-p","udp","--sport",str(PORT+1),"--dport",str(PORT),"-j","ACCEPT")
        poke(peers)
        assert reader(downstream)=="scoped-positive "+SECOND
        assert peers.wait(timeout=5)==0 and downstream.wait(timeout=5)==0
    result={"known_remote_reply":True,"new_peer_packet_reached_phone_but_not_child":True,
            "single_tuple_dnat_positive_control":True,"android_full_cone_product_enabled":False,
            "coverage":"OWNED_LINUX_IPV4_SECOND_NAT_BOUNDARY_NOT_ANDROID_HARDWARE"}
    Path("h3106-tether-fullcone-boundary.json").write_text(json.dumps(result,indent=2)+"\n")
    print("H3106_TETHER_FULLCONE_BOUNDARY_PASS",json.dumps(result))


if __name__=="__main__":
    main()
