"""Linux Native A4 paired high-PPS and same-lease scaling fixture. Stage evidence, no product changes."""
from pathlib import Path
import hashlib,json,os,re,subprocess,sys,tempfile,time,traceback,threading
import m0_h2974_mixed as mixed
from m0_h2974_mixed import h,app

ROOT=Path('linux-plan029-public-bundle').resolve()
SELF=Path(__file__).resolve()
GE=int(os.environ["TRIAL_GE"])
DIRECTION=os.environ.get("TRIAL_DIRECTION","down")
assert DIRECTION in ("up","down")
N=int(os.environ["TRIAL_FLOWS"])
SECONDS=36 if GE else 24
app.SECONDS=app.udp_fixture.SECONDS=SECONDS
app.udp_fixture.ROUTED_TAIL_S=4
HZ=os.sysconf("SC_CLK_TCK")
MASK=sorted(os.sched_getaffinity(0))
SERVER_CORES=int(os.environ.get("TRIAL_SERVER_CORES","2"))
MODE=os.environ.get("TRIAL_FEC_MODE","fixed")
TOKEN=os.environ.get("TRIAL_TOKEN","0")
CHECKSUM=os.environ.get("TRIAL_CHECKSUM","0")
DRIVER=os.environ.get("TRIAL_DRIVER_PROFILE","0")
FEC_HELPER=os.environ.get("TRIAL_FEC_HELPER","0")
FEC_PROFILE=os.environ.get("TRIAL_FEC_PROFILE","0")
ROTATION=os.environ.get("TRIAL_ROTATION","0s")
SETTLE=os.environ.get("TRIAL_SETTLE","0")
CHILD=os.environ.get("TRIAL_CHILD","0")
RESERVE=os.environ.get("TRIAL_RESERVE","0")
WIDE_OFF=os.environ.get("TRIAL_WIDE_OFF","0")
WIDE_FIXED=os.environ.get("TRIAL_WIDE_FIXED","0")
H3192=os.environ.get("TRIAL_H3192","0")
HP=os.environ.get("TRIAL_HP","0")
GAME=MODE.startswith("game")
KICK=os.environ.get("TRIAL_KICK_PROFILE","0")
GAME_OBS=os.environ.get("TRIAL_GAME_OBS","0")
FIXED_GROUP=os.environ.get("TRIAL_FIXED_GROUP","0")
assert MODE in ("fixed","off","game2","game4","game2-fec","game4-fec")

def mask():
    # Prefer separate physical cores when the guest exposes topology.
    chosen=[];seen=set()
    for cpu in MASK:
        try: group=Path(f"/sys/devices/system/cpu/cpu{cpu}/topology/thread_siblings_list").read_text().strip()
        except OSError: group=str(cpu)
        if group not in seen:
            chosen.append(cpu);seen.add(group)
        if len(chosen)==SERVER_CORES:return chosen
    for cpu in MASK:
        if cpu not in chosen:chosen.append(cpu)
        if len(chosen)==SERVER_CORES:return chosen
    raise RuntimeError("insufficient server CPU mask")

def core_ticks():
    return {l.split()[0]:[int(x) for x in l.split()[1:9]] for l in Path("/proc/stat").read_text().splitlines() if re.fullmatch(r"cpu\d+",l.split()[0] if l.split() else "")}

def sample_cpu(server,client,apps):
    def proc(p,threads=False):
        try:
            row={"ticks":app.cpu(p)}
            if threads:row["threads"]=app.thread_cpu(p)
            return row
        except (OSError,ValueError):return None
    return {"ns":time.monotonic_ns(),"per_core":core_ticks(),"psi":Path("/proc/pressure/cpu").read_text().strip(),
            "server":proc(server,True),"client":proc(client,True),
            "apps":{f"{i}-{p.fixture_log.name}":proc(p) for i,p in enumerate(apps)}}

