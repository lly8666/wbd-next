#!/usr/bin/env python3
"""Real two-OS numbered UDP and independent relay/NIC capture.
Windows capture proves positive NIC appearances, not absence if ETW loses events."""
import collections as c,json,os,pathlib,select,shlex,socket,struct,subprocess,sys,time
import m0_h2968_reconcile as h
SIZE=1000;RATE=5_000_000;SECONDS=20;TARGET=SECONDS*RATE//(SIZE*8)
WSL=["wsl.exe","-d","Ubuntu","-u","root","--"]
def msg(role,n):
    return b"H2968UDP"+role.encode()+n.to_bytes(8,"big")+bytes([(n*17+ord(role))%251])*(SIZE-17)
def peer(role,local,remote,gate):
    gate=pathlib.Path(gate);other="S" if role=="C" else "C"
    with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as s:
        s.setsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF,4*1024*1024)
        s.setsockopt(socket.SOL_SOCKET,socket.SO_SNDBUF,1024*1024)
        s.bind((local,45901));s.connect((remote,45901));s.setblocking(False)
        print("H2975_APP_READY",flush=True)
        until=time.monotonic()+30
        while not gate.exists():
            if time.monotonic()>until:raise TimeoutError("app gate")
            time.sleep(.01)
        start=time.monotonic()+.5;end=start+SECONDS
        seen=set();sent=bad=dups=0
        while time.monotonic()<end+6:
            now=time.monotonic()
            due=min(TARGET,int(max(0,now-start)*RATE/(SIZE*8))+1)
            for _ in range(min(32,max(0,due-sent))):
                if now>=end or now<start:break
                try:s.send(msg(role,sent));sent+=1
                except BlockingIOError:break
            while True:
                try:data=s.recv(4096)
                except BlockingIOError:break
                if len(data)!=SIZE or data[:9]!=b"H2968UDP"+other.encode():bad+=1;continue
                n=int.from_bytes(data[9:17],"big")
                if n>=TARGET or data!=msg(other,n):bad+=1;continue
                if n in seen:dups+=1
                seen.add(n)
            select.select([s],[],[],.001)
        drops=None
        if sys.platform!="win32":
            inode=os.readlink("/proc/self/fd/"+str(s.fileno())).split("[")[-1].rstrip("]")
            row=next((l.split() for l in pathlib.Path("/proc/net/udp").read_text().splitlines()[1:] if l.split()[9]==inode),None)
            drops=int(row[-1]) if row else None
        print(json.dumps({"role":role,"target":TARGET,"sent":sent,"received":sorted(seen),"bad":bad,"duplicates":dups,"socket_drops":drops}),flush=True)
