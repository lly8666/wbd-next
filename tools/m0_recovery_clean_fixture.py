"""No-loss direction control using the same binaries as the GE20 upload screen."""
import ast,os,pathlib
up=os.environ["WBD_W3_SAT_DIRECTION"]=="up"
assert os.environ.get("GITHUB_ACTIONS")=="true" and os.environ.get("WBD_W3_NORMAL_TCP300_GE0")=="1"
w=pathlib.Path("tools/m0_w2_direct_batch.py")
t=pathlib.Path("tools/m0_winxdp_pressure_tcp.py")
def one(s,a,b):
    assert s.count(a)==1,("ORIGINAL_LIVE_FIXTURE_ANCHOR",a[:120],s.count(a))
    return s.replace(a,b)
s=w.read_text(encoding="utf-8")
def rw(a,b):
    global s
    s=one(s,a,b)
rw('and MODE=="fixed" and WEAK_LOSS==WEAK_JITTER==20\n        assert sum((STOCK80_TCP300,RETRY_UP80,RETRY_UNLIMITED_DOWN))',
   'and MODE in ("normal","fixed") and ROUTED_NORMAL_TCP300_GE0 and WEAK_LOSS==0\n        assert sum((STOCK80_TCP300,RETRY_UP80,RETRY_UNLIMITED_DOWN))')
rw('        assert 0<accepted<=tx["sent"] and tx["sent"]-accepted<=65536\n        assert set(row["netem_delta"])=={"eth0","l4router0"} and all(x["drops"]>0 and x["packets"]>0 for x in row["netem_delta"].values())','        assert 0<accepted<=tx["sent"] and tx["sent"]-accepted<=65536\n        assert set(row["netem_delta"])=={"eth0","l4router0"} and all(x["drops"]==0 and x["packets"]>0 for x in row["netem_delta"].values())')
rw('and "loss-gemodel" in opt\n        assert rx["rx_gaps_ge_10s"]','and not any(k.startswith("loss") for k in opt)\n        assert rx["rx_gaps_ge_10s"]')
if up:
    rw('RETRY_UP80=RETRY_AB and os.environ.get("WBD_W3_SAT_DIRECTION")=="up"',
       'RETRY_UP80=RETRY_AB and not RETRY_UNLIMITED_DOWN and os.environ.get("WBD_W3_SAT_DIRECTION")=="up"')
    rw('if RETRY_UNLIMITED_DOWN:assert SAT_DIRECTION=="down"', 'if RETRY_UNLIMITED_DOWN:assert SAT_DIRECTION=="up"')
    rw('assert not up and row["rate_mbps"]==0 and tx["uncapped_send_request_bytes"]', 'assert up and row["rate_mbps"]==0 and tx["uncapped_send_request_bytes"]')
    s=s.replace("RETRY_UNLIMITED_DOWN","RETRY_UNLIMITED_UP").replace("retry_unlimited_down","retry_unlimited_up")
else:
    anchor='        try:result=original_start(i)\n        finally:\n'
    rw(anchor,'        os.environ["WBD_M0_MIDDLE_RECOVERY_PROBE"]="1" if b.CASES[i]["server_variant"]=="candidate" else "0"\n'+anchor+'            os.environ.pop("WBD_M0_MIDDLE_RECOVERY_PROBE")\n')
