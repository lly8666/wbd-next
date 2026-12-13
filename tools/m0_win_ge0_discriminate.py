"""H2816 two orthogonal same-host interventions on H2815 frozen products."""
import ast,os,pathlib
kind=os.environ["WBD_M0_WIN_GE0_DISCRIMINATE"]
assert kind in ("load","direction") and os.environ["WBD_W3_SAT_DIRECTION"]=="up"
w=pathlib.Path("tools/m0_w2_direct_batch.py")
s=w.read_text(encoding="utf-8")
def one(s,a,b):
    assert s.count(a)==1,(a[:120],s.count(a))
    return s.replace(a,b)
def rw(a,b):
    global s
    s=one(s,a,b)
rw('env["WBD_M0_MIDDLE_RECOVERY_PROBE"]="1" if arm=="C" else "0"',
   'env["WBD_M0_MIDDLE_RECOVERY_PROBE"]="0"')
rw('safe["head_repair"]={"enabled":arm=="C",','safe["head_repair"]={"enabled":False,')
rw('                if WIN_ARCH_CAPACITY:\n                    row["guest_capacity_before"]',
   '                if True:\n                    row["guest_capacity_before"]')
rw('                if WIN_ARCH_CAPACITY:\n                    row["host_capacity_after"]',
   '                if True:\n                    row["host_capacity_after"]')
# Keep raw qdisc option receipts and named numeric last-sample transport counters.
anchor='                    if not safe["verified"]:\n'
rw(anchor,'''                    safe["intervention"]={"method":"'''+kind+'''","arm":row["arm"],"rate_mbps":row.get("rate_mbps"),"qdisc_options":{dev:q["options"] for dev,q in row.get("netem_before",{}).get("qdiscs",{}).items()}}
                    safe["transport_last"]={}
                    for marker in ("WBD_M0_TCP_DETAIL","WBD_M0_PAWS","WBD_M0_SACK_MERGE","WBD_M0_ACK2","WBD_M0_RATE_SAMPLE","WBD_M0_TCP_M4_CLOCK","WBD_FEC_MAX_PIPELINE_STOP","WBD_M0_ARCH_L4_STOP"):
                        for side,lg in (("client",llog),("server",(h.SERVER/("case-"+str(i))/"server.log").read_text(errors="replace") if (h.SERVER/("case-"+str(i))/"server.log").exists() else "")):
                            vals=[v.split(marker,1)[1].strip() for v in lg.splitlines() if marker+" " in v and ("leg=" not in v or "-middle " in v)]
                            if vals:safe["transport_last"][side+"_"+marker]=vals[-1][:4000]
                    safe["guest_capacity"]={k:row.get(k) for k in ("guest_capacity_before","guest_capacity_after")}
'''+anchor)
if kind=="load":
    # Receiver stays identical (uncapped receive-only); change only Windows app's
    # offer, using the pre-existing QPC paced sender path.
    rw('paced_up80=UP_PROBE300 or RETRY_UP80,app_gap_event=app_gap_event,retry_unlimited_up=RETRY_UNLIMITED_UP)',
       'paced_up80=UP_PROBE300 or RETRY_UP80 or rate==80,app_gap_event=app_gap_event,retry_unlimited_up=RETRY_UNLIMITED_UP and rate==0)')
    rw('            if STOCK80_TCP300 or UP_PROBE300 or RETRY_UP80:row["rate_mbps"]=STOCK80_MBPS',
       '            if RETRY_AB:row["rate_mbps"]=80 if arm=="C" else 0\n            elif STOCK80_TCP300 or UP_PROBE300 or RETRY_UP80:row["rate_mbps"]=STOCK80_MBPS')
    rw('else:row["business"]={"long":long_flow(TUNNEL,local,STOCK80_MBPS if (STOCK80_TCP300 or RETRY_UP80) else UP100_MBPS if UP100_TCP300 else CALIBRATION_MBPS if SHORT_GE0 else 0,row["direction"],1)}',
       'else:row["business"]={"long":long_flow(TUNNEL,local,row["rate_mbps"],row["direction"],1)}')
    rw('    assert expected_direction in ("up","down") and row["direction"]==expected_direction and row["streams"]==1 and row["rate_mbps"]==rate',
       '    rate=80 if row["arm"]=="C" else 0\n    assert expected_direction in ("up","down") and row["direction"]==expected_direction and row["streams"]==1 and row["rate_mbps"]==rate')
    rw('    if RETRY_UNLIMITED_UP:\n        assert up and row["rate_mbps"]==0',
       '    if RETRY_UNLIMITED_UP and row["rate_mbps"]==0:\n        assert up and row["rate_mbps"]==0')
    anchor='    return {"direction":row["direction"],"scope":("one app-paced TCP "'
    rw(anchor,'''    if row["rate_mbps"]==80:
        assert tx["paced_app_target_mbps"]==80 and tx["retry_sender_clock"]["arm"]=="qpc"
        accepted=tx["paced_app_accepted_window_bytes"]
        assert 0<accepted<=tx["sent"]
        offer={"app_target_mbps":80,"app_offer":"QPC paced socket sends","app_accepted_window_bytes":accepted,
            "app_accepted_window_mbps":accepted*8/300/1e6,"app_accepted_after_window_bytes":tx["sent"]-accepted,
            "app_send_timeouts":tx["send_timeouts"],"zero_receive_seconds":sum(n==0 for n in bins),
            "steady_long_gap_counts":rx["rx_steady_long_gap_counts"],"sender_clock":tx["retry_sender_clock"]}
'''+anchor)
    rw('if UP100_TCP300 or STOCK80_TCP300 or UP_PROBE300 or RETRY_UP80 else "one uncapped TCP application flow over Normal; no UDP or rotation"),**offer,',
       'if row["rate_mbps"]==80 else "one uncapped TCP application flow over Normal; no UDP or rotation"),**offer,')
