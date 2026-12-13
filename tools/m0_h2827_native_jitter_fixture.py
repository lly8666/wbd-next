"""Native Linux control: same frozen product and carrier, fixed vs forward jitter.
Separate TCP and independent UDP jobs; no Windows/WSL causal equivalence.
"""
import ast,pathlib
p=pathlib.Path("tools/m0_dual_tcp_symmetric_matrix.py")
s=p.read_text()
def rw(a,b):
    global s
    assert s.count(a)==1,("H2827_NATIVE_ANCHOR",a[:120],s.count(a))
    s=s.replace(a,b)
rw('        if arch_trial:order=["C","B","B","C"] if os.uname().machine=="aarch64" else ["B","C","C","B"]',
   '''        if arch_trial:order=["C","B","B","C"] if os.uname().machine=="aarch64" else ["B","C","C","B"]
        if final_workload:order=["C","B","B","C"] if os.uname().machine=="aarch64" else ["B","C","C","B"]''')
rw('            else:\n                if on and loss:args+=["20ms","distribution","normal"]\n                args+=["loss",str(loss if on else 0)+"%"]',
   '''            else:
                if on and arm=="C" and dev==("rs0" if direction=="up" else "rc0"):
                    args+=["20ms","50%","distribution","normal"]
                elif on and loss:args+=["20ms","distribution","normal"]
                args+=["loss",str(loss if on else 0)+"%"]''')
rw('                shape(True);wire_shaper(True);row["qdisc_before"]=qdisc()',
   '''                shape(True);wire_shaper(True);row["qdisc_before"]=qdisc()
                row["jitter_arm"]="forward20ms" if arm=="C" else "fixed"
                row["runner_capacity_before"]=runner_capacity()''')
rw('                if arch_trial in ("l3","l4","l5","l6","l7"):row["runner_capacity_after"]=runner_capacity()',
   '                if final_workload or arch_trial in ("l3","l4","l5","l6","l7"):row["runner_capacity_after"]=runner_capacity()')
ast.parse(s)
p.write_text(s)
print("WBD_H2827_NATIVE_JITTER_FIXTURE")
