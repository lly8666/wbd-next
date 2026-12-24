#!/usr/bin/env python3
"""H2953: frozen H2949 versus user-selected aggressive recovery; real mixed latency controls."""
import hashlib,json,os,pathlib,platform,re,socket,subprocess,sys,time
import m0_dual_rust_tcp_local as h
from m0_winxdp_pressure_tcp import exchange
from m0_h2847_cold_capacity import measure

HOST="198.18.77.2"
PORT=5402
SECONDS=60
UDP_RATE=int(os.environ.get("H2947_UDP_MBPS","400"))*1_000_000
TCP_RATE=int(os.environ.get("H2947_TCP_MBPS","0"))
UDP_ONLY=TCP_RATE==-1
UDP_SIZE=int(os.environ.get("H2953_UDP_SIZE","1200"))
UDP_BURST=int(os.environ.get("H2953_UDP_BURST","32"))
SAMPLE_STRIDE=64 if UDP_SIZE<=512 else 1024
import m0_udp_up_capacity as udp_fixture
udp_fixture.SIZE=UDP_SIZE
udp_fixture.PADDING=b"U"*(UDP_SIZE-8)
udp_fixture.BURST=UDP_BURST
GE0_JITTER=False
JITTER_SIDE='forward'
MODE=os.environ["H2849_MODE"]
ROOT=pathlib.Path("linux-plan029-public-bundle").resolve()
def peer(role,direction):
    client=role=="client"
    def work(s):
        with s:
            s.setsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF,67108864)
            # Linux P1 GE20 only. Bound fixture write-ahead, never the tunnel or its pace.
            sndbuf = 131072 if os.getenv("WBD_P1_GE20_BOUNDED_WRITER")=="1" else 16777216
            s.setsockopt(socket.SOL_SOCKET,socket.SO_SNDBUF,sndbuf)
            s.settimeout(40)
            if client:
                s.sendall(b"L");assert s.recv(1)==b"R"
            else:
                assert s.recv(1)==b"L";s.sendall(b"R")
            send=(direction=="up")==client
            from m0_udp_up_capacity import await_load_gate
            await_load_gate()
            gate_ns=int(pathlib.Path(os.environ["WBD_M0_FIXTURE_LOAD_GO"]).read_text())
            pause=(gate_ns-time.monotonic_ns())/1e9
            if pause>0:time.sleep(pause)
            os.environ["WBD_W3_WEAK_MATRIX"]="1"
            row=exchange(s,SECONDS,TCP_RATE,send,not send,False,app_pacing=TCP_RATE>0,on_window_start=lambda _:None)
            row["native_gate_ns"]=gate_ns
            print(json.dumps(row),flush=True)
            assert row["rx_end"]=="eof" and not row["errors"]
    if client:
        work(socket.create_connection((HOST,PORT),timeout=40))
    else:
        with socket.socket() as listener:
            listener.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)
            listener.bind((HOST,PORT));listener.listen(1);listener.settimeout(90)
            print("SOURCE_READY",flush=True)
            work(listener.accept()[0])

