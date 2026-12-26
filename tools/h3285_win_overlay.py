#!/usr/bin/env python3
"""Overlay only the exact Windows fixture entry, no product files or diagnostic toggles."""
from pathlib import Path
p=Path("tools/m0_wl_public_normal_e2e.py")
s=p.read_text(encoding="utf-8")
def inject(old,new):
 global s
 assert s.count(old)==1,old
 s=s.replace(old,new,1)
inject('h3216_peer_outer=os.environ.get("WBD_H3216_PEER_OUTER","")',
'''h3285_health=os.environ.get("WBD_H3285_FIXTURE")=="1"
if h3285_health:
 assert os.environ["GITHUB_ACTIONS"]=="true" and os.environ["GITHUB_REF"]=="refs/heads/experiment/h3285-health-regression"
 assert mode in ("normal","fixed","auto","game4-fec") and unified_shared
 assert all(os.environ.get(k)==os.environ["GITHUB_SHA"] for k in ("WIN_PRODUCT_SOURCE","WBD_WL_BINARY_SOURCE"))
 assert os.environ["LINUX_BINARY_SRC"]==os.environ["H3285_PEER_SOURCE"]==os.environ["H2882_LINUX_SOURCE"]
h3216_peer_outer=os.environ.get("WBD_H3216_PEER_OUTER","")''')
inject(' if h3216_peer_outer:\n  from m0_outer_business import exchange',
''' if h3285_health:
  from h3285_win_health import run as health_run
  report["h3285_health"]=health_run(root,out,server_cmd,unix,w,s)
 if h3216_peer_outer:
  from m0_outer_business import exchange''')
p.write_text(s,encoding="utf-8")

p=Path("tools/m0_wl_public_modes_e2e.py")
s=p.read_text(encoding="utf-8")
inject(' if env.get("WBD_H2962_PACKAGED_GUI")=="1":mode_seconds=300',
''' if env.get("WBD_H3285_FIXTURE")=="1":
  assert env.get("GITHUB_ACTIONS")=="true" and env.get("GITHUB_REF")=="refs/heads/experiment/h3285-health-regression"
  mode_seconds=580
 if env.get("WBD_H2962_PACKAGED_GUI")=="1":mode_seconds=300''')
p.write_text(s,encoding="utf-8")
