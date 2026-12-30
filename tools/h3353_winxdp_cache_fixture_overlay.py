"""H3328 minimal extension of exact H3317 proven WinDivert fixture.
Only fixture code, no source/probe/driver modifications.
"""
import os
from pathlib import Path

BRANCH="experiment/m0-h3317-linux-fec-audit"
assert os.environ["GITHUB_ACTIONS"]=="true" and os.environ["RUNNER_ENVIRONMENT"]=="github-hosted"
assert os.environ["GITHUB_REF"]=="refs/heads/"+BRANCH
assert os.environ["H3328_COMPARE_ARM"]=="base"
assert os.environ["H3353_CAPACITY_ARM"] in ("A","B")
assert os.environ["H3303_WIN_FLOWS"]=="1"
assert os.environ["H3310_FORMAL_SECONDS"]=="60"
assert os.environ["H3310_EXPECT_BACKEND"]=="xdp"
assert os.environ["WBD_OUTER_STRESS_DIRECTION"]=="up"
assert os.environ["WBD_WL_PUBLIC_MODE"] in ("game4","game4-fec")
assert os.environ.get("WBD_H3349_GAME_WIDE_CACHE")==("0" if os.environ["H3353_CAPACITY_ARM"]=="A" else None)
assert os.environ.get("WBD_H3349_GAME_WIDE_PRESSURE") is None
assert os.environ["WBD_H3342_GAME_AUDIT"]=="1"
assert os.environ["PRODUCT_SOURCE"]==os.environ["H3285_PEER_SOURCE"]
legacy=Path("tools/h3316_win_fec_grade_audit_fixture_overlay.py")
text=legacy.read_text(encoding="utf-8").replace("experiment/m0-h3310-windivert",BRANCH)
# Legacy source is an exact committed fixture from H3317, not product code.
exec(compile(text,str(legacy),"exec"),{"__name__":"h3317_legacy_fixture","__file__":str(legacy)})

def edit(name,transform):
    p=Path("tools",name)
    s=p.read_text(encoding="utf-8")
    def exact(old,new):
        nonlocal s
        assert s.count(old)==1,(name,repr(old[:160]),s.count(old))
        s=s.replace(old,new)
    transform(exact)
    compile(s,name,"exec")
    p.write_text(s,encoding="utf-8",newline="\n")

