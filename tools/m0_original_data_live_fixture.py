"""Isolated opt-in app-gap sampling of the existing uncapped same-runner pair."""
import ast,os,pathlib
assert os.environ.get("GITHUB_ACTIONS")=="true" and os.environ.get("WBD_W3_RETRY_ORIGINAL_DIAG")=="1"
w=pathlib.Path("tools/m0_w2_direct_batch.py")
t=pathlib.Path("tools/m0_winxdp_pressure_tcp.py")
def one(s,a,b):
    assert s.count(a)==1,("ORIGINAL_LIVE_FIXTURE_ANCHOR",a[:120],s.count(a))
    return s.replace(a,b)
s=w.read_text(encoding="utf-8")
def rw(a,b):
    global s
    s=one(s,a,b)
rw('RETRY_UNLIMITED_DOWN=RETRY_AB and os.environ.get("WBD_M0_RETRY_UNLIMITED_DOWN")=="1"\n',
   'RETRY_UNLIMITED_DOWN=RETRY_AB and os.environ.get("WBD_M0_RETRY_UNLIMITED_DOWN")=="1"\n'
   'RETRY_ORIG=RETRY_UNLIMITED_DOWN and os.environ.get("WBD_W3_RETRY_ORIGINAL_DIAG")=="1"\n'
   'RETRY_ORIG_COVER=int(os.environ.get("WBD_W3_ORIGINAL_COVER_LIVE","0")) if RETRY_ORIG else 0\n'
   'RETRY_ORIG_FRONTIER=RETRY_ORIG_COVER==2 and os.environ.get("WBD_W3_ORIGINAL_FRONTIER")=="1"\n')
rw('            assert (INNER_STALL or INNER_HEAD_UP or LINUX_FULL_HEAD or DOWN_HEAD_TCP300 or GE0_ROUTE4 or UP_PROBE300) and n==1\n',
   '            assert (INNER_STALL or INNER_HEAD_UP or LINUX_FULL_HEAD or DOWN_HEAD_TCP300 or GE0_ROUTE4 or UP_PROBE300 or RETRY_ORIG) and n==1\n')
rw('            expected=(ROUTE4_CLIENT,ROUTE4_ORIGIN) if GE0_ROUTE4 or UP_PROBE300 else (DOWN_CLIENT,DOWN_ORIGIN) if DOWN_HEAD_TCP300 else (STALL_CLIENT,STALL_ORIGIN)\n',
   '            expected=(ROUTE4_CLIENT,ROUTE4_ORIGIN) if GE0_ROUTE4 or UP_PROBE300 or RETRY_ORIG else (DOWN_CLIENT,DOWN_ORIGIN) if DOWN_HEAD_TCP300 else (STALL_CLIENT,STALL_ORIGIN)\n')
rw('    root=h.ROOT;out=h.OUT;peer=h.PEER;physical=h.HOST\n',
   '    root=h.ROOT;out=h.OUT;peer=h.PEER;physical=h.HOST\n'
   '    if RETRY_ORIG:\n'
   '        assert RETRY_AB and not (HELD_HEAD or DOWN_APP_GAP or DOWN_ACK_MODE or ROUTE4_PACER)\n')
rw('    if DOWN_APP_GAP:\n        from m0_down_app_gap import LocalEvent\n',
   '    if RETRY_ORIG:private=pathlib.Path(os.environ["RUNNER_TEMP"])/"m0-firstdata-private";private.mkdir(exist_ok=False)\n'
   '    if DOWN_APP_GAP or RETRY_ORIG:\n        from m0_down_app_gap import LocalEvent\n')
rw('    def path_cmd(action,*args):\n',
   '    def original_tuple_reusable():\n'
   '        # Same waiting ceremony already qualified by m0_up_app_qpc_pair.ps1.\n'
   '        command="@((Get-NetTCPConnection -ErrorAction Stop) | Where-Object {$_.LocalAddress -eq \'10.66.0.2\' -and $_.LocalPort -eq 54393 -and $_.RemoteAddress -eq \'192.0.2.2\' -and $_.RemotePort -eq 5402}).Count"\n'
   '        due=time.monotonic()+130;absent=0\n'
   '        while time.monotonic()<due:\n'
   '            absent=absent+1 if h.ps(command).strip()=="0" else 0\n'
   '            if absent>=2:return\n'
   '            time.sleep(1)\n'
   '        raise RuntimeError("OWNED_ORIGINAL_AB_EXACT_TUPLE_STILL_PRESENT")\n'
   '    def path_cmd(action,*args):\n')
