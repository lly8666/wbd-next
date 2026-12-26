#!/usr/bin/env python3
"""Real WSL IPv4 origin -> authenticated WinXDP/Wintun UDP socket PMTU proof.
No raw packet injection; Linux IP fragmentation/ICMP error queue are native.
The existing Windows public fixture owns the real tunnel and both processes.
"""
import errno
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

WIN, LINUX, PORT = "10.66.0.2", "10.66.0.1", 45901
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
        sock.bind((WIN,PORT));sock.settimeout(8)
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


def sender(token,small,large):
    # Scoped actual kernel capture on the existing server TUN. No packet
    # injection; only small snaplen private test datagrams, no PCAP artifact.
    with tempfile.TemporaryDirectory(prefix="h3281-tun-capture-") as td:
        cap=Path(td)/"tuples.pcap";err=Path(td)/"tcpdump.log"
        with err.open("w") as ef:
            p=subprocess.Popen(["tcpdump","-i","wbdwl4","-nn","-s","80","-U","-w",str(cap),
                "ip and src host "+LINUX+" and dst host "+WIN+" and ip proto 17"],stdout=subprocess.DEVNULL,stderr=ef)
            try:
                until=time.monotonic()+5
                while time.monotonic()<until and p.poll() is None and "listening on" not in err.read_text(errors="replace"):
                    time.sleep(.05)
                assert p.poll() is None and "listening on" in err.read_text(errors="replace"),"actual TUN capture not ready"
                result=sender_io(token,small,large)
            finally:
                if p.poll() is None:
                    p.send_signal(signal.SIGINT)
                    try:p.wait(timeout=5)
                    except subprocess.TimeoutExpired:p.kill();p.wait()
        receipt=err.read_text(errors="replace")
        assert p.returncode==0 and re.search(r"(?m)^0 packets dropped by kernel",receipt),receipt
        lines=subprocess.check_output(["tcpdump","-nn","-tt","-v","-r",str(cap)],text=True,stderr=subprocess.DEVNULL).splitlines()
        groups={}
        for line in lines:
            m=re.search(r"id (\d+), offset (\d+), flags \[([^]]+)\], proto UDP \(17\), length (\d+)",line)
            if m:
                ident,offset,flags,total=m.groups()
                groups.setdefault(int(ident),[]).append((int(offset),flags,int(total)))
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
        print(json.dumps(result),flush=True)


def tail_json(path):
    for line in reversed(path.read_text(errors="replace").splitlines()):
        if line.startswith("{"):return json.loads(line)
    raise RuntimeError("no exact application receipt: "+path.name)


def qualify(root,out,server_cmd,unix,ready,w,s,small,large):
    assert os.name=="nt" and small<large and w.poll() is None and s.poll() is None
    tool=root/"tools"/"m0_h3281_win_pmtu.py"
    token=secrets.token_hex(20)
    winlog=out/"h3281-mtu-windows-app.log";linlog=out/"h3281-mtu-linux-origin-app.log"
    receiver_process=sender_process=None
    try:
        with winlog.open("w") as wf,linlog.open("w") as lf:
            receiver_process=subprocess.Popen([sys.executable,"-u",str(tool),"receiver",token,str(small),str(large)],stdout=wf,stderr=subprocess.STDOUT)
            ready(winlog,"H3281_WIN_MTU_RECEIVER_READY",receiver_process,10)
            sender_process=subprocess.Popen(server_cmd("python3","-u",unix(tool),"sender",token,str(small),str(large)),stdout=lf,stderr=subprocess.STDOUT)
            if sender_process.wait(timeout=40)!=0:raise RuntimeError("real Linux origin DF0/PTB failed: "+linlog.read_text(errors="replace")[-1800:])
            if receiver_process.wait(timeout=12)!=0:raise RuntimeError("real Windows UDP delivery failed: "+winlog.read_text(errors="replace")[-1800:])
        a,b=tail_json(linlog),tail_json(winlog)
        expected=[(tag,n,hashlib.sha256(payload(token,tag,n)).hexdigest()) for tag,n in cases(small,large)]
        assert [(x["tag"],x["bytes"],x["sha256"]) for x in a["rows"]]==expected
        assert [(x["tag"],x["received"],x["sha256"]) for x in b["rows"]]==expected
        assert all(x["ack_exact"] for x in a["rows"])
        assert b["actual_bound"]==[WIN,PORT] and a["ptb"]["mtu"]==small and a["ptb"]["origin"]==SO_EE_ORIGIN_ICMP
        assert a["capture_kernel_drops"]==0 and a["kernel_tun_df0_1472"]["reassembled_udp_ip_payload_bytes"]==1480
        result={"result":"PASS_REAL_NATIVE_DF0_OVERCAP_DF1_PTB","windows_inner":small,"server_inner":large,
                "linux":a,"windows":b,"df0_1472_exact":True,"df1_lowered_exact":True}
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
    {"receiver":receiver,"sender":sender}[role](token,int(small),int(large))