def starvation(exact):
    exact("from m0_outer_stress import gate_start, ready","from m0_outer_stress import gate_start, ready\nfrom h3328_win_quota_fixture import CpuCaps")
    exact('    procs = {}\n\n    def start(flow, role, token):','    procs = {}\n    caps=None\n    ping_proc=None\n\n    def start(flow, role, token):')
    exact('        row["affinity"]=affinity_setup(win_pid,wsl_base)','''        row["affinity"]=affinity_setup(win_pid,wsl_base)
        caps=CpuCaps(out,win_pid,wsl_base,server_cmd,topo)
        try:
            caps.start()
        except Exception as exc:
            row["h3328_quota_unqualified"]={"reason":"actual Windows Job hard-cap or exact path counter unavailable","error":type(exc).__name__,"detail":str(exc)[:200]}
            print("H3328_CPU_CAP_UNQUALIFIED "+json.dumps(row["h3328_quota_unqualified"]),flush=True)
            raise
'''.rstrip())
    # Gate semantics unchanged. Capture formal PRE+0 and PRE+35 second
    # process/window link counters, with monotonic sample offset readback.
    exact('''            stage = gate.with_suffix(".pending")
            stage.write_text(str(time.time_ns()+900_000_000),encoding="ascii")
            stage.replace(gate)
            deadline = time.monotonic()+TOTAL+110
            end_active=time.monotonic()+TOTAL
            while time.monotonic()<end_active and any(proc.poll() is None for proc in procs.values()):
                time.sleep(min(5,max(0,end_active-time.monotonic())))
                sample()
            for proc in procs.values():
                proc.wait(timeout=max(1,deadline-time.monotonic()))''','''            stage=gate.with_suffix(".pending")
            epoch_ns=time.time_ns()+900_000_000
            stage.write_text(str(epoch_ns),encoding="ascii")
            stage.replace(gate)
            start_mono=time.monotonic()+(epoch_ns-time.time_ns())/1e9
            formal_begin=start_mono+PRE
            formal_end=formal_begin+SECONDS
            deadline=start_mono+TOTAL+110
            time.sleep(max(0,formal_begin-time.monotonic()))
            ping_log=out/"h3328-gateway-ping.log"
            with ping_log.open("w",encoding="utf-8") as pl:
                ping_proc=subprocess.Popen(["ping.exe","-n",str(SECONDS),"-w","900",origin],stdout=pl,stderr=subprocess.STDOUT)
            row["h3328_ping_started_monotonic"]=time.monotonic()
            caps.capture("begin")
            sample()
            next_sample=max(formal_begin+5,time.monotonic()+1)
            while next_sample<formal_end-5:
                time.sleep(max(0,next_sample-time.monotonic()))
                sample()
                next_sample+=5
            time.sleep(max(0,formal_end-time.monotonic()))
            ping_cutoff=ping_proc.poll() is None
            if ping_cutoff:ping_proc.kill();ping_proc.wait(timeout=5)
            caps.capture("end")
            row["h3328_quota"]=caps.finish()
            sample()
            ping_raw=ping_log.read_text(encoding="utf-8",errors="replace")
            replies=[float(v) if sign=="=" else 0.5 for sign,v in re.findall(r"Reply from 10\.66\.0\.1:.*?time([=<])(\d+)ms",ping_raw,re.I)]
            def pct(xs,q):
                if not xs:return None
                ys=sorted(xs);return ys[min(len(ys)-1,int(len(ys)*q))]
            sent=re.search(r"Packets: Sent = (\\d+)",ping_raw,re.I)
            actual_sent=int(sent.group(1)) if sent else None
            row["h3328_gateway_ping"]=dict(configured_attempts=SECONDS,actual_sent=actual_sent,parsed_success=len(replies),observed_missing=actual_sent-len(replies) if actual_sent is not None else None,p50_ms=pct(replies,.5),p99_ms=pct(replies,.99),max_ms=max(replies) if replies else None,raw=ping_raw,process_rc=ping_proc.returncode,cutoff_terminated=ping_cutoff,scope="native 10.66.0.1 ICMP; cutoff before formal end capture; <1ms assigned .5 for quantiles; if no summary actual sent unknown")
            for proc in procs.values():
                proc.wait(timeout=max(1,deadline-time.monotonic()))''')
    exact('''        gate.unlink(missing_ok=True)
        gate.with_suffix(".pending").unlink(missing_ok=True)''','''        if ping_proc is not None and ping_proc.poll() is None:
            ping_proc.kill();ping_proc.wait(timeout=5)
        if caps is not None:
            try:caps.close()
            except Exception as exc:
                row["h3328_quota_cleanup_error"]=type(exc).__name__
                row["status"]="CPU_QUOTA_CLEANUP_FAILURE"
        gate.unlink(missing_ok=True)
        gate.with_suffix(".pending").unlink(missing_ok=True)''')
    exact('    underlay=work["clean_underlay"]','''    # Live product Stop counters, no extra measurement in the product binary.
    quota=work["h3328_quota"]; flags=list(quota["formal"]["flags"]); cap_flags=list(quota["formal"]["cap_flags"])
    mode_fec="off" if mode in ("normal","game2","game4") else "auto" if mode=="auto" else "fixed"
    planned=generated=offered=copied=None
    if mode_fec!="off":
        if audit_win["game"]:
            planned=sum(v["planned"] for v in audit_win["game"])
            generated=sum(v["generated"] for v in audit_win["game"])
            offered=sum(v["offered"] for v in audit_win["game"])
            copied=sum(v["copied"] for v in audit_win["game"])
        elif audit_win["normal"]:
            planned=sum(v["planned"] for v in audit_win["normal"])
            generated=sum(v["generated"] for v in audit_win["normal"])
            copied=sum(v["driver_copied"] for v in audit_win["normal"])
        if mode_fec=="fixed" and (planned is None or planned<=0):flags.append("missing_fixed_fec_plan")
    repair={"mode":mode_fec,"configured_grade":os.environ["H3316_FEC_GRADE"] if mode_fec=="fixed" else None,
            "planned":planned,"generated":generated,"offered":offered,"actual_copied":copied,
            "generated_pct_plan":100*generated/planned if planned and generated is not None else None,
            "offered_pct_plan":100*offered/planned if planned and offered is not None else None,
            "copied_pct_plan":100*copied/planned if planned and copied is not None else None,
            "normal_offer_unavailable":bool(audit_win["normal"] and offered is None),
            "auto_active":bool(planned) if mode_fec=="auto" else None}
    # Actual Linux peer socket drops and M4 evidence remain independent of a
    # scoped WSL path byte count. WinXDP published==completed is not peer delivery.
    if not lx or lp<=0 or ld!=0 or any("unavailable" in x or "drops" not in x for x in lx):flags.append("peer_packet_socket_drops_or_missing")
    if backend_rec["backend"]=="divert":
        win_rx_drop=backend_rec["rx"].get("dropped") # not emitted by stock WFP owner
    else:
        xrx=audit_fields(c,"WBD_XDP_RX_STOP")
        win_rx_drop=sum(v["dropped"] for v in xrx) if xrx and all("dropped" in v for v in xrx) else None
        if win_rx_drop is None:flags.append("windows_native_rx_drop_stats_missing")
    if win_rx_drop:flags.append("windows_native_rx_drop")
    linux_m4=audit_fields(s,"WBD_M0_TCP_M4_CLOCK")
    if linux_m4 and any(v.get("not_proven_copied",0) or v.get("no_same_turn_m4",0) for v in linux_m4):flags.append("linux_m4_unproven")
    def guest_cores(raw):
        return {v[0]:[int(x) for x in v[1:9]] for l in raw.splitlines() if (v:=l.split()) and re.fullmatch(r"cpu\\d+",v[0])}
    guest_core={}
    for x,y in zip(work.get("cpu_samples",[]),work.get("cpu_samples",[])[1:]):
        a=guest_cores(x["guest_proc_stat"]);b=guest_cores(y["guest_proc_stat"])
        for cpu,old in a.items():
            if cpu not in b:continue
            delta=[q-p for p,q in zip(old,b[cpu])]
            if min(delta)<0 or sum(delta)<=0:continue
            v=guest_core.setdefault(cpu,{"busy":[],"softirq":[],"steal":[]})
            v["busy"].append(100*(sum(delta)-delta[3]-delta[4])/sum(delta))
            v["softirq"].append(100*delta[6]/sum(delta))
            v["steal"].append(100*delta[7]/sum(delta))
    guest_core={cpu:{"busy_peak":max(v["busy"]),"busy_intervals_ge95":sum(x>=95 for x in v["busy"]),
                     "softirq_peak":max(v["softirq"]),"steal_peak":max(v["steal"]),"samples":len(v["busy"])} for cpu,v in guest_core.items()}
    if not guest_core or any(v["busy_intervals_ge95"]>=3 for v in guest_core.values()):flags.append("guest_core_pressure_or_missing")
    if flags:quota["formal"]["qualified_same_scope_cpu_s_per_GiB"]=None
    def marks(log):
        keep=("H3303_WIN_UPLINK","H3314_DIVERT_GAME_ROW","H3315_DIVERT_GAME_REPAIR_FEEDBACK","H3316_WIN_GAME_FEC",
              "H3317_","H3319_","H3274_","H3276_","H3288_","H3296_","H3298_","WBD_M0_WORK_CREDIT_STOP",
              "WBD_M0_TCP_M4_CLOCK","WBD_GAME_FEC_PIPELINE_STOP","WBD_H3066_FIXED_REPAIR_STOP","WBD_FEC_MAX_PIPELINE_STOP",
              "H3303_GAME_FEC_RX_STOP","H3303_GAME_RX_LANE_STOP","WBD_DIVERT_TX_STOP","WBD_DIVERT_RX_STOP","WBD_XDP_TX_STOP","WBD_XDP_RX_STOP")
        return [l for l in log.splitlines() if any(k in l for k in keep)]
    queues={role:[{"admitted":list(map(int,a.split(","))),"served":list(map(int,b.split(","))),"refused":list(map(int,d.split(",")))} for a,b,d in re.findall(r"WBD_M0_WORK_CREDIT_STOP [^\\n]*?admitted=\\[([\\d, ]+)\\] served=\\[([\\d, ]+)\\] refused=\\[([\\d, ]+)\\]",log)] for role,log in (("windows",c),("linux",s))}
    actual={"cell":quota["cell"],"arm":quota["arm"],"backend":backend_rec["backend"],"mode":mode,
        "formal":quota["formal"],"job_setup":quota["win_setup"] if quota["arm"]=="cap" else None,"job_nested":quota["already_in_parent_job"],
        "gate_observed":work.get("h3303_adaptive_receipt"),"uplink_receipts":uplink_receipts,
        "internal_retx_pct":work.get("h3310_internal_up_retx_pct"),"repair":repair,"native_backend":backend_rec,
        "linux_packet_socket_rows":lx,"windows_native_rx_drops":win_rx_drop,"linux_m4":linux_m4,"queues":queues,"guest_per_core":guest_core,
        "gateway_ping":work["h3328_gateway_ping"],"path_flags":sorted(set(flags)),"cap_flags":sorted(set(cap_flags)),
        "native_stop_rows":{role:marks(log) for role,log in (("windows",c),("linux",s))}}
    work["h3328_actual"]=actual
    dump(dest/"h3328-actual.json",actual)
    print("H3328_WIN_ACTUAL "+json.dumps({k:v for k,v in actual.items() if k!="native_stop_rows"},separators=(",",":")),flush=True)
    underlay=work["clean_underlay"]''')
    exact('                    row["h3307_quality_evidence"]=summary','                    summary["h3328_actual"]=row["h3328_actual"]\n                    row["h3307_quality_evidence"]=summary')
    exact('keep=("WL_PUBLIC_REAL_MODE_","STARVE_PRESSURE_FAILED","H3307_FIXTURE_FAILURE_LOCATION"', 'keep=("H3328_","WL_PUBLIC_REAL_MODE_","STARVE_PRESSURE_FAILED","H3307_FIXTURE_FAILURE_LOCATION"')
    exact('                direct=quality["direct_underlay_unshaped"];out=[]','                direct=quality["direct_underlay_unshaped"];out=list(quality["h3328_actual"]["path_flags"])+list(quality["h3328_actual"]["cap_flags"])')