def udp_peer(role,direction,lease,gate,port,token):
    # New local port per arm; learn the actual translated peer from the
    # clean nonce round trip. Do not assume MASQUERADE preserves a port.
    from m0_udp_up_capacity import PORT,await_load_gate,send_connected,receive_bound,ROUTED_TAIL_S
    client=role=="client"
    sender=(direction=="up")==client
    marker=("H2946-UDP-"+token).encode("ascii")
    ack=marker+b"-ACK"
    with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as s:
        s.setsockopt(socket.SOL_SOCKET,socket.SO_SNDBUF if sender else socket.SO_RCVBUF,1024*1024 if sender else 4*1024*1024)
        s.settimeout(10)
        s.bind((lease,int(port)) if client else (HOST,PORT))
        if client:
            s.connect((HOST,PORT))
            assert s.send(marker)==len(marker)
            assert s.recv(96)==ack
        else:
            print("UDP_READY",flush=True)
            got,peer=s.recvfrom(96)
            assert got==marker and peer[0]=="198.18.77.1" and 0<peer[1]<=65535,(got,peer)
            s.connect(peer)
            assert s.send(ack)==len(ack)
        locator={"token":token,"local":s.getsockname(),"peer":s.getpeername()}
        await_load_gate()
        gate_ns=int(pathlib.Path(gate).read_text())
        pause=(gate_ns-time.monotonic_ns())/1e9
        if pause>0:time.sleep(pause)
        s.settimeout(2 if sender else .5)
        report=send_connected(s,HOST,seconds=SECONDS,rate_bps=UDP_RATE,second_bins=True,sample_stride=SAMPLE_STRIDE) if sender else receive_bound(
            s,HOST,count_limit=UDP_RATE*SECONDS//(8*UDP_SIZE),routed_window=(gate_ns/1e9,SECONDS,UDP_RATE,ROUTED_TAIL_S),sample_stride=SAMPLE_STRIDE)
        print(json.dumps({**report,"native_gate_ns":gate_ns,"fixture_local":s.getsockname(),"fixture_peer":s.getpeername(),"locator":locator}),flush=True)

def shape(loss):
    for dev in ("rc0","rs0"):
        args=["tc","qdisc","replace","dev",dev,"root","netem","delay","200ms"]
        forward_dev="rs0" if os.environ["H2831_DIRECTION"]=="up" else "rc0"
        jitter_here=(dev==forward_dev)==(JITTER_SIDE=="forward")
        if loss or jitter_here:
            args+=["20ms","50%","distribution","paretonormal"]
        if loss:
            p=25*(loss-.1)/(90-loss)
            args+=["loss","gemodel",f"{p:.8f}%","25%","90%","0.1%"]
        h.ns(h.R,*args,"limit","262144")

def qdisc():
    return {d:next(x for x in json.loads(h.ns(h.R,"tc","-s","-j","qdisc","show","dev",d)) if x["kind"]=="netem") for d in ("rc0","rs0")}
def cpu(p):
    v=pathlib.Path(f"/proc/{p.pid}/stat").read_text().rsplit(")",1)[1].split()
    return int(v[11])+int(v[12])
def host_cpu():
    return list(map(int,pathlib.Path("/proc/stat").read_text().splitlines()[0].split()[1:9]))
def read(p):
    for line in reversed(p.read_text().splitlines()):
        if line.startswith("{"):
            return json.loads(line)
    raise RuntimeError("missing app JSON: "+str(p))
def thread_cpu(p):
    rows={}
    for task in pathlib.Path(f"/proc/{p.pid}/task").iterdir():
        try:
            raw=(task/"stat").read_text()
            name,stat=raw.rsplit(")",1)
            v=stat.split()
            rows[task.name]={"name":name.split("(",1)[1],"ticks":int(v[11])+int(v[12]),"start_ticks":int(v[19])}
        except (FileNotFoundError,ProcessLookupError):pass
    return rows
def recovery(log,role):
    rows={}
    for m in re.finditer(r"WBD_M0_RECOVERY_PROBE leg="+role+r"-middle id=(\d+) open=(\d+) recovery=(\d+) loss=(\d+) armed=(\d+) attempts=(\d+) due=(\d+) sent=(\d+)",log):
        rows[m[1]]=list(map(int,m.groups()[1:]))
    return dict(zip(("open","recovery","loss","armed","attempts","due","sent"),map(sum,zip(*rows.values())))) if rows else None
def tcp_last(log,role):
    fields=("bytes_sent","bytes_acked","bytes_received","bytes_retrans","total_retrans","timeouts","recoveries","reord_seen","dsack_dups","undos")
    rows={}
    for l in log.splitlines():
        if "WBD_M0_TCP_INFO " not in l or "leg="+role+"-middle " not in l:continue
        ident=re.search(r"\bid=(\d+)",l)
        if not ident:continue
        row={k:int(m.group(1)) for k in fields if (m:=re.search(r"\b"+k+r": (\d+)",l))}
        if row:rows[ident[1]]=row
    return rows

def leg(index,direction,loss,on,variant,carrier):
    d=h.O/f"{index:02}-{direction}-ge{loss}-{'on' if on else 'off'}";d.mkdir()
    sender="client" if direction=="up" else "server"
    row={"index":index,"direction":direction,"loss":loss,"variant":variant,"source_sha":json.loads((ROOT/"manifest.json").read_text())["source_sha"],"recovery":on,"recovery_selector":"unset-both","recovery_policy":"h2949-contention-only" if variant=="B" else "h2953-aggressive-pressure","carrier":carrier,"sender":sender,"jitter_ms":20 if loss or GE0_JITTER else 0,"status":"INCOMPLETE"}
    udp_direction=os.environ["H2945_UDP_DIRECTION"]
    assert udp_direction in ("up","down")
    row.update(udp_direction=udp_direction,source_seconds=SECONDS,udp_offer_target_mbps=UDP_RATE/1e6,udp_payload_bytes=UDP_SIZE,tcp_offer_target_mbps=TCP_RATE,udp_only=UDP_ONLY)
    procs=[]
    def spawn(ns,name,*args):
        p=h.spawn(ns,d/name,*args);procs.append(p);return p
    try:
        row["runner_calibration"]=measure()
        h.shape(False)
        common=["--server-name","wbd-h2228.example.test","--route-key-hex-file",h.O/"route-key.hex","--mode","fec-fixed" if MODE=="fixed" else "fec-auto" if MODE=="auto" else "normal","--outer-repair","on","--outer-mtu","1460"]+(["--fec-profile","6"] if MODE=="fixed" else [])
        game=MODE.startswith("game")
        if game:
            common=["--server-name","wbd-h2228.example.test","--route-key-hex-file",h.O/"route-key.hex","--mode",MODE[:5],"--game-fec","fixed6" if MODE.endswith("-fec") else "off","--outer-mtu","1460"]
        envs={}
        for role,space,dev,peer_ip,gateway in (("client",h.C,"rc0","10.248.82.2","10.248.81.1"),("server",h.S,"rs0","10.248.81.2","10.248.82.1")):
            route=json.loads(h.ns(space,"ip","-j","route","get",peer_ip))[0]
            assert route["dev"]=="wan0" and route["gateway"]==gateway
            envs[role]=["-u","WBD_M0_NATIVE_EDT","-u","WBD_M0_ARCH_XSK_NEXT_HOP","-u","WBD_M0_ARCH_XSK_PEER","LD_LIBRARY_PATH="+str(ROOT),"WBD_M0_ACK_PROBE=2","WBD_M0_ACK_PROBE_PORT=5402","WBD_M0_RX_PACKET_STATS=1","WBD_FEC_MAX_PIPELINE="+("2" if MODE=="fixed" else "0")]
            envs[role]=["-u","WBD_M0_MIDDLE_RECOVERY_PROBE","-u","WBD_M0_MIDDLE_HEAD_REPAIR","-u","WBD_M0_LINUX_PARITY","-u","WBD_M0_MIDDLE_CC"]+envs[role]
            if os.environ.get("H2896_HEAD_WITNESS")=="1":envs[role].append("WBD_M0_INNER_STALL_TRACE=1")
            if carrier=="raw":envs[role].append("WBD_M0_NATIVE_EDT=train8")
        server=spawn(h.S,"server.log","env",*envs["server"],ROOT/"wbd-v4-server","--raw-interface","wan0","--local-ip","10.248.82.2","--local-port","443","--tun-name","wbds0","--tun-ipv4","10.66.0.1/24","--users-file",h.O/"users.json","--lease-pool","10.66.0.128/25","--tls-cert",h.O/"cert.pem","--tls-key",h.O/"key.pem",*common)
        h.until(server,lambda:("V4_PUBLIC_GAME_MULTI_SERVER_READY role=server port=443" if game else "V4_PUBLIC_MULTI_SERVER_READY role=server port=443") in (d/"server.log").read_text())
        client=spawn(h.C,"client.log","env",*envs["client"],ROOT/"wbd-v4-client","--raw-interface","wan0","--local-ip","10.248.81.2","--local-port",str(44100+index*16),"--peer-ip","10.248.82.2","--peer-port","443","--tun-name","wbdc0","--username","bench","--password","DUAL-TCP-FIXTURE","--auto-ip","--installation-id-file",d/"install","--rotation-interval","0s",*common)
        h.until(client,lambda:("V4_ORIGINAL_GO_GAME_NATIVE_READY role=client" if game else "V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client") in (d/"client.log").read_text())
        h.until(server,lambda:"WBD_DUAL_RUST_TCP_OWNER_START" in (d/"server.log").read_text())
        assert "WBD_DUAL_RUST_TCP_OWNER_START" in (d/"client.log").read_text()
        h.ns(h.C,"ip","route","replace",HOST+"/32","dev","wbdc0")
        assert "dev wbdc0" in h.ns(h.C,"ip","route","get",HOST)
        # Historical H2836 used 60s, uncapped app TCP, 400M/1200B
        # one-way UDP, CUBIC external TCP and a common load gate.
        path=pathlib.Path(__file__).resolve()
        gate=d/"load-go"
        load_env=["env","WBD_M0_FIXTURE_LOAD_GO="+str(gate),"WBD_UDP_RATE_MBPS="+str(UDP_RATE//1_000_000)]
        lease=json.loads(h.ns(h.C,"ip","-j","route","get",HOST))[0]["prefsrc"]
        row["udp_client_lease"]=lease
        udp_port=15404+index
        token=f"{os.environ['GITHUB_RUN_ID']}-{index}"
        row["udp_port"]=udp_port
        udp_origin=spawn(h.T,"udp-origin.log",*load_env,sys.executable,path,"udp","origin",udp_direction,lease,gate,udp_port,token)
        h.until(udp_origin,lambda:"UDP_READY" in udp_origin.fixture_log.read_text())
        udp_app=spawn(h.C,"udp-app.log",*load_env,sys.executable,path,"udp","client",udp_direction,lease,gate,udp_port,token)
        for p in (udp_origin,udp_app):h.until(p,lambda p=p:"LOAD_READY" in p.fixture_log.read_text())
        shape(loss)
        if not UDP_ONLY:
            origin=spawn(h.T,"origin.log",*load_env,sys.executable,path,"peer","origin",direction)
            h.until(origin,lambda:"SOURCE_READY" in origin.fixture_log.read_text())
            app=spawn(h.C,"app.log",*load_env,sys.executable,path,"peer","client",direction)
            for p in (origin,app):h.until(p,lambda p=p:"LOAD_READY" in p.fixture_log.read_text())
        row["sender_qdisc_before"]={role:json.loads(h.ns(space,"tc","-s","-j","qdisc","show","dev","wan0")) for role,space in (("client",h.C),("server",h.S))}
        assert all(any(q["kind"]=="fq" for q in qs) for qs in row["sender_qdisc_before"].values())
        before=qdisc();pre=[cpu(server),cpu(client)];hp=host_cpu()
        row["threads_before"]={r:thread_cpu(p) for r,p in (("server",server),("client",client))}
        gate_ns=time.monotonic_ns()+250_000_000
        row["native_gate_ns"]=gate_ns
        tmp=gate.with_suffix(".pending");tmp.write_text(str(gate_ns));tmp.replace(gate)
        # Capture UDP before testing TCP exactness, so an actual stalled
        # TCP close does not erase the simultaneous offered-load evidence.
        udp_sender,udp_receiver=(udp_app,udp_origin) if udp_direction=="up" else (udp_origin,udp_app)
        udp_sender.wait(SECONDS+20)
        row["udp_tx"]=read(udp_sender.fixture_log)
        assert udp_sender.returncode==0 and row["udp_tx"]["offer_qualified"] and not row["udp_tx"]["error"],row["udp_tx"]
        udp_receiver.wait(30)
        a,b=(read(udp_app.fixture_log),read(udp_origin.fixture_log)) if udp_direction=="up" else (read(udp_origin.fixture_log),read(udp_app.fixture_log))
        row.update(udp_tx=a,udp_rx=b)
        from m0_udp_up_capacity import account
        assert udp_app.returncode==udp_origin.returncode==0
        row["udp_accounted"]=account(a,b)
        assert b["latency_sample_count"]>0
        row["udp_max_missing_run"]=max(b["first_seq"],b["max_internal_missing_run"],a["sent"]-1-b["max_seq"])
        uc,uo=(a,b) if udp_direction=="up" else (b,a)
        assert uc["locator"]["token"]==uo["locator"]["token"]==token
        assert tuple(uc["fixture_local"])==(lease,udp_port) and tuple(uc["fixture_peer"])==(HOST,5403)
        assert tuple(uo["fixture_local"])==(HOST,5403) and uo["fixture_peer"][0]=="198.18.77.1"
        assert a["native_gate_ns"]==b["native_gate_ns"]==gate_ns
        assert a["target_mbps"]==UDP_RATE/1e6 and a["seconds"]==SECONDS and a["size"]==UDP_SIZE
        assert sum(b["rx_unique_by_local_s"])==b["rx_within_local_window"] and b["rx_within_local_window"]+b["tail_received"]==b["received"]
        if not UDP_ONLY:app.wait(SECONDS+80);origin.wait(20)
        after=qdisc();post=[cpu(server),cpu(client)];hz=host_cpu()
        row["threads_after"]={r:thread_cpu(p) for r,p in (("server",server),("client",client))}
        row["host_ticks_before"]=hp;row["host_ticks_after"]=hz
        row["sender_qdisc_after"]={role:json.loads(h.ns(space,"tc","-s","-j","qdisc","show","dev","wan0")) for role,space in (("client",h.C),("server",h.S))}
        row["endpoint_cpu_s"]={role:(b-a)/os.sysconf("SC_CLK_TCK") for role,a,b in zip(("server","client"),pre,post)}
        row["qdisc_before"]=before;row["qdisc_after"]=after;row["jitter_side"]=JITTER_SIDE
        row["netem_delta"]={dev:{k:after[dev][k]-before[dev][k] for k in ("bytes","packets","drops")} for dev in before}
        if UDP_ONLY:
            rx={"received":0,"rx_bytes_per_second":[0]*SECONDS,"rx_after_business_bytes":0,"mixed_tcp_max_no_rx_s":None}
            row.update(tcp_zero_seconds=None,tcp_window_mbps=None,tcp_steady_mbps=None)
        else:
            c,s=read(d/"app.log"),read(d/"origin.log")
            tx,rx=(c,s) if direction=="up" else (s,c)
            row.update(tx=tx,rx=rx,tcp_exit_codes=[app.returncode,origin.returncode])
            row["tcp_zero_seconds"]=sum(n==0 for n in rx["rx_bytes_per_second"])
            row["tcp_window_mbps"]=sum(rx["rx_bytes_per_second"])*8/SECONDS/1e6
            row["tcp_steady_mbps"]=rx["steady_rx_bytes"]*8/(SECONDS-15)/1e6
            overlap=min(tx["window_start_unix"]+SECONDS,a["window_start_unix"]+a["elapsed_s"])-max(tx["window_start_unix"],a["window_start_unix"])
            row["offered_load_overlap_s"]=overlap
            assert app.returncode==origin.returncode==0 and overlap>=.95*SECONDS
            assert c["native_gate_ns"]==s["native_gate_ns"]==gate_ns
            assert c["sent"]==s["received"] and s["sent"]==c["received"] and c["tx_sha256"]==s["rx_sha256"] and s["tx_sha256"]==c["rx_sha256"]
            assert c["rx_end"]==s["rx_end"]=="eof" and not c["errors"] and not s["errors"] and tx["sent"]==rx["received"] and tx["received"]==rx["sent"]==0
            assert tx["tx_end"]=="deadline" and len(rx["rx_bytes_per_second"])==SECONDS
        total=rx["received"]+row["udp_rx"]["received"]*UDP_SIZE
        gib=total/2**30;ticks=os.sysconf("SC_CLK_TCK")
        # Same-window bins, including a zero-TCP starvation observation.
        # Tail-inclusive total is separately used for CPU and wire cost.
        u=row["udp_rx"]["rx_unique_by_local_s"]
        t=rx["rx_bytes_per_second"]
        row.update(steady_mbps=row["tcp_steady_mbps"],window_mbps=row["tcp_window_mbps"],
            max_full_gap_s=rx["mixed_tcp_max_no_rx_s"],zero_receive_seconds=row["tcp_zero_seconds"],
            udp_window_mbps=sum(u)*UDP_SIZE*8/SECONDS/1e6,
            udp_steady_mbps=sum(u[10:SECONDS-5])*UDP_SIZE*8/(SECONDS-15)/1e6,
            mixed_window_mbps=(sum(t)+sum(u)*UDP_SIZE)*8/SECONDS/1e6,
            mixed_steady_mbps=(sum(t[10:SECONDS-5])+sum(u[10:SECONDS-5])*UDP_SIZE)*8/(SECONDS-15)/1e6,
            total_delivered_bytes_including_tail=total,tcp_tail_bytes=rx["rx_after_business_bytes"],
            endpoint_cpu_s_per_gib=sum(b-a for a,b in zip(pre,post))/ticks/gib,
            host_cpu_s_per_gib=sum(hz[j]-hp[j] for j in (0,1,2,5,6))/ticks/gib)
        row["thread_cpu_s"]={}
        for role,previous in row["threads_before"].items():
            later=row["threads_after"][role]
            row["thread_cpu_s"][role]={tid:{"name":v["name"],"cpu_s":(later[tid]["ticks"]-v["ticks"])/ticks} for tid,v in previous.items() if tid in later and later[tid]["start_ticks"]==v["start_ticks"]}
        for dev,delta in row["netem_delta"].items():
            forward_dev="rs0" if direction=="up" else "rc0"
            jitter_here=(dev==forward_dev)==(JITTER_SIDE=="forward")
            expected={"delay":.2,"jitter":.02,"correlation":.5} if loss or jitter_here else {"delay":.2}
            for snap in (before,after):
                opts=snap[dev]["options"]
                actual=opts["delay"]
                assert all(actual.get(k)==v for k,v in expected.items()) and ("jitter" in expected or actual.get("jitter",0)==0),(dev,opts)
                if not loss:assert not any(k.startswith("loss") for k in opts),opts
            # A starved reverse stream can have very few packets. Preserve
            # actual observed rate rather than discarding overload results.
            if loss:assert "loss-gemodel" in before[dev]["options"] and "loss-gemodel" in after[dev]["options"]
            denom=delta["packets"]+delta["drops"]
            delta["observed_drop_pct"]=100*delta["drops"]/denom if denom else None
        primary="rs0" if udp_direction=="up" else "rc0"
        assert row["netem_delta"][primary]["packets"]>0
        if loss:assert row["netem_delta"][primary]["drops"]>0
        h.stop(client);h.stop(server)
        assert client.returncode==server.returncode==0
        row["native"]={}
        for role in ("client","server"):
            log=(d/(role+".log")).read_text(errors="replace")
            assert "WBD_DUAL_RUST_TCP_OWNER_STOP" in log and "V4_PUBLIC_SHARED_TUN_STOP" in log and "reader_joined=1" in log
            if carrier=="l4":
                assert any("WBD_M0_ARCH_L4 active=1" in l and "routed=1" in l for l in log.splitlines())
                stops=[dict(re.findall(r"(\w+)=(\d+)",l)) for l in log.splitlines() if "WBD_M0_ARCH_L4_STOP " in l]
                assert stops and all(int(x["published"])>0 and x["published"]==x["completed"] and x["pending"]=="0" for x in stops),stops
            else:
                assert "WBD_M0_ARCH_L4 active=1" not in log
                assert any("WBD_M0_TCP_EDT " in l and "mode=8" in l for l in log.splitlines()),role
                if role==sender:assert any("WBD_M0_TCP_EDT " in l and re.search(r"planned_copied=[1-9]\d*",l) for l in log.splitlines()),role
            if not UDP_ONLY:assert "WBD_M0_TCP_M4_CLOCK " in log
            fec_marker="V4_PUBLIC_FEC2_READBACK role=client" if role=="client" else "V4_PUBLIC_MULTI_NATIVE_FEC_EFFECTIVE role=server"
            if game:
                assert f"V4_PUBLIC_GAME_FEC_APPLIED role={role} lanes={MODE[4]} mode="+("fixed profile=6" if MODE.endswith("-fec") else "off profile=0") in log
            if MODE=="fixed":assert any(fec_marker in l and "mode=fixed" in l and "profile=6" in l and "applied=1" in l and "pending=false" in l for l in log.splitlines())
            elif MODE=="normal":assert "WBD_FEC_MAX_PIPELINE_START " not in log
            elif MODE=="auto":assert "mode=auto" in log or "mode=fec-auto" in log,role
            counters=recovery(log,role)
            assert (counters is not None)==(on==9 and not UDP_ONLY), (role,counters)
            row["native"][role]={"recovery_last_observed":counters,"tcp_last_observed":tcp_last(log,role),"copy_stop":[l for l in log.splitlines() if "WBD_M0_ARCH_L4_STOP " in l],"m4":[l for l in log.splitlines() if "WBD_M0_TCP_M4_CLOCK " in l],"tcp_final":[l for l in log.splitlines() if "WBD_M0_TCP_FLOW_FINAL " in l or "WBD_M0_TCP_FLOW_STOP " in l],"pipeline":[l for l in log.splitlines() if "WBD_FEC_MAX_PIPELINE_STOP " in l],"edt":[l for l in log.splitlines() if "WBD_M0_TCP_EDT " in l],"sack_merge":[l for l in log.splitlines() if "WBD_M0_SACK_MERGE " in l][-2:],"ingress":[l for l in log.splitlines() if "WBD_M0_TCP_INGRESS " in l or "V4_PUBLIC_SHARED_TUN_STOP " in l][-8:]}
            region_rows={m[1]:list(map(int,m.groups()[1:])) for m in re.finditer(r"WBD_M0_RECOVERY_REGION leg="+role+r"-middle id=(\d+) waves=(\d+) neighbours=(\d+) bytes=(\d+) early=(\d+)",log)}
            assert bool(region_rows)==(on==9 and not UDP_ONLY),(role,region_rows)
            row["native"][role]["region_last_observed"]=dict(zip(("waves","neighbours","bytes","early"),map(sum,zip(*region_rows.values())))) if region_rows else None
            progress_rows={m[1]:list(map(int,m.groups()[1:])) for m in re.finditer(r"WBD_M0_RECOVERY_PROGRESS leg="+role+r"-middle id=(\d+) first=(\d+) extra=(\d+) deferred=(\d+) converted=(\d+)",log)}
            assert bool(progress_rows)==(on==9 and not UDP_ONLY),(role,progress_rows)
            assert all(extra<=first//10 for first,extra,_,_ in progress_rows.values()),progress_rows
            terminal=set(re.findall(r"WBD_M0_TCP_FLOW_(?:FINAL|STOP) wall_ns=\d+ id=(\d+) leg="+role+r"-middle",log))
            assert set(progress_rows)<=terminal,(role,progress_rows,terminal)
            if role==sender and not UDP_ONLY:assert sum(v[0] for v in progress_rows.values())>=rx["received"],progress_rows
            row["native"][role]["progress_last_observed"]=dict(zip(("first","extra","deferred","converted"),map(sum,zip(*progress_rows.values())))) if progress_rows else None
            sparse_rows={m[1]:list(map(int,m.groups()[1:])) for m in re.finditer(r"WBD_M0_RECOVERY_SPARSE leg="+role+r"-middle id=(\d+) waves=(\d+) segments=(\d+) bytes=(\d+)",log)}
            assert bool(sparse_rows)==(on==9 and not UDP_ONLY),(role,sparse_rows)
            row["native"][role]["sparse_last_observed"]=dict(zip(("waves","segments","bytes"),map(sum,zip(*sparse_rows.values())))) if sparse_rows else None
            pressure_rows={m[1]:list(map(int,m.groups()[1:])) for m in re.finditer(r"WBD_M0_RECOVERY_PRESSURE leg="+role+r"-middle id=(\d+) tightened=(\d+) waves=(\d+) head_bytes=(\d+)",log)}
            assert bool(pressure_rows)==(on==9 and not UDP_ONLY),(role,pressure_rows)
            row["native"][role]["pressure_last_observed"]=dict(zip(("tightened","waves","head_bytes"),map(sum,zip(*pressure_rows.values())))) if pressure_rows else None
            # Preserve actual outer repair receipts, not inferred copies.
            if os.environ.get("H2896_HEAD_WITNESS")=="1":
                head_events=[l for l in log.splitlines() if "WBD_H2872_HEAD " in l]
                row["native"][role]["head_witness_counts"]={stage:sum("stage="+stage+" " in l for l in head_events) for stage in ("rto","generate","m4","m4_ack","watch","auth_ingress","owner_input","paws_reject","seq_reject","insert","ack_emit","ack_input")}
            markers=[l for l in log.splitlines() if "V4_PUBLIC_M2_OUTER role="+role+" " in l]
            row["native"][role]["outer_last_observed"]=dict(re.findall(r"(\w+)=(\d+)",markers[-1])) if markers else None
            credit=[l for l in log.splitlines() if "WBD_M0_WORK_CREDIT_STOP " in l]
            service=[l for l in log.splitlines() if "WBD_M0_WORK_SOURCE_STOP " in l]
            assert credit and service,(role,credit,service)
            assert all("elastic_refill_refused=" not in l for l in credit),(role,credit)
            row["native"][role]["credit_stop"]=credit
            row["native"][role]["source_service"]=service
            row["native"][role]["shared_tun_stop"]=[l for l in log.splitlines() if "V4_PUBLIC_SHARED_TUN_STOP " in l]
        row["netem_observed_bytes_per_app_byte"]=sum(v["bytes"] for v in row["netem_delta"].values())/total
        if not UDP_ONLY:assert all(row["native"][role]["tcp_last_observed"] for role in ("client","server"))
        if MODE=="fixed" and not UDP_ONLY:assert any(re.search(r"depth=2 source_copied=[1-9]\d* repair_copied=[1-9]\d*",l) for l in row["native"][sender]["pipeline"])
        row["status"]="MEASURED_EXACT" if row["udp_accounted"]["receiver_app_qualified"] else "MEASURED_ACCOUNTED_SOCKET_DROPS"
        row["mode"]=MODE
    except Exception as e:
        row["error"]=repr(e)
    finally:
        for p in reversed(procs):
            if p.poll() is None:
                try:h.stop(p)
                except Exception as e:row["cleanup_error"]=repr(e)
        (d/"install").unlink(missing_ok=True)
        h.save(d/"result.json",row)
        print("WBD_LINUX_RECOVERY_PAIR "+json.dumps({k:v for k,v in row.items() if k not in ("tx","rx","qdisc_before","qdisc_after")}),flush=True)
    return row
def main():
    global ROOT,GE0_JITTER,JITTER_SIDE
    order=os.environ["RECOVERY_ORDER"];assert order in ("ABBA","BAAB")
    track=os.environ["H2855_TRACK"];assert track=="work-credit"
    path=os.environ["H2855_PATH"];assert path in ("raw","l4")
    roots={"B":pathlib.Path("product-B").resolve(),"C":pathlib.Path("product-C").resolve()}
    manifests={}
    for variant,root in roots.items():
        m=json.loads((root/"manifest.json").read_text())
        expected=os.environ["SOURCE_B" if variant=="B" else "SOURCE_C"]
        assert m["source_sha"]==expected and m["architecture"]==platform.machine()
        for n in ("wbd-v4-client","wbd-v4-server","libwbd_engine.so"):
            assert hashlib.sha256((root/n).read_bytes()).hexdigest()==m["sha256"][n]
        manifests[variant]=m
    h.save(h.O/"build.json",manifests)
    rows=[]
    try:
        # Same fq setup for both arms; L4 deliberately bypasses it.
        os.environ.pop("WBD_M0_NATIVE_EDT",None)
        h.make()
        for endpoint in (h.C,h.S):
            h.ns(endpoint,"tc","qdisc","replace","dev","wan0","root","fq")
        h.ns(h.T,"tc","qdisc","replace","dev","app0","root","fq")
        for space in (h.C,h.T):h.ns(space,"sysctl","-qw","net.ipv4.tcp_congestion_control=cubic")
        (h.O/"route-key.hex").write_text(hashlib.sha256(("linux-recovery-"+os.environ["GITHUB_RUN_ID"]).encode()).hexdigest()+"\n")
        (h.O/"users.json").write_text(json.dumps({"bench":"DUAL-TCP-FIXTURE"}))
        for n in ("route-key.hex","users.json"):(h.O/n).chmod(0o600)
        h.run("openssl","req","-x509","-newkey","rsa:2048","-sha256","-days","1","-nodes","-out",str(h.O/"cert.pem"),"-keyout",str(h.O/"key.pem"),"-subj","/CN=wbd-h2228.example.test","-addext","subjectAltName=DNS:wbd-h2228.example.test")
        (h.O/"key.pem").chmod(0o600)
        direction=os.environ["H2831_DIRECTION"];loss=int(os.environ["H2831_LOSS"])
        assert path=="l4" and MODE in ("normal","fixed","auto","game2","game4","game2-fec","game4-fec") and loss in (0,5)
        for arm in order:
            variant="B" if arm=="A" else "C";GE0_JITTER=True;JITTER_SIDE="forward"
            carrier="l4"
            ROOT=roots[variant]
            on=9
            rows.append(leg(len(rows),direction,loss,on,variant,carrier))
            h.save(h.O/"summary.json",{"sources":manifests,"fixture_source":os.environ["GITHUB_SHA"],"order":order,"track":track,"rows":rows})
        assert all(r["status"]=="MEASURED_EXACT" for r in rows),"one or more incomplete periods"
    finally:
        for n in ("route-key.hex","users.json","key.pem","cert.pem"):(h.O/n).unlink(missing_ok=True)
        for n in reversed(h.N):subprocess.run(["ip","netns","del",n],check=False)
if __name__=="__main__":
    if len(sys.argv)>1 and sys.argv[1]=="udp":
        udp_peer(*sys.argv[2:])
    elif len(sys.argv)>1:peer(sys.argv[2],sys.argv[3])
    else:main()