rw("    b.CASES=[dict(b.CASES[0]) for _ in range(2 if RETRY_AB else len(DIRECTION_CASES) if DIRECTION_BOUNDARY else (4 if PAIR_REPEAT else 3))]","    b.CASES=[dict(b.CASES[0]) for _ in range(4 if RETRY_AB else len(DIRECTION_CASES) if DIRECTION_BOUNDARY else (4 if PAIR_REPEAT else 3))]")
rw("        for c,arm in zip(b.CASES,(\"C\",\"B\") if RETRY_REVERSE else (\"B\",\"C\")):","        for c,arm in zip(b.CASES,\"CBBC\" if RETRY_REVERSE else \"BCCB\"):")
rw("    if RETRY_AB:order=[\"C\",\"B\"] if RETRY_REVERSE else [\"B\",\"C\"];rotations=[False,False]","    if RETRY_AB:order=list(\"CBBC\" if RETRY_REVERSE else \"BCCB\");rotations=[False]*4")
rw("            if RETRY_AB and i==1:","            if RETRY_AB and i>0:")
rw("                assert rows[0].get(\"stop\") and rows[0].get(\"server\",{}).get(\"stop\")","                assert rows[-1].get(\"stop\") and rows[-1].get(\"server\",{}).get(\"stop\")")
rw("                assert rows[0].get(\"route_cleanup\") and all(v.get(\"absent\") for v in rows[0][\"route_cleanup\"])","                assert rows[-1].get(\"route_cleanup\") and all(v.get(\"absent\") for v in rows[-1][\"route_cleanup\"])")
rw("                            assert row[\"server\"][\"server_identity\"][\"retry_patch_sha256\"]==(os.environ[\"RETRY_PATCH_SHA256\"] if arm==\"C\" else \"none\")","                            assert row[\"server\"][\"server_identity\"][\"retry_patch_sha256\"]==os.environ[\"RETRY_PATCH_SHA256\"]")
rw("                    safe={\"arm\":\"variant\" if arm==\"C\" else \"baseline\",\"order\":\"BA\" if RETRY_REVERSE else \"AB\",","                    safe={\"arm\":\"variant\" if arm==\"C\" else \"baseline\",\"order\":\"BAAB\" if RETRY_REVERSE else \"ABBA\",\"period\":i+1,")
rw('assert identity["retry_patch_sha256"]==(os.environ["RETRY_PATCH_SHA256"] if arm=="C" else "none")',
   'assert identity["retry_patch_sha256"]==os.environ["RETRY_PATCH_SHA256"]')
if up:
    anchor='                    env.pop("WBD_M0_ACK_PROBE",None);env.pop("WBD_M0_TRACE_RETRANS",None)\n'
    rw(anchor,anchor+'                    env["WBD_M0_MIDDLE_RECOVERY_PROBE"]="1" if arm=="C" else "0"\n')
