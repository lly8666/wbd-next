"""H3107 kernel Full Cone control; only three isolated host namespaces."""
from contextlib import ExitStack
from pathlib import Path
import json
import os
import select
import subprocess as sp
import sys

from m0_android_h3106_fullcone_boundary import cmd,shell

FIRST,PHONE,OTHER,CLIENT,DOWN="10.66.0.1","10.66.0.2","10.66.0.3","192.168.49.2","192.168.49.1"
PORT=43107

def spawn(stack,ns,argv):
    p=sp.Popen(["ip","netns","exec",ns,*argv],bufsize=0,
               stdin=sp.PIPE,stdout=sp.PIPE,stderr=None)
    def cleanup():
        if p.poll() is None:
            p.terminate()
            try:p.wait(2)
            except sp.TimeoutExpired:p.kill();p.wait(2)
        p.stdin.close();p.stdout.close()
    stack.callback(cleanup)
    return p

def get(p,timeout=8):
    if not select.select([p.stdout],[],[],timeout)[0]: raise TimeoutError("owned fixture timeout")
    s=p.stdout.readline()
    if not s: raise RuntimeError("owned fixture exited: "+str(p.poll()))
    return s.strip().decode()

def give(p,s):
    p.stdin.write((s+"\n").encode())

def main():
    assert os.environ.get("GITHUB_ACTIONS")=="true" and os.environ.get("RUNNER_ENVIRONMENT")=="github-hosted"
    assert os.geteuid()==0
    client,phone,server=["h3107"+str(os.getpid())+v for v in "cps"]
    with ExitStack() as clean:
        for ns in (client,phone,server):
            cmd("ip","netns","add",ns)
            clean.callback(cmd,"ip","netns","del",ns)
            shell(ns,"ip","link","set","lo","up")
        cmd("ip","link","add","lan0","netns",client,"type","veth","peer","name","down0","netns",phone)
        cmd("ip","link","add","up0","netns",phone,"type","veth","peer","name","tunmate","netns",server)
        for n,iface,address in ((client,"lan0",CLIENT+"/24"),(phone,"down0",DOWN+"/24"),
                               (phone,"up0",PHONE+"/24"),(server,"tunmate",FIRST+"/24")):
            shell(n,"ip","addr","add",address,"dev",iface)
            shell(n,"ip","link","set",iface,"up")
        shell(server,"ip","addr","add",OTHER+"/32","dev","tunmate")
        shell(client,"ip","route","add","default","via",DOWN)
        shell(phone,"sysctl","-qw","net.ipv4.ip_forward=1")
        def ipt(*args): return shell(phone,os.environ.get("WBD_H3107_IPTABLES","iptables"),"-w","2",*args)
        ipt("-P","FORWARD","DROP")
        ipt("-A","FORWARD","-i","down0","-o","up0","-s",CLIENT,"-j","ACCEPT")
        ipt("-A","FORWARD","-i","up0","-o","down0","-m","conntrack","--ctstate","ESTABLISHED,RELATED","-j","ACCEPT")
        ipt("-t","nat","-A","POSTROUTING","-s",CLIENT,"-o","up0","-j","SNAT","--to-source",PHONE)
        before=ipt("-S")
        helper=spawn(clean,phone,["env","GITHUB_ACTIONS=true","WBD_H3107_CONE_FIXTURE=1","WBD_H3107_IPTABLES="+os.environ.get("WBD_H3107_IPTABLES","iptables"),sys.argv[1],
                     "-test.run","^TestH3107TetherConeOwnerWire$","-test.v","-test.timeout=40s"])
        assert get(helper).startswith("=== RUN")
        s=get(helper)
        if s!="WBD_H3107_CONE_ACTIVE":raise AssertionError(s)
        peers=spawn(clean,server,[sys.executable,"-u","-c",f"""
import socket,sys
a=socket.socket(socket.AF_INET,socket.SOCK_DGRAM);a.bind(('{FIRST}',{PORT}))
b=socket.socket(socket.AF_INET,socket.SOCK_DGRAM);b.bind(('{OTHER}',{PORT}))
d=socket.socket(socket.AF_INET,socket.SOCK_DGRAM);d.bind(('{FIRST}',53))
a.settimeout(7);b.settimeout(7);d.settimeout(7)
for c in sys.stdin:
 c=c.strip()
 if c in ('A','B','D'):
  s=a if c=='A' else b if c=='B' else d
  data,addr=s.recvfrom(128)
  print(data.decode(),addr[0],addr[1])
  s.sendto(c.encode(),addr)
 elif c.startswith('push '):
  _,target,port=c.split()
  b.sendto(b'other-peer',(target,int(port)))
  print('pushed')
"""])
        guest=spawn(clean,client,[sys.executable,"-u","-c",f"""
import socket,sys
s=socket.socket(socket.AF_INET,socket.SOCK_DGRAM);s.bind(('{CLIENT}',{PORT}))
d=socket.socket(socket.AF_INET,socket.SOCK_DGRAM);d.bind(('{CLIENT}',{PORT+1}))
for c in sys.stdin:
 c=c.strip()
 if c=='A' or c=='B': s.sendto(c.encode(),('{FIRST}' if c=='A' else '{OTHER}',{PORT}))
 elif c=='D': d.sendto(b'D',('{FIRST}',53))
 elif c.startswith('read'):
  r=d if c.endswith('D') else s
  r.settimeout(1.4)
  try:
   data,src=r.recvfrom(128)
   print(data.decode(),src[0])
  except socket.timeout: print('none')
"""])
        def ask_peer(name):
            give(guest,name);give(peers,name)
            data,addr,port=get(peers).split()
            give(guest,"read"+(" D" if name=="D" else ""))
            assert get(guest)==name+" "+(OTHER if name=="B" else FIRST)
            assert data==name and addr==PHONE and port.isdecimal()
            return port
        def inject(port,want,dns=False):
            give(peers,"push "+PHONE+" "+str(port))
            assert get(peers)=="pushed"
            give(guest,"read"+(" D" if dns else ""))
            assert get(guest)==want
        inject(43333,"none")  # no outbound mapping yet
        dns=ask_peer("D")
        inject(dns,"none",dns=True)
        ext=ask_peer("A")
        inject(ext,"other-peer "+OTHER)  # B had never been contacted
        assert ask_peer("B")==ext
        give(helper,"off")
        assert get(helper)=="WBD_H3107_CONE_OFF"
        assert ipt("-S")==before and "wbd_afc_" not in shell(phone,"nft","list","tables")
        inject(ext,"none")
        ordinary=ask_peer("A")  # same client socket works again using stock NAT
        inject(ordinary,"none")
        give(helper,"on")
        assert get(helper)=="WBD_H3107_CONE_ACTIVE"
        give(helper,"stop")
        assert get(helper)=="WBD_H3107_CONE_STOP"
        assert helper.wait(4)==0 and ipt("-S")==before and "wbd_afc_" not in shell(phone,"nft","list","tables")
    result=dict(default_before_mapping_blocked=True,never_contacted_remote_delivered=True,mapping_port_stable=True,
                off_and_stop_clean=True,dns53_never_mapped=True,same_socket_returns_to_ordinary_nat=True,backend=os.environ.get("WBD_H3107_IPTABLES","iptables"),scope="owned Linux kernel; same product owners")
    Path("h3107-tether-cone-kernel.json").write_text(json.dumps(result,indent=2)+"\n")
    print("H3107_TETHER_CONE_KERNEL_PASS",json.dumps(result))

if __name__=="__main__":main()
