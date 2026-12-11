"""Replay the existing 12s GE0 DOWN calibration with one opt-in original-data gate."""
import ast,os,pathlib,subprocess
assert os.environ.get("GITHUB_ACTIONS")=="true" and os.environ.get("WBD_W3_ORIGINAL_CAL")=="1"
p=pathlib.Path("tools/m0_w2_direct_batch.py")
got=subprocess.check_output(["git","rev-parse","HEAD:tools/m0_w2_direct_batch.py"],text=True).strip()
assert got=="51e52a96afc30bcfb1b8600bd2e609ecd94be670"
s=p.read_text(encoding="utf-8")
def one(a,b):
    global s
    assert s.count(a)==1,("ORIGINAL_FIXTURE_EXACT_ANCHOR",a[:96])
    s=s.replace(a,b)
one('DOWN_ACK_CAL=DOWN_ACK_MODE=="calibration"\n',
    'DOWN_ACK_CAL=DOWN_ACK_MODE=="calibration"\nORIGINAL_CAL=os.environ.get("WBD_W3_ORIGINAL_CAL")=="1"\n'
    'assert not ORIGINAL_CAL or DOWN_ACK_CAL\n')
one('            os.environ["WBD_M0_ROUTE4_ACK_RX"]="calibration" if DOWN_ACK_CAL else "1"\n',
    '            os.environ["WBD_M0_ROUTE4_ACK_RX"]="calibration" if DOWN_ACK_CAL else "1"\n'
    '            if ORIGINAL_CAL:os.environ["WBD_M0_ORIGINAL_DATA"]="calibration"\n')
one('        "WBD_W3_HELD_HEAD_ROOT="+(h.wpath(private) if HELD_HEAD else ""),\n',
    '        "WBD_W3_HELD_HEAD_ROOT="+(h.wpath(private) if HELD_HEAD else ""),\n'
    '        "WBD_W3_ORIGINAL_CAL="+str(int(ORIGINAL_CAL)),\n')
one('                        if app_gap_event is not None:env["WBD_M0_DOWN_APP_GAP_EVENT"]=app_gap_event.name\n',
    '                        if ORIGINAL_CAL:\n'
    '                            env.update(WBD_M0_ROUTE4_POST_HEAD_ONLY="1",WBD_M0_ROUTE4_POST_HEAD_MULTI="1",\n'
    '                                WBD_M0_ROUTE4_POST_FIRSTDATA="1",WBD_M0_ROUTE4_POST_BIN=str(private/"win.bin"))\n'
    '                            if os.environ.get("WBD_ORIGINAL_CAL_ROLLING_ARM") in ("B","C"):env["WBD_M0_ROUTE4_POST_ROLLING"]="1"\n'
    '                        if app_gap_event is not None:env["WBD_M0_DOWN_APP_GAP_EVENT"]=app_gap_event.name\n')
one('                                            from m0_down_ack_chain import report as ack_report\n',
    '                                            if ORIGINAL_CAL:\n'
    '                                                from m0_original_data_diag_cold import report as ack_report\n'
    '                                            else:\n'
    '                                                from m0_down_ack_chain import report as ack_report\n')
one('                                            if DOWN_ACK_CAL:assert row["down_ack_chain"]["classification"]=="EXACT_CAL_ORDINARY_ACK_ADVANCED_UNA","ACK_GATE_NO_EXACT_ADVANCE"\n',
    '                                            if DOWN_ACK_CAL:\n'
    '                                                expected="EXACT_CAL_ORIGINAL_DATA_ACK_OWNER_ADVANCED" if ORIGINAL_CAL else "EXACT_CAL_ORDINARY_ACK_ADVANCED_UNA"\n'
    '                                                assert row["down_ack_chain"]["classification"]==expected,"EXACT_DATA_ACK_GATE_NOT_PROVED"\n')
one('          x.get("down_ack_chain",{}).get("status")=="DIAGNOSTIC_ONLY")) and\n',
    '          x.get("down_ack_chain",{}).get("status")=="DIAGNOSTIC_ONLY")) and\n'
    '        (not ORIGINAL_CAL or x.get("down_ack_chain",{}).get("classification")=="EXACT_CAL_ORIGINAL_DATA_ACK_OWNER_ADVANCED") and\n')
one('                            env["WBD_M0_ROUTE4_WIN_ACK_BIN"]=str(private/"win.acktx.bin")\n',
    '                            env["WBD_M0_ROUTE4_WIN_ACK_BIN"]=str(private/"win.acktx.bin")\n'
    '                            if ORIGINAL_CAL and os.environ.get("WBD_ORIGINAL_CAL_COVER_ACK")=="1":env["WBD_M0_ROUTE4_WIN_ACK_MODE"]="covering-submit"\n')
ast.parse(s)
p.write_bytes(s.encode("utf-8"))
print("WBD_ORIGINAL_CAL_FIXTURE_REPLAY_PASS")
