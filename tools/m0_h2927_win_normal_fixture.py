"""Normal FEC OFF is independent of the configured link loss.
Compose after H2925; retain the existing strict authenticated OFF receipt.
No product change, no relaxation of actual FEC or business assertions.
"""
import ast,pathlib
p=pathlib.Path("tools/m0_w2_direct_batch.py")
s=p.read_text(encoding="utf-8")
a='if ROUTED_L4_OFF_GE0 or (ROUTED_NORMAL_TCP300_GE0 and MODE=="normal") or (ROUTED_IID and not ROUTED_IID_FEC6) else {'
b='if ROUTED_L4_OFF_GE0 or (ROUTED_NORMAL_TCP300 and MODE=="normal") or (ROUTED_IID and not ROUTED_IID_FEC6) else {'
assert s.count(a)==1
s=s.replace(a,b)
ast.parse(s)
p.write_text(s,encoding="utf-8")