edit("m0_outer_win_starvation.py",starvation)
print("H3328 WinXDP/WinDivert same-cell real Windows user-process CPU cap fixture ready")

def capacity_receipts(exact):
    exact('    work["h3328_actual"]=actual','''    # The Windows GameTx scheduler records physical copy attempts, not
    # the driver's positive prefix. Keep both ledgers, never substitute.
    def cap_records(log,marker):
        out=[]
        for line in log.splitlines():
            if marker not in line:continue
            tail=line.split(marker,1)[1]
            fields=dict(re.findall(r"(\\w+)=(\\[[^\\]]*\\]|[^\\s]+)",tail))
            vals={}
            for key,v in fields.items():
                try:vals[key]=json.loads(v)
                except (ValueError,TypeError):vals[key]=v
            out.append(vals)
        return out
    arm=os.environ["H3353_CAPACITY_ARM"]
    sched=cap_records(c,"WBD_WINDOWS_GAME4_COPY_SCHEDULE ")
    wide_start=cap_records(c,"H3349_GAME_WIDE_START ")
    wide_stop=cap_records(c,"H3349_GAME_WIDE_STOP ")
    linux_wide_start=cap_records(s,"H3349_GAME_WIDE_START ")
    linux_wide_stop=cap_records(s,"H3349_GAME_WIDE_STOP ")
    field_ok=lambda z,k: isinstance(z.get(k),list) and len(z[k])==4 and all(isinstance(i,int) and i>=0 for i in z[k])
    schedule_exact=len(sched)==1 and sched[0].get("mode")==2 and all(field_ok(sched[0],k) for k in ("planned","sent","abandoned","capacity_evicted","deadline_expired","dispatch_pressure","late_max_ns"))
    selector_exact=schedule_exact and ((not wide_start and not wide_stop) if arm=="A" else (len(wide_start)==len(wide_stop)==1 and wide_start[0].get("jobs")==wide_stop[0].get("jobs")==8192 and wide_start[0].get("bytes")==16777216 and wide_start[0].get("pressure")==wide_stop[0].get("pressure")==0 and isinstance(wide_stop[0].get("peak"),int)))
    # Linux peer is intentionally the selected native default in both arms.
    peer_selector_exact=bool(linux_wide_start and linux_wide_stop) and all(v.get("jobs")==8192 and v.get("pressure")==0 for v in linux_wide_start+linux_wide_stop)
    raw_phys=cap_records(c,"H3342_GAME_M4_STOP ")
    raw_extra=cap_records(c,"H3342_GAME_SHORT_REPAIR_STOP ")
    phys=None;physical_exact=None
    if mode=="game4-fec":
        physical_exact=len(raw_phys)==len(raw_extra)==1
        if physical_exact:
            p,e=raw_phys[0],raw_extra[0]
            keys=[f"source_lane{i}" for i in range(4)]+[f"repair_lane{i}" for i in range(4)]
            physical_exact=all(isinstance(p.get(k),int) and p[k]>=0 for k in keys) and all(isinstance(e.get(f"lane{i}"),int) and e[f"lane{i}"]>=0 for i in range(4))
            if physical_exact:
                source=[p[f"source_lane{i}"] for i in range(4)]
                all_repair=[p[f"repair_lane{i}"] for i in range(4)]
                extra=[e[f"lane{i}"] for i in range(4)]
                base=[x-y for x,y in zip(all_repair,extra)]
                physical_exact=min(base)>=0 and sum(extra)==e.get("physical_copied")
                phys={"source_positive_by_lane":source,"all_repair_positive_by_lane":all_repair,"extra_positive_by_lane":extra,"base_repair_positive_by_lane":base,
                      "base_configured_physical_plan":planned*4 if planned is not None else None,"base_logical_positive":copied,
                      "extra_logical_plan":e.get("planned"),"extra_physical_plan":e.get("physical_planned"),"extra_logical_positive":e.get("copied")}
    xdp_tx=audit_fields(c,"WBD_XDP_TX_STOP")
    actual["h3353_capacity"]={"arm":arm,"cache_selector":"0" if arm=="A" else "unset","selector_exact":selector_exact,"peer_selector_exact":peer_selector_exact,
        "schedule_exact":schedule_exact,"copy_schedule":sched,"wide_start":wide_start,"wide_stop":wide_stop,"peer_wide_start":linux_wide_start,"peer_wide_stop":linux_wide_stop,
        "actual_positive_fec":phys,"physical_fec_exact":physical_exact,"raw_physical":raw_phys,"raw_extra":raw_extra,"actual_xdp_tx_stop":xdp_tx,
        "scope":"Copy schedule sent is physical STAGED by GameTx, not independent positive driver receipt; Off scope has scheduler/driver aggregate evidence only. FEC audit positive by lane distinguishes source/base/extra. Lifetime counters may exceed formal 60s."}
    work["h3328_actual"]=actual''')
