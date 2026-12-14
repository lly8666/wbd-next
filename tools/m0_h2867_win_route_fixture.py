"""Lab-only route sampling: accommodate actual slow pwsh startup without skipping any route predicate."""
import pathlib,ast
p=pathlib.Path("tools/m0_w2_direct_batch.py")
s=p.read_text(encoding="utf-8")
a=s.index("def routed_l4_underlay_stable(");z=s.index("\ndef windows():",a)
f=s[a:z]
for old,new in [('deadline=started+8.0','deadline=started+45.0'),('check=True,timeout=remaining)','check=True,timeout=min(15.0,remaining))'),('"deadline_s":8.0','"deadline_s":45.0')]:
    assert f.count(old)==1,old
    f=f.replace(old,new)
s=s[:a]+f+s[z:]
ast.parse(s)
p.write_text(s,encoding="utf-8")
