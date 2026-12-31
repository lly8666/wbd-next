"""H3356 source-locked real Windows/WSL physical DNS retry and rotation."""
import json,os,re,select,socket,struct,subprocess,sys,time
from pathlib import Path
NAME="vpn.edge.cn.example"
QNAME=b"\x03vpn\x04edge\x02cn\x07example\x00"
RETRY="WBD_WINDOWS_BOOTSTRAP_DNS_RETRY "
DEFER="WBD_WINDOWS_TIMER_ROTATION_DNS_DEFER "
def lines(path):
    return path.read_text(encoding="utf-8",errors="replace") if path.exists() else ""
def authority(out,guest,host):
    out=Path(out);log=out/"client.log";phase="startup-fail";dropped=0
    with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as udp,socket.socket(socket.AF_INET,socket.SOCK_STREAM) as tcp:
        udp.bind((guest,53));tcp.bind((guest,53));tcp.listen(4)
        print("H3356_DNS_READY",flush=True)
        def exact(c,n):
            b=b""
            while len(b)<n:
                chunk=c.recv(n-len(b))
                if not chunk:raise EOFError()
                b+=chunk
            return b
        def respond(q,transport,addr):
            nonlocal phase,dropped
            if addr[0]!=host or len(q)!=12+len(QNAME)+4 or q[4:6]!=b"\0\1" or q[12:12+len(QNAME)].lower()!=QNAME:return None
            typ,cls=struct.unpack("!HH",q[-4:])
            if cls!=1 or typ not in (1,28):return None
            if phase=="startup-fail" and RETRY in lines(log):phase="bootstrap-recover"
            if (out/"h3356-dns-outage").exists():active="rotation-fail"
            elif (out/"h3356-dns-restore").exists():active="rotation-recover"
            else:active=phase
            action="drop"
            answer=b"";flags=0x8180
            if active not in ("startup-fail","rotation-fail"):
                if typ==28:action="nodata"
                elif transport=="udp":
                    if active=="bootstrap-recover" and dropped==0:dropped+=1
                    else:action="tc";flags=0x8380
                else:
                    action="A";answer=b"\xc0\x0c"+struct.pack("!HHIH",1,1,2,4)+socket.inet_aton(guest)
                    if active=="bootstrap-recover":phase="bootstrap-complete"
            print("H3356_DNS_PACKET "+json.dumps(dict(phase=active,transport=transport,source=addr[0],port=addr[1],id=q[:2].hex(),qtype=typ,action=action,ttl=2 if answer else None)),flush=True)
            if action=="drop":return None
            return q[:2]+struct.pack("!5H",flags,1,int(bool(answer)),0,0)+q[12:]+answer
        end=time.monotonic()+240
        while time.monotonic()<end and not (out/"h3356-dns-stop").exists():
            for sk in select.select([udp,tcp],[],[],.1)[0]:
                if sk is udp:
                    q,addr=udp.recvfrom(2048);a=respond(q,"udp",addr)
                    if a:udp.sendto(a,addr)
                else:
                    conn,addr=tcp.accept()
                    with conn:
                        conn.settimeout(.5)
                        try:
                            n=struct.unpack("!H",exact(conn,2))[0]
                            if not 12<=n<=1000:continue
                            a=respond(exact(conn,n),"tcp",addr)
                            if a:conn.sendall(struct.pack("!H",len(a))+a)
                        except (OSError,EOFError):pass