edit("m0_outer_win_starvation.py",capacity_receipts)

def native_cache_env(exact):
    # Real peer must keep the existing 8192 default for both arms.
    old="exec env \"+(\"-u WBD_H3299_DELAYED_MIDDLE_RETRANS "
    exact(old,"exec env -u WBD_H3349_GAME_WIDE_CACHE -u WBD_H3349_GAME_WIDE_PRESSURE \"+(\"-u WBD_H3299_DELAYED_MIDDLE_RETRANS ")
    exact(' WBD_M0_RX_PACKET_STATS=1 WBD_H3303_DIAG=1',' WBD_M0_RX_PACKET_STATS=1 WBD_H3303_DIAG=1 WBD_H3342_GAME_AUDIT=1')
    exact(' w=subprocess.Popen(args,stdin=subprocess.PIPE,stdout=log,stderr=subprocess.STDOUT,',''' client_env["WBD_H3342_GAME_AUDIT"]="1"
 client_env.pop("WBD_H3349_GAME_WIDE_PRESSURE",None)
 if os.environ["H3353_CAPACITY_ARM"]=="A":client_env["WBD_H3349_GAME_WIDE_CACHE"]="0"
 else:client_env.pop("WBD_H3349_GAME_WIDE_CACHE",None)
 w=subprocess.Popen(args,stdin=subprocess.PIPE,stdout=log,stderr=subprocess.STDOUT,''')
edit("m0_wl_public_normal_e2e.py",native_cache_env)
print("H3353 WinXDP mode2 Game4 Off/Fixed capacity receipt fixture ready")
