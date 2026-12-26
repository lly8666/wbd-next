#!/usr/bin/env python3
"""Overlay only the existing original native fixture at exact anchor points."""
from pathlib import Path
p=Path("tools/m0_wl_public_normal_e2e.py")
s=p.read_text(encoding="utf-8")
def inject(old,new):
 global s
 assert s.count(old)==1,old
 s=s.replace(old,new,1)
inject('h3216_peer_outer=os.environ.get("WBD_H3216_PEER_OUTER","")',
'''h3283_memory_run=None
h3283_memory=os.environ.get("WBD_H3283_WIN_MEMORY")=="1"
if h3283_memory:
 assert os.environ["GITHUB_ACTIONS"]=="true" and os.environ["GITHUB_REF"]=="refs/heads/experiment/h3283-win-memory"
 assert mode in ("normal","fixed","game4-fec") and unified_shared
 assert os.environ["GITHUB_SHA"]=="5715585dd3c9738f6aac12fa77f8e6893c3c3043"
 assert all(os.environ.get(k)==os.environ["GITHUB_SHA"] for k in ("WIN_PRODUCT_SOURCE","LINUX_BINARY_SRC","WBD_WL_BINARY_SOURCE"))
h3216_peer_outer=os.environ.get("WBD_H3216_PEER_OUTER","")''')
inject(' if h3216_peer_outer:\n  from m0_outer_business import exchange',
''' if h3283_memory:
  from m0_h3283_win_memory import MemoryRun
  assert w.poll() is None and s.poll() is None
  h3283_memory_run=MemoryRun(root,out,server_cmd,unix,w,s)
  report["h3283_memory"]=h3283_memory_run.run()
 if h3216_peer_outer:
  from m0_outer_business import exchange''')
inject(' report["stop"]="PASS_GUI_OWNED_RECOVERY_LINUX_JOINED" if h3113_gui else "PASS_BOTH_OWNED"',
''' report["stop"]="PASS_GUI_OWNED_RECOVERY_LINUX_JOINED" if h3113_gui else "PASS_BOTH_OWNED"
 if h3283_memory_run is not None:
  report["h3283_memory"].update(h3283_memory_run.finish_after_stop())''')
inject('finally:\n if game_tcp_owned_routes:',
'''finally:
 if h3283_memory_run is not None:h3283_memory_run.close()
 if game_tcp_owned_routes:''')
p.write_text(s,encoding="utf-8")

p=Path("tools/m0_wl_public_modes_e2e.py")
s=p.read_text(encoding="utf-8")
inject(' if env.get("WBD_H2962_PACKAGED_GUI")=="1":mode_seconds=300',
''' if env.get("WBD_H3283_WIN_MEMORY")=="1":
  assert env.get("GITHUB_ACTIONS")=="true" and env.get("GITHUB_REF")=="refs/heads/experiment/h3283-win-memory"
  assert env.get("GITHUB_SHA")=="5715585dd3c9738f6aac12fa77f8e6893c3c3043"
  mode_seconds=850
 if env.get("WBD_H2962_PACKAGED_GUI")=="1":mode_seconds=300''')
p.write_text(s,encoding="utf-8")