anchor='                    save(d/"native-retry-pair-safe.json",safe)\n'
rw(anchor,'''                    import re as head_re
                    p_log=(d/"client.log") if row["direction"]=="up" else h.SERVER/("case-"+str(i))/"server.log"
                    llog=p_log.read_text(errors="replace") if p_log.exists() else ""
                    head_seen={}
                    for flow,*counts in head_re.findall(r"WBD_M0_RECOVERY_PROBE leg=(?:client|server)-middle id=([0-9]+) open=([0-9]+) recovery=([0-9]+) loss=([0-9]+) armed=([0-9]+) attempts=([0-9]+) due=([0-9]+) sent=([0-9]+)",llog):
                        head_seen[flow]=tuple(map(int,counts))
                    # Last observed counters, not a send/receipt proof. Missing != zero.
                    safe["head_repair"]={"enabled":arm=="C","flows_seen":len(head_seen),"last_observed":
                        dict(zip(("open","recovery","loss","armed","attempts","due","sent"),map(sum,zip(*head_seen.values())))) if head_seen else None}
                    safe["linux_so"]=row.get("server",{}).get("server_identity",{}).get("sha256",{}).get("libwbd_engine.so")
                    safe["product_cpu_s_per_gib"]=row.get("product_cpu_s_per_gib")
                    safe["combined_cpu_s_per_gib"]=row.get("combined_cpu_s_per_gib")
                    safe["drain_s"]=row.get("peer_drain_seconds")
                    if os.environ.get("WBD_M0_WIN_GE0_CPU_RECEIPT")=="1":
                        safe["cpu_receipt"]={k:row.get(k) for k in ("product_cpu_s","product_cpu_sample_seconds","server_product_cpu_s","host_capacity_before","host_capacity_after")}
                        samples_path=d/"windows-cpu.jsonl"
                        if samples_path.exists():
                            import statistics as cpu_stats
                            samples=[json.loads(v) for v in samples_path.read_text().splitlines() if v.strip()]
                            samples=[v for v in samples if row.get("start",float("inf"))<=v["monotonic_s"]<=row.get("end",float("-inf"))]
                            pct=[v["cpu_pct_one_logical_core"] for v in samples if isinstance(v.get("cpu_pct_one_logical_core"),(float,int))]
                            tids={}
                            for v in samples:
                                for t in (v.get("thread_cpu") or {}).get("hottest_threads",[]):
                                    if isinstance(t.get("tid"),int):
                                        key=str(t["tid"])
                                        r=tids.setdefault(key,{"cpu_s_lower_bound":0.0,"samples":0,"name":t.get("name")})
                                        r["cpu_s_lower_bound"]+=max(0.0,t.get("cpu_delta_s",0))
                                        r["samples"]+=1
                            safe["cpu_receipt"].update(samples=len(samples),logical_cpus=samples[0].get("logical_cpus_reported") if samples else None,process_pct_one_core_median=cpu_stats.median(pct) if pct else None,process_pct_one_core_max=max(pct) if pct else None,top_threads=sorted(tids.values(),key=lambda t:t["cpu_s_lower_bound"],reverse=True)[:6])
                        tcp={}
                        for line in llog.splitlines():
                            if "WBD_M0_TCP_INFO " not in line or "leg=client-middle " not in line:continue
                            m=head_re.search(r"\\bid=(\\d+)",line)
                            if not m:continue
                            tcp[m[1]]={k:int(v[1]) for k in ("bytes_sent","bytes_acked","bytes_retrans","total_retrans","timeouts","recoveries","reord_seen","dsack_dups","undos") if (v:=head_re.search(r"\\b"+k+r": (\\d+)",line))}
                        safe["tcp_last_observed"]=tcp
                        safe["sender_fec_parity_per_source"]=None
                        measurement=safe.get("measurement") or {}
                        if measurement.get("sender_copied_fec_source"):
                            safe["sender_fec_parity_per_source"]=measurement.get("sender_copied_fec_parity",0)/measurement["sender_copied_fec_source"]
                    if not safe["verified"]:
                        wf=(row.get("business",{}).get("long",{}).get("flows") or [{}])[0]
                        safe["failure"]={"app_end":{k:wf.get(k) for k in ("tx_end","tx_shutdown_elapsed_s","rx_end","rx_eof_elapsed_s","sent","received")},
                            "peer_receipt":row.get("peer_drain",{}).get("receipt_present"),"client_stop":row.get("stop"),"server_stop":row.get("server",{}).get("stop"),
                            "operation":{key:str(row[key]).split("(",1)[0] if str(row[key]).split("(",1)[0].isidentifier() else "other" for key in ("peer_drain_error","stop_error") if key in row}}
'''+anchor)
ast.parse(s);w.write_bytes(s.encode("utf-8"))
if up:
    s=t.read_text(encoding="utf-8")
    s=one(s,'    if retry_unlimited_down and (rate or seconds!=300 or not long_tcp or pressure or paced80 or paced_up100 or paired_cpu100 or (send,receive)!=((False,True) if windows else (True,False))):',
          '    if retry_unlimited_down and (rate or seconds!=300 or not long_tcp or pressure or paced80 or paced_up100 or paired_cpu100 or (send,receive)!=((True,False) if windows else (False,True))):')
    s=s.replace("retry_unlimited_down","retry_unlimited_up").replace("300s Linux sender and Windows receiver","300s Windows sender and Linux receiver")
    ast.parse(s);t.write_bytes(s.encode("utf-8"))
print("WBD_M0_RECOVERY_GE0_CROSSOVER_FIXTURE")