else:
    rw('                    row["netem_before"]=iid_router("damage",str(ROUTED_IID)) if ROUTED_IID else path_cmd(shape_action,physical)',
       '                    shape_action="shape-ge0-data" if arm=="B" else "shape-ge0-ack"\n                    row["netem_before"]=path_cmd(shape_action,physical)')
    rw('            for leaf in row[stage]["qdiscs"].values():\n                opt=leaf["options"]\n                assert opt["delay"]=={"delay":.2,"jitter":.02,"correlation":.5} and not any(k.startswith("loss") for k in opt)',
       '            for dev,leaf in row[stage]["qdiscs"].items():\n                opt=leaf["options"]; jitter=(dev==("l4router0" if row["arm"]=="B" else "eth0"))\n                assert opt["delay"].get("delay")==.2 and opt["delay"].get("jitter",0)==(.02 if jitter else 0) and opt["delay"].get("correlation",0)==(.5 if jitter else 0) and not any(k.startswith("loss") for k in opt)')
    p=pathlib.Path("tools/m0_w3_wsl_l4_path.py")
    q=p.read_text(encoding="utf-8")
    q=one(q,'def shape(host,loss_free=False,loss=20.,*,keep_jitter=False,devices=QDEVS):',
        'def shape(host,loss_free=False,loss=20.,*,keep_jitter=False,devices=QDEVS,jitter_device=None):')
    q=one(q,'        if dev not in devices:continue\n        h.root("tc","qdisc","replace"',
        '        if dev not in devices:continue\n        if jitter_device is not None:impairment=("delay","200ms","20ms","50%","distribution","paretonormal") if dev==jitter_device else ("delay","200ms")\n        h.root("tc","qdisc","replace"')
    q=one(q,'            delay=options["delay"]\n            expected=',
        '            delay=options["delay"]\n            if jitter_device is not None:keep_jitter=dev==jitter_device\n            expected=')
    q=one(q,'    elif action=="shape-ge0-long":print(json.dumps(shape(sys.argv[2],loss_free=True,keep_jitter=True)))',
        '    elif action=="shape-ge0-long":print(json.dumps(shape(sys.argv[2],loss_free=True,keep_jitter=True)))\n    elif action=="shape-ge0-data":print(json.dumps(shape(sys.argv[2],loss_free=True,jitter_device=VETH)))\n    elif action=="shape-ge0-ack":print(json.dumps(shape(sys.argv[2],loss_free=True,jitter_device="eth0")))')
    ast.parse(q);p.write_bytes(q.encode("utf-8"))