class Capture:
    def __init__(self,out,unix,topology):
        self.out=out/"h2975";self.out.mkdir(exist_ok=True)
        self.unix=unix;self.topology=topology;self.caps=[];self.pkt=False;self.receipts=[]
        for name in ("client","server"):(self.out/name).mkdir(exist_ok=True)
    def command(self,*args,check=True):
        r=subprocess.run(list(map(str,args)),capture_output=True,text=True,errors="replace",timeout=90)
        self.receipts.append({"cmd":list(map(str,args)),"rc":r.returncode,"stdout":r.stdout,"stderr":r.stderr})
        if check and r.returncode:raise RuntimeError("H2975 command failed "+str(args[:4])+": "+(r.stdout+r.stderr)[-500:])
        return r
    def start(self,ready):
        server=self.topology["endpoint"];host=self.topology["host"];ns=self.topology["namespace"]
        self.command("pktmon","filter","add","H2975","-i",server,"-t","TCP","-p","443")
        self.command("pktmon","start","--capture","--comp","nics","--pkt-size","0","--file-size","512","--file-name",self.out/"windows.etl")
        self.pkt=True
        for name,dev,prefix in (("pre-c","eth0",[]),("pre-s","l4router0",[]),("post-s","wan0",["ip","netns","exec",ns])):
            pid=self.out/(name+".pid");log=self.out/(name+".capture.log");pcap=self.out/(name+".pcap")
            # WSL's Windows command-line bridge lost sh -c positional
            # arguments in H2976. Use the existing LF guest-script pattern.
            script=self.out/(name+".capture.sh")
            args=["tcpdump","-n","-p","-Q","in","-i",dev,"-s","1600","-B","8192","-w",self.unix(pcap),
                  "tcp port 443 and host "+server+" and host "+host]
            script.write_bytes(("#!/bin/sh\nset -eu\necho "+chr(36)*2+" > "+shlex.quote(self.unix(pid))+
                                "\nexec "+shlex.join(args)+"\n").encode("utf-8"))
            f=log.open("w")
            p=subprocess.Popen([*WSL,*prefix,"sh",self.unix(script)],stdout=f,stderr=subprocess.STDOUT)
            self.caps.append((p,f,pid))
            ready(log,"listening on",p,20)
    def run(self,root,server_cmd,ready,linux_ip):
        weak=os.environ.get("H2975_WEAK")=="1"
        gate=self.out/"gate";script=root/"tools"/"m0_h2975_wl_audit.py"
        jobs=[]
        try:
            for role,args in (("S",server_cmd("python3","-u",self.unix(script),"peer","S",linux_ip,"10.66.0.2",self.unix(gate))),
                              ("C",[sys.executable,"-u",str(script),"peer","C","10.66.0.2",linux_ip,str(gate)])):
                path=self.out/("app-"+role+".log");f=path.open("w")
                p=subprocess.Popen(args,stdout=f,stderr=subprocess.STDOUT);jobs.append((p,f,path))
                ready(path,"H2975_APP_READY",p,20)
            if weak:
                # Existing owned forwarding router is outside both endpoint
                # AF_XDP paths. Apply only TCP443 tuple via its existing prio
                # filter, then replace the netem child with stronger profile.
                host=self.topology["host"]
                router=root/"tools"/"m0_w3_wsl_l4_path.py"
                self.command(*WSL,"python3",self.unix(router),"shape",host)
                for dev in ("eth0","l4router0"):
                    self.command(*WSL,"tc","qdisc","change","dev",dev,"parent","41:2","handle","42:","netem",
                                 "delay","400ms","150ms","50%","distribution","paretonormal","loss","gemodel",f"{25*(30-.1)/(90-30):.8f}%","25%","90%","0.1%","limit","262144")
            for dev in ("eth0","l4router0"):self.command(*WSL,"tc","-s","-j","qdisc","show","dev",dev)
            tmp=gate.with_suffix(".pending");tmp.write_text("go");tmp.replace(gate)
            for p,f,path in jobs:
                if p.wait(timeout=45):raise RuntimeError("numbered UDP failed: "+str(path))
            for dev in ("eth0","l4router0"):self.command(*WSL,"tc","-s","-j","qdisc","show","dev",dev)
            result={"mode":os.environ["WBD_WL_PUBLIC_MODE"],"weak":weak,"status":"MEASURED","app_c":json.loads((self.out/"app-C.log").read_text().splitlines()[-1]),"app_s":json.loads((self.out/"app-S.log").read_text().splitlines()[-1])}
            (self.out/"result.json").write_text(json.dumps(result,indent=2)+"\n")
            return {k:v for k,v in result.items() if k not in ("app_c","app_s")}
        finally:
            for p,f,path in jobs:
                if p.poll() is None:p.kill();p.wait()
                f.close()
            if weak:self.command(*WSL,"python3",self.unix(root/"tools"/"m0_w3_wsl_l4_path.py"),"clear",check=False)
    def close(self):
        for p,f,pid in self.caps:
            try:
                if p.poll() is None and pid.exists():self.command(*WSL,"kill","-INT",pid.read_text().strip(),check=False)
                if p.poll() is None:p.wait(timeout=15)
            except Exception as e:self.receipts.append({"capture_close_error":repr(e)})
            finally:
                if p.poll() is None:p.terminate()
                f.close()
                pid.unlink(missing_ok=True)
        if self.pkt:
            self.command("pktmon","counters",check=False)
            self.command("pktmon","stop",check=False)
            self.command("pktmon","etl2pcap",self.out/"windows.etl","--out",self.out/"windows.pcapng",check=False)
        self.command("pktmon","filter","remove","H2975",check=False)
        (self.out/"capture-receipts.json").write_text(json.dumps(self.receipts,indent=2)+"\n")
