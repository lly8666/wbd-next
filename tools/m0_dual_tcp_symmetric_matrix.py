#!/usr/bin/env python3
"""Real native Linux paired upload/download. Existing namespace and app exchange fixtures."""
import hashlib,json,os,pathlib,re,socket,subprocess,sys,time,threading
from m0_winxdp_pressure_tcp import active,exchange

HOST="198.18.77.2"
PORT=5402
def peer(role,direction,seconds,streams=1):
    if streams!=1:
        # Diagnostic-only independent TCP flows. Each flow keeps its own
        # exact bytes/hash/EOF. This is not single-flow acceptance.
        from concurrent.futures import ThreadPoolExecutor
        rows=[None]*streams
        def exchange_one(s,index):
            with s:
                s.setsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF,67108864)
                s.setsockopt(socket.SOL_SOCKET,socket.SO_SNDBUF,16777216)
                s.settimeout(40)
                if role=="origin":
                    index=s.recv(1)[0]
                    assert 0<=index<streams
                    s.sendall(b"R")
                else:
                    s.sendall(bytes([index]))
                    assert s.recv(1)==b"R"
                rows[index]=exchange(s,seconds,0,*active(direction,role=="client"),False)
        os.environ["WBD_W3_WEAK_MATRIX"]="1"
        with ThreadPoolExecutor(max_workers=streams) as pool:
            if role=="origin":
                with socket.socket() as listener:
                    listener.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)
                    listener.bind((HOST,PORT));listener.listen(streams);listener.settimeout(90)
                    print("SOURCE_READY",flush=True)
                    jobs=[pool.submit(exchange_one,listener.accept()[0],None) for _ in range(streams)]
                    for job in jobs:job.result()
            else:
                def connect_one(index):
                    exchange_one(socket.create_connection((HOST,PORT),timeout=40),index)
                jobs=[pool.submit(connect_one,i) for i in range(streams)]
                for job in jobs:job.result()
        assert all(r is not None for r in rows)
        print(json.dumps({"flows":rows}),flush=True)
        assert all(r["rx_end"]=="eof" and not r["errors"] for r in rows)
        return
    def work(s):
        s.setsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF,67108864)
        s.setsockopt(socket.SOL_SOCKET,socket.SO_SNDBUF,16777216)
        s.settimeout(40)
        if role=="origin":
            assert s.recv(1)==b"L"
            s.sendall(b"R")
        else:
            s.sendall(b"L")
            assert s.recv(1)==b"R"
        if os.environ.get("WBD_M0_FIXTURE_LOAD_GO"):
            from m0_udp_up_capacity import await_load_gate
            await_load_gate()
        os.environ["WBD_W3_WEAK_MATRIX"]="1"
        rotation=os.environ.get("WBD_W3_ROTATION_STRESS")=="1"
        paced=int(os.environ.get("DUAL_MATRIX_GAME4_DIAG_TCP_MBPS","0"))
        rate=paced or (int(os.environ.get("WBD_W3_STRESS_TCP_MBPS","25")) if rotation else 0)
        result=exchange(s,seconds,rate,*active(direction,role=="client"),rotation,app_pacing=bool(paced))
        print(json.dumps(result),flush=True)
        assert result["rx_end"]=="eof" and not result["errors"]
    if role=="origin":
        with socket.socket() as listener:
            listener.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)
            listener.bind((HOST,PORT));listener.listen(1);listener.settimeout(90)
            print("SOURCE_READY",flush=True)
            s,_=listener.accept()
            with s:work(s)
    else:
        with socket.create_connection((HOST,PORT),timeout=40) as s:work(s)

def udp_primary_peer(role,direction,lease,gate):
    # Native source-locked UDP socket, connected before the qdisc gate. It
    # also supports the single scoped ARM Normal mixed audit on this gate.
    from m0_udp_up_capacity import (PORT as udp_port, REQUEST, RATE, SECONDS, COUNT,
                                    ROUTED_TAIL_S, await_load_gate, send_connected, receive_bound)
    assert role in ("client","origin") and direction in ("up","down")
    client=role=="client"
    sender=(direction=="up")==client
    local=(lease,udp_port+1) if client else (HOST,udp_port)
    expected=(HOST,udp_port) if client else ("198.18.77.1",udp_port+1)
    with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as s:
        s.setsockopt(socket.SOL_SOCKET,socket.SO_SNDBUF if sender else socket.SO_RCVBUF,
                     1024*1024 if sender else 4*1024*1024)
        s.settimeout(100)
        s.bind(local)
        if not client:print("UDP_READY",flush=True)
        if not client and direction=="down":
            req,src=s.recvfrom(64)
            assert req==REQUEST and src==expected,(req,src)
        s.connect(expected)
        if client and direction=="down":assert s.send(REQUEST)==len(REQUEST)
        await_load_gate()
        gate_ns=int(pathlib.Path(gate).read_text(encoding="ascii"))
        pause=gate_ns-time.monotonic_ns()
        if pause>0:time.sleep(pause/1e9)
        s.settimeout(2 if sender else .5)
        report=send_connected(s,HOST,seconds=SECONDS,rate_bps=RATE,second_bins=True) if sender else receive_bound(
            s,HOST,count_limit=COUNT,routed_window=(gate_ns/1e9,SECONDS,RATE,ROUTED_TAIL_S))
        print(json.dumps({**report,"native_gate_ns":gate_ns,"fixture_local":s.getsockname(),"fixture_peer":s.getpeername()}),flush=True)

def tc_text_stats(raw,kind,handle):
    # HTB's tc class dump on the hosted iproute2 did not produce
    # parseable JSON. Use the normal stats display, keep it verbatim
    # in the receipt, and identify exactly the requested class/leaf.
    prefix=re.escape(kind+" "+handle)
    block=re.search(r"(?m)^"+prefix+r"(?:[ \t]|$)[^\n]*(?:\n(?!class |qdisc )[^\n]*)*",raw)
    if block is None:raise ValueError("missing tc statistics for "+kind+" "+handle+": "+raw)
    s=block.group()
    sent=re.search(r"Sent\s+(\d+)\s+bytes\s+(\d+)\s+pkt\s+\(dropped\s+(\d+),\s*overlimits\s+(\d+)\s+requeues\s+(\d+)\)",s)
    if sent is None:raise ValueError("missing Sent counters: "+s)
    result=dict(zip(("bytes","packets","drops","overlimits","requeues"),map(int,sent.groups())))
    backlog=re.search(r"backlog\s+(\S+)\s+(\d+)p",s)
    if backlog:result.update(backlog=backlog.group(1),qlen=int(backlog.group(2)))
    return result