boundary=os.environ.get("WBD_M0_WIN_GE0_BOUNDARY","")
if boundary:
    assert kind=="direction" and boundary in ("rack","pace","quantum")
    rw('shape_action="shape-ge0-data" if arm=="B" else "shape-ge0-ack"',
       'shape_action="shape-ge0-data"')
    rw('jitter=(dev==("l4router0" if row["arm"]=="B" else "eth0"))',
       'jitter=(dev=="l4router0")')
    anchor='                    env["WBD_M0_MIDDLE_RECOVERY_PROBE"]="0"'
    if boundary=="rack":
        rw(anchor,anchor+'\n                    env["WBD_M0_RACK_KEEP_WINDOW"]="1" if arm=="C" else "0"')
    elif boundary=="pace":
        # Set after GE0's ordinary env cleanup and profile selection.
        anchor='                    args=[str(h.BIN/"wbd-client-embedded.exe"),'
        rw(anchor,'                    env["WBD_M0_NATIVE_PACE_MBPS"]="160" if arm=="C" else "500"\n'+anchor)
    else:
        anchor='                    args=[str(h.BIN/"wbd-client-embedded.exe"),'
        rw(anchor,'                    env["WBD_M0_NATIVE_PACE_MBPS"]="500"\n                    env["WBD_M0_NATIVE_PACE_QUANTUM8"]="1" if arm=="C" else "0"\n'+anchor)
    anchor='                    safe["transport_last"]={}'
    rw(anchor,'''                    safe["intervention"]["boundary"]="'''+boundary+'''"
                    infos=[v for v in llog.splitlines() if "WBD_M0_TCP_INFO " in v and "leg=client-middle " in v]
                    safe["client_tcp_config"]=None
                    if infos:
                        last=infos[-1]
                        m=head_re.search(r"rack_keep_reo_window=(true|false)",last)
                        n=head_re.search(r"native_pace_ceiling_bytes_s=(\\d+)",last)
                        q=head_re.search(r"pace_quantum_mss=(\\d+)",last)
                        safe["client_tcp_config"]={"rack_keep":m[1] if m else None,"pace_ceiling_Bps":int(n[1]) if n else None,"pace_quantum_mss":int(q[1]) if q else None}
                    if safe["verified"]:
                        applied=safe["client_tcp_config"] or {}
                        if "'''+boundary+'''"=="rack":assert applied.get("rack_keep")==("true" if arm=="C" else "false"),applied
                        elif "'''+boundary+'''"=="pace":assert applied.get("pace_ceiling_Bps")== (20000000 if arm=="C" else 62500000),applied
                        else:assert applied.get("pace_ceiling_Bps")==62500000 and applied.get("pace_quantum_mss")== (8 if arm=="C" else 32),applied
'''+anchor)
census=os.environ.get("WBD_M0_WIN_GE0_CENSUS","")
if census:
    assert kind=="direction" and not boundary and census in ("fixed","normal")
    # Request pre-existing socket statistics at Stop, no packet logging.
    sp=pathlib.Path("tools/m0_winxdp_pressure_server.py")
    st=sp.read_text(encoding="utf-8")
    st=one(st,'        if "fec_pipeline" in c:pacing.append("WBD_FEC_MAX_PIPELINE="+c["fec_pipeline"])',
       '        pacing.append("WBD_M0_RX_PACKET_STATS=1")\n        if "fec_pipeline" in c:pacing.append("WBD_FEC_MAX_PIPELINE="+c["fec_pipeline"])')
    ast.parse(st);sp.write_bytes(st.encode("utf-8"))
    anchor='                    safe["transport_last"]={}'
    rw(anchor,'''                    safe["boundary_census"]={"mode":row.get("mode"),"server_inbox":row.get("server",{}).get("tcp_ingress") or None,"server_service":row.get("server",{}).get("tcp_ingress_service") or None,"stages":{},"timeline":{}}
                    census_markers=("WBD_WIN_RUST_TCP_STOP","WBD_WIN_TCP_SERVICE_STOP","WBD_M0_ARCH_WIN_DIRECT_STOP","WBD_XDP_TX_STOP","WBD_XDP_RX_STOP","WBD_WINDOWS_RUST_NATIVE_WAKE_BATCH","WBD_WINDOWS_NATIVE_OUTER_REPAIR","WBD_M0_RAW_RX_PACKET_STATS","WBD_M0_TCP_INGRESS","WBD_M0_TCP_INGRESS_SERVICE_STOP","WBD_M0_ARCH_L4_STOP","V4_PUBLIC_FEC2_EGRESS_DIAG","WBD_FEC_MAX_PIPELINE_STOP","WBD_M0_TCP_M4_CLOCK","V4_PUBLIC_SHARED_TUN_STOP")
                    def numeric(line):
                        return {k:int(v) for k,v in head_re.findall(r"\\\\b([A-Za-z_][A-Za-z_0-9]*)=(\\\\d+)\\\\b",line)}
                    server_path=h.SERVER/("case-"+str(i))/"server.log"
                    for side,lg in (("client",llog),("server",server_path.read_text(errors="replace") if server_path.exists() else "")):
                        lines=lg.splitlines()
                        safe["boundary_census"]["stages"][side]={marker:[numeric(v) for v in lines if marker+" " in v][-8:] for marker in census_markers}
                        # Existing periodic probes: aggregate change per host-local
                        # second; no cross-host clock subtraction or packet loss inference.
                        per={}
                        for v in lines:
                            if "WBD_M0_TCP_INFO " not in v or "leg="+side+"-middle " not in v:continue
                            tm=head_re.search(r"wall_ns=(\\\\d+).*? id=(\\\\d+)",v)
                            if not tm:continue
                            vals={k:int(m[1]) for k in ("bytes_acked","bytes_received","bytes_retrans","timeouts","total_retrans","reord_seen","dsack_dups","recoveries") if (m:=head_re.search(r"\\\\b"+k+r": (\\\\d+)",v))}
                            per[(int(tm[1])//1000000000,tm[2])]=vals
                        # Relative to first observed host second; retain distinct flows.
                        first=min((sec for sec,f in per),default=0)
                        safe["boundary_census"]["timeline"][side]=[{"second_from_first_probe":sec-first,"flow":f,**v} for (sec,f),v in sorted(per.items())]
                    safe["boundary_census"]["worker_cpu"]={}
                    if samples_path.exists():
                        workers=head_re.findall(r"WBD_WINDOWS_RUST_NATIVE_WORKER_TID role=(TX|RX) tid=(\\\\d+)",llog)
                        for role,tid in workers:
                            ts=[t for v in samples for t in (v.get("thread_cpu") or {}).get("hottest_threads",[]) if t.get("tid")==int(tid)]
                            safe["boundary_census"]["worker_cpu"][role]={"observations":len(ts),"cpu_s_lower_bound":sum(max(0,t.get("cpu_delta_s",0)) for t in ts)}
                    safe["boundary_census"]["failure_codes"]={}
                    for key in ("error","task_error","validation_error","peer_drain_error","stop_error","route_cleanup_error"):
                        if key in row:
                            v=str(row[key]);safe["boundary_census"]["failure_codes"][key]={"exception_class":v.split("(",1)[0] if v.split("(",1)[0].isidentifier() else "unknown","winerror":head_re.findall(r"WinError (\\\\d+)",v)}
'''+anchor)
ast.parse(s);w.write_bytes(s.encode("utf-8"))
print("WBD_H2816_GE0_DISCRIMINATE_FIXTURE",kind,boundary,census)