rw('        "WBD_W3_HELD_HEAD_ROOT="+(h.wpath(private) if HELD_HEAD else ""),\n',
   '        "WBD_W3_HELD_HEAD_ROOT="+(h.wpath(private) if HELD_HEAD else ""),\n'
   '        "WBD_W3_RETRY_ORIGINAL_DIAG="+str(int(RETRY_ORIG)),\n'
   '        "WBD_W3_ORIGINAL_COVER_LIVE="+str(RETRY_ORIG_COVER),\n'
   '        "WBD_W3_ORIGINAL_FRONTIER="+str(int(RETRY_ORIG_FRONTIER)),\n'
   '        "WBD_W3_ORIGINAL_PRIVATE="+(h.wpath(private) if RETRY_ORIG else ""),\n')
rw('        if UP_PROBE300:os.environ["WBD_M0_ROUTE4_LINUX_UP_RX"]=str(private/"linux-up")\n        try:result=original_start(i)\n        finally:\n',
   '        if UP_PROBE300:os.environ["WBD_M0_ROUTE4_LINUX_UP_RX"]=str(private/"linux-up")\n'
   '        diag_env={}\n'
   '        if RETRY_ORIG:\n'
   '            d=pathlib.Path(os.environ["WBD_W3_ORIGINAL_PRIVATE"])/("case-"+str(i));assert d.is_dir()\n'
   '            diag_env=dict(WBD_M0_ROUTE4_HOST=os.environ["WBD_W3_HOST"],WBD_M0_ROUTE4_FIXED="1",\n'
   '                          WBD_M0_ROUTE4_WITNESS80="1",WBD_M0_ROUTE4_RTO_SPARSE="1",\n'
   '                          WBD_M0_ROUTE4_ACK_RX="rolling-cover" if RETRY_ORIG_COVER==2 else "1",WBD_M0_ORIGINAL_DATA="1",WBD_M0_ROUTE4_BIN=str(d/"linux.bin"))\n'
   '            if RETRY_ORIG_FRONTIER:diag_env["WBD_M0_ORIGINAL_FRONTIER"]="1"\n'
   '            assert not any(k in os.environ for k in diag_env);os.environ.update(diag_env)\n'
   '        try:result=original_start(i)\n'
   '        finally:\n'
   '            for k in diag_env:os.environ.pop(k,None)\n')
rw('        for i,arm in enumerate(order):\n',
   '        for i,arm in enumerate(order):\n'
   '            if RETRY_ORIG:\n'
   '                origin_private=private/("case-"+str(i));origin_private.mkdir(exist_ok=False)\n')
rw('                    if UP_PROBE300:\n                        env["WBD_M0_ROUTE4_WIN_UP_RETRY_BIN"]=str(private/"win.retry.bin")\n',
   '                    if RETRY_ORIG:\n'
   '                        for k in ("WBD_M0_ROUTE4_HOST","WBD_M0_ROUTE4_BIN","WBD_M0_ROUTE4_WINDOW",\n'
   '                                  "WBD_M0_ROUTE4_WINDOW_ID","WBD_M0_ROUTE4_WITNESS80","WBD_M0_ROUTE4_POST_FIRSTDATA"):\n'
   '                            env.pop(k,None)\n'
   '                        env.update(WBD_M0_ROUTE4_POST_HEAD_ONLY="1",WBD_M0_ROUTE4_POST_HEAD_MULTI="1",\n'
   '                                   WBD_M0_ROUTE4_POST_ROLLING="1",WBD_M0_ROUTE4_POST_BIN=str(origin_private/"win.bin"),\n'
   '                                   WBD_M0_ROUTE4_WIN_ACK_MODE="rolling-cover" if RETRY_ORIG_COVER==2 else "covering-submit" if RETRY_ORIG_COVER else "below",\n'
   '                                   WBD_M0_ROUTE4_WIN_ACK_BIN=str(origin_private/"win.acktx.bin"),\n'
   '                                   WBD_M0_DOWN_APP_GAP_EVENT=app_gap_event.name)\n'
   '                        if RETRY_ORIG_FRONTIER:env["WBD_M0_ORIGINAL_FRONTIER"]="1"\n'
   '                    if UP_PROBE300:\n                        env["WBD_M0_ROUTE4_WIN_UP_RETRY_BIN"]=str(private/"win.retry.bin")\n')