def measure(root,out,unix,win,server):
    backend=os.environ["WBD_WINDOWS_CARRIER"]
    script=root/"tools/m0_winxdp_windows_rotation.py"
    with (out/"h3356-echo.log").open("w") as f:
        p=subprocess.Popen(["wsl.exe","-d","Ubuntu","-u","root","--","python3","-u",unix(script),"echo"],stdout=f,stderr=subprocess.STDOUT)
        try:
            until=time.monotonic()+10
            while "WINDOWS_ROTATION_ECHO_READY" not in lines(out/"h3356-echo.log"):
                if p.poll() is not None or time.monotonic()>=until:raise RuntimeError("echo readiness")
                time.sleep(.1)
            initial=lines(out/"client.log")
            assert RETRY in initial and initial.count("WBD_WINDOWS_CLIENT_READY")==1
            # Startup answer TTL=2, first timer 30–35s, so no cached address
            # can satisfy planned renewal. Disable DNS before timer starts.
            if backend=="divert":(out/"h3356-dns-outage").touch()
            start=time.monotonic();next_send=start;seq=0;sent={};replies={};deferred=None;restored=None;ready_at=None
            baseline_disconnect=initial.count("WBD_WINDOWS_NATIVE_DISCONNECTED_V1")
            with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as sk:
                sk.bind(("10.66.0.2",0));sk.setblocking(False)
                while time.monotonic()-start<135:
                    now=time.monotonic();txt=lines(out/"client.log")
                    assert win.poll() is None and server.poll() is None
                    if backend=="divert" and restored is None:
                        assert txt.count("WBD_WINDOWS_NATIVE_DISCONNECTED_V1")==baseline_disconnect,"old owner stopped without DNS"
                        assert txt.count("WBD_WINDOWS_CLIENT_READY")==1
                        if DEFER in txt and deferred is None:deferred=now
                        if deferred is not None and now-deferred>=2:
                            assert sum(1 for t in replies.values() if t>=deferred)>=25,"old owner not delivering during DNS failure"
                            (out/"h3356-dns-restore").touch();(out/"h3356-dns-outage").unlink();restored=now
                    if restored is not None and ready_at is None and txt.count("WBD_WINDOWS_CLIENT_READY")>=2:ready_at=now
                    if now>=next_send:
                        try:sk.sendto(b"H3356/"+str(seq).encode(),("10.66.0.1",45903));sent[seq]=now
                        except OSError:pass
                        seq+=1;next_send=now+.02
                    if select.select([sk],[],[],.01)[0]:
                        try:
                            data,peer=sk.recvfrom(2048)
                            if peer[0]=="10.66.0.1" and data.startswith(b"H3356/"):
                                n=int(data[6:]); 
                                if n in sent:replies.setdefault(n,time.monotonic())
                        except (OSError,ValueError):pass
                    if backend=="xdp" and now-start>=3 and len(replies)>=60:break
                    if ready_at is not None and now-ready_at>=3 and sum(1 for n,t in replies.items() if sent[n]>=ready_at)>=60:break
            result={"backend":backend,"same_socket":True,"sent":len(sent),"received":len(replies),
                    "old_after_defer_rx":sum(1 for t in replies.values() if deferred is not None and restored is not None and deferred<=t<restored),
                    "new_after_ready_rx":sum(1 for n,t in replies.items() if ready_at is not None and sent[n]>=ready_at),
                    "deferred":deferred is not None,"restored":restored is not None,"new_ready":ready_at is not None,
                    "max_gap_ms":max((b-a for a,b in zip(sorted(replies.values()),sorted(replies.values())[1:])),default=0)*1000}
            (out/"h3356-business.json").write_text(json.dumps(result,indent=2))
            if backend=="divert":assert result["old_after_defer_rx"]>=25 and result["new_after_ready_rx"]>=60,result
            else:assert result["received"]>=60,result
            return result
        finally:
            p.terminate()
            try:p.wait(timeout=5)
            except subprocess.TimeoutExpired:p.kill()
def patch():
    p=Path("tools/m0_wl_public_normal_e2e.py");s=p.read_text(encoding="utf-8")
    def exact(a,b):
        nonlocal s
        assert s.count(a)==1,(a[:100],s.count(a));s=s.replace(a,b)
    exact(' if timed_rotation:\n  args.extend(["--rotate-min","30s","--rotate-max","35s"])',
          ' if timed_rotation:\n  args.extend(["--rotate-min","30s","--rotate-max","35s"])\n  args[args.index("--server-ip")+1]="'+NAME+'"\n  args[args.index("--route-mode")+1]="all"\n  args.extend(["--dns.direct",peer,"--dns.tunnel","10.66.0.1"])')
    a=s.index(' elif timed_rotation:\n  from m0_winxdp_windows_rotation import measure_rotation')
    b=s.index(' elif p029_direct or p029b_b4',a)
    s=s[:a]+' elif timed_rotation:\n  from h3356_win_dns_rotation_fixture import measure\n  report["windows_timed_rotation"]=measure(root,out,unix,w,s)\n'+s[b:]
    exact('  from m0_winxdp_windows_rotation import audit_stop\n  report["windows_timed_rotation"].update(audit_stop(out))',
          '  report["windows_timed_rotation"]["scope"]="H3356_REAL_DNS_DEFER_AND_RECOVERY"')
    compile(s,str(p),"exec");p.write_text(s,encoding="utf-8",newline="\n")