def cpu_intervals(samples):
    out={}
    for a,b in zip(samples,samples[1:]):
        if b["ns"]-a["ns"]<500_000_000:continue
        for core,x in a["per_core"].items():
            y=b["per_core"].get(core)
            if y is None:continue
            d=[j-i for i,j in zip(x,y)];n=sum(d)
            if n<=0:continue
            row=out.setdefault(core,{"busy_pct":[],"softirq_pct":[],"steal_pct":[]})
            row["busy_pct"].append(100*(1-(d[3]+d[4])/n))
            row["softirq_pct"].append(100*d[6]/n)
            row["steal_pct"].append(100*d[7]/n)
    return {core:{**r,"saturated_intervals_ge95":sum(v>=95 for v in r["busy_pct"]),"samples":len(r["busy_pct"])} for core,r in out.items()}

def launch(idx,variant,d,certs,procs):
    cores=mask()
    def start(ns,file,*args):
        p=h.spawn(ns,d/file,*args)
        procs.append(p)
        return p
    def wait(p,marker):
        h.until(p,lambda:marker in p.fixture_log.read_text())
    def wait_all(ps,marker,seconds=60):
        deadline=time.monotonic()+seconds
        pending=list(ps)
        while pending:
            for p in list(pending):
                if marker in p.fixture_log.read_text(errors="replace"):pending.remove(p)
                elif p.poll() is not None:raise RuntimeError(f"app exited before {marker}: {p.fixture_log.name}")
            if pending and time.monotonic()>=deadline:raise TimeoutError(f"common {marker} deadline: {len(pending)} pending")
            if pending:time.sleep(.05)
    mixed.shape(0)
    common=["--server-name","wbd-h2228.example.test","--route-key-hex-file",certs/"route-key.hex",
            "--mode","fec-fixed" if MODE=="fixed" else "normal","--outer-mtu","1460"]+(["--fec-profile","6"] if MODE=="fixed" else [])
    if GAME:common=["--server-name","wbd-h2228.example.test","--route-key-hex-file",certs/"route-key.hex","--mode",MODE[:5],"--game-fec","fixed6" if MODE.endswith("-fec") else "off","--outer-mtu","1460"]
    env=["env","-u","WBD_FEC_MAX_PIPELINE","LD_LIBRARY_PATH="+str(ROOT),"WBD_M0_ACK_PROBE=2","WBD_H3182_CHECKSUM="+CHECKSUM,"WBD_H3185_HP_CORE="+HP,"WBD_H3196_KICK_PROFILE="+KICK,"WBD_H3199_GAME_FLUSH_OBS="+GAME_OBS,"WBD_H3203_GAME_GROUP_OBS=1","WBD_H3203_GAME_GROUP_FIXED6="+FIXED_GROUP,"WBD_FEC_RECOVERY_OBSERVE=1"]
    if not GE: env.append("WBD_M0_NATIVE_PACE_MBPS=0")
    server_env=env+["WBD_H3171_ACK_PARALLEL=0","WBD_H3174_SHARDS="+os.environ.get("TRIAL_SHARDS","0"),"WBD_H3171_BUDGET="+os.environ.get("TRIAL_BUDGET","0"),"WBD_H3176_REAL_READY=1","WBD_H3179_MAILBOX_BATCH="+os.environ["TRIAL_BATCH"],"WBD_H3179_ALL_MIDDLE="+os.environ["TRIAL_ALL"],"WBD_H3180_FLOW_FAIR="+os.environ["TRIAL_FAIR"],"WBD_H3178_M4_TOKEN="+TOKEN,"WBD_H3182_DRIVER_PROFILE="+DRIVER,"WBD_H3183_FEC_HELPER="+FEC_HELPER,"WBD_H3183_FEC_PROFILE="+FEC_PROFILE,"WBD_H3186_SETTLE_REUSE="+SETTLE,"WBD_H3187_CHILD_M4="+CHILD,"WBD_H3188_ELASTIC_RESERVE="+RESERVE,"WBD_H3190_WIDE_OFF="+WIDE_OFF,"WBD_H3193_WIDE_FIXED6="+WIDE_FIXED,"WBD_H3192_CHILD_FENCE="+H3192]
    s=start(h.S,"server.log","taskset","-c",",".join(map(str,cores)),*server_env,"WBD_H3154="+variant,
            ROOT/"wbd-v4-server","--raw-interface","wan0","--local-ip","10.248.82.2","--local-port","443",
            "--tun-name","wbds0","--tun-ipv4","10.66.0.1/24","--users-file",certs/"users.json",
            "--lease-pool","10.66.0.128/25","--tls-cert",certs/"cert.pem","--tls-key",certs/"key.pem",*common)
    wait(s,"V4_PUBLIC_GAME_MULTI_SERVER_READY role=server port=443" if GAME else "V4_PUBLIC_MULTI_SERVER_READY role=server port=443")
    c=start(h.C,"client.log","taskset","-c",",".join(str(i) for i in MASK if i not in cores),*env,
            ROOT/"wbd-v4-client","--raw-interface","wan0","--local-ip","10.248.81.2","--local-port",str(44100+idx*16),
            "--peer-ip","10.248.82.2","--peer-port","443","--tun-name","wbdc0","--username","bench",
            "--password","DUAL-TCP-FIXTURE","--auto-ip","--installation-id-file",certs/f"install-{idx}","--rotation-interval",ROTATION,*common)
    wait(c,"V4_ORIGINAL_GO_GAME_NATIVE_READY role=client" if GAME else "V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client")
    wait(s,"WBD_DUAL_RUST_TCP_OWNER_START")
    h.ns(h.C,"ip","route","replace",app.HOST+"/32","dev","wbdc0")
    lease=json.loads(h.ns(h.C,"ip","-j","route","get",app.HOST))[0]["prefsrc"]
    gate=d/"load-go"
    cmd=["env","WBD_M0_FIXTURE_LOAD_GO="+str(gate),"WBD_UDP_RATE_MBPS="+str(app.UDP_RATE//1_000_000),sys.executable,"-u",SELF]
    args=[lease,gate,str(15404+idx),f"{os.environ['GITHUB_RUN_ID']}-{idx}"]
    udp_origin=start(h.T,"udp-origin.log",*cmd,"udp","origin",*args)
    wait(udp_origin,"UDP_READY")
    udp_client=start(h.C,"udp-client.log",*cmd,"udp","client",*args)
    sender,receiver=(udp_origin,udp_client) if DIRECTION=="down" else (udp_client,udp_origin)
    for p in (sender,receiver): wait(p,"LOAD_READY")
    # Already impaired at the first real TCP SYN. Never reset netem after the preface.
    mixed.shape(GE)
    setup_deadline=time.monotonic()+70
    origins=[start(h.T,f"origin{flow}.log",*cmd,"tcp","origin",5402+flow*10) for flow in range(N)]
    wait_all(origins,"SOURCE_READY",max(0,setup_deadline-time.monotonic()))
    receivers=[start(h.C,f"client{flow}.log",*cmd,"tcp","client",5402+flow*10) for flow in range(N)]
    pairs=list(zip(origins,receivers)) if DIRECTION=="down" else list(zip(receivers,origins))
    wait_all(origins+receivers,"LOAD_READY",max(0,setup_deadline-time.monotonic()))
    def snapshot():
        return [app.cpu(s),app.cpu(c),app.thread_cpu(s),app.host_cpu(),app.qdisc(),time.monotonic(),app.thread_cpu(c)]
    pre=snapshot()
    samples=[sample_cpu(s,c,procs[2:])]
    end=threading.Event()
    def monitor():
        while not end.wait(1.0):
            try:samples.append(sample_cpu(s,c,procs[2:]))
            except (OSError,ValueError):pass
    watcher=threading.Thread(target=monitor,daemon=True);watcher.start()
    tmp=gate.with_suffix(".tmp")
    gate_ns=time.monotonic_ns()+200_000_000
    tmp.write_text(str(gate_ns))
    tmp.replace(gate)
    try:
        deadline=time.monotonic()+SECONDS+85
        for p in procs[2:]:p.wait(max(.1,deadline-time.monotonic()))
        post=snapshot()
    finally:
        end.set();watcher.join()
        samples.append(sample_cpu(s,c,procs[2:]))
        h.save(d/"cpu-samples.json",{"hz":HZ,"server_mask":cores,"gate_ns":gate_ns,"samples":samples})
    h.stop(c)
    h.stop(s)
    return pre,post,s,c,pairs,sender,receiver,samples,gate_ns

def measure(idx,variant,certs):
    d=h.O/f"{idx:02}-{variant}"
    d.mkdir()
    procs=[]
    row=dict(direction=DIRECTION,ack_parallel="0",shards=os.environ.get("TRIAL_SHARDS","0"),real_ready="1",mail_batch=os.environ["TRIAL_BATCH"],all_middle=os.environ["TRIAL_ALL"],flow_fair=os.environ["TRIAL_FAIR"],budget=os.environ.get("TRIAL_BUDGET","0"),variant=variant,ge=GE,flows=N,seconds=SECONDS,mask=mask(),source=os.environ["PRODUCT_SOURCE"],udp_size=app.UDP_SIZE,udp_target_mbps=app.UDP_RATE/1e6,tcp_target_mbps_per_flow=app.TCP_RATE,ok=False)
    try:
        pre,post,s,c,pairs,sender,receiver,samples,gate_ns=launch(idx,variant,d,certs,procs)
        results=[]
        for tx,rx in pairs:
            a,b=app.read(tx.fixture_log),app.read(rx.fixture_log)
            exact=(a["sent"]==b["received"]>0 and b["sent"]==a["received"] and a["tx_sha256"]==b["rx_sha256"]
                   and b["tx_sha256"]==a["rx_sha256"] and a["rx_end"]==b["rx_end"]=="eof" and not a["errors"] and not b["errors"])
            assert a.get("native_gate_ns")==b.get("native_gate_ns")==gate_ns
            bins=b["rx_bytes_per_second"]
            results.append(dict(bytes=b["received"],sent_bytes=a["sent"],sent_mbps=a["sent"]*8e-6/SECONDS,sha=b["rx_sha256"],exact=exact,mbps=sum(bins)*8e-6/SECONDS,
                                max_gap=b["mixed_tcp_max_no_rx_s"],zero_s=bins.count(0),active_bins=sum(v>0 for v in bins),rx_bins=bins))
        tx,rx=app.read(sender.fixture_log),app.read(receiver.fixture_log)
        account=mixed.account(tx,rx,require_offer=False)
        assert tx.get("native_gate_ns")==rx.get("native_gate_ns")==gate_ns
        valid_udp_offer=bool(tx.get("offer_qualified")) and tx["offer_mbps"]>=.95*(app.UDP_RATE/1e6)
        overlap=[sum(i<len(v["rx_bins"]) and v["rx_bins"][i]>0 for v in results) for i in range(SECONDS)]
        gib=(sum(v["bytes"] for v in results)+rx["received"]*app.UDP_SIZE)/2**30
        elapsed=post[5]-pre[5]
        times=[(post[i]-pre[i])/HZ for i in range(2)]
        diffs=[x-y for x,y in zip(post[3],pre[3])]
        row.update(tcp=results,mbps=sum(v["mbps"] for v in results),udp=account,udp_p99=rx["sample_oneway_p99_ms"],
                   udp_offer_qualified=valid_udp_offer,udp_offer_pps=tx["sent"]/tx["elapsed_s"],udp_delivered_pps=rx["received"]/tx["elapsed_s"],
                   udp_sender_app_cpu_s=tx.get("app_cpu_s"),udp_receiver_app_cpu_s=rx.get("app_cpu_s"),
                   concurrent_active_flows_by_second=overlap,seconds_all_flows_delivered=overlap.count(N),cpu_intervals=cpu_intervals(samples),
                   tcp_accepted_mbps=sum(v["sent_mbps"] for v in results),tcp_target_reached=app.TCP_RATE==0 or all(v["sent_mbps"]>=.95*app.TCP_RATE for v in results),
                   udp_offer=tx["offer_mbps"],sender_s_gib=times[0]/gib,total_s_gib=sum(times)/gib,elapsed=elapsed,
                   cores=[v/elapsed for v in times],host_busy=1-(diffs[3]+diffs[4])/sum(diffs),
                   threads={f"{v['name']}-{tid}":(v["ticks"]-pre[2].get(tid,{"ticks":0})["ticks"])/HZ for tid,v in post[2].items()},
                   client_threads={f"{v['name']}-{tid}":(v["ticks"]-pre[6].get(tid,{"ticks":0})["ticks"])/HZ for tid,v in post[6].items()},
                   observed_loss={},qdisc_before=pre[4],qdisc_after=post[4],middle={},stop_codes=[c.returncode,s.returncode])
        for dev,x in pre[4].items():
            y=post[4][dev]
            drops=y["drops"]-x["drops"]
            row["observed_loss"][dev]=100*drops/(drops+y["packets"]-x["packets"])
            if GE:
                assert y["options"]["delay"]["delay"]==.2 and "loss-gemodel" in y["options"] and drops>0
        for proc,role in ((c,"client"),(s,"server")):
            log=proc.fixture_log.read_text(errors="replace")
            assert "V4_PUBLIC_SHARED_TUN_STOP" in log and "reader_joined=1" in log
            if GAME:
                assert f"V4_PUBLIC_GAME_FEC_APPLIED role={role} lanes={MODE[4]} mode="+("fixed profile=6" if MODE.endswith("-fec") else "off profile=0") in log,role
            elif MODE=="fixed":assert any(all(k in l for k in ("mode=fixed","profile=6","applied=1","pending=false")) for l in log.splitlines()),role
            else:assert "mode=off" in log or "mode=normal" in log or "mode=fec-off" in log,role
            row["middle"][role]=app.tcp_last(log,role)
            assert row["middle"][role],role
            row.setdefault("kick_markers",{})[role]=[l for l in log.splitlines() if "H3196_KICK_SITE " in l]
            row.setdefault("game_obs",{})[role]=[l for l in log.splitlines() if "H3199_GAME_FLUSH" in l]
            if GAME_OBS=="1":
                assert any("phase=source" in l and re.search(r"flushes=[1-9][0-9]*",l) for l in row["game_obs"][role]),role
                assert any("H3199_GAME_FLUSH_HIST " in l for l in row["game_obs"][role]),role
            else:assert not row["game_obs"][role],role
            row.setdefault("fixed_group_markers",{})[role]=[l for l in log.splitlines() if "H3203_GAME_GROUP " in l]
            row.setdefault("game_fec_markers",{})[role]=[l for l in log.splitlines() if any(k in l for k in ("H3203_GAME_FEC_RECOVERY ","WBD_GAME_FEC_PIPELINE_STOP ","V4_PUBLIC_GAME_FEC_COUNTERS "))]
            assert row["fixed_group_markers"][role] and any("H3203_GAME_FEC_RECOVERY " in l for l in row["game_fec_markers"][role]),role
            for l in row["fixed_group_markers"][role]:
                assert "profile=6 depth=2" in l and "uncertain_lanes=0" in l and "group_error_lanes=0" in l,role
                if FIXED_GROUP=="0":
                    counts=re.search(r"groups=(\d+).*?original_calls=(\d+).*?actual_calls=(\d+)",l)
                    assert counts and int(counts[1])==0 and counts[2]==counts[3],role
            if FIXED_GROUP=="1" and role=="server":
                assert any(re.search(r"groups=[1-9][0-9]*",l) for l in row["fixed_group_markers"][role]),"no actual Fixed6 grouping"

            if KICK=="1":
                assert row["kick_markers"][role],role
                assert any("site=publish" in l and re.search(r"\bchecks=[1-9]",l) and re.search(r"\bring_published=[1-9]",l) for l in row["kick_markers"][role]),role
            else:assert not row["kick_markers"][role],role
        row.update(fec_mode=MODE,kick_profile=KICK,token=TOKEN,checksum=CHECKSUM,driver_profile=DRIVER,fec_helper=FEC_HELPER,fec_profile=FEC_PROFILE,rotation=ROTATION)
        witness=re.findall(r"H3178_ATTEMPT lane=(\d+) matched=(\d+) stale=(\d+) changed=(\d+) unclosed=(\d+)",log)
        row["token_receipts"]=[list(map(int,a)) for a in witness]
        if TOKEN=="1":
            assert witness and sum(int(a[1]) for a in witness)>0
            assert not any(x in log for x in ("H3178_ATTEMPT_ORDER_FAIL","H3178_TOKEN_CLOCK_MISSING"))
            assert not any(int(a[2]) or int(a[4]) for a in witness),witness
        else:assert not witness
        if DRIVER=="1":assert "H3182_DRIVER_STAGE" in log and "phase=stop" in log
        else:assert "H3182_DRIVER_STAGE" not in log
        if FEC_PROFILE=="1":assert "H3183_FEC_MATH" in log
        if FEC_HELPER=="1":
            fp=re.search(r"H3183_FEC_PIN main=(\d+) owner_helper=(\d+) fec_helper=(\d+) actual=(\d+)",log)
            assert fp
            m,o,f,a=map(int,fp.groups())
            assert a==f and len({m,o,f})==3 and {m,o,f}.issubset(set(mask()))
            row["fec_pin"]=[m,o,f]
        else:assert "H3183_FEC_PIN" not in log
        row.update(settle=SETTLE,child=CHILD,reserve=RESERVE)
        row["settle_receipts"]=re.findall(r"H3186_SETTLE batches=(\d+) indexed=(\d+) records=(\d+)",log)
        if SETTLE=="1":assert row["settle_receipts"] and sum(int(v[0]) for v in row["settle_receipts"])>0
        else:assert not row["settle_receipts"]
        row["child_gates"]=[l for l in log.splitlines() if "H3187_GATES " in l]
        row["child_carrier"]=[l for l in log.splitlines() if "H3187_CARRIER_CHILD " in l]
        if CHILD=="1":
            assert row["child_gates"] and "H3187_CHILD_M4_FAIL" not in log
        else:assert not row["child_gates"]
        row["elastic_reserve"]=[l for l in log.splitlines() if "H3188_ELASTIC_RESERVE " in l]
        if RESERVE!="0":
            assert row["elastic_reserve"]
        else:assert not row["elastic_reserve"]
        row.update(wide_off=WIDE_OFF,wide_fixed=WIDE_FIXED,h3192=H3192,hp=HP)
        row["wide_markers"]=[l for l in log.splitlines() if "H3190_WIDE_OFF " in l or "H3193_WIDE_FIXED6 " in l]
        if WIDE_OFF=="1" or WIDE_FIXED=="1":assert row["wide_markers"]
        row["fence_markers"]=[l for l in log.splitlines() if "H3192_" in l]
        if H3192=="1":assert any("H3192_GATES " in l for l in row["fence_markers"]) and any("H3192_FRONT_CLASS " in l for l in row["fence_markers"])
        row["witness"]=[l for l in log.splitlines() if "H3154_" in l or "H3171_" in l or "H3174_" in l or "H3179_" in l or "H3180_" in l or "WBD_H3066_FIXED_REPAIR_STOP " in l or "WBD_LINUX_SERVER_CPU phase=start " in l]
        assert all(v['exact'] for v in results) and all(p.returncode==0 for p in procs[2:])
        assert c.returncode==s.returncode==0 and row['udp_p99'] is not None
        if variant=="base":assert "H3154_PIN" not in log
        else:
            main,helper,actual=map(int,re.search(r'H3154_PIN main=(\d+) helper=(\d+) actual=(\d+)',log).groups())
            assert helper==actual!=main and {main,helper}.issubset(set(mask()))
            assert re.search(r'H3154_STOP worker=\S+ jobs=\d+',log)
            activated=bool(re.search(r'H3154_STOP worker=\S+ jobs=[1-9]',log) and re.search('H3154_TCP output_frames=[1-9]' if variant=="A" else 'H3154_FEC ready_blocks=[1-9]',log))
            p=re.search(r"H3171_OWNER jobs=(\d+)",log)
            row["parallel_jobs"]=int(p[1]) if p else 0
            if row["ack_parallel"]=="1" or row["budget"]=="1":assert p and "poisoned=false" in log
            sp=re.search(r"H3174_SHARDS ready_jobs=(\d+) ack_jobs=(\d+)",log)
            row["shard_jobs"]=int(sp[1])+int(sp[2]) if sp else 0
            if row["shards"]=="1":
                assert sp and "poisoned=false" in log
                ready_profile=re.search(r"H3174_SHARDS .*?real_ready=(true|false) wake_skipped=(\d+)",log)
                assert ready_profile and ready_profile[1]==("true" if row["real_ready"]=="1" else "false")
                row["wake_skipped"]=int(ready_profile[2])
                all_profile=re.search(r"H3174_SHARDS .*?all_inputs=(\d+) all_nonack=(\d+)",log)
                assert all_profile
                row["all_inputs"],row["all_nonack"]=map(int,all_profile.groups())
                if row["all_middle"]=="0":assert row["all_inputs"]==0
                bp=re.search(r"H3179_MAILBOX count_hint=true prefix_calls=(\d+) prefix_items=(\d+)",log)
                if row["mail_batch"]=="1" or row["all_middle"]=="1":assert bp
                if bp:row["prefix_calls"],row["prefix_items"]=map(int,bp.groups())
                fk=re.search(r"H3180_MIDDLE_FAIR peak_flows=(\d+) peak_depth=(\d+) pops=(\d+) multi_pops=(\d+)",log)
                if row["flow_fair"]=="1":assert fk
                else:assert fk is None
                if fk:row["fair_peak"],row["fair_depth"],row["fair_pops"],row["fair_multi"]=map(int,fk.groups())
            row["helper_activated"]=activated or row["parallel_jobs"]>0 or row["shard_jobs"]>0
            allow_idle=app.TCP_RATE>0 and os.environ.get("TRIAL_ALLOW_IDLE_HELPER")=="1"
            assert activated or allow_idle or row["parallel_jobs"]>0 or row["ack_parallel"]=="1" or row["budget"]=="1" or row["shards"]=="1"
        row["qualification"]="OFFER_AND_SOCKET_QUALIFIED" if valid_udp_offer and account["receiver_socket_drops"]==0 else "GENERATOR_OR_RECEIVER_CAPACITY_CHECK_REQUIRED"
        if overlap.count(N)<.90*SECONDS:row["flow_overlap_status"]="NOT_ALL_STREAMS_SUSTAINED_IN_EACH_BIN"
        else:row["flow_overlap_status"]="ALL_STREAMS_SUSTAINED"
        row["ok"]=True
    except Exception:
        row['error']=traceback.format_exc()[-1300:]
    finally:
        for p in reversed(procs):
            if p.poll() is None:
                try:h.stop(p)
                except Exception:row["ok"]=False
        h.save(d/"result.json",row)
        print("TRIAL",json.dumps(row),flush=True)
    return row

def main():
    os.umask(0o077)  # owner-only ephemeral identity and TLS input
    assert len(MASK)>=SERVER_CORES+(1 if SERVER_CORES==3 else 2) and SERVER_CORES in (2,3,4) and N in (1,2,4,8,16) and GE in (0,20)
    assert app.UDP_SIZE in (128,192) and app.UDP_RATE==int(os.environ["H2947_UDP_MBPS"])*1_000_000
    m=json.loads((ROOT/"manifest.json").read_text())
    assert m["source_sha"]==os.environ["PRODUCT_SOURCE"] and m["build_glibc"]=="glibc 2.31"
    assert not set(h.N).intersection(h.run("ip","netns","list").split())
    try:
        mixed.prepare()
        with tempfile.TemporaryDirectory(prefix="h3154-") as tmp:
            d=Path(tmp)
            (d/"route-key.hex").write_text(hashlib.sha256(os.urandom(32)).hexdigest()+"\n")
            (d/"users.json").write_text(json.dumps({"bench":"DUAL-TCP-FIXTURE"}))
            h.run("openssl","req","-x509","-newkey","rsa:2048","-sha256","-days","1","-nodes",
                "-out",d/"cert.pem","-keyout",d/"key.pem","-subj","/CN=wbd-h2228.example.test",
                "-addext","subjectAltName=DNS:wbd-h2228.example.test")
            order=["base","A","B"] if os.uname().machine=="x86_64" else ["B","A","base"]
            requested=os.environ.get("TRIAL_ORDER")
            if requested is not None:
                assert N in (1,2,4,8,16) and GE in (0,20) and requested in ("base,A","A,base","A","base")
                order=requested.split(",")
            rows=[measure(i,v,d) for i,v in enumerate(order)]
            h.save(h.O/"summary.json",dict(source=m["source_sha"],arch=m["architecture"],rows=rows))
            assert all(r["ok"] for r in rows)
    finally:
        for n in reversed(h.N):subprocess.run(["ip","netns","del",n],check=False)
if __name__=="__main__":
    if len(sys.argv)==1:main()
    elif sys.argv[1]=="udp":app.udp_peer(sys.argv[2],DIRECTION,*sys.argv[3:])
    else:
        app.PORT=int(sys.argv[3])
        app.peer(sys.argv[2],DIRECTION)