rw('                    elif HELD_HEAD:\n                        assert (local,PORT)==(ROUTE4_CLIENT[0],ROUTE4_ORIGIN[1])\n',
   '                    elif RETRY_ORIG:\n'
   '                        assert (local,PORT)==(ROUTE4_CLIENT[0],ROUTE4_ORIGIN[1])\n'
   '                        assert "WBD_DOWN_APP_WAIT_EVENT_OPEN opened=1" in (d/"client.log").read_text(errors="replace")\n'
   '                        original_tuple_reusable()\n'
   '                        print("WBD_M0_ORIGINAL_UNLIMITED_BUSINESS_WINDOW arm="+arm+" seconds=300 rate_cap=none cover_ack="+str(int(RETRY_ORIG_COVER))+" frontier="+str(int(RETRY_ORIG_FRONTIER)),flush=True)\n'
   '                        row["business"]={"long":long_flow(TUNNEL,local,0,"down",1,ROUTE4_CLIENT[1],app_gap_event=app_gap_event)}\n'
   '                    elif HELD_HEAD:\n                        assert (local,PORT)==(ROUTE4_CLIENT[0],ROUTE4_ORIGIN[1])\n')
rw('                          "measurement":row.get("normal_tcp300"),"qdisc_egress_totals_with_drain":row.get("netem_delta")}\n',
   '                          "measurement":row.get("normal_tcp300"),"qdisc_egress_totals_with_drain":row.get("netem_delta")}\n'
   '                    if RETRY_ORIG:\n'
   '                        from m0_original_data_live_cold import cold_report\n'
   '                        winlog=(d/"client.log").read_text(errors="replace") if (d/"client.log").is_file() else ""\n'
   '                        sp=h.SERVER/("case-"+str(i))/"server.log"\n'
   '                        llog=sp.read_text(errors="replace") if sp.is_file() else ""\n'
   '                        rx=(row.get("business",{}).get("long",{}).get("flows") or [{}])[0]\n'
   '                        diag=cold_report(origin_private,winlog,llog,rx,row,covering=RETRY_ORIG_COVER)\n'
   '                        if RETRY_ORIG_FRONTIER:\n'
   '                            from m0_frontier_probe_cold import frontier_report\n'
   '                            diag["frontier_owner_probe"]=frontier_report(origin_private,winlog,llog,rx,row)\n'
   '                        save(d/"original-data-retry-safe.json",diag)\n'
   '                        safe["original_data_probe"]=diag\n'
   '                        row["original_data_probe"]=diag\n')