def main():
    import m0_dual_rust_tcp_local as h
    mode=os.environ["DUAL_MATRIX_MODE"];direction=os.environ["DUAL_MATRIX_DIRECTION"]
    loss=int(os.environ["DUAL_MATRIX_LOSS"]);platform=os.environ.get("DUAL_PLATFORM_AB")=="1"
    rotation=os.environ.get("WBD_W3_ROTATION_STRESS")=="1"
    rotate=rotation and os.environ.get("WBD_W3_STRESS_ROTATE","1")=="1"
    seconds=int(os.environ.get("WBD_W3_STRESS_SECONDS","360")) if rotation else (120 if platform or not loss else 180)
    from m0_dual_tcp_lane_stress_udp import pair as stress_udp_pair
    from m0_udp_up_capacity import account as udp_up_account, SECONDS as UDP_SECONDS, SIZE as UDP_SIZE, RATE as UDP_RATE
    final_workload=os.environ.get("DUAL_MATRIX_FINAL_NATIVE","")
    repair_audit=os.environ.get("DUAL_MATRIX_REPAIR_AUDIT","")
    if repair_audit:
        assert repair_audit in ("on","off") and platform and final_workload=="mixed" and not rotation
    game4_copy_trial=os.environ.get("DUAL_MATRIX_GAME4_COPY_AB")=="1"
    game4_copy_arm=os.environ.get("DUAL_MATRIX_GAME4_COPY_ARM")=="1"
    game4_copy_both=os.environ.get("DUAL_MATRIX_GAME4_COPY_BOTH")=="1"
    paced=int(os.environ.get("DUAL_MATRIX_GAME4_DIAG_TCP_MBPS","0"))
    game_copy_ge20=os.environ.get("DUAL_MATRIX_GAME_COPY_GE20")=="1"
    game_copy_ge5=os.environ.get("DUAL_MATRIX_GAME_COPY_GE5")=="1"
    game_copy_ge20_reverse=os.environ.get("DUAL_MATRIX_GAME_COPY_GE20_REVERSE")=="1"
    if game_copy_ge20_reverse:assert game_copy_ge20 and not game_copy_ge5 and not paced
    game_copy_ge5_reverse=os.environ.get("DUAL_MATRIX_GAME_COPY_GE5_REVERSE")=="1"
    if game_copy_ge5_reverse:assert game_copy_ge5 and not game_copy_ge20 and not game_copy_ge20_reverse and not paced
    game_copy_reverse=game_copy_ge20_reverse or game_copy_ge5_reverse
    game_copy_ge_sweep=game_copy_ge20 or game_copy_ge5
    game_copy_ge5_matched=game_copy_ge5 and paced==50
    game_copy_off_both=os.environ.get("DUAL_MATRIX_GAME_COPY_OFF_BOTH")=="1"
    game_copy_off_reverse=os.environ.get("DUAL_MATRIX_GAME_COPY_OFF_REVERSE")=="1"
    if game_copy_off_reverse:assert game_copy_off_both
    if game4_copy_both and not game_copy_ge_sweep and not game_copy_off_both:assert game4_copy_trial and (mode,loss,paced)==("game4fixed",10,25) and direction in ("up","down")
    paced_direction=direction if game4_copy_both else "down"
    if paced:assert game4_copy_trial and direction==paced_direction and (paced==25 if not game_copy_ge_sweep else game_copy_ge5_matched and not game_copy_ge20 and game4_copy_both and not game4_copy_arm)
    game2_copy_trial=os.environ.get("DUAL_MATRIX_GAME2_COPY_AB")=="1"
    game_copy_trial=game4_copy_trial or game2_copy_trial
    game2_copy_both=os.environ.get("DUAL_MATRIX_GAME2_COPY_BOTH")=="1"
    game_copy_both=game2_copy_both or game4_copy_both
    game2_copy_arm=os.environ.get("DUAL_MATRIX_GAME2_COPY_ARM")=="1"
    game_copy_lanes=4 if game4_copy_trial else 2
    game2_off_direction,game4_off_direction=("down","up") if game_copy_off_reverse else ("up","down")
    game_copy_off=game_copy_trial and (mode,direction,loss)==(("game4off",game4_off_direction,0) if game4_copy_trial else ("game2off",game2_off_direction,0))
    game_copy_primary_udp=os.environ.get("DUAL_MATRIX_GAME_COPY_PRIMARY_UDP")=="1"
    arm_outer_timed_udp=os.environ.get("DUAL_MATRIX_ARM_OUTER_TIMED_UDP")=="1"
    if arm_outer_timed_udp:
        assert (os.uname().machine,mode,loss,direction,final_workload,repair_audit)==("aarch64","fixed",20,"down","mixed","on")
        assert platform and not game_copy_trial and not game_copy_primary_udp
    timed_udp_fixture=game_copy_primary_udp or arm_outer_timed_udp
    game_copy_primary_udp_arm=os.environ.get("DUAL_MATRIX_GAME_COPY_PRIMARY_UDP_ARM")=="1"
    game_copy_primary_udp_reverse=os.environ.get("DUAL_MATRIX_GAME_COPY_PRIMARY_UDP_REVERSE")=="1"
    if game_copy_primary_udp_arm or game_copy_primary_udp_reverse:assert game_copy_primary_udp
    if game_copy_off_both:
        assert game_copy_off and final_workload=="mixed" and not (game_copy_ge_sweep or game_copy_reverse or game_copy_primary_udp or paced)
        assert (mode,direction,game2_copy_trial,game4_copy_trial,game2_copy_both,game4_copy_both) in (
            ("game2off",game2_off_direction,True,False,True,False),
            ("game4off",game4_off_direction,False,True,False,True),
        )
        assert not (game2_copy_arm if game4_copy_trial else game4_copy_arm)
    elif game_copy_primary_udp:
        assert (loss,final_workload,UDP_RATE)==(20,"udp",400_000_000) and not (game_copy_ge_sweep or game_copy_reverse or game_copy_both or paced)
        game2_udp_dir,game4_udp_dir=("down","up") if game_copy_primary_udp_reverse else ("up","down")
        assert (mode,direction,game2_copy_trial,game4_copy_trial) in (("game2fixed",game2_udp_dir,True,False),("game4fixed",game4_udp_dir,False,True))
        assert (game2_copy_arm,game4_copy_arm)==(game_copy_primary_udp_arm and game2_copy_trial,game_copy_primary_udp_arm and game4_copy_trial)
    elif game_copy_ge_sweep:
        assert (loss,game_copy_ge5,game_copy_ge20) in ((5,True,False),(20,False,True)) and (not paced or game_copy_ge5_matched)
        assert (mode,direction,game2_copy_trial,game4_copy_trial,game2_copy_both,game4_copy_both) in (
            ("game2fixed","down" if game_copy_reverse else "up",True,False,True,False),
            ("game4fixed","up" if game_copy_reverse else "down",False,True,False,True),
        )
        assert not (game2_copy_arm if game4_copy_trial else game4_copy_arm)
    else:
        if game4_copy_arm:
            assert game4_copy_trial and ((game_copy_off and not game4_copy_both and not paced) or (paced==25 and (direction,loss)==(paced_direction,10)))
        if game2_copy_both or game2_copy_arm:
            assert game_copy_trial and not game4_copy_trial
            assert (game_copy_off and game2_copy_arm and not game2_copy_both) or (loss==10 and (direction=="down" or (game2_copy_both and direction=="up")))
    if game_copy_trial:
        expected_arch="aarch64" if game2_copy_arm or game4_copy_arm else "x86_64"
        assert platform and os.uname().machine==expected_arch and (mode==f"game{game_copy_lanes}fixed" or game_copy_off) and final_workload==("udp" if game_copy_primary_udp else "mixed")
        assert game_copy_primary_udp or game_copy_ge_sweep or game_copy_off or (direction,loss) in ((("up",10),("down",10)) if game4_copy_trial or game2_copy_arm or game2_copy_both else (("up",0),("down",10)))
    final_udp_owner_diag=os.environ.get("DUAL_MATRIX_FINAL_UDP_OWNER_DIAG")=="1"
    final_udp=final_workload in ("udp","mixed")
    game_tx_steady=os.environ.get("DUAL_MATRIX_GAME_TX_STEADY")=="1"
    udp_up=os.environ.get("DUAL_MATRIX_UDP_UP")=="1"
    udp_only=udp_up or final_workload=="udp"
    if udp_up:
        assert platform and not rotation and not loss and mode in ("fixed","normal") and direction in ("up","down")
        seconds=UDP_SECONDS
    if final_workload:
        assert final_workload in ("tcp","udp","mixed") and platform and os.environ.get("DUAL_MATRIX_NATIVE_HOST")=="1" and not rotation and not udp_up
        assert mode in ("normal","fixed","game2off","game2fixed","game4off","game4fixed") and direction in ("up","down") and loss in (0,5,10,20)
        seconds=UDP_SECONDS
    arch_trial=os.environ.get("DUAL_ARCH_TRIAL","")
    arch_mixed=os.environ.get("DUAL_ARCH_MIXED")=="1"
    arch_l4_dual=os.environ.get("DUAL_ARCH_L4_DUAL")=="1"
    if arch_l4_dual:assert arch_trial=="l4" and arch_mixed and mode=="fixed" and direction in ("up","down")
    arch_l4_dual_ge10=os.environ.get("DUAL_ARCH_L4_DUAL_GE10")=="1"
    if arch_l4_dual_ge10:assert arch_l4_dual and loss==10 and not os.environ.get("DUAL_MATRIX_DAMAGE")
    xsk_slots=int(os.environ.get("DUAL_ARCH_XSK_SLOTS","256"))
    l7_l4=os.environ.get("DUAL_ARCH_L7_L4")=="1"
    if arch_trial=="l7":assert mode=="fixed" and direction=="up" and xsk_slots in (16,256)
    if arch_mixed:assert arch_trial in ("l4","l5","l6","l7") and not udp_up and not rotation and (not loss or arch_l4_dual_ge10)
    if arch_trial:
        assert arch_trial in ("l1","l2","l3","l4","l5","l6","l7") and platform and (udp_up or arch_trial in ("l3","l4","l5","l6","l7")) and not rotation and (not loss or arch_l4_dual_ge10)
        if arch_trial in ("l3","l5","l6","l7"):assert direction=="up" and mode in ("normal","fixed")
        if arch_trial=="l4":assert mode in ("normal","fixed")
        arch_base=pathlib.Path(os.environ["DUAL_ARCH_BASELINE_BUNDLE"]).resolve()
        arch_base_identity=json.loads((arch_base/"manifest.json").read_text())
        assert arch_base_identity["source_sha"]==os.environ["BASELINE_SOURCE"]
        if arch_l4_dual:assert arch_base==pathlib.Path(os.environ["DUAL_PLATFORM_BUNDLE"]).resolve()
    trace=os.environ.get("DUAL_FEC_TRACE")=="1"
    udp_identity=os.environ.get("DUAL_GAME4_UDP_IDENTITY")=="1"
    internet=rotation or os.environ.get("DUAL_MATRIX_DAMAGE")=="internet"
    auto_gap=os.environ.get("DUAL_MATRIX_AUTO_GAP")=="1"
    pipeline=int(os.environ.get("DUAL_FEC_PIPELINE_ABBA","0"))
    reuse=os.environ.get("DUAL_FEC_PIPELINE_REUSE_ABBA")=="1"
    quality=os.environ.get("DUAL_FEC_QUALITY_CASE","")
    depths=tuple(map(int,os.environ.get("DUAL_FEC_QUALITY_DEPTHS","0,2").split(",")))
    wire_cap=int(os.environ.get("DUAL_FEC_WIRE_CAP_MBPS","0"))
    profiles=tuple(map(int,os.environ.get("DUAL_FEC_QUALITY_PROFILES","6,6").split(",")))
    profile_ab=profiles!=(6,6)
    fec_diag=profile_ab or os.environ.get("DUAL_FEC_QUALITY_DIAG")=="1"
    if profile_ab:assert quality and mode in ("fixed","auto") and pipeline and len(profiles)==2 and all(0<=p<=6 for p in profiles) and all(d in (0,1,2) for d in depths)
    if reuse:assert profiles[0]==profiles[1]
    if reuse:assert pipeline in (1,2)
    if pipeline:assert pipeline in (1,2) and platform and mode in ("fixed","auto") and rotation and not rotate and direction=="duplex" and (quality or loss==20)
    cold_ab=os.environ.get("DUAL_FEC_COLD_SNDBUF_AB")=="1"
    if cold_ab:assert quality=="cap-ge20-high" and not reuse and depths==(0,0) and profiles==(4,4)
    native_direction=os.environ.get("DUAL_MATRIX_NATIVE_DIRECTION_ABBA")=="1"
    if native_direction:assert platform and not rotation and not loss and (mode=="fixed" or (udp_up and mode=="normal")) and not pipeline
    downlink_capacity=os.environ.get("DUAL_MATRIX_DOWNLINK_CAPACITY")=="1"
    downlink_profile=os.environ.get("DUAL_MATRIX_DOWNLINK_PROFILE")=="1"
    if downlink_capacity:assert platform and not rotation and not loss and direction=="down" and not pipeline
    if downlink_profile:assert downlink_capacity
    downlink_cipher=os.environ.get("DUAL_MATRIX_DOWNLINK_CIPHER")=="1"
    if downlink_cipher:assert downlink_capacity and not downlink_profile
    if final_workload:assert not (arch_trial or native_direction or downlink_capacity or internet or wire_cap or auto_gap or pipeline)
    shared_fixture=platform or auto_gap
    candidate_mode=mode
    reference_mode=os.environ.get("DUAL_MATRIX_REFERENCE_MODE",mode)
    if quality:assert pipeline and len(depths)==2 and (reuse or depths[0]!=depths[1] or profiles[0]!=profiles[1] or cold_ab or reference_mode!=candidate_mode)
    auto_reference=reference_mode=="auto" and bool(pipeline)
    outer_profile=final_workload or arch_mixed or udp_up or native_direction or downlink_capacity or bool(quality) or os.environ.get("DUAL_MATRIX_OUTER_PROFILE")=="1" or reference_mode!=candidate_mode
    delay_ms=200
    o=h.O;rows=[]
    def qdisc():
        return {dev:next(q for q in json.loads(h.ns(h.R,"tc","-s","-j","qdisc","show","dev",dev)) if q["kind"]=="netem") for dev in ("rc0","rs0")}
    def outer_link():
        return {role:json.loads(h.ns(space,"ip","-s","-j","link","show","dev","wan0"))[0]["stats64"] for role,space in (("client",h.C),("server",h.S))}
    # Independent sender-side rate shaper BEFORE router loss/delay.
    # Retain fq as the leaf so the existing product pacing mechanism still
    # has the same scheduling interface. Queue loss is measured separately.
    def wire_shaper(on):
        if not wire_cap:return
        for space in (h.C,h.S):
            if on:
                rate=str(wire_cap)+"mbit"
                h.ns(space,"tc","qdisc","replace","dev","wan0","root","handle","1:","htb","default","10")
                h.ns(space,"tc","class","replace","dev","wan0","parent","1:","classid","1:10","htb",
                     "rate",rate,"ceil",rate,"burst","64kb","cburst","64kb")
                h.ns(space,"tc","qdisc","replace","dev","wan0","parent","1:10","handle","10:","fq",
                     "limit","1024","flow_limit","1024")
            else:h.ns(space,"tc","qdisc","replace","dev","wan0","root","fq")
    def wire_shaper_snapshot(row,label):
        snapshot={}
        row["wire_shaper_"+label]=snapshot
        for role,space in (("client",h.C),("server",h.S)):
            receipt={}
            snapshot[role]=receipt
            receipt["class_text"]=h.ns(space,"tc","-s","class","show","dev","wan0")
            receipt["qdisc_text"]=h.ns(space,"tc","-s","qdisc","show","dev","wan0")
            receipt["monotonic_ns"]=time.monotonic_ns()
            receipt["class"]=tc_text_stats(receipt["class_text"],"class htb","1:10")
            receipt["fq"]=tc_text_stats(receipt["qdisc_text"],"qdisc fq","10:")
            assert "qlen" in receipt["fq"] and "backlog" in receipt["fq"]
        return snapshot
    def shape(on, dynamic_loss=None):
        for dev in ("rc0","rs0"):
            args=["tc","qdisc","change" if dynamic_loss is not None else "replace","dev",dev,"root","netem","delay",str(delay_ms)+"ms" if on else "0ms"]
            scene_loss=5 if quality=="asymmetric" and dev=="rc0" else loss
            if quality=="auto-dynamic":scene_loss=0 if dynamic_loss is None else dynamic_loss
            if on and quality=="auto-dynamic" and scene_loss==0:
                args+=["50ms","50%","distribution","paretonormal","loss","0%"]
            elif on and quality=="blackout":
                args+=["50ms","50%","distribution","paretonormal","loss","0%"]
            elif on and quality=="iid":
                args+=["50ms","50%","distribution","paretonormal","loss",str(scene_loss)+"%"]
            elif on and scene_loss and internet:
                # GE stationary loss = (p*90% + r*0.1%)/(p+r).
                recovery=5 if quality=="ge-long" else 25
                p=recovery*(scene_loss-0.1)/(90-scene_loss)
                args+=["50ms","50%","distribution","paretonormal","loss","gemodel",f"{p:.8f}%",f"{recovery}%","90%","0.1%"]
            elif on and loss and platform:
                p=25*(loss-0.1)/(90-loss)
                args+=["20ms","50%","distribution","paretonormal","loss","gemodel",f"{p:.8f}%","25%","90%","0.1%"]
            else:
                if on and loss:args+=["20ms","distribution","normal"]
                args+=["loss",str(loss if on else 0)+"%"]
            args+=["limit","262144"]
            h.ns(h.R,*args)
    def cpu(p):
        stat=pathlib.Path(f"/proc/{p.pid}/stat").read_text().split(") ",1)[1].split()
        return {"start_ticks":int(stat[19]),"ticks":int(stat[11])+int(stat[12]),"hz":os.sysconf("SC_CLK_TCK"),"exe":os.readlink(f"/proc/{p.pid}/exe")}
    def runner_capacity():
        # Boundary samples only. Distinguish VM capacity from product cost.
        stat=pathlib.Path("/proc/stat").read_text().splitlines()
        raw={}
        for path in ("/proc/pressure/cpu","/sys/fs/cgroup/cpu.max","/sys/fs/cgroup/cpu.stat"):
            p=pathlib.Path(path)
            raw[path]=p.read_text() if p.exists() else None
        return {"monotonic_ns":time.monotonic_ns(),"affinity":sorted(os.sched_getaffinity(0)),
                "cpu_count":os.cpu_count(),"cpu_ticks":[x for x in stat if re.match(r"^cpu(?:\d+)? ",x)],
                "pressure_and_quota":raw}
    def thread_cpu(p, runnable=False):
        # Fixture boundary snapshots only; exited threads are not included.
        tasks={}
        for task in pathlib.Path(f"/proc/{p.pid}/task").iterdir():
            try:
                stat=(task/"stat").read_text()
                prefix,rest=stat.rsplit(") ",1)
                a=rest.split()
                tasks[task.name]={"name":prefix.split(" (",1)[1],"start_ticks":int(a[19]),"ticks":int(a[11])+int(a[12])}
                if runnable:
                    sched=task/"schedstat"
                    tasks[task.name]["schedstat_run_wait_slices"]=list(map(int,sched.read_text().split())) if sched.exists() else None
            except FileNotFoundError:
                continue
        return tasks
    def game_tx_sample(p):
        tid,=(tid for tid,t in thread_cpu(p).items() if t["name"]=="wbd-v4-game-tx")
        task=pathlib.Path(f"/proc/{p.pid}/task/{tid}")
        stat=(task/"stat").read_text().rsplit(") ",1)[1].split()
        sched=task/"schedstat"
        return {"monotonic_ns":time.monotonic_ns(),"tid":int(tid),"start_ticks":int(stat[19]),
                "user_ticks":int(stat[11]),"system_ticks":int(stat[12]),
                "schedstat_run_wait_slices":list(map(int,sched.read_text().split())) if sched.exists() else None,
                "wan_tx":outer_link()["client"]["tx"]}
    def record_udp_tx_owner(server, d, perf):
        prefix="V4_PUBLIC_M4_EXTERNAL_STAGE_DIAG role=server "
        last=next((l for l in reversed((d/"server.log").read_text().splitlines()) if l.startswith(prefix)), "")
        if not last:return {"status":"NOT_RUN_NO_TX_ROLE_CLOCK"}
        sample={k:int(v) for k,v in re.findall(r"(\w+)=(\d+)",last)}
        tasks=thread_cpu(server, runnable=True)
        age=time.monotonic_ns()-sample["mono_ns"]
        cpu=sample["tx_worker_cpu_ns"]
        candidates=[(tid,t) for tid,t in tasks.items() if t["name"]=="wbd-original-m4" and
                    (rt:=t.get("schedstat_run_wait_slices")) and abs(rt[0]-cpu)<=age+200_000_000]
        if not (0<=age<=1_000_000_000 and cpu>=5_000_000_000 and len(candidates)==1):
            return {"status":"NOT_RUN_TX_TID_UNPROVEN","role_clock_ns":cpu,"sample_age_ns":age}
        tid,task=candidates[0]
        with (d/"udp-owner-tx-record.log").open("w") as log:
            rc=subprocess.run([perf,"record","-e","cpu-clock","-F","99","-t",tid,
                "-o",str(d/"udp-owner-tx.perf"),"--","sleep","10"],stdout=log,stderr=subprocess.STDOUT).returncode
        after=thread_cpu(server, runnable=True).get(tid,{})
        return {"status":"RECORDED" if rc==0 and after.get("start_ticks")==task["start_ticks"] else "NOT_USABLE",
                "tid":int(tid),"perf_rc":rc,"role_clock_ns":cpu,"sample_age_ns":age,
                "before":task,"after":after}
    def bare_downlink(label):
        # Same WAN veth/router, bypass product and origin TCP proxy.
        # This is a host/fixture reference, not a FEC physical-rate promise.
        d=o/("bare-"+label);d.mkdir()
        p=None;row={"label":label,"added_rtt_ms":2*delay_ms,"status":"INCOMPLETE"}
        try:
            shape(True);row["qdisc_before"]=qdisc()
            p=h.spawn(h.S,d/"server.log","iperf3","-s","-1","-p","5201")
            h.until(p,lambda:":5201 " in h.ns(h.S,"ss","-ltn"))
            # Use the original namespace TCP autotuning. H2746 iperf
            # rejected the forced 16M socket option before any transfer.
            # Preserve raw stdout/stderr even if the reference fails.
            cmd=["ip","netns","exec",h.C,"iperf3","-c","10.248.82.2","-p","5201","-R","-P","4","-t","30","-O","5","-J"]
            run=subprocess.run(cmd,capture_output=True,text=True,timeout=60)
            (d/"iperf.json").write_text(run.stdout)
            (d/"iperf.stderr").write_text(run.stderr)
            row["iperf_rc"]=run.returncode
            assert run.returncode==0
            result=json.loads(run.stdout);p.wait(timeout=10)
            row["qdisc_after"]=qdisc()
            row["received_mbps"]=result["end"]["sum_received"]["bits_per_second"]/1e6
            row["netem_drops"]={dev:row["qdisc_after"][dev]["drops"]-row["qdisc_before"][dev]["drops"] for dev in row["qdisc_after"]}
            assert p.returncode==0 and row["received_mbps"]>0 and all(v==0 for v in row["netem_drops"].values())
            row["status"]="MEASURED_EXACT"
        except Exception as ex:row["error"]=repr(ex)
        finally:
            if p and p.poll() is None:h.stop(p)
            shape(False)
            h.save(d/"result.json",row)
        return row
    try:
        h.make()
        for space in (h.C,h.S):h.ns(space,"tc","qdisc","replace","dev","wan0","root","fq")
        if shared_fixture:
            h.ns(h.T,"tc","qdisc","replace","dev","app0","root","fq")
            for space in (h.C,h.T):h.ns(space,"sysctl","-qw","net.ipv4.tcp_congestion_control=cubic")
        (o/"route-key.hex").write_text(hashlib.sha256(("H2649-"+os.environ["GITHUB_RUN_ID"]).encode()).hexdigest()+"\n")
        (o/"users.json").write_text(json.dumps({"bench":"DUAL-TCP-FIXTURE"}))
        for name in ("route-key.hex","users.json"):(o/name).chmod(0o600)
        h.run("openssl","req","-x509","-newkey","rsa:2048","-sha256","-days","1","-nodes","-keyout",str(o/"key.pem"),"-out",str(o/"cert.pem"),"-subj","/CN=wbd-h2228.example.test","-addext","subjectAltName=DNS:wbd-h2228.example.test")
        (o/"key.pem").chmod(0o600)
        # Independent cases have opposite order across direction/loss; no cross-runner rate comparison.
        order=["B"] if platform else (["B","C"] if (direction=="up")!=(loss==3) else ["C","B"])
        if not platform and os.environ.get("DUAL_MATRIX_REPEAT")=="1":
            order=order+order[::-1]
        if auto_gap and not platform:
            assert rotation and mode==reference_mode=="auto" and direction=="duplex" and loss==20
            order=["C","B"] if os.environ.get("DUAL_MATRIX_AUTO_GAP_REVERSE")=="1" else ["B","C"]
        if pipeline:order=["B","C","C","B"]
        if native_direction:order=["B"]*4
        if game_copy_trial:order=["C"] if game_copy_primary_udp or repair_audit else ["B","C"]
        if arch_trial:order=["C","B","B","C"] if os.uname().machine=="aarch64" else ["B","C","C","B"]
        capacity_cases=([("fixed",400,1),("normal",400,1)] if downlink_profile else [("fixed",400,1),("normal",400,1),("fixed",20,1),("fixed",400,4),("normal",400,1),("fixed",400,1)]) if downlink_capacity else []
        if downlink_cipher:capacity_cases=[("fixed",400,1)]*4
        bare=[]
        if downlink_capacity:
            order=["B"]*len(capacity_cases)
            delay_ms=200
            bare.append(bare_downlink("before"))
        for i,arm in enumerate(order):
            if native_direction:direction=(("up","down","down","up") if udp_up and os.uname().machine=="aarch64" else ("down","up","up","down"))[i]
            if auto_gap and not platform:rotate=arm=="C"
            mode=reference_mode if arm=="B" else candidate_mode
            streams=1
            if downlink_capacity:
                mode,rtt,streams=capacity_cases[i]
                delay_ms=rtt//2
            game=mode.startswith("game");kind=mode[:5] if game else {"normal":"normal","fixed":"fec-fixed","auto":"fec-auto"}[mode]
            final_copy=bool(final_workload and not game)
            game_copy=game_copy_trial and arm=="C"
            both_copy=final_copy or (arch_l4_dual and arm=="C")
            profile=profiles[arm=="C"]
            flags=["--mode",kind]+(["--game-fec","fixed6" if mode.endswith("fixed") else "off"] if game else ["--fec-profile",str(profile)] if mode=="fixed" else [])
            d=o/("case-"+str(i));d.mkdir()
            root=pathlib.Path(os.environ["DUAL_PIPELINE_BASELINE_BUNDLE"] if reuse and arm=="B" else os.environ["DUAL_PLATFORM_BUNDLE"] if platform else ("linux-matrix-baseline" if arm=="B" else "linux-matrix-candidate")).resolve()
            if arch_trial and arch_trial not in ("l3","l4","l5","l6","l7") and arm=="B":root=arch_base
            identity=json.loads((root/"manifest.json").read_text())
            expected=os.environ["BASELINE_SOURCE"] if reuse and arm=="B" else (os.environ["CANDIDATE_SOURCE"] if platform else (os.environ["BASELINE_SOURCE"] if arm=="B" else os.environ.get("CANDIDATE_SOURCE",os.environ["GITHUB_SHA"])))
            if arch_trial and arch_trial not in ("l3","l4","l5","l6","l7") and arm=="B":expected=os.environ["BASELINE_SOURCE"]
            assert identity["source_sha"]==expected
            row={"arm":arm,"mode":mode,"direction":direction,"loss_pct":loss,"seconds":seconds,"identity":identity,"status":"INCOMPLETE"}
            row["fec_trace"]=trace and arm=="C"
            if native_direction or udp_up or arch_mixed or final_workload:row.update(added_rtt_ms=400,streams=1,fec_pipeline=2 if mode=="fixed" else 0)
            if final_workload:
                assert mode==candidate_mode and profile==6
                row.update(workload=final_workload,architecture=os.uname().machine,arch_scope="both-endpoint COPY" if final_copy else "RAW Game; L4 unsupported",
                           udp_offer_target_mbps=UDP_RATE/1e6 if final_udp else None,damage_scope="steady-state business only")
            if game_copy_trial:
                game_sender="client" if direction=="up" else "server"
                game_receiver="server" if direction=="up" else "client"
                game_copy_roles=("client","server") if game_copy_both else (game_sender,)
                copy_scope="both-endpoint COPY" if game_copy_both else f"{game_sender} business COPY; {game_receiver} RAW"
                row.update(arch_scope=copy_scope if game_copy else "both-endpoint RAW",rotation_interval="0s")
            if arch_mixed:row.update(protocol="tcp-with-udp-echo",udp_pps=100,udp_payload_size=128,udp_probe_seconds=seconds+40)
            if udp_up:row.update(protocol="udp-"+direction,payload_size=UDP_SIZE,rate_mbps=UDP_RATE/1e6)
            if downlink_capacity:
                row.update(capacity_case=f"{mode}-{2*delay_ms}ms-{streams}flow",added_rtt_ms=2*delay_ms,streams=streams,fec_pipeline=2 if mode=="fixed" else 0)
            if downlink_cipher:
                row["record_cipher"]=("chacha20-poly1305","aes-128-gcm","aes-128-gcm","chacha20-poly1305")[i]
            if pipeline:row["fec_pipeline"]=depths[arm=="C"] if quality else (pipeline if reuse or arm=="C" else 0)
            if reuse:row["pipeline_workspace_reuse"]=arm=="C"
            if quality:
                row["quality_case"]=quality
                row["comparison_depths"]=depths
                row["comparison_profiles"]=profiles
                row["fec_profile"]=profile if mode=="fixed" else None
                row["udp_pps"]=int(os.environ.get("WBD_W3_STRESS_UDP_PPS","625"))
                row["udp_size"]=int(os.environ.get("WBD_W3_STRESS_UDP_SIZE","1000"))
            row["damage_profile"]="GE-paretonormal-50ms-correlated" if internet and loss else ("platform-GE" if platform and loss else ("IID-normal-20ms" if loss else "zero-loss"))
            if quality:row["damage_profile"]=quality
            if wire_cap:
                row["wire_cap_mbps_each_direction"]=wire_cap
                row["wire_cap_location"]="sender wan0 HTB before router netem, fq leaf 1024 packets"
            if platform:
                row["platform_arm"]="B"
                row["client_platform"]=("Linux "+os.uname().machine+" native namespaces" if os.environ.get("DUAL_MATRIX_NATIVE_HOST")=="1" else "Linux x86_64 in WSL2 native namespaces")
            if rotation:row["rate_mbps"]=int(os.environ.get("WBD_W3_STRESS_TCP_MBPS","25"))
            client=server=origin=app=udp_origin=udp_app=None
            profile_process=None;profile_log=None
            udp_capture=None
            sampler=None;sample_stop=threading.Event()
            blackout_worker=None;blackout_stop=threading.Event();blackout_errors=[];blackout_edges=[]
            damage_worker=None;damage_stop=threading.Event();damage_errors=[];damage_edges=[]
            try:
                shape(False)
                env=["WBD_M0_ACK_PROBE=2","WBD_M0_ACK_PROBE_PORT=5402","WBD_M0_RX_PACKET_STATS=1","LD_LIBRARY_PATH="+str(root)]
                if row["fec_trace"]:env.append("WBD_M0_SACK_SAMPLE=1")
                if pipeline or downlink_capacity or native_direction or udp_up or arch_mixed or final_workload:env.append("WBD_FEC_MAX_PIPELINE="+str(row["fec_pipeline"]))
                if fec_diag:env.append("WBD_FEC_EGRESS_DIAG=1")
                if cold_ab:
                    row["cold_sndbuf_request"]="1048576" if arm=="C" else "default"
                    env.extend(["WBD_M0_RAW_TX_SOCKET_DIAG=1","WBD_M0_RAW_TX_SNDBUF_AB="+row["cold_sndbuf_request"]])
                if auto_gap:
                    env.append("WBD_FEC_EGRESS_DIAG=1")
                    row["rotation_required"]=rotate
                    row["scope"]="historical hosted WSL2 Linux rotation after Windows arm; diagnostic only" if platform else "frozen identical shared-server Linux x86 native; static B vs rotate C; diagnostic only, not WSL or physical parity"
                server_root=client_root=root
                server_env=list(env);client_env=list(env)
                if arch_trial or final_workload:
                    if arch_trial:
                        row["arch_trial"]=arch_trial if arm=="C" else "baseline"
                        if arch_l4_dual:
                            row["arch_scope"]="both-endpoint COPY" if arm=="C" else "both-endpoint RAW"
                        elif direction=="up":server_root=arch_base
                        else:client_root=arch_base
                    row["endpoint_identities"]={role:json.loads((path/"manifest.json").read_text()) for role,path in (("server",server_root),("client",client_root))}
                    server_env=[x for x in env if not x.startswith("LD_LIBRARY_PATH=")]+["LD_LIBRARY_PATH="+str(server_root)]
                    client_env=[x for x in env if not x.startswith("LD_LIBRARY_PATH=")]+["LD_LIBRARY_PATH="+str(client_root)]
                    if final_copy or arch_trial in ("l2","l4","l5","l6","l7"):
                        server_env.append("WBD_M0_NATIVE_EDT=0");client_env.append("WBD_M0_NATIVE_EDT=0")
                    if both_copy:
                        row["ring_route"]={}
                        for role,space,dev,peer,gateway,endpoint_env in (
                            ("client",h.C,"rc0","10.248.82.2","10.248.81.1",client_env),
                            ("server",h.S,"rs0","10.248.81.2","10.248.82.1",server_env),
                        ):
                            route=json.loads(h.ns(space,"ip","-j","route","get",peer))[0]
                            assert route["dev"]=="wan0" and route["gateway"]==gateway,route
                            mac=json.loads(h.ns(h.R,"ip","-j","link","show","dev",dev))[0]["address"]
                            row["ring_route"][role]={"route":route,"next_hop_mac":mac}
                            endpoint_env.extend(["WBD_M0_ARCH_XSK_NEXT_HOP="+mac,"WBD_M0_ARCH_XSK_PEER="+peer])
                    elif arch_trial and not arch_l4_dual and (arm=="C" or arch_trial in ("l5","l6","l7")):
                        sender_env=client_env if direction=="up" else server_env
                        if arch_trial=="l1":sender_env.append("WBD_M0_ARCH_L1=1")
                        elif arch_trial=="l3":sender_env.append("WBD_M0_ARCH_L3=1")
                        else:
                            space,dev,peer,gateway=(h.C,"rc0","10.248.82.2","10.248.81.1") if direction=="up" else (h.S,"rs0","10.248.81.2","10.248.82.1")
                            route=json.loads(h.ns(space,"ip","-j","route","get",peer))[0]
                            assert route["dev"]=="wan0" and route["gateway"]==gateway,route
                            mac=json.loads(h.ns(h.R,"ip","-j","link","show","dev",dev))[0]["address"]
                            row["ring_route"]={"route":route,"next_hop_mac":mac}
                            if arch_trial in ("l4","l5","l6","l7"):
                                sender_env.extend(["WBD_M0_ARCH_XSK_NEXT_HOP="+mac,"WBD_M0_ARCH_XSK_PEER="+peer])
                                if arch_trial=="l6" or arch_trial=="l7" and not l7_l4 or arch_trial=="l5" and arm=="C":sender_env.append("WBD_M0_ARCH_L3=1")
                                if arch_trial=="l7":
                                    row["xsk_slots"]=xsk_slots
                                    sender_env.append("WBD_M0_ARCH_XSK_SLOTS="+str(xsk_slots))
                                    if arm=="C":sender_env.append("WBD_M0_ARCH_L7=1")
                                if arch_trial=="l6" and arm=="C":sender_env.append("WBD_M0_ARCH_L6=1")
                            else:sender_env.extend(["WBD_M0_ARCH_RING_NEXT_HOP="+mac,"WBD_M0_ARCH_RING_PEER="+peer])
                if game_copy_trial:
                    for role,space,dev,peer,gateway,endpoint_env in (
                        ("client",h.C,"rc0","10.248.82.2","10.248.81.1",client_env),
                        ("server",h.S,"rs0","10.248.81.2","10.248.82.1",server_env),
                    ):
                        if role not in game_copy_roles:continue
                        endpoint_env.append("WBD_GAME_TX_SAMPLE=1")
                        if not game_copy:continue
                        route=json.loads(h.ns(space,"ip","-j","route","get",peer))[0]
                        assert route["dev"]=="wan0" and route["gateway"]==gateway,route
                        mac=json.loads(h.ns(h.R,"ip","-j","link","show","dev",dev))[0]["address"]
                        receipt={"role":role,"route":route,"next_hop_mac":mac}
                        if game_copy_both:row.setdefault("ring_route",{})[role]=receipt
                        else:row["ring_route"]=receipt
                        endpoint_env.extend(["WBD_M0_ARCH_GAME_XSK_NEXT_HOP="+mac,"WBD_M0_ARCH_GAME_XSK_PEER="+peer])
                        if game4_copy_trial:endpoint_env.append("WBD_M0_ARCH_GAME_XSK_LANES=4")
                if final_udp_owner_diag:server_env.append("WBD_PLAN028_EXTERNAL_STAGE_DIAG=1")
                if repair_audit:server_env.append("WBD_M0_OUTER_REPAIR_AUDIT=1")
                base_common=["--server-name","wbd-h2228.example.test","--route-key-hex-file",o/"route-key.hex","--outer-repair",repair_audit or "on","--outer-mtu","1460"]
                common=[*base_common,*flags]
                if downlink_cipher:common.extend(["--record-cipher",row["record_cipher"]])
                server_common=[*base_common,"--mode","shared","--peer-persona","windows11"] if shared_fixture else common
                server=h.spawn(h.S,d/"server.log","env",*server_env,server_root/"wbd-v4-server","--raw-interface","wan0","--local-ip","10.248.82.2","--local-port","443","--tun-name","wbds0","--tun-ipv4","10.66.0.1/24","--users-file",o/"users.json","--lease-pool","10.66.0.128/25","--tls-cert",o/"cert.pem","--tls-key",o/"key.pem",*server_common)
                ready="V4_PUBLIC_MIXED_MULTI_SERVER_READY" if shared_fixture else ("V4_PUBLIC_GAME_MULTI_SERVER_READY role=server port=443" if game else "V4_PUBLIC_MULTI_SERVER_READY role=server port=443")
                h.until(server,lambda:ready in (d/"server.log").read_text())
                client=h.spawn(h.C,d/"client.log","env",*client_env,client_root/"wbd-v4-client","--raw-interface","wan0","--local-ip","10.248.81.2","--local-port",str(44100+i*16),"--peer-ip","10.248.82.2","--peer-port","443","--tun-name","wbdc0","--username","bench","--password","DUAL-TCP-FIXTURE","--auto-ip","--installation-id-file",d/"install","--rotation-interval","30s" if rotate else "0s",*(["--rotation-jitter","0s"] if rotation else []),*common)
                ready="V4_ORIGINAL_GO_GAME_NATIVE_READY role=client" if game else "V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client"
                h.until(client,lambda:ready in (d/"client.log").read_text())
                h.until(server,lambda:"WBD_DUAL_RUST_TCP_OWNER_START" in (d/"server.log").read_text())
                h.ns(h.C,"ip","route","replace",HOST+"/32","dev","wbdc0")
                row["route"]=h.ns(h.C,"ip","route","get",HOST);assert "dev wbdc0" in row["route"]
                script=pathlib.Path(__file__).resolve()
                if final_workload:
                    # The UDP download registration runs before impairment; data still waits at load-go.
                    gate=d/"load-go"
                    load_env=["env","WBD_M0_FIXTURE_LOAD_GO="+str(gate)]
                    if paced:load_env.append("DUAL_MATRIX_GAME4_DIAG_TCP_MBPS="+str(paced))
                    if timed_udp_fixture:
                        import ipaddress
                        rr=json.loads(h.ns(h.C,"ip","-j","route","get",HOST))[0]
                        udp_lease=rr["prefsrc"]
                        assert rr["dev"]=="wbdc0" and ipaddress.IPv4Address(udp_lease) in ipaddress.IPv4Network("10.66.0.128/25"),rr
                        row["udp_verified_client_lease"]=udp_lease
                        base=[*load_env,sys.executable,script,"udp-primary"]
                        udp_origin=h.spawn(h.T,d/"udp-origin.log",*base,"origin",direction,udp_lease,gate)
                        h.until(udp_origin,lambda:"UDP_READY" in udp_origin.fixture_log.read_text())
                        udp_app=h.spawn(h.C,d/"udp-app.log",*base,"client",direction,udp_lease,gate)
                        udp_sender,udp_receiver=(udp_app,udp_origin) if direction=="up" else (udp_origin,udp_app)
                        for proc in (udp_sender,udp_receiver):h.until(proc,lambda:"LOAD_READY" in proc.fixture_log.read_text())
                    elif final_udp:
                        udp_tool=script.with_name("m0_udp_up_capacity.py")
                        udp_env=[*load_env,"WBD_UDP_SAMPLE_LATENCY=1"]
                        udp_origin=h.spawn(h.T,d/"udp-origin.log",*udp_env,sys.executable,udp_tool,"receiver" if direction=="up" else "download-origin",HOST)
                        h.until(udp_origin,lambda:"UDP_READY" in udp_origin.fixture_log.read_text())
                        udp_app=h.spawn(h.C,d/"udp-app.log",*udp_env,sys.executable,udp_tool,"sender" if direction=="up" else "download-client",HOST,"0.0.0.0")
                        udp_sender,udp_receiver=(udp_app,udp_origin) if direction=="up" else (udp_origin,udp_app)
                        h.until(udp_sender,lambda:"LOAD_READY" in udp_sender.fixture_log.read_text())
                elif udp_up:
                    udp_script=script.with_name("m0_udp_up_capacity.py")
                    origin=h.spawn(h.T,d/"origin.log","env","WBD_UDP_SAMPLE_LATENCY="+("1" if arch_trial in ("l3","l4","l5","l6","l7") else "0"),sys.executable,udp_script,"receiver" if direction=="up" else "download-origin",HOST)
                    h.until(origin,lambda:"UDP_READY" in (d/"origin.log").read_text())
                else:
                    origin=h.spawn(h.T,d/"origin.log",sys.executable,script,"peer","origin",direction,seconds,streams)
                    h.until(origin,lambda:"SOURCE_READY" in (d/"origin.log").read_text())
                if rotation or arch_mixed:
                    udp_script=pathlib.Path("tools/m0_dual_tcp_lane_stress_udp.py").resolve()
                    probe_env=["env","WBD_W3_STRESS_UDP_PPS=100","WBD_W3_STRESS_UDP_SIZE=128","WBD_W3_ARCH_UP_PROBE=1"] if arch_mixed else []
                    udp_origin=h.spawn(h.T,d/"udp-origin.log",*probe_env,sys.executable,udp_script,"origin",HOST,5403)
                    h.until(udp_origin,lambda:"UDP_READY" in (d/"udp-origin.log").read_text())
                shape(True);wire_shaper(True);row["qdisc_before"]=qdisc()
                if final_workload:
                    for q in row["qdisc_before"].values():
                        opts=q["options"]
                        assert q["root"] and opts["delay"]["delay"]==0.2,q
                        ge=opts.get("loss-gemodel")
                        if loss:
                            assert ge and opts["delay"]["jitter"]==0.02 and abs(100*(ge["p"]*ge["1-h"]+ge["r"]*ge["1-k"])/(ge["p"]+ge["r"])-loss)<.01,q
                        else:assert ge is None,q
                    if not udp_only:
                        origin=h.spawn(h.T,d/"origin.log",*load_env,sys.executable,script,"peer","origin",direction,seconds)
                        h.until(origin,lambda:"SOURCE_READY" in origin.fixture_log.read_text())
                        app=h.spawn(h.C,d/"app.log",*load_env,sys.executable,script,"peer","client",direction,seconds)
                        for proc in (origin,app):h.until(proc,lambda:"LOAD_READY" in proc.fixture_log.read_text())
                if wire_cap:wire_shaper_snapshot(row,"before")
                row["time_namespaces"]={r:os.readlink(f"/proc/{p.pid}/ns/time") for r,p in (("client",client),("server",server),("origin",origin or udp_origin))}
                if timed_udp_fixture:
                    row["time_namespaces"]["udp_app"]=os.readlink(f"/proc/{udp_app.pid}/ns/time")
                    assert len(set(row["time_namespaces"].values()))==1,row["time_namespaces"]
                if arch_trial in ("l3","l4","l5","l6","l7"):
                    def tun_receipt():
                        return {"link":json.loads(h.ns(h.C,"ip","-s","-j","link","show","dev","wbdc0"))[0]["stats64"],
                                "qdisc":json.loads(h.ns(h.C,"tc","-s","-j","qdisc","show","dev","wbdc0"))}
                    row["client_tun_before"]=tun_receipt()
                    assert row["time_namespaces"]["client"]==row["time_namespaces"]["origin"]
                row["runner_stat_before"]=pathlib.Path("/proc/stat").read_text().splitlines()[0]
                if arch_trial in ("l3","l4","l5","l6","l7"):row["runner_capacity_before"]=runner_capacity()
                if outer_profile:row["outer_link_before"]=outer_link()
                before={r:cpu(p) for r,p in (("client",client),("server",server))}
                if final_udp_owner_diag:row["udp_owner_before"]={"threads":thread_cpu(server, runnable=True),"runner":runner_capacity()}
                if downlink_capacity or native_direction or arch_trial in ("l3","l4","l5","l6","l7"):row["thread_cpu_before"]={r:thread_cpu(p) for r,p in (("client",client),("server",server))}
                if auto_gap:
                    # Fixture-only one-second boundary snapshots. Existing
                    # per-generation product FEC diagnostics remain unmodified.
                    def sample():
                        with (d/"path-timeline.jsonl").open("w") as out:
                            while not sample_stop.is_set():
                                at=time.monotonic_ns();wall=time.time_ns()
                                try:
                                    q=qdisc();wan=outer_link()
                                    tun={r:json.loads(h.ns(space,"ip","-s","-j","link","show","dev",dev))[0]["stats64"] for r,space,dev in (("client",h.C,"wbdc0"),("server",h.S,"wbds0"))}
                                    print(json.dumps({"monotonic_ns":at,"wall_ns":wall,"end_monotonic_ns":time.monotonic_ns(),"qdisc":q,"wan":wan,"tun":tun}),file=out,flush=True)
                                except Exception as ex:
                                    print(json.dumps({"monotonic_ns":at,"wall_ns":wall,"error":repr(ex)}),file=out,flush=True)
                                    return
                                sample_stop.wait(max(0,1-(time.monotonic_ns()-at)/1e9))
                    sampler=threading.Thread(target=sample,name="fixture-path-timeline");sampler.start()
                if quality=="blackout":
                    # Fixture-only wall-clock loss; preserve the netem delay queue.
                    h.ns(h.R,"iptables","-N","WBD_QUALITY_BLACKOUT")
                    h.ns(h.R,"iptables","-A","WBD_QUALITY_BLACKOUT","-j","DROP")
                    def blackout():
                        base=time.monotonic()
                        try:
                            for tick in range(1,seconds):
                                if blackout_stop.wait(max(0,base+tick-time.monotonic())):break
                                a=time.monotonic_ns()
                                h.ns(h.R,"iptables","-I","FORWARD","1","-j","WBD_QUALITY_BLACKOUT")
                                b=time.monotonic_ns()
                                try:blackout_stop.wait(.05)
                                finally:
                                    c=time.monotonic_ns()
                                    h.ns(h.R,"iptables","-D","FORWARD","-j","WBD_QUALITY_BLACKOUT")
                                    blackout_edges.append([a,b,c,time.monotonic_ns()])
                                if blackout_stop.is_set():break
                        except Exception as ex:blackout_errors.append(repr(ex))
                    blackout_worker=threading.Thread(target=blackout,name="fixture-wall-clock-loss")
                if udp_identity:
                    from m0_game4_udp_identity import Capture
                    udp_capture=Capture(h,d)
                    udp_capture.start()
                start=time.monotonic()
                if quality=="auto-dynamic":
                    assert seconds in (300,660) and loss==20
                    damage_edges.append({"target_s":0,"loss":0,"monotonic_ns":time.monotonic_ns(),"wall_ns":time.time_ns(),"qdisc":qdisc(),"wan":row["outer_link_before"],"cpu":before})
                    def dynamic_damage():
                        try:
                            for offset,scene in (((100,20),(180,0)) if seconds==300 else ((240,20),(420,0))):
                                if damage_stop.wait(max(0,start+offset-time.monotonic())):return
                                before=time.monotonic_ns()
                                shape(True,scene)
                                damage_edges.append({"target_s":offset,"loss":scene,"before_ns":before,
                                    "monotonic_ns":time.monotonic_ns(),"wall_ns":time.time_ns(),"qdisc":qdisc(),
                                    "wan":outer_link(),"cpu":{r:cpu(p) for r,p in (("client",client),("server",server))}})
                        except Exception as ex:damage_errors.append(repr(ex))
                    damage_worker=threading.Thread(target=dynamic_damage,name="fixture-auto-dynamic")
                    damage_worker.start()
                if blackout_worker is not None:blackout_worker.start()
                if arch_mixed:
                    udp_app=h.spawn(h.C,d/"udp-client.json",*probe_env,sys.executable,udp_script,"client",HOST,5403,"0.0.0.0",seconds+40)
                    time.sleep(10)
                if final_workload:
                    row["load_start_unix"]=time.time()
                    if timed_udp_fixture:
                        row["native_udp_gate_ns"]=time.monotonic_ns()+100_000_000
                        tmp=gate.with_suffix(".pending")
                        tmp.write_text(str(row["native_udp_gate_ns"]),encoding="ascii")
                        tmp.replace(gate)
                    else:gate.touch()
                    if game_tx_steady:
                        time.sleep(15)
                        steady_start=game_tx_sample(client)
                        steady_end_due=time.monotonic()+25
                        perf=os.environ.get("DUAL_MATRIX_GAME_TX_PERF","")
                        if perf:
                            with (d/"game-tx-record.log").open("w") as log:
                                row["game_tx_perf_rc"]=subprocess.run([perf,"record","-e","cpu-clock:k","-F","99","-g",
                                    "-t",str(steady_start["tid"]),"-o",str(d/"game-tx.perf"),"--","sleep","10"],
                                    stdout=log,stderr=subprocess.STDOUT).returncode
                        time.sleep(max(0,steady_end_due-time.monotonic()))
                        steady_end=game_tx_sample(client)
                        schedstats=pathlib.Path("/proc/sys/kernel/sched_schedstats")
                        row["game_tx_steady"]={"start":steady_start,"end":steady_end,"hz":os.sysconf("SC_CLK_TCK"),
                                               "sched_schedstats":schedstats.read_text().strip() if schedstats.exists() else None}
                    elif final_udp_owner_diag and (perf:=os.environ.get("DUAL_MATRIX_GAME_TX_PERF","")):
                        time.sleep(15)
                        row["udp_owner_perf"]=record_udp_tx_owner(server,d,perf)
                else:
                    app=h.spawn(h.C,d/"app.log","env","WBD_UDP_SAMPLE_LATENCY="+("1" if arch_trial in ("l3","l4","l5","l6","l7") else "0"),sys.executable,udp_script,"sender" if direction=="up" else "download-client",HOST,"0.0.0.0") if udp_up else h.spawn(h.C,d/"app.log",sys.executable,script,"peer","client",direction,seconds,streams)
                if downlink_profile:
                    # Diagnostic-only sampling of the running original server.
                    # Start 20s into the existing application, sample for 45s.
                    # No new product instrumentation or source change.
                    perf=os.environ["DUAL_MATRIX_PERF_BIN"]
                    profile_log=(d/"perf-record.log").open("w")
                    profile_process=subprocess.Popen(["sh","-c",'sleep 20; exec "$@"',"profile",perf,"record","-e","cpu-clock","-F","99","-p",str(server.pid),"-o",str(d/"perf.data"),"--","sleep","45"],stdout=profile_log,stderr=subprocess.STDOUT)
                if rotation:udp_app=h.spawn(h.C,d/"udp-client.json",sys.executable,udp_script,"client",HOST,5403,"0.0.0.0",seconds)
                if app:app.wait(timeout=seconds+100)
                if final_udp:
                    for proc in (udp_sender,udp_receiver):proc.wait(timeout=seconds+30)
                    a,b=(json.loads(proc.fixture_log.read_text().splitlines()[-1]) for proc in (udp_sender,udp_receiver))
                    row["udp_sender"]=a;row["udp_receiver"]=b
                    row["udp_up"]=udp_up_account(a,b)
                    assert udp_sender.returncode==udp_receiver.returncode==0 and row["udp_up"]["receiver_app_qualified"],row["udp_up"]
                    if direction=="down":assert tuple(b["peer"])==tuple(a["local"])
                    if timed_udp_fixture:
                        from m0_udp_up_capacity import PORT as udp_port, ROUTED_TAIL_S
                        c,t=(a,b) if direction=="up" else (b,a)
                        assert tuple(c["fixture_local"])==(udp_lease,udp_port+1) and tuple(c["fixture_peer"])==(HOST,udp_port),c
                        assert tuple(t["fixture_local"])==(HOST,udp_port) and tuple(t["fixture_peer"])==("198.18.77.1",udp_port+1),t
                        assert a["native_gate_ns"]==b["native_gate_ns"]==row["native_udp_gate_ns"]
                        assert 0<=a["window_start_monotonic_s"]-row["native_udp_gate_ns"]/1e9<=0.2,a
                        assert b["rx_window_local_s"]==seconds and b["tail_budget_s"]==ROUTED_TAIL_S and b["rx_only_interarrival_samples"]>0,b
                        assert sum(b["rx_unique_by_local_s"])==b["rx_within_local_window"] and b["rx_within_local_window"]+b["tail_received"]==b["received"],b
                        row["udp_in_window_mbps"]=b["rx_within_local_window"]*UDP_SIZE*8/seconds/1e6
                        if arm_outer_timed_udp:
                            row["arm_outer_udp_timed_window"]={"offer_s":seconds,"tail_s":b["tail_budget_s"],
                                "max_rx_gap_ms":b["rx_only_interarrival_max_ms"],
                                "first_rx_offset_s":b["first_rx_local_offset_s"],
                                "last_rx_offset_s":b["last_rx_local_offset_s"]}
                    else:assert b["latency_sample_count"]>0 and len(set(row["time_namespaces"].values()))==1,b
                if rotation or arch_mixed:
                    udp_app.wait(timeout=seconds+60 if arch_mixed else seconds+20)
                    h.stop(udp_origin)
                    row["udp"]=json.loads((d/"udp-client.json").read_text().splitlines()[-1])
                    row["udp_origin"]=json.loads((d/"udp-origin.log").read_text().splitlines()[-1])
                    row["udp_pair"]=stress_udp_pair(row["udp"],row["udp_origin"])
                    if udp_capture is not None:
                        row["udp_identity"]=udp_capture.finish(row["udp"],row["udp_origin"])
                    row["rotation_promoted"]=sum(("V4_PUBLIC_GAME_SINGLE_LANE_READY role=client" in line) if game else ("V4_PUBLIC_PATH_NEW_GENERATION_READY role=client" in line and "old_generation=true" in line) for line in (d/"client.log").read_text().splitlines())
                    row["rotation_retired"]=sum(("V4_PUBLIC_GAME_OLD_COLD_TUPLE_RETIRE_SCHEDULED" if game else "V4_PUBLIC_PATH_OLD_EXACT_STOP role=client") in line for line in (d/"client.log").read_text().splitlines())
                if origin:origin.wait(timeout=20)
                if profile_process is not None:
                    profile_process.wait(timeout=10)
                    profile_log.close();profile_log=None
                    row["profile_record_rc"]=profile_process.returncode
                    if profile_process.returncode==0:
                        # Leaf symbols separated by actual PID/TID; report
                        # unresolved addresses explicitly, no inferred stacks.
                        for name,args in (("report",["report","--stdio","--no-children","--sort","pid,comm,dso,symbol","--percent-limit","0.1"]),("script",["script","-F","comm,pid,tid,time,event,ip,sym,dso"])):
                            result=subprocess.run([perf,*args,"-i",str(d/"perf.data")],capture_output=True,text=True,timeout=60)
                            (d/("perf-"+name+".txt")).write_text(result.stdout)
                            (d/("perf-"+name+".stderr")).write_text(result.stderr)
                            row["profile_"+name+"_rc"]=result.returncode
                    profile_process=None
                if damage_worker is not None:
                    damage_stop.set();damage_worker.join();damage_worker=None
                    row["damage_edges"]=damage_edges;row["damage_errors"]=damage_errors
                    assert not damage_errors and [x["loss"] for x in damage_edges]==[0,20,0]
                if blackout_worker is not None:
                    blackout_stop.set();blackout_worker.join();blackout_worker=None
                    row["blackout_edges_monotonic_ns"]=blackout_edges
                    row["blackout_counts"]=h.ns(h.R,"iptables","-L","WBD_QUALITY_BLACKOUT","-v","-x","-n")
                    h.ns(h.R,"iptables","-F","WBD_QUALITY_BLACKOUT")
                    h.ns(h.R,"iptables","-X","WBD_QUALITY_BLACKOUT")
                    assert not blackout_errors and blackout_edges
                if not rotation and app:assert app.returncode==origin.returncode==0
                if arch_mixed:assert udp_app.returncode==0 and udp_origin.returncode==0
                row["seconds_wall"]=time.monotonic()-start
                if sampler is not None:sample_stop.set();sampler.join();sampler=None
                after={r:cpu(p) for r,p in (("client",client),("server",server))}
                if final_udp_owner_diag:row["udp_owner_after"]={"threads":thread_cpu(server, runnable=True),"runner":runner_capacity()}
                if downlink_capacity or native_direction or arch_trial in ("l3","l4","l5","l6","l7"):row["thread_cpu_after"]={r:thread_cpu(p) for r,p in (("client",client),("server",server))}
                if arch_trial in ("l3","l4","l5","l6","l7"):
                    row["client_tun_after"]=tun_receipt()
                    row["client_tun_delta"]={side:{k:row["client_tun_after"]["link"][side][k]-row["client_tun_before"]["link"][side][k] for k in ("packets","bytes","dropped","errors")} for side in ("rx","tx")}
                row["runner_stat_after"]=pathlib.Path("/proc/stat").read_text().splitlines()[0]
                if arch_trial in ("l3","l4","l5","l6","l7"):row["runner_capacity_after"]=runner_capacity()
                row["cpu_before"]=before;row["cpu_after"]=after
                for r in before:assert before[r]["start_ticks"]==after[r]["start_ticks"] and before[r]["exe"]==after[r]["exe"]
                row["product_cpu_s"]={r:(after[r]["ticks"]-before[r]["ticks"])/before[r]["hz"] for r in before}
                if outer_profile:row["outer_link_after"]=outer_link()
                row["qdisc_after"]=qdisc()
                if wire_cap:
                    wire_shaper_snapshot(row,"after")
                    row["wire_shaper_delta"]={}
                    for role in ("client","server"):
                        before_shaper=row["wire_shaper_before"][role]
                        after_shaper=row["wire_shaper_after"][role]
                        before_class=before_shaper["class"];after_class=after_shaper["class"]
                        before_leaf=before_shaper["fq"];after_leaf=after_shaper["fq"]
                        keys=("bytes","packets","drops","overlimits","requeues")
                        delta={k:after_class[k]-before_class[k] for k in keys}
                        leaf={k:after_leaf[k]-before_leaf[k] for k in keys}
                        elapsed=(after_shaper["monotonic_ns"]-before_shaper["monotonic_ns"])/1e9
                        row["wire_shaper_delta"][role]={"class":delta,"fq":leaf,
                            "seconds":elapsed,"class_mbps":delta["bytes"]*8/elapsed/1e6,
                            "final_backlog":after_leaf["backlog"],"final_qlen":after_leaf["qlen"]}
                row["netem_delta"]={dev:{k:row["qdisc_after"][dev][k]-row["qdisc_before"][dev][k] for k in ("bytes","packets","drops")} for dev in row["qdisc_after"]}
                if arch_l4_dual_ge10:
                    assert all(v["packets"]>0 and v["drops"]>0 for v in row["netem_delta"].values()),row["netem_delta"]
                    row["observed_netem_drop_pct"]={dev:100*v["drops"]/(v["packets"]+v["drops"]) for dev,v in row["netem_delta"].items()}
                if final_workload:
                    counters=row["netem_delta"]
                    primary=counters["rs0" if direction=="up" else "rc0"]
                    assert primary["packets"]>0 and (primary["drops"]>0 if loss else all(v["drops"]==0 for v in counters.values())),counters
                    row["observed_netem_drop_pct"]={dev:100*v["drops"]/(v["packets"]+v["drops"]) if v["packets"]+v["drops"] else None for dev,v in counters.items()}
                    if game_copy_primary_udp:
                        assert set(counters)=={"rc0","rs0"},counters
                        forward_dev,reverse_dev=("rs0","rc0") if direction=="up" else ("rc0","rs0")
                        back=counters[reverse_dev]
                        row["udp_qdisc_scope"]={"business_forward":forward_dev,"reverse":reverse_dev,
                                                "reverse_actual":"OBSERVED_WIRE_ONLY" if back["packets"] or back["drops"] else "NOT_OBSERVED",
                                                "reverse_application_offer":False,"pre_shape_locator":"reverse-only" if direction=="down" else "none"}
                    elif game_copy_trial and loss:
                        assert set(counters)=={"rc0","rs0"} and all(v["packets"]>0 and v["drops"]>0 for v in counters.values()),counters
                    if game_copy_off:
                        assert set(counters)=={"rc0","rs0"} and all(v["packets"]>0 and v["drops"]==0 for v in counters.values()),counters
                def business_receipt(path):
                    # Preserve real business result even if the peer's
                    # subsequent exactness assertion printed a traceback.
                    for line in reversed(path.read_text().splitlines()):
                        if line.startswith("{"):
                            value=json.loads(line)
                            if ("tx_sha256" in value and "rx_sha256" in value) or (downlink_capacity and streams>1 and "flows" in value):return value
                    raise RuntimeError("missing business JSON: "+str(path))
                if udp_only:
                    if final_udp:
                        a,b=row["udp_sender"],row["udp_receiver"]
                    else:
                        a=json.loads((d/("app.log" if direction=="up" else "origin.log")).read_text().splitlines()[-1])
                        b=json.loads((d/("origin.log" if direction=="up" else "app.log")).read_text().splitlines()[-1])
                        row["udp_sender"]=a;row["udp_receiver"]=b
                        row["udp_up"]=udp_up_account(a,b)
                    if arch_trial in ("l3","l4","l5","l6","l7"):assert b["latency_sample_count"]>0 and b["sample_oneway_p99_ms"] is not None,b
                    if direction=="down":assert tuple(b["peer"])==tuple(a["local"])
                    if not final_workload:assert all(v["drops"]==0 for v in row["netem_delta"].values()),row["netem_delta"]
                    row[direction+"_mbps"]=row["udp_up"]["delivered_mbps"]
                    row["business_mbps"]=row[direction+"_mbps"]
                    delivered=b["received"]*UDP_SIZE
                    row["cpu_s_per_business_gib"]=sum(row["product_cpu_s"].values())/(delivered/2**30)
                    row["cpu_s_per_outer_gib"]=sum(row["product_cpu_s"].values())/(sum(v["bytes"] for v in row["netem_delta"].values())/2**30)
                else:
                    c=business_receipt(d/"app.log");s=business_receipt(d/"origin.log")
                    row["client"]=c;row["origin"]=s
                    def crossed(c,s):
                        assert c["sent"]==s["received"] and s["sent"]==c["received"] and c["tx_sha256"]==s["rx_sha256"] and s["tx_sha256"]==c["rx_sha256"] and c["rx_end"]==s["rx_end"]=="eof" and not c["errors"] and not s["errors"]
                        if downlink_capacity:assert s["received"]==c["sent"]==0 and c["received"]>0
                    if downlink_capacity and streams>1:
                        assert len(c["flows"])==len(s["flows"])==streams
                        for cf,sf in zip(c["flows"],s["flows"]):crossed(cf,sf)
                        def aggregate(x):
                            return {k:sum(f[k] for f in x["flows"]) for k in ("sent","received","steady_rx_bytes")}
                        c,s=aggregate(c),aggregate(s)
                    else:crossed(c,s)
                    if final_workload=="mixed":
                        tcp_sender=c if direction=="up" else s
                        tcp_start=tcp_sender["window_start_unix"];udp_start=row["udp_sender"]["window_start_unix"]
                        overlap=min(tcp_start+seconds,udp_start+row["udp_sender"]["elapsed_s"])-max(tcp_start,udp_start)
                        row["offered_load_overlap_s"]=overlap
                        assert overlap>=.95*seconds,row
                    if downlink_capacity or native_direction or (arch_mixed and not arch_l4_dual_ge10):assert all(v["drops"]==0 for v in row["netem_delta"].values()),row["netem_delta"]
                    rx=s if direction=="up" else c
                    row["up_mbps"]=s["steady_rx_bytes"]*8/(seconds-15)/1e6;row["down_mbps"]=c["steady_rx_bytes"]*8/(seconds-15)/1e6
                    row["business_mbps"]=row["up_mbps"]+row["down_mbps"] if shared_fixture else rx["steady_rx_bytes"]*8/(seconds-15)/1e6
                    assert rx["received"]>0
                    if rotation:
                        assert direction=="duplex" and c["received"]>0 and s["received"]>0
                        row["rotation_required"]=rotate
                        assert (row["rotation_promoted"]>0 and row["rotation_retired"]>0) if rotate else row["rotation_promoted"]==row["rotation_retired"]==0
                        assert row["udp"]["offer_qualified"],"actual UDP offer outside 5% of configured pps"
                        assert row["udp_pair"]["exact_sequence_accounting"] and row["udp_pair"]["same_origin_socket"]
                        assert row["udp"]["sent"]>0 and row["udp"]["received"]>0 and not row["udp"]["bad"] and not row["udp"]["outside"] and not row["udp"]["errors"]
                        assert not row["udp_origin"]["bad"] and not row["udp_origin"]["errors"]
                    else:
                        assert direction in ("up","down")
                        assert (c["received"]==s["sent"]==0) if direction=="up" else (s["received"]==c["sent"]==0)
                    if arch_mixed:
                        u=row["udp"];o_udp=row["udp_origin"];p=row["udp_pair"]
                        assert u["offer_qualified"] and p["exact_sequence_accounting"] and p["same_origin_socket"] and u["received"]>0 and not u["bad"] and not u["outside"] and not u["errors"] and not o_udp["bad"] and not o_udp["errors"]
                        # Same native clock namespace. Match actual first arrivals by sequence, not echo RTT.
                        import statistics
                        sent=dict(u["probe_send_clock"]);got=dict(o_udp["probe_receive_clock"]);back_sent=dict(o_udp["probe_echo_clock"]);back_got=dict(u["probe_return_clock"])
                        t=c["window_start_unix"]
                        phases={}
                        for label,(lo,hi) in {"idle":(u["window_start_unix"]+1,t-1),"steady":(t+10,t+seconds-5)}.items():
                            ids={i for i,v in sent.items() if lo<=v<hi};up=ids&got.keys();down=ids&back_sent.keys()&back_got.keys()
                            a=sorted((got[i]-sent[i])*1000 for i in up);b=sorted((back_got[i]-back_sent[i])*1000 for i in down)
                            phases[label]={"sent":len(ids),"up_missing":len(ids-up),"down_missing":len((ids&back_sent.keys())-down),"up_p99_ms":a[int(.99*(len(a)-1))] if a else None,"down_p99_ms":b[int(.99*(len(b)-1))] if b else None,"up_median_ms":statistics.median(a) if a else None,"down_median_ms":statistics.median(b) if b else None}
                        row["first_delivery_phases"]=phases
                    business_bytes=c["received"]+s["received"] if shared_fixture else rx["received"]
                    row["cpu_s_per_business_gib"]=sum(row["product_cpu_s"].values())/(business_bytes/2**30)
                    row["cpu_s_per_outer_gib"]=sum(row["product_cpu_s"].values())/(sum(v["bytes"] for v in row["netem_delta"].values())/2**30)
                if outer_profile:
                    row["outer_link_delta"]={r:{d:{k:row["outer_link_after"][r][d][k]-row["outer_link_before"][r][d][k] for k in ("bytes","packets")} for d in ("tx","rx")} for r in ("client","server")}
                    total_tx=sum(x["tx"]["bytes"] for x in row["outer_link_delta"].values())
                    total_packets=sum(x["tx"]["packets"] for x in row["outer_link_delta"].values())
                    row["outer_tx_mbps"]=total_tx*8/row["seconds_wall"]/1e6
                    row["cpu_s_per_outer_tx_gib"]=sum(row["product_cpu_s"].values())/(total_tx/2**30)
                    row["cpu_s_per_million_outer_tx_packets"]=sum(row["product_cpu_s"].values())/(total_packets/1e6)
                wire_shaper(False);shape(False);h.stop(client);h.stop(server);assert client.returncode==server.returncode==0
                for role in ("client","server"):
                    log=(d/(role+".log")).read_text()
                    assert "WBD_DUAL_RUST_TCP_OWNER_STOP" in log and "V4_PUBLIC_SHARED_TUN_STOP" in log and "reader_joined=1" in log
                    if final_udp_owner_diag and role=="server":
                        row["udp_owner_stage_samples"]=sum(l.startswith("V4_PUBLIC_M4_EXTERNAL_STAGE_DIAG role=server ") for l in log.splitlines())
                    if arch_trial or final_workload:
                        markers=[x for x in log.splitlines() if any(k in x for k in ("WBD_M0_ARCH_L1 ","WBD_M0_ARCH_L2 ","WBD_M0_ARCH_L2_STOP ","WBD_M0_ARCH_L3 ","WBD_M0_ARCH_L3_READER ","WBD_M0_ARCH_L3_STOP ","WBD_M0_ARCH_L4 ","WBD_M0_ARCH_L4_STOP ","WBD_M0_ARCH_L4_GAME ","WBD_M0_ARCH_L6 ","WBD_M0_ARCH_L6_STOP ","WBD_M0_ARCH_L7 ","WBD_M0_ARCH_L7_STOP "))]
                        row.setdefault("architecture_receipts",{})[role]=markers
                        primary_sender=role==("client" if direction=="up" else "server")
                        active=(both_copy or game_copy and role in game_copy_roles) if (arch_l4_dual or final_workload) else (
                            (arm=="C" or arch_trial in ("l5","l6","l7")) and primary_sender
                        )
                        if arch_l4_dual or final_workload:assert all("WBD_M0_ARCH_L4" in x for x in markers),markers
                        if not active:assert not markers,markers
                        elif arch_trial=="l1":assert any("direct_owned_tun_read=1" in x for x in markers),markers
                        elif arch_trial=="l3":
                            assert any("no_dispatch_thread=1" in x for x in markers) and any("client_tx_owned_read=1" in x for x in markers),markers
                            assert any("WBD_M0_ARCH_L3_STOP" in x and int(re.search(r"reads=(\d+)",x)[1])>0 for x in markers),markers
                        elif final_copy or game_copy or arch_trial in ("l4","l5","l6","l7"):
                            if arch_trial in ("l5","l6","l7"):
                                direct=[x for x in markers if "WBD_M0_ARCH_L3" in x]
                                if not l7_l4 and (arm=="C" or arch_trial in ("l6","l7")):
                                    assert any("no_dispatch_thread=1" in x for x in direct) and any("client_tx_owned_read=1" in x for x in direct),markers
                                    assert any("WBD_M0_ARCH_L3_STOP" in x and int(re.search(r"reads=(\d+)",x)[1])>0 for x in direct),markers
                                else:assert not direct,markers
                            if arch_trial=="l6":
                                fair=[x for x in markers if "WBD_M0_ARCH_L6" in x]
                                if arm=="C":assert any("first_ready_source_quantum=4" in x for x in fair) and any("WBD_M0_ARCH_L6_STOP" in x and int(re.search(r"reads_with_generated_output=(\d+)",x)[1])>0 for x in fair),markers
                                else:assert not fair,markers
                            if arch_trial=="l7":
                                credit=[x for x in markers if "WBD_M0_ARCH_L7" in x]
                                if arm=="C":
                                    assert any("real_xsk_credit=1" in x for x in credit) and any("WBD_M0_ARCH_L7_STOP" in x for x in credit),markers
                                else:assert not credit,markers
                                assert any("actual_zerocopy=0" in x and "slots="+str(xsk_slots)+" " in x for x in markers),markers
                            assert any("actual_zerocopy=0" in x and (not both_copy or "slots=256 " in x) for x in markers),markers
                            stops=[dict(re.findall(r"(\w+)=(\d+)",x)) for x in markers if "WBD_M0_ARCH_L4_STOP " in x]
                            assert stops and all(x["published"]==x["completed"] and x["pending"]=="0" for x in stops),markers
                            published=sum(int(x["published"]) for x in stops)
                            if not final_workload or primary_sender or game_copy_both:assert published>0,markers
                            if game_copy:
                                opened=[x for x in markers if "WBD_M0_ARCH_L4 " in x]
                                owners=[x for x in markers if "WBD_M0_ARCH_L4_GAME " in x]
                                assert len(opened)==len(owners)==len(stops)==1 and "slots=256 " in opened[0],markers
                                assert f"role={role} lanes={game_copy_lanes} owner_rings=1 tx_business_only=1" in owners[0],markers
                            if final_workload:row.setdefault("copy_published",{})[role]=published
                        else:
                            assert any("tpacket=2" in x for x in markers),markers
                            assert any("WBD_M0_ARCH_L2_STOP" in x and int(re.search(r"copied=(\d+)",x)[1])>0 and "pending=0" in x for x in markers),markers
                    if game_copy_trial and role in game_copy_roles:
                        lanes=[{k:int(v) for k,v in re.findall(r"(\w+)=(\d+)",x)}
                               for x in log.splitlines() if x.startswith("WBD_M0_GAME_TX_LANE_SAMPLE ")]
                        row[f"{role}_game_tx_lanes"]=lanes
                        assert sorted(x["lane"] for x in lanes)==list(range(1,game_copy_lanes+1)),lanes
                        assert all(x["copied"]>0 and 0<x["first_submit_ns"]<=x["last_submit_ns"] for x in lanes),lanes
                        if primary_sender:assert all(x["first_submit_ns"]<x["last_submit_ns"] for x in lanes),lanes
                        if game_copy:assert sum(x["copied"] for x in lanes)==row["copy_published"][role],lanes
                    if downlink_cipher and role=="server":
                        negotiated=[x for x in log.splitlines() if "V4_PUBLIC_PER_CLIENT_NORMAL_FEC_READY " in x]
                        cipher_id=1 if row["record_cipher"]=="chacha20-poly1305" else 2
                        assert negotiated and all(f"cipher={cipher_id} " in x and "authenticated_TLS=1" in x and "original_Rust_M4=1" in x for x in negotiated),negotiated
                        row["actual_cipher_receipt"]=negotiated
                    if final_workload:
                        if game:
                            marker=f"V4_PUBLIC_GAME_FEC_APPLIED role={role} lanes={mode[4]} mode="+("fixed profile=6" if mode.endswith("fixed") else "off profile=0")
                        elif mode=="normal":
                            marker="V4_PUBLIC_GO_RX_POST_HANDOFF role=client mode=off" if role=="client" else "V4_PUBLIC_PER_CLIENT_NORMAL_FEC_READY mode=off "
                        else:
                            marker="V4_PUBLIC_FEC2_READBACK role=client mode=fixed" if role=="client" else "V4_PUBLIC_PER_CLIENT_NORMAL_FEC_READY mode=fixed profile=6 "
                        fec_lines=[x for x in log.splitlines() if marker in x]
                        row.setdefault("effective_fec",{})[role]=fec_lines
                        assert fec_lines and (mode!="fixed" or any("profile=6 " in x for x in fec_lines)),(marker,log[-4000:])
                        if game_copy_primary_udp:assert all("auth_original_tls=1 original_M4=1" in x for x in fec_lines),fec_lines
                        if game_copy_off:
                            applied=[x for x in log.splitlines() if f"V4_PUBLIC_GAME_FEC_APPLIED role={role} lanes={game_copy_lanes} " in x]
                            assert applied and all("mode=off profile=0 auth_original_tls=1 original_M4=1" in x for x in applied),applied
                            parity=[x for x in log.splitlines() if f"V4_PUBLIC_GAME_FEC_COUNTERS role={role} " in x]
                            assert not parity,parity
                            row.setdefault("game_off_fec_counter_receipts",{})[role]=parity
                        if game and mode.endswith("fixed") and primary_sender:
                            parity=[int(m[1]) for x in log.splitlines() if f"V4_PUBLIC_GAME_FEC_COUNTERS role={role} " in x and (m:=re.search(r"\brsent=(\d+)",x))]
                            assert parity and max(parity)>0,parity
                            row["game_fec_parity_copied"]=max(parity)
                    if pipeline or downlink_capacity or native_direction or udp_up or arch_mixed or final_workload:
                        starts=[x for x in log.splitlines() if "WBD_FEC_MAX_PIPELINE_START " in x]
                        stops=[x for x in log.splitlines() if "WBD_FEC_MAX_PIPELINE_STOP " in x]
                        row.setdefault("pipeline_receipts",{})[role]={"start":starts,"stop":stops}
                        selected=row["fec_pipeline"]
                        if selected:
                            sender=primary_sender if final_workload else (not udp_up or role==("client" if direction=="up" else "server"))
                            if sender or starts or stops:
                                assert starts and stops and all("depth="+str(selected)+" " in x for x in starts+stops)
                            if not quality and sender:assert any(int(x.split("mixed_turns=")[1].split()[0])>0 for x in stops)
                            if downlink_capacity or native_direction or udp_up or arch_mixed:
                                marker="V4_PUBLIC_FEC2_READBACK" if role=="client" else "V4_PUBLIC_MIXED_NORMAL_FEC_EFFECTIVE"
                                readbacks=[x for x in log.splitlines() if marker in x]
                                assert readbacks and all("profile=6 " in x and ("applied=1" in x or (udp_up and not sender and "applied=0" in x)) for x in readbacks),readbacks
                                if udp_up and not sender:
                                    assert "V4_PUBLIC_FEC2_RX_CAP " in log
                        else:assert not starts and not stops
                    if quality:
                        row.setdefault("fec_stop_receipts",{})[role]=[x for x in log.splitlines() if any(k in x for k in ("FEC2_TX","FEC_TX","V4_PUBLIC_SHARED_TUN_STOP","V4_PUBLIC_FEC2_FAILURE","V4_PUBLIC_FEC2_RX_CAP","V4_PUBLIC_RAW_TX_PRESSURE_BOUNDED_ADAPT","WBD_M0_RAW_RX_PACKET_STATS","WBD_M0_TCP_M4_CLOCK","V4_PUBLIC_FEC2_READBACK","V4_PUBLIC_MIXED_NORMAL_FEC_EFFECTIVE"))]
                    if cold_ab:
                        socket_lines=[x for x in log.splitlines() if "V4_PUBLIC_RAW_TX_SOCKET_" in x or "V4_PUBLIC_RAW_TX_PRESSURE_BOUNDED_ADAPT" in x]
                        opened=[x for x in socket_lines if "V4_PUBLIC_RAW_TX_SOCKET_OPEN " in x]
                        assert opened and all("mode="+row["cold_sndbuf_request"]+" " in x for x in opened),opened
                        row.setdefault("socket_receipts",{})[role]={"open":opened,"last":socket_lines[-3:]}
                    if fec_diag:
                        marker="V4_PUBLIC_FEC2_READBACK" if role=="client" else "V4_PUBLIC_MIXED_NORMAL_FEC_EFFECTIVE"
                        readbacks=[x for x in log.splitlines() if marker in x]
                        if auto_reference and mode=="auto":
                            # Existing Auto reports, not a fixed requested profile.
                            assert readbacks and all("mode=auto " in x for x in readbacks),readbacks
                            quality_lines=[x for x in log.splitlines() if "V4_PUBLIC_FEC2_AUTO_QUALITY " in x]
                            stages=[x for x in log.splitlines() if "V4_PUBLIC_FEC2_AUTO_STAGE " in x]
                            row.setdefault("auto_policy_receipts",{})[role]={"readback":readbacks,"quality":quality_lines,"stage":stages}
                        else:
                            assert readbacks and all("profile="+str(profile)+" " in x and "applied=1" in x for x in readbacks),readbacks
                        # The already existing opt-in TX stage sampler, same on both arms.
                        # Full samples remain in the raw log; retain the first/last in JSON.
                        if quality=="auto-dynamic":
                            row.setdefault("quality_window_receipts",{})[role]=[x for x in log.splitlines() if "V4_PUBLIC_AUTO_QUALITY_" in x]
                        samples=[x for x in log.splitlines() if "V4_PUBLIC_FEC2_EGRESS_DIAG " in x and "side=tx " in x]
                        row.setdefault("fec_egress_diag",{})[role]={"count":len(samples),"first":samples[:1],"last":samples[-1:]}
                    if not udp_only:
                        middle=[x for x in log.splitlines() if "WBD_M0_TCP_INFO " in x and "leg="+role+"-middle " in x]
                        assert middle
                        expected_sack=True
                        expected_feedback=0
                        assert all("native_pace_ceiling_bytes_s=62500000 " in x and "sack_linux="+str(expected_sack).lower()+" " in x and "sack_no_reregister="+str(expected_sack).lower()+" " in x and "native_feedback_mode="+str(expected_feedback)+" " in x for x in middle)
                        assert any("WBD_M0_PAWS " in x and "leg="+role+"-middle " in x and "exception_enabled=true " in x for x in log.splitlines())
                        if not game:
                            pub=next(x for x in log.splitlines() if "WBD_M0_TCP_PUBLISH " in x)
                            assert "ingress_first="+str(True).lower()+" " in pub
                if outer_profile:
                    row["stage_receipts"]={role:[line for line in (d/(role+".log")).read_text().splitlines() if line.startswith(("WBD_M0_GAME_TCP_INGRESS ","M0_GAME_M4_RX_STAGE_BOUNDARY ","M0_GAME_M4_COPY_ABANDON_REASONS ","WBD_M0_TCP_INGRESS ","WBD_M0_TCP_M4_CLOCK ","WBD_M0_GAME_TCP_OWNER ","V4_PUBLIC_SHARED_TUN_STOP "))] for role in ("client","server")}
                row["status"]="MEASURED_UDP_ACCOUNTED" if udp_only else "MEASURED_EXACT"
            except Exception as ex:
                row["error"]=repr(ex)
                import traceback
                row["fixture_traceback"]=traceback.format_exc()
            finally:
                if damage_worker is not None:
                    damage_stop.set();damage_worker.join()
                    row["damage_edges"]=damage_edges;row["damage_errors"]=damage_errors
                if blackout_worker is not None:
                    blackout_stop.set();blackout_worker.join()
                    row["blackout_edges_monotonic_ns"]=blackout_edges
                    row["blackout_errors"]=blackout_errors
                    row["blackout_counts"]=h.ns(h.R,"iptables","-L","WBD_QUALITY_BLACKOUT","-v","-x","-n")
                    h.ns(h.R,"iptables","-F","WBD_QUALITY_BLACKOUT")
                    h.ns(h.R,"iptables","-X","WBD_QUALITY_BLACKOUT")
                if sampler is not None:sample_stop.set();sampler.join()
                if udp_capture is not None:udp_capture.stop()
                if profile_process is not None and profile_process.poll() is None:
                    profile_process.terminate();profile_process.wait(timeout=10)
                if profile_log is not None:profile_log.close()
                for p in (app,origin,udp_app,udp_origin,client,server):
                    if p and p.poll() is None:h.stop(p)
                wire_shaper(False)
                if rotation:
                    row["process_rc"]={k:p.returncode if p else None for k,p in (("app",app),("origin",origin),("udp_app",udp_app),("udp_origin",udp_origin),("client",client),("server",server))}
                    for role in ("client","server"):
                        log=(d/(role+".log")).read_text(errors="replace") if (d/(role+".log")).exists() else ""
                        row.setdefault("stop_receipts",{})[role]="WBD_DUAL_RUST_TCP_OWNER_STOP" in log and "V4_PUBLIC_SHARED_TUN_STOP" in log and "reader_joined=1" in log
                        row.setdefault("rotation_logs",{})[role]=[line for line in log.splitlines() if any(m in line for m in ("SINGLE_LANE_","PATH_CANDIDATE","PATH_NEW_GENERATION","PATH_OLD_","TUN_PROMOTED","HEALTH_DEAD","OWNER_START","OWNER_STOP"))]
                (d/"install").unlink(missing_ok=True)
                h.save(d/"result.json",row);rows.append(row)
                print("H2649_LINUX_MATRIX "+json.dumps(row),flush=True)
        if downlink_capacity:
            delay_ms=200
            bare.append(bare_downlink("after"))
        paced_summary={}
        if paced and len(rows)==2 and all(r["status"]=="MEASURED_EXACT" for r in rows):
            rx={r["arm"]:r[direction+"_mbps"] for r in rows}
            tx_role="client" if direction=="up" else "origin"
            tx={r["arm"]:r[tx_role]["sent"]*8/r["seconds"]/1e6 for r in rows}
            delta=abs(rx["B"]-rx["C"])
            delta_percent=100*delta/rx["B"] if rx["B"]>0 else None
            matched=all(v>=0.95*paced for v in rx.values()) and delta_percent is not None and delta_percent<=3
            udp_match={}
            if game_copy_ge5_matched:
                offered_packets={r["arm"]:r["udp_up"]["sent"] for r in rows}
                offer_mbps={r["arm"]:r["udp_up"]["offer_mbps"] for r in rows}
                udp_matched=UDP_RATE==25_000_000 and set(offered_packets.values())=={UDP_RATE*seconds//(8*UDP_SIZE)} and all(abs(v-25)<=0.25 for v in offer_mbps.values())
                udp_match={"udp_offered_packets":offered_packets,"udp_offer_mbps":offer_mbps,"udp_offer_matched":udp_matched}
                matched=matched and udp_matched
            paced_summary={"paced_tcp_pair":{"target_mbps":paced,"steady_window_s":seconds-15,
                           "sender_socket_mbps":tx,"steady_receiver_mbps":rx,"receiver_delta_mbps":delta,
                           "receiver_delta_pct_vs_raw":delta_percent,"matched":matched,
                           "status":"MATCHED" if matched else "NOT_MATCHED",**udp_match}}
            print("H2649_GAME4_PACED_AB "+json.dumps(paced_summary),flush=True)
        h.save(o/"summary.json",{"source_sha":os.environ.get("CANDIDATE_SOURCE",os.environ["GITHUB_SHA"]),"fixture_sha":os.environ["GITHUB_SHA"],"rows":rows,"scope":"same native host and real namespaces; no physical path or cross-platform speed equivalence",**paced_summary,**({"bare_downlink":bare} if downlink_capacity else {})})
        if downlink_capacity:assert all(x["status"]=="MEASURED_EXACT" for x in bare),bare
        assert len(rows)==len(order) and all(r["status"]==("MEASURED_UDP_ACCOUNTED" if udp_only else "MEASURED_EXACT") for r in rows)
        if game4_copy_both and not game_copy_off_both and (game_copy_ge5_matched or (not game_copy_ge_sweep and (direction=="down" or not game4_copy_arm))):assert paced_summary.get("paced_tcp_pair",{}).get("matched") is True,paced_summary
        if downlink_profile:assert all(r.get("profile_record_rc")==r.get("profile_report_rc")==r.get("profile_script_rc")==0 for r in rows),"native CPU profile incomplete"
    finally:
        for name in ("route-key.hex","users.json","key.pem","cert.pem"):(o/name).unlink(missing_ok=True)
        for n in reversed(h.N):subprocess.run(["ip","netns","del",n],check=False)

if __name__=="__main__":
    if len(sys.argv)>1 and sys.argv[1]=="udp-primary":udp_primary_peer(*sys.argv[2:])
    elif len(sys.argv)>1:peer(sys.argv[2],sys.argv[3],int(sys.argv[4]),int(sys.argv[5]) if len(sys.argv)>5 else 1)
    else:main()
