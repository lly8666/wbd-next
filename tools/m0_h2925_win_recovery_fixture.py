"""Compose after the frozen H2849/H2851/H2857/H2860/H2864/H2867 lab fixture.
Only change the comparison factor: integrated recovery OFF/9 on both endpoints.
Every arm uses the same current W1Q/L4 owner, binary, mode, link shape and app.
"""
import ast,pathlib
p=pathlib.Path("tools/m0_w2_direct_batch.py")
s=p.read_text(encoding="utf-8")
def rw(a,b):
    global s
    assert s.count(a)==1,(a[:160],s.count(a))
    s=s.replace(a,b)
rw('''                variants=["dual",contrast,contrast,"dual"]
                if PAIR_REVERSE:variants=[contrast,"dual","dual",contrast]
                row.update(jitter_ms=20,ge0_delay_arm="forward" if ROUTED_NORMAL_TCP300_GE0 else "bilateral-ge20",h2857_trial=variants[i])''',
'''                variants=[0,9,9,0] if not PAIR_REVERSE else [9,0,0,9]
                row.update(jitter_ms=20,ge0_delay_arm="forward" if ROUTED_NORMAL_TCP300_GE0 else "bilateral-ge"+str(WEAK_LOSS),h2857_trial="w1q",recovery=variants[i])''')
rw('''                        if trial=="dual":env["WBD_M0_ARCH_WIN"]="dual"
                        else:assert trial=="w1q" and "WBD_M0_ARCH_WIN" not in env''',
'''                        assert trial=="w1q" and "WBD_M0_ARCH_WIN" not in env
                        env["WBD_M0_MIDDLE_RECOVERY_PROBE"]=str(row["recovery"])
                        env["WBD_M0_MIDDLE_HEAD_REPAIR"]="0"''')
rw('''    b.CASES=[dict(b.CASES[0]) for _ in range(4)]''','''    b.CASES=[dict(b.CASES[0]) for _ in range(4)]
    for c,recovery in zip(b.CASES,[9,0,0,9] if PAIR_REVERSE else [0,9,9,0]):
        c["recovery"]=recovery''')
rw('''            assert MODE=="fixed" and WEAK_MATRIX and INTERNET_DAMAGE and WEAK_LOSS==20
        assert not (PAIR or ROTATION_STRESS or ROUTED_IID or INNER_STALL or ROUTED_L4_GAP_DIAG''',
'''            assert WEAK_MATRIX and INTERNET_DAMAGE and (MODE,WEAK_LOSS) in (("normal",5),("fixed",20))
        assert not (PAIR or ROTATION_STRESS or ROUTED_IID or INNER_STALL or ROUTED_L4_GAP_DIAG''')
rw('''                    if GE0_JITTER_CONTROL and ROUTED_NORMAL_TCP300_GE0:shape_action="shape-ge0-one-"+("up" if (row["direction"]=="up")==(row["ge0_delay_arm"]=="forward") else "down")
                    row["netem_before"]''',
'''                    if GE0_JITTER_CONTROL and ROUTED_NORMAL_TCP300_GE0:shape_action="shape-ge0-one-"+("up" if (row["direction"]=="up")==(row["ge0_delay_arm"]=="forward") else "down")
                    if GE0_JITTER_CONTROL and not ROUTED_NORMAL_TCP300_GE0 and WEAK_LOSS==5:shape_action="shape-ge5"
                    row["netem_before"]''')
rw('''"GE20 configure, see observed egress counters"''','''"GE"+str(WEAK_LOSS)+" configure, see observed egress counters"''')
rw('''                                row["normal_tcp300"]=routed_normal_tcp300_result(row,d/"routed-netem-1hz.jsonl",s,raw)''',
'''                                row["normal_tcp300"]=routed_normal_tcp300_result(row,d/"routed-netem-1hz.jsonl",s,raw)
                                from m0_h2925_win_recovery_accept import recovery_readback
                                row["recovery_readback"]=recovery_readback(row,s,raw)
                                win_flow=row["business"]["long"]["flows"][0]
                                guest_flow=row["server"]["peers"][0]
                                rx=guest_flow if row["direction"]=="up" else win_flow
                                row["normal_tcp300"]["zero_receive_seconds"]=sum(n==0 for n in rx["rx_bytes_per_second"])
                                row["normal_tcp300"]["netem_bytes_per_app_byte"]=sum(v["bytes"] for v in row["netem_delta"].values())/row["normal_tcp300"]["received_bytes"]''')
ast.parse(s)
p.write_text(s,encoding="utf-8")
p=pathlib.Path("tools/m0_winxdp_pressure_server.py")
s=p.read_text(encoding="utf-8")
rw('''        if "fec_pipeline" in c:pacing.append("WBD_FEC_MAX_PIPELINE="+c["fec_pipeline"])''',
'''        if "recovery" in c:pacing.extend(["WBD_M0_MIDDLE_RECOVERY_PROBE="+str(c["recovery"]),"WBD_M0_MIDDLE_HEAD_REPAIR=0"])
        if "fec_pipeline" in c:pacing.append("WBD_FEC_MAX_PIPELINE="+c["fec_pipeline"])''')
ast.parse(s)
p.write_text(s,encoding="utf-8")
