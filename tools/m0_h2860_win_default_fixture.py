"""Compose after H2857. Explicit dual versus genuine unset W1Q default; GE20 retains real bilateral shaping."""
import ast,pathlib
p=pathlib.Path("tools/m0_w2_direct_batch.py")
s=p.read_text(encoding="utf-8")
for a,b in [["                        if trial in (\"w1\",\"w1q\"):env[\"WBD_M0_ARCH_WIN\"]=trial","                        if trial==\"dual\":env[\"WBD_M0_ARCH_WIN\"]=\"dual\"\n                        else:assert trial==\"w1q\" and \"WBD_M0_ARCH_WIN\" not in env"],["assert ROUTED_NORMAL_TCP300 and ROUTED_NORMAL_TCP300_GE0 and MODE in (\"normal\",\"fixed\") and SAT_DIRECTION in (\"up\",\"down\")","assert ROUTED_NORMAL_TCP300 and MODE in (\"normal\",\"fixed\") and SAT_DIRECTION in (\"up\",\"down\")"],["if GE0_JITTER_CONTROL:shape_action=\"shape-ge0-one-\"+","if GE0_JITTER_CONTROL and ROUTED_NORMAL_TCP300_GE0:shape_action=\"shape-ge0-one-\"+"],["row.update(jitter_ms=20,ge0_delay_arm=\"forward\",h2857_trial=variants[i])","row.update(jitter_ms=20,ge0_delay_arm=\"forward\" if ROUTED_NORMAL_TCP300_GE0 else \"bilateral-ge20\",h2857_trial=variants[i])"],["                    row[\"win_placement\"]=placement(p.pid,d/\"client.log\",row[\"h2857_trial\"])","                    row[\"win_placement\"]=placement(p.pid,d/\"client.log\",row[\"h2857_trial\"])\n                    row[\"h2860_arch_override\"]=env.get(\"WBD_M0_ARCH_WIN\")"]]:
    assert s.count(a)==1,(a[:120],s.count(a))
    s=s.replace(a,b)
ast.parse(s)
p.write_text(s,encoding="utf-8")