if os.environ.get("WBD_M0_HEAD_PAIR")=="1":
    rw("    b.CASES=[dict(b.CASES[0]) for _ in range(2 if RETRY_AB else len(DIRECTION_CASES) if DIRECTION_BOUNDARY else (4 if PAIR_REPEAT else 3))]","    b.CASES=[dict(b.CASES[0]) for _ in range(4 if RETRY_AB else len(DIRECTION_CASES) if DIRECTION_BOUNDARY else (4 if PAIR_REPEAT else 3))]")
    rw("        for c,arm in zip(b.CASES,(\"C\",\"B\") if RETRY_REVERSE else (\"B\",\"C\")):","        for c,arm in zip(b.CASES,\"CBBC\" if RETRY_REVERSE else \"BCCB\"):")
    rw("    if RETRY_AB:order=[\"C\",\"B\"] if RETRY_REVERSE else [\"B\",\"C\"];rotations=[False,False]","    if RETRY_AB:order=list(\"CBBC\" if RETRY_REVERSE else \"BCCB\");rotations=[False]*4")
    rw("            if RETRY_AB and i==1:","            if RETRY_AB and i>0:")
    rw("                assert rows[0].get(\"stop\") and rows[0].get(\"server\",{}).get(\"stop\")","                assert rows[-1].get(\"stop\") and rows[-1].get(\"server\",{}).get(\"stop\")")
    rw("                assert rows[0].get(\"route_cleanup\") and all(v.get(\"absent\") for v in rows[0][\"route_cleanup\"])","                assert rows[-1].get(\"route_cleanup\") and all(v.get(\"absent\") for v in rows[-1][\"route_cleanup\"])")
    rw("                            assert row[\"server\"][\"server_identity\"][\"retry_patch_sha256\"]==(os.environ[\"RETRY_PATCH_SHA256\"] if arm==\"C\" else \"none\")","                            assert row[\"server\"][\"server_identity\"][\"retry_patch_sha256\"]==os.environ[\"RETRY_PATCH_SHA256\"]")
    rw("                    safe={\"arm\":\"variant\" if arm==\"C\" else \"baseline\",\"order\":\"BA\" if RETRY_REVERSE else \"AB\",","                    safe={\"arm\":\"variant\" if arm==\"C\" else \"baseline\",\"order\":\"BAAB\" if RETRY_REVERSE else \"ABBA\",\"period\":i+1,")
    # Windows is identical in both arms. Only the candidate Linux server
    # receives this option for the duration of its own original_start().
    rw('assert identity["retry_patch_sha256"]==(os.environ["RETRY_PATCH_SHA256"] if arm=="C" else "none")',
       'assert identity["retry_patch_sha256"]=="none"')
    anchor='            assert not any(k in os.environ for k in diag_env);os.environ.update(diag_env)\n'
    rw(anchor,'            if b.CASES[i]["server_variant"]=="candidate":diag_env["WBD_M0_MIDDLE_RECOVERY_PROBE"]="1"\n'+anchor)
    anchor='                        safe["original_data_probe"]=diag\n'
    rw(anchor,anchor+'''                        import re as head_re
                        head_seen={}
                        for flow,*counts in head_re.findall(r"WBD_M0_RECOVERY_PROBE leg=server-middle id=([0-9]+) open=([0-9]+) recovery=([0-9]+) loss=([0-9]+) armed=([0-9]+) attempts=([0-9]+) due=([0-9]+) sent=([0-9]+)",llog):
                            head_seen[flow]=tuple(map(int,counts))
                        # Last observed counters, not a send/receipt proof. Missing != zero.
                        safe["head_repair"]={"enabled":arm=="C","flows_seen":len(head_seen),"last_observed":
                            dict(zip(("open","recovery","loss","armed","attempts","due","sent"),map(sum,zip(*head_seen.values())))) if head_seen else None}
                        safe["linux_so"]=row.get("server",{}).get("server_identity",{}).get("sha256",{}).get("libwbd_engine.so")
                        safe["product_cpu_s_per_gib"]=row.get("product_cpu_s_per_gib")
                        safe["combined_cpu_s_per_gib"]=row.get("combined_cpu_s_per_gib")
''')
ast.parse(s);w.write_bytes(s.encode("utf-8"))
s=t.read_text(encoding="utf-8")
s=one(s,'            assert windows and receive and not send and pressure=="held300"\n',
      '            assert windows and receive and not send and (pressure=="held300" or (retry_unlimited_down and long_tcp and not pressure and rate==0))\n')
s=one(s,'            from m0_down_app_gap import GapPulse\n            app_gap=GapPulse(start,app_gap_event.set,app_gap_event.reset)\n',
      '            from m0_down_app_gap import GapPulse,RollingGapPulse\n'
      '            pulse_class=RollingGapPulse if retry_unlimited_down and long_tcp and not pressure and rate==0 else GapPulse\n'
      '            app_gap=pulse_class(start,app_gap_event.set,app_gap_event.reset)\n')
ast.parse(s);t.write_bytes(s.encode("utf-8"))
print("WBD_M0_ORIGINAL_UNLIMITED_FIXTURE_REPLAY_PASS")


