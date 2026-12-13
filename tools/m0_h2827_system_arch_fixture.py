"""H2827: same frozen products, independent W1Q/L4 architecture contrasts.
Apply after H2826 fixture. The Windows/WSL routed topology stays identical.
"""
import ast, pathlib
p=pathlib.Path("tools/m0_w2_direct_batch.py")
s=p.read_text(encoding="utf-8")
def rw(a,b):
    global s
    assert s.count(a)==1,("H2827_ANCHOR",a[:120],s.count(a))
    s=s.replace(a,b)
rw('                c["joint_xsk"]=True\n                if MODE=="fixed":c["fec_pipeline"]="2"',
   '''                c["joint_xsk"]=not (os.environ["WBD_M0_H2827_SYSTEM_ARCH"] in ("raw","joint") and c.get("server_variant")=="candidate")
                if MODE=="fixed":c["fec_pipeline"]="2"''')
rw('env["WBD_M0_ARCH_WIN"]="w1q" if arm=="B" else "w1"\n                        row["windows_arch"]=env["WBD_M0_ARCH_WIN"]',
   '''dual=arm=="C" and os.environ["WBD_M0_H2827_SYSTEM_ARCH"] in ("dual","joint")
                        if dual:env.pop("WBD_M0_ARCH_WIN",None)
                        else:env["WBD_M0_ARCH_WIN"]="w1q"
                        row["windows_arch"]="dual" if dual else "w1q"''')
rw('                    row["l4_before_load"]=h.wsl("grep","-F",marker,server_log).strip()',
   '''                    row["l4_before_load"]="\\n".join(l for l in h.wsl("cat",server_log).splitlines() if marker in l)
                    row["requested_l4"]=not (arm=="C" and os.environ["WBD_M0_H2827_SYSTEM_ARCH"] in ("raw","joint"))
                    assert bool(row["l4_before_load"])==row["requested_l4"]''')
rw('    assert row["l4_before_load"] and ("WBD_M0_ARCH_WIN_OWNER mode="+("w1q" if row["arm"]=="B" else "w1")+" single_bidirectional_worker=1") in windows',
   '''    tids={role:{int(n) for r,n in re.findall(r"WBD_WINDOWS_RUST_NATIVE_WORKER_TID role=(TX|RX) tid=(\\d+)",windows) if r==role} for role in ("TX","RX")}
    assert tids["TX"] and tids["RX"],tids
    if row["windows_arch"]=="dual":
        assert tids["TX"].isdisjoint(tids["RX"]) and "WBD_M0_ARCH_WIN_OWNER mode=w1q " not in windows,tids
    else:
        assert tids["TX"]==tids["RX"] and "WBD_M0_ARCH_WIN_OWNER mode=w1q single_bidirectional_worker=1" in windows,tids
    assert bool(row["l4_before_load"])==row["requested_l4"]''')
rw('    marks=row["server"]["joint_xsk_receipt"]\n    stops=[dict(re.findall(r"(\\w+)=(\\d+)",l)) for l in marks if "WBD_M0_ARCH_L4_STOP " in l]\n    assert stops and all(int(r["published"])>0 and r["published"]==r["completed"] and r["pending"]=="0" for r in stops),stops',
   '''    marks=row["server"].get("joint_xsk_receipt",[])
    stops=[dict(re.findall(r"(\\w+)=(\\d+)",l)) for l in marks if "WBD_M0_ARCH_L4_STOP " in l]
    if row["requested_l4"]:
        assert stops and all(int(r["published"])>0 and r["published"]==r["completed"] and r["pending"]=="0" for r in stops),stops
    else:
        assert not stops and "WBD_M0_ARCH_L4 active=1" not in linux,marks''')
rw('"kind":"windows_w1q_vs_w1_rx_service"','"kind":"bilateral_architecture_"+os.environ["WBD_M0_H2827_SYSTEM_ARCH"]')
rw('requested="w1q" if arm=="B" else "w1"','requested=row["windows_arch"]')
rw('"owner_receipt":("WBD_M0_ARCH_WIN_OWNER mode="+requested+" single_bidirectional_worker=1") in llog',
   '"owner_receipt":(requested=="dual" and "WBD_M0_ARCH_WIN_OWNER mode=w1q " not in llog) or ("WBD_M0_ARCH_WIN_OWNER mode="+requested+" single_bidirectional_worker=1") in llog')
rw('                    safe["transport_last"]={}',
   '''                    safe["bilateral_arch"]={"contrast":os.environ["WBD_M0_H2827_SYSTEM_ARCH"],"windows":row["windows_arch"],"linux_tx":"l4" if row["requested_l4"] else "raw","linux_l4_live":bool(row["l4_before_load"])}
                    safe["transport_last"]={}''')
ast.parse(s)
p.write_bytes(s.encode("utf-8"))
print("WBD_H2827_BILATERAL_ARCH_FIXTURE")
