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
'''h3284_memory_run=None
h3284_memory=os.environ.get("WBD_H3284_WIN_MEMORY")=="1"
if h3284_memory:
 assert os.environ["GITHUB_ACTIONS"]=="true" and os.environ["GITHUB_REF"]=="refs/heads/experiment/h3284-win-clean-memory"
 assert mode in ("fixed","game4-fec") and unified_shared
 assert os.environ["GITHUB_SHA"]==os.environ["WBD_H3284_FROZEN_PRODUCT"]
 assert all(os.environ.get(k)==os.environ["GITHUB_SHA"] for k in ("WIN_PRODUCT_SOURCE","LINUX_BINARY_SRC","WBD_WL_BINARY_SOURCE"))
 assert not any(k in os.environ for k in ("WBD_H2929_DEFAULT_RECOVERY","WBD_H2921_RECOVERY","WBD_M0_ACK_PROBE","WBD_M0_ACK_PROBE_PORT","WBD_M0_MIDDLE_RECOVERY_PROBE"))
 assert os.environ["WBD_H2955_ISOLATED_CLOCK"]=="1"
h3216_peer_outer=os.environ.get("WBD_H3216_PEER_OUTER","")''')
inject(' if h3216_peer_outer:\n  from m0_outer_business import exchange',
''' if h3284_memory:
  from m0_h3284_win_memory import MemoryRun
  assert w.poll() is None and s.poll() is None
  h3284_memory_run=MemoryRun(root,out,server_cmd,unix,w,s)
  report["h3284_memory"]=h3284_memory_run.run()
 if h3216_peer_outer:
  from m0_outer_business import exchange''')
inject(' report["stop"]="PASS_GUI_OWNED_RECOVERY_LINUX_JOINED" if h3113_gui else "PASS_BOTH_OWNED"',
''' report["stop"]="PASS_GUI_OWNED_RECOVERY_LINUX_JOINED" if h3113_gui else "PASS_BOTH_OWNED"
 if h3284_memory_run is not None:
  report["h3284_memory"].update(h3284_memory_run.finish_after_stop())''')
inject('finally:\n if game_tcp_owned_routes:',
'''finally:
 if h3284_memory_run is not None:h3284_memory_run.close()
 if game_tcp_owned_routes:''')
# Reuse ONLY existing fixture-owned isolation lifecycle, not old pressure or full-flow diagnostics.
old='if h2962_gui or os.environ.get("WBD_H2947_WORK_CREDIT")=="1":'
assert s.count(old)==2
s=s.replace(old,'if h3284_memory or h2962_gui or os.environ.get("WBD_H2947_WORK_CREDIT")=="1":')
# Source guard at actual original server/client spawn.
inject(' if udp_down_offer==50:server_rx_diag+=" WBD_SHARED_TUN_ROUTE_DIAG=1"',
''' if h3284_memory:assert "ACK_PROBE" not in server_rx_diag
 if udp_down_offer==50:server_rx_diag+=" WBD_SHARED_TUN_ROUTE_DIAG=1"''')
inject(' if p029b_b4:\n  client_env["WBD_PLAN029B_B4_GUEST_READY_PATH"]',
''' if h3284_memory:assert not any(k.startswith("WBD_M0_ACK_PROBE") for k in client_env)
 if p029b_b4:
  client_env["WBD_PLAN029B_B4_GUEST_READY_PATH"]''')
# Actual log gates, not just declared environment.
inject('  h3284_memory_run=MemoryRun(root,out,server_cmd,unix,w,s)',
'''  assert h2955_isolation is not None and h2955_isolation.receipt.get("after_apply")
  for role in ("client","server"):
   text=(out/(role+".log")).read_text(errors="replace")
   assert "WBD_M0_TCP_INFO " not in text and "WBD_M0_TCP_PROBE_COST" not in text,role
  h3284_memory_run=MemoryRun(root,out,server_cmd,unix,w,s)''')
inject('  report["h3284_memory"].update(h3284_memory_run.finish_after_stop())',
'''  report["h3284_memory"].update(h3284_memory_run.finish_after_stop())
  for role in ("client","server"):
   text=(out/(role+".log")).read_text(errors="replace")
   assert "WBD_M0_TCP_INFO " not in text and "WBD_M0_TCP_PROBE_COST" not in text,role
  report["h3284_memory"]["both_logs_probe_absent"]=True''')
p.write_text(s,encoding="utf-8")

p=Path("tools/m0_wl_public_modes_e2e.py")
s=p.read_text(encoding="utf-8")
inject(' if env.get("WBD_H2962_PACKAGED_GUI")=="1":mode_seconds=300',
''' if env.get("WBD_H3284_WIN_MEMORY")=="1":
  assert env.get("GITHUB_ACTIONS")=="true" and env.get("GITHUB_REF")=="refs/heads/experiment/h3284-win-clean-memory"
  assert env.get("GITHUB_SHA")==env.get("WBD_H3284_FROZEN_PRODUCT")
  mode_seconds=850
 if env.get("WBD_H2962_PACKAGED_GUI")=="1":mode_seconds=300''')
p.write_text(s,encoding="utf-8")