def run():
    assert os.name=="nt" and os.environ["GITHUB_ACTIONS"]=="true" and os.environ["GITHUB_REF"]=="refs/heads/experiment/m0-h3317-linux-fec-audit"
    out=Path("result/wl-public").resolve();backend=os.environ["WBD_WINDOWS_CARRIER"]
    def unix(p):
        p=p.resolve();return "/mnt/"+p.drive[0].lower()+"/"+p.relative_to(p.anchor).as_posix()
    patch()
    path=out/"h3356-dns.log"
    with path.open("w") as f:
        p=subprocess.Popen(["wsl.exe","-d","Ubuntu","-u","root","--","python3","-u",unix(Path(__file__)),"authority",unix(out),
          os.environ["WBD_PLAN024_NATIVE_VERIFIED_GUEST_IP4"],os.environ["WBD_PLAN024_NATIVE_VERIFIED_HOST_IP4"]],stdout=f,stderr=subprocess.STDOUT)
        try:
            until=time.monotonic()+10
            while "H3356_DNS_READY" not in lines(path):
                if p.poll() is not None or time.monotonic()>=until:raise RuntimeError("DNS authority not ready")
                time.sleep(.1)
            subprocess.run([sys.executable,"-u","tools/m0_wl_public_modes_e2e.py"],check=True,timeout=240)
        finally:
            (out/"h3356-dns-stop").touch()
            try:p.wait(timeout=5)
            except subprocess.TimeoutExpired:p.terminate();p.wait(timeout=5)
    dns=[json.loads(l.split(" ",1)[1]) for l in lines(path).splitlines() if l.startswith("H3356_DNS_PACKET ")]
    c=lines(out/"client.log");srv=lines(out/"server.log")
    # mode wrapper archives the native logs; use archived exact owner if moved.
    if not c:c=lines(out/"mode-results/normal/client.log")
    if not srv:srv=lines(out/"mode-results/normal/server.log")
    report=json.loads((out/"normal-report.json").read_text())
    business=json.loads((out/"h3356-business.json").read_text())
    assert report["product_binary_source"]==os.environ["PRODUCT_SOURCE"] and report["linux_binary_source"]==os.environ["PEER_SOURCE"]
    assert report["stop"]=="PASS_BOTH_OWNED" and "wal_restored=1 rust_stopped=1" in c
    assert RETRY in c and any(x["phase"]=="startup-fail" and x["transport"]=="udp" for x in dns) and any(x["phase"]=="startup-fail" and x["transport"]=="tcp" for x in dns)
    assert any(x["phase"]=="bootstrap-recover" and x["action"]=="drop" for x in dns)
    assert any(x["phase"]=="bootstrap-recover" and x["action"]=="tc" for x in dns)
    assert any(x["phase"]=="bootstrap-recover" and x["action"]=="A" and x["transport"]=="tcp" for x in dns)
    if backend=="divert":
        assert DEFER in c and "old_owner_preserved=1" in c and "prepared=true" in c and c.count("WBD_WINDOWS_CLIENT_READY")>=2
        assert any(x["phase"]=="rotation-fail" and x["action"]=="drop" for x in dns)
        assert any(x["phase"]=="rotation-recover" and x["action"]=="A" for x in dns)
        assert "WBD_DIVERT_TX_STOP " in c and "WBD_DIVERT_RX_STOP " in c
    else:assert "WBD_XDP_TX_STOP " in c and "WBD_XDP_RX_STOP " in c
    rows=[l for l in c.splitlines() if any(k in l for k in (RETRY,DEFER,"WBD_PLAN029_BOOTSTRAP_DNS_SELECTED","WBD_WINDOWS_TIMER_ROTATION_REAUTHORIZE","WBD_WINDOWS_CLIENT_READY","WBD_WINDOWS_NATIVE_DISCONNECTED_V1"))]
    receipt=dict(backend=backend,source=os.environ["PRODUCT_SOURCE"],peer=os.environ["PEER_SOURCE"],business=business,dns=dns,markers=rows,stop=report["stop"])
    (out/"h3356-receipt.json").write_text(json.dumps(receipt,indent=2))
    print("H3356_WIN_DNS_ROTATION_ACTUAL "+json.dumps(receipt,separators=(",",":")),flush=True)
if __name__=="__main__":
    if len(sys.argv)>1 and sys.argv[1]=="authority":authority(*sys.argv[2:])
    elif sys.argv[1:]==["preflight"]:patch()
    else:run()
