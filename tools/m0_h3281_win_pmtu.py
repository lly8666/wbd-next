#!/usr/bin/env python3
"""Real WSL IPv4 origin -> authenticated WinXDP/Wintun UDP socket PMTU proof.
No raw packet injection; Linux IP fragmentation/ICMP error queue are native.
The existing Windows public fixture owns the real tunnel and both processes.
"""
import errno
from contextlib import ExitStack, contextmanager
import hashlib
import json
import os
from pathlib import Path
import secrets
import re
import signal
import tempfile
import socket
import struct
import subprocess
import sys
import time

WIN, LINUX, PORT = "10.66.0.2", "203.0.113.77", 45901
ORIGIN_GW, ORIGIN_NET = "203.0.113.78", "203.0.113.76/30"
IP_MTU_DISCOVER, IP_RECVERR, IP_MTU = 10,11,14
IP_PMTUDISC_DONT, IP_PMTUDISC_DO = 0,2
SO_EE_ORIGIN_ICMP = 2


def cases(small,large):
    assert 576<=small<large<=1500 and large-small>=16
    over=min(large-28,small-28+64)
    assert over>small-28
    return [("df0_exact",small-28),("df0_over",over),("df0_1472",1472),("df1_lower",small-28)]


def payload(token,tag,size):
    head=(token+":"+tag+":").encode()
    assert len(head)<size
    seed=hashlib.sha256(head).digest()
    return (head+seed*((size-len(head)+len(seed)-1)//len(seed)))[:size]


def ack(tag,body):
    return ("ACK:"+tag+":"+hashlib.sha256(body).hexdigest()).encode()


def receiver(token,small,large):
    assert os.name=="nt"
    plan=cases(small,large)
    rows=[]
    with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as sock:
        sock.bind((WIN,PORT));sock.settimeout(15)
        assert sock.getsockname()==(WIN,PORT)
        print("H3281_WIN_MTU_RECEIVER_READY",flush=True)
        for tag,size in plan:
            data,peer=sock.recvfrom(65535)
            assert peer[0]==LINUX,(tag,peer)
            expect=payload(token,tag,size)
            # An unexpected DF1 oversize delivery cannot be mistaken for the
            # subsequent lowered send, even with the same source address.
            assert data==expect,(tag,len(data),size,hashlib.sha256(data).hexdigest())
            sock.sendto(ack(tag,data),peer)
            rows.append({"tag":tag,"received":len(data),"sha256":hashlib.sha256(data).hexdigest()})
    print(json.dumps({"role":"receiver","rows":rows,"actual_bound":[WIN,PORT]}),flush=True)


def recv_ack(sock,tag,body):
    got,peer=sock.recvfrom(4096)
    assert peer==(WIN,PORT) and got==ack(tag,body),(tag,peer)
    return {"tag":tag,"bytes":len(body),"sha256":hashlib.sha256(body).hexdigest(),"ack_exact":True}


def await_icmp_ptb(sock,small):
    deadline=time.monotonic()+7
    last=None
    while time.monotonic()<deadline:
        try:
            _,anc,_,peer=sock.recvmsg(4096,512,socket.MSG_ERRQUEUE|socket.MSG_DONTWAIT)
        except BlockingIOError:
            time.sleep(.025);continue
        for level,kind,raw in anc:
            if level!=socket.IPPROTO_IP or kind!=IP_RECVERR or len(raw)<16:continue
            ee_errno,origin,typ,code,_,info,data=struct.unpack_from("=IBBBBII",raw)
            last={"errno":ee_errno,"origin":origin,"type":typ,"code":code,"mtu":info,"destination":list(peer),"data":data}
            assert (ee_errno,origin,typ,code,info)==(errno.EMSGSIZE,SO_EE_ORIGIN_ICMP,3,4,small),last
            assert peer and peer[0]==WIN,last
            last["kernel_connected_pmtu"]=sock.getsockopt(socket.IPPROTO_IP,IP_MTU)
            assert last["kernel_connected_pmtu"]==small,last
            return last
    raise RuntimeError("no authentic connected Linux ICMP3/code4 error-queue receipt "+repr(last))


def sender_io(token,small,large):
    assert sys.platform.startswith("linux")
    plan=cases(small,large);rows=[]
    with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as sock:
        sock.bind((LINUX,0));sock.settimeout(7)
        sock.setsockopt(socket.IPPROTO_IP,IP_MTU_DISCOVER,IP_PMTUDISC_DONT)
        assert sock.getsockopt(socket.IPPROTO_IP,IP_MTU_DISCOVER)==IP_PMTUDISC_DONT
        for tag,size in plan[:-1]:
            body=payload(token,tag,size)
            assert sock.sendto(body,(WIN,PORT))==size
            rows.append(recv_ack(sock,tag,body))
    with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as sock:
        sock.bind((LINUX,0));sock.settimeout(7)
        sock.setsockopt(socket.IPPROTO_IP,IP_MTU_DISCOVER,IP_PMTUDISC_DO)
        sock.setsockopt(socket.IPPROTO_IP,IP_RECVERR,1)
        sock.connect((WIN,PORT))
        assert sock.getsockopt(socket.IPPROTO_IP,IP_MTU_DISCOVER)==IP_PMTUDISC_DO
        over=min(large-28,small-28+64)
        before=sock.getsockopt(socket.IPPROTO_IP,IP_MTU)
        assert before>=over+28,("fresh Linux path already cached smaller PMTU",before,over)
        body=payload(token,"df1_over_must_not_deliver",over)
        assert sock.send(body)==over,"DF1 original kernel send not accepted"
        ptb=await_icmp_ptb(sock,small)
        tag,size=plan[-1];body=payload(token,tag,size)
        assert size+28==ptb["mtu"] and sock.send(body)==size
        rows.append(recv_ack(sock,tag,body))
    return {"role":"sender","rows":rows,"df0_pmtudisc":IP_PMTUDISC_DONT,
       "df1_pmtudisc":IP_PMTUDISC_DO,"df1_original_udp_payload":over,"pre_ptb_kernel_pmtu":before,
       "df1_oversize_accepted_by_linux_socket":True,"ptb":ptb}


def checked(*cmd,timeout=10):
    return subprocess.check_output([str(x) for x in cmd],text=True,stderr=subprocess.STDOUT,timeout=timeout)


@contextmanager
def owned_origin():
    """Independent real kernel origin behind scoped WSL server forwarding."""
    tag=secrets.token_hex(3)
    ns="h3281-origin-"+tag;dev="h32o"+tag
    assert not checked("ip","-4","route","show","exact",ORIGIN_NET).strip(),"foreign origin prefix"
    with ExitStack() as cleanup:
        checked("ip","netns","add",ns)
        cleanup.callback(checked,"ip","netns","del",ns)
        checked("ip","link","add",dev,"type","veth","peer","name","edge0","netns",ns)
        checked("ip","addr","add",ORIGIN_GW+"/30","dev",dev)
        checked("ip","link","set",dev,"up")
        prefix=["ip","netns","exec",ns]
        checked(*prefix,"ip","link","set","lo","up")
        checked(*prefix,"ip","addr","add",LINUX+"/30","dev","edge0")
        checked(*prefix,"ip","link","set","edge0","up")
        checked(*prefix,"ip","route","add",WIN+"/32","via",ORIGIN_GW,"dev","edge0")
        for interface in (dev,"wbdwl4"):
            key="net.ipv4.conf."+interface+".forwarding"
            old=checked("sysctl","-n",key).strip()
            assert old in ("0","1")
            if old!="1":
                checked("sysctl","-qw",key+"=1")
                cleanup.callback(checked,"sysctl","-qw",key+"="+old)
        rules=[
          ("-i",dev,"-o","wbdwl4","-s",LINUX+"/32","-d",WIN+"/32","-p","udp","--dport",str(PORT)),
          ("-i","wbdwl4","-o",dev,"-s",WIN+"/32","-d",LINUX+"/32","-p","udp","--sport",str(PORT)),
          ("-i","wbdwl4","-o",dev,"-d",LINUX+"/32","-p","icmp","--icmp-type","fragmentation-needed"),
        ]
        for rule in rules:
            # Only the generated origin and authenticated test lease, not
            # arbitrary WSL routing or public network firewall policy.
            checked("iptables","-I","FORWARD","1",*rule,"-j","ACCEPT")
            cleanup.callback(checked,"iptables","-D","FORWARD",*rule,"-j","ACCEPT")
        to=json.loads(checked(*prefix,"ip","-j","route","get",WIN))[0]
        back=json.loads(checked("ip","-j","route","get",LINUX))[0]
        tun=json.loads(checked("ip","-j","route","get",WIN))[0]
        assert to["gateway"]==ORIGIN_GW and to["dev"]=="edge0" and back["dev"]==dev and tun["dev"]=="wbdwl4",(to,back,tun)
        yield prefix,{"source":LINUX,"gateway":ORIGIN_GW,"origin_route":to,"server_return_route":back,"server_lease_route":tun}
    assert not checked("ip","-4","route","show","exact",ORIGIN_NET).strip(),"owned origin route remains"


def ipv4_fragments_from_pcap(path):
    """Parse actual offline packet headers, independent of tcpdump's formatting."""
    raw=path.read_bytes()
    assert len(raw)>=24,"empty/malformed native PCAP"
    endian={b"\xd4\xc3\xb2\xa1":"<",b"\xa1\xb2\xc3\xd4":">",b"\x4d\x3c\xb2\xa1":"<",b"\xa1\xb2\x3c\x4d":">"}.get(raw[:4])
    assert endian is not None,("unknown PCAP format",raw[:4].hex())
    linktype=struct.unpack_from(endian+"I",raw,20)[0]&0xffff
    cursor=24;groups={};count=0
    while cursor<len(raw):
        assert cursor+16<=len(raw),"truncated PCAP frame header"
        _,_,incl,original=struct.unpack_from(endian+"IIII",raw,cursor);cursor+=16
        assert incl<=original and cursor+incl<=len(raw),"truncated native capture"
        packet=raw[cursor:cursor+incl];cursor+=incl;count+=1
        if linktype in (101,228):
            at=0
        elif linktype==113:
            if len(packet)<16 or packet[14:16]!=b"\x08\x00":continue
            at=16
        elif linktype==276:
            if len(packet)<20 or packet[:2]!=b"\x08\x00":continue
            at=20
        elif linktype==1:
            if len(packet)<14 or packet[12:14]!=b"\x08\x00":continue
            at=14
        elif linktype in (0,108):
            if len(packet)<4 or int.from_bytes(packet[:4],"little" if linktype==0 else "big")!=2:continue
            at=4
        else:
            raise AssertionError(("unexpected native capture linktype",linktype))
        ip=packet[at:]
        if len(ip)<20 or ip[0]>>4!=4 or ip[9]!=17:continue
        if ip[12:16]!=socket.inet_aton(LINUX) or ip[16:20]!=socket.inet_aton(WIN):continue
        ihl=(ip[0]&15)*4
        assert ihl==20 and len(ip)>=ihl,"fixture kernel UDP has unexpected IPv4 options"
        total,ident,frag=struct.unpack_from("!HHH",ip,2)
        assert total>=ihl and original>=at+total,(total,original,at)
        groups.setdefault(ident,[]).append(((frag&0x1fff)*8,"+" if frag&0x2000 else "none",total))
    return groups,{"linktype":linktype,"captured_frames":count,"pcap_bytes":len(raw)}


def sender(token,small,large):
    # Scoped actual kernel capture on the existing server TUN. No packet
    # injection; only small snaplen private test datagrams, no PCAP artifact.
    with tempfile.TemporaryDirectory(prefix="h3281-tun-capture-") as td:
        cap=Path(td)/"tuples.pcap";err=Path(td)/"tcpdump.log"
        with err.open("w") as ef:
            p=subprocess.Popen(["tcpdump","--immediate-mode","-i","wbdwl4","-nn","-s","80","-U","-w",str(cap),
                "ip and src host "+LINUX+" and dst host "+WIN+" and ip proto 17"],stdout=subprocess.DEVNULL,stderr=ef)
            try:
                until=time.monotonic()+5
                while time.monotonic()<until and p.poll() is None and "listening on" not in err.read_text(errors="replace"):
                    time.sleep(.05)
                assert p.poll() is None and "listening on" in err.read_text(errors="replace"),"actual TUN capture not ready"
                with owned_origin() as (prefix,route):
                    out=checked(*prefix,sys.executable,"-u",str(Path(__file__).resolve()),"sender-inner",token,small,large,timeout=50)
                    result=json.loads(out.strip().splitlines()[-1])
                    result["native_origin_route"]=route
                result["native_origin_cleanup"]="PASS"
                # Preserve actual completed business independently of capture parsing.
                print(json.dumps({"native_business_before_capture":result}),flush=True)
                time.sleep(1.5)
            finally:
                if p.poll() is None:
                    p.send_signal(signal.SIGINT)
                    try:p.wait(timeout=5)
                    except subprocess.TimeoutExpired:p.kill();p.wait()
        receipt=err.read_text(errors="replace")
        assert p.returncode==0 and re.search(r"(?m)^0 packets dropped by kernel",receipt),receipt
        groups,capture_meta=ipv4_fragments_from_pcap(cap)
        print(json.dumps({"native_capture_meta":capture_meta,"kernel_receipt":receipt,"fragment_groups":groups}),flush=True)
        matching=[]
        for ident,rows in groups.items():
            rows=sorted(rows)
            if len(rows)<2 or rows[0][0]!=0:continue
            offset=0;ok=True
            for i,(at,flag,tot) in enumerate(rows):
                if at!=offset or not 20<tot<=large or ((i+1<len(rows))!=("+" in flag)):
                    ok=False;break
                offset+=tot-20
            # 1472 application bytes + UDP header. Kernel emitted native
            # whole original fragment set under actual larger server TUN.
            if ok and offset==1480:matching.append({"id":ident,"fragments":[list(x) for x in rows],"reassembled_udp_ip_payload_bytes":offset})
        assert len(matching)==1,("real server TUN exact 1472 fragment witness missing/ambiguous",groups)
        result["kernel_tun_df0_1472"]=matching[0]
        result["capture_kernel_drops"]=0
        result["capture_meta"]=capture_meta
        print(json.dumps(result),flush=True)


def tail_json(path):
    for line in reversed(path.read_text(errors="replace").splitlines()):
        if line.startswith("{"):return json.loads(line)
    raise RuntimeError("no exact application receipt: "+path.name)


def qualify(root,out,server_cmd,unix,ready,w,s,small,large):
    assert os.name=="nt" and small<large and w.poll() is None and s.poll() is None
    tool=root/"tools"/"m0_h3281_win_pmtu.py"
    route_cmd="$r=@(Find-NetRoute -RemoteIPAddress '203.0.113.77' | Where-Object {$_.DestinationPrefix}); $a=@(Get-NetIPAddress -AddressFamily IPv4 -InterfaceAlias 'WBDWLMAIN' | Where-Object {$_.IPAddress -eq '10.66.0.2'}); ConvertTo-Json -InputObject @{route=@($r | Select-Object InterfaceAlias,InterfaceIndex,DestinationPrefix); source=@($a | Select-Object IPAddress,InterfaceIndex)} -Depth 3 -Compress"
    route=json.loads(subprocess.check_output(["powershell.exe","-NoProfile","-NonInteractive","-Command",route_cmd],text=True,timeout=15))
    selected,=route["route"];source,=route["source"]
    assert selected["InterfaceAlias"]=="WBDWLMAIN" and selected["InterfaceIndex"]==source["InterfaceIndex"] and source["IPAddress"]==WIN,route
    token=secrets.token_hex(20)
    winlog=out/"h3281-mtu-windows-app.log";linlog=out/"h3281-mtu-linux-origin-app.log"
    receiver_process=sender_process=None
    try:
        with winlog.open("w") as wf,linlog.open("w") as lf:
            receiver_process=subprocess.Popen([sys.executable,"-u",str(tool),"receiver",token,str(small),str(large)],stdout=wf,stderr=subprocess.STDOUT)
            ready(winlog,"H3281_WIN_MTU_RECEIVER_READY",receiver_process,10)
            sender_process=subprocess.Popen(server_cmd("python3","-u",unix(tool),"sender",token,str(small),str(large)),stdout=lf,stderr=subprocess.STDOUT)
            if sender_process.wait(timeout=65)!=0:raise RuntimeError("real Linux origin DF0/PTB failed: "+linlog.read_text(errors="replace")[-1800:])
            if receiver_process.wait(timeout=12)!=0:raise RuntimeError("real Windows UDP delivery failed: "+winlog.read_text(errors="replace")[-1800:])
        a,b=tail_json(linlog),tail_json(winlog)
        expected=[(tag,n,hashlib.sha256(payload(token,tag,n)).hexdigest()) for tag,n in cases(small,large)]
        assert [(x["tag"],x["bytes"],x["sha256"]) for x in a["rows"]]==expected
        assert [(x["tag"],x["received"],x["sha256"]) for x in b["rows"]]==expected
        assert all(x["ack_exact"] for x in a["rows"])
        assert b["actual_bound"]==[WIN,PORT] and a["ptb"]["mtu"]==small and a["ptb"]["origin"]==SO_EE_ORIGIN_ICMP
        assert a["capture_kernel_drops"]==0 and a["kernel_tun_df0_1472"]["reassembled_udp_ip_payload_bytes"]==1480
        assert a["native_origin_cleanup"]=="PASS" and a["native_origin_route"]["source"]==LINUX
        result={"result":"PASS_REAL_NATIVE_DF0_OVERCAP_DF1_PTB","windows_inner":small,"server_inner":large,
                "linux":a,"windows":b,"windows_origin_route":route,"df0_1472_exact":True,"df1_lowered_exact":True}
        (out/"h3281-mtu-receipt.json").write_text(json.dumps(result,indent=2))
        print("H3281_WIN_MTU_APP_PASS "+json.dumps(result),flush=True)
        assert w.poll() is None and s.poll() is None
        return result
    finally:
        for p in (sender_process,receiver_process):
            if p is not None and p.poll() is None:
                p.kill();p.wait(timeout=5)


if __name__=="__main__":
    role,token,small,large=sys.argv[1:]
    if role=="sender-inner":
        print(json.dumps(sender_io(token,int(small),int(large))),flush=True)
    else:
        {"receiver":receiver,"sender":sender}[role](token,int(small),int(large))
