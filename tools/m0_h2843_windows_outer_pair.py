"""H2843: paired real WinXDP/WSL UDP, no product instrumentation.
Apply only to the existing standalone UDP_UP fixture. Both arms GE0
forward jitter, same 400Mbps offered application load and same topology.
"""
import ast,pathlib
p=pathlib.Path("tools/m0_w2_direct_batch.py")
s=p.read_text(encoding="utf-8")
def rw(a,b):
    global s
    assert s.count(a)==1,(a[:120],s.count(a))
    s=s.replace(a,b)
rw('((os.environ["WBD_W3_SAT_DIRECTION"],400),) if UDP_UP','((os.environ["WBD_W3_SAT_DIRECTION"],400),)*4 if UDP_UP')
rw('    if TARGET:\n        if PAIR and PAIR_REPEAT:',
   '    if UDP_UP:\n        arms=["B","C","C","B"] if PAIR_REVERSE else ["C","B","B","C"]\n        for i,c in enumerate(b.CASES):\n            c["server_variant"]="frozen" if arms[i]=="B" else "candidate"\n    if TARGET:\n        if PAIR and PAIR_REPEAT:')
rw('MODE in ("fixed","normal") and not WEAK_MATRIX and not ROTATION_STRESS',
   'MODE in ("fixed","normal","game2off","game2fixed","game4off","game4fixed") and not WEAK_MATRIX and not ROTATION_STRESS')
rw('    if PLATFORM_AB:\n        order=["C"];rotations=[STRESS_ROTATE]',
   '    if UDP_UP:\n        order=["B","C","C","B"] if PAIR_REVERSE else ["C","B","B","C"];rotations=[False]*4\n    elif PLATFORM_AB:\n        order=["C"];rotations=[STRESS_ROTATE]')
rw('                    if WIN_READY:\n                        assert identity["source_sha"]==',
   '                    if UDP_UP:\n                        assert identity["source_sha"]==(os.environ["EXPECTED_PRODUCT_SHA"] if arm=="B" else os.environ["GITHUB_SHA"]) and identity["lab"] is False\n                    if WIN_READY:\n                        assert identity["source_sha"]==')
rw('                            loss_terms=[str(WEAK_LOSS)+"%"]',
   '                            if UDP_UP and dev==("ifbwlm0" if row["direction"]=="up" else "eth0"):\n                                delay+=["20ms","50%","distribution","normal"]\n                            loss_terms=[str(WEAK_LOSS)+"%"]')
rw('and abs(q["options"]["delay"].get("jitter",0)-WEAK_JITTER/1000)<.000001 for q in actual)',
   'and abs(q["options"]["delay"].get("jitter",0)-(.02 if UDP_UP and q["dev"]==("ifbwlm0" if row["direction"]=="up" else "eth0") else WEAK_JITTER/1000))<.000001 for q in actual)')
rw('                if SATURATE and not ROUTED_L4_UDP_DOWN_CPU and "server_cpu_before" not in row:',
   '                if UDP_UP:\n                    row["jitter_ms"]=20\n                    row["damage_profile"]="GE0_FORWARD_JITTER20"\n                if SATURATE and not ROUTED_L4_UDP_DOWN_CPU and "server_cpu_before" not in row:')
rw('                        if (STATIC or TARGET) and row["server_source_sha"]!=expected:raise RuntimeError("actual server source mismatch")',
   '                        if UDP_UP:\n                            assert row["server_source_sha"]==(os.environ["EXPECTED_PRODUCT_SHA"] if arm=="B" else os.environ["GITHUB_SHA"]),row["server_source_sha"]\n                        if (STATIC or TARGET) and row["server_source_sha"]!=expected:raise RuntimeError("actual server source mismatch")')
ast.parse(s)
p.write_text(s,encoding="utf-8")