def pcapng(path):
    # Pktmon NICs can report the same packet on several components.
    # Only distinct full ciphertext tags are used for conservation.
    v=c.Counter();raw=path.read_bytes();at=0;endian="<";links=[];truncated=0;blocks=0
    while at+12<=len(raw):
        if raw[at:at+4]==b"\x0a\x0d\x0d\x0a":
            endian="<" if raw[at+8:at+12]==b"\x4d\x3c\x2b\x1a" else ">"
            links=[]
        kind,n=struct.unpack_from(endian+"II",raw,at)
        if n<12 or at+n>len(raw) or struct.unpack_from(endian+"I",raw,at+n-4)[0]!=n:raise ValueError("truncated pcapng block")
        body=raw[at+8:at+n-4];at+=n
        if kind==1:links.append(struct.unpack_from(endian+"H",body)[0])
        if kind!=6:continue
        blocks+=1
        idx,_,_,cap,wire=struct.unpack_from(endian+"IIIII",body)
        if cap!=wire:truncated+=1
        if idx>=len(links) or links[idx]!=1 or cap<54:continue
        f=body[20:20+cap]
        if f[12:14]!=b"\x08\x00":continue
        ip=f[14:];ih=(ip[0]&15)*4;length=int.from_bytes(ip[2:4],"big")
        if ih<20 or ih+20>length or length>len(ip) or ip[9]!=6:continue
        th=(ip[ih+12]>>4)*4;w=ip[ih+th:length]
        if th>=20 and len(w)>=31 and w[:3]==b"\x17\x03\x03" and 5+int.from_bytes(w[3:5],"big")==len(w):v[w[-16:].hex()]+=1
    if at!=len(raw):raise ValueError("pcapng trailing partial block")
    return v,{"enhanced_packet_blocks":blocks,"truncated_packets":truncated,"distinct_ciphertext_tags":len(v),"appearance_count_not_independent":sum(v.values())}
def reconcile(root):
    r=json.loads((root/"result.json").read_text());tx=h.trace(root/"client");rx=h.trace(root/"server")
    pre_c=h.pcap(root/"pre-c.pcap");pre_s=h.pcap(root/"pre-s.pcap");post_s=h.pcap(root/"post-s.pcap")
    post_c,cap=pcapng(root/"windows.pcapng")
    up=h.direction("up",tx,rx,pre_c,post_s,r["app_c"],r["app_s"],r["weak"])
    down=h.direction("down",rx,tx,pre_s,post_c,r["app_s"],r["app_c"],r["weak"])
    # Windows ETW witness is independent but loss accounting differs from
    # tcpdump. Never claim no loss solely from capture absence. Raw tags
    # absent in pktmon distinguish capture visibility from product loss.
    sent={a[0] for a in rx[0]["T"]};raw=h.tags(tx[0],"RAW")&sent
    cap["win_raw_without_nic_witness"]=len(raw-set(post_c))
    cap["nic_witness_without_relay_pre"]=len((set(post_c)&sent)-set(pre_s))
    # Pktmon is a positive NIC witness, not a complete physical loss oracle.
    # Keep the exact witnessed-stage analysis but do not label missing ETW
    # observations or repeated component appearances as network loss.
    down["repair_without_nic_witness"]=down.pop("repair_network_missing")
    down["repair_missing_appearance_estimate_not_network_loss"]=down.pop("repair_network_missing_appearances")
    down["repair_network_missing"]=None
    down["repair_network_missing_appearances"]=None
    down["limit"]+="; Windows NIC witness subset, socket drops unknown"
    summary={"mode":r["mode"],"weak":r["weak"],"directions":[up,down],"windows_capture":cap,
             "windows_socket_drop_count":"UNKNOWN_NOT_INFERRED",
             "limit":"NIC positive observations only; component duplicates collapsed by tag; absence not proof of loss without capture completeness; WSL/WinXDP VM not physical NIC"}
    (root/"audit.json").write_text(json.dumps(summary,indent=2)+"\n")
    print("H2975_WINDOWS_RX_AUDIT",json.dumps(summary),flush=True)
if __name__=="__main__":
    if sys.argv[1]=="peer":peer(*sys.argv[2:])
    else:reconcile(pathlib.Path(sys.argv[2]))
