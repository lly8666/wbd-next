"""Mirror the uncapped fixture for a W1Q sender, controlling only its Recovery opt-in."""
import ast,os,pathlib
assert os.environ.get("GITHUB_ACTIONS")=="true" and os.environ.get("WBD_W3_SAT_DIRECTION")=="up"
w=pathlib.Path("tools/m0_w2_direct_batch.py")
t=pathlib.Path("tools/m0_winxdp_pressure_tcp.py")
def one(s,a,b):
    assert s.count(a)==1,("ORIGINAL_LIVE_FIXTURE_ANCHOR",a[:120],s.count(a))
    return s.replace(a,b)
s=w.read_text(encoding="utf-8")
def rw(a,b):
    global s
    s=one(s,a,b)
rw('RETRY_UP80=RETRY_AB and os.environ.get("WBD_W3_SAT_DIRECTION")=="up"',
   'RETRY_UP80=RETRY_AB and not RETRY_UNLIMITED_DOWN and os.environ.get("WBD_W3_SAT_DIRECTION")=="up"')
rw('if RETRY_UNLIMITED_DOWN:assert SAT_DIRECTION=="down"', 'if RETRY_UNLIMITED_DOWN:assert SAT_DIRECTION=="up"')
rw('assert not up and row["rate_mbps"]==0 and tx["uncapped_send_request_bytes"]', 'assert up and row["rate_mbps"]==0 and tx["uncapped_send_request_bytes"]')
s=s.replace("RETRY_UNLIMITED_DOWN","RETRY_UNLIMITED_UP").replace("retry_unlimited_down","retry_unlimited_up")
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
anchor='                    env.pop("WBD_M0_ACK_PROBE",None);env.pop("WBD_M0_TRACE_RETRANS",None)\n'
rw(anchor,anchor+'                    env["WBD_M0_MIDDLE_RECOVERY_PROBE"]="1" if arm=="C" else "0"\n')
anchor='                    save(d/"native-retry-pair-safe.json",safe)\n'
rw(anchor,'''                    import re as head_re
                    llog=(d/"client.log").read_text(errors="replace") if (d/"client.log").exists() else ""
                    head_seen={}
                    for flow,*counts in head_re.findall(r"WBD_M0_RECOVERY_PROBE leg=client-middle id=([0-9]+) open=([0-9]+) recovery=([0-9]+) loss=([0-9]+) armed=([0-9]+) attempts=([0-9]+) due=([0-9]+) sent=([0-9]+)",llog):
                        head_seen[flow]=tuple(map(int,counts))
                    # Last observed counters, not a send/receipt proof. Missing != zero.
                    safe["head_repair"]={"enabled":arm=="C","flows_seen":len(head_seen),"last_observed":
                        dict(zip(("open","recovery","loss","armed","attempts","due","sent"),map(sum,zip(*head_seen.values())))) if head_seen else None}
                    safe["linux_so"]=row.get("server",{}).get("server_identity",{}).get("sha256",{}).get("libwbd_engine.so")
                    safe["product_cpu_s_per_gib"]=row.get("product_cpu_s_per_gib")
                    safe["combined_cpu_s_per_gib"]=row.get("combined_cpu_s_per_gib")
'''+anchor)
ast.parse(s);w.write_bytes(s.encode("utf-8"))
s=t.read_text(encoding="utf-8")
s=one(s,'    if retry_unlimited_down and (rate or seconds!=300 or not long_tcp or pressure or paced80 or paced_up100 or paired_cpu100 or (send,receive)!=((False,True) if windows else (True,False))):',
      '    if retry_unlimited_down and (rate or seconds!=300 or not long_tcp or pressure or paced80 or paced_up100 or paired_cpu100 or (send,receive)!=((True,False) if windows else (False,True))):')
s=s.replace("retry_unlimited_down","retry_unlimited_up").replace("300s Linux sender and Windows receiver","300s Windows sender and Linux receiver")
ast.parse(s);t.write_bytes(s.encode("utf-8"))
print("WBD_M0_W1Q_RECOVERY_UP_CROSSOVER_FIXTURE")
