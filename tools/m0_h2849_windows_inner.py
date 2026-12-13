"""H2849 current routed 300s, reverse delay order only."""
import ast,pathlib
p=pathlib.Path("tools/m0_w2_direct_batch.py")
s=p.read_text(encoding="utf-8")
def rw(a,b):
    global s
    assert s.count(a)==1,(a[:120],s.count(a))
    s=s.replace(a,b)
rw("if GE0_JITTER_CONTROL:row.update(jitter_ms=(20,0)[i],ge0_delay_arm=(\"jitter20\",\"constant\")[i])","if GE0_JITTER_CONTROL:\n                jitter=(i==0)!=PAIR_REVERSE\n                row.update(jitter_ms=20 if jitter else 0,ge0_delay_arm=\"jitter20\" if jitter else \"constant\")\n                from m0_h2847_cold_capacity import measure\n                row[\"runner_calibration\"]={\"windows\":measure(),\"guest\":json.loads(h.wsl(\"python3\",\"-c\",\"import sys,json;sys.path.insert(0,\"+repr(h.wpath(root/\"tools\"))+\");from m0_h2847_cold_capacity import measure;print(json.dumps(measure()))\"))}")
rw("assert ROUTED_NORMAL_TCP300 and ROUTED_NORMAL_TCP300_GE0 and MODE==\"normal\" and SAT_DIRECTION==\"up\"\n        assert not (W1Q_FEEDBACK_AB or LINUX_FULL_HEAD","assert ROUTED_NORMAL_TCP300 and ROUTED_NORMAL_TCP300_GE0 and MODE in (\"normal\",\"fixed\") and SAT_DIRECTION in (\"up\",\"down\")\n        assert not (W1Q_FEEDBACK_AB or LINUX_FULL_HEAD")
ast.parse(s)
p.write_text(s,encoding="utf-8")
