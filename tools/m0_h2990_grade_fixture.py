#!/usr/bin/env python3
"""Source-locked fixture only: select seven existing Fixed grades and Off."""
import ast,re
from pathlib import Path
ops=[["tools/m0_wl_public_normal_e2e.py","fixed6=mode==\"fixed\"","fixed6=mode==\"fixed\"\nh2990_grade=int(os.environ[\"H2990_GRADE\"]) if fixed6 else None\nh2990_names=(\"light\",\"mild\",\"medium\",\"balanced\",\"high\",\"strong\",\"maximum\")"],["tools/m0_wl_public_normal_e2e.py","\"fec-fixed --fec-profile 6\" if fixed6","f\"fec-fixed --fec-profile {h2990_grade}\" if fixed6"],["tools/m0_wl_public_normal_e2e.py","\"maximum\" if fixed6 or game_fixed else \"strong\"","h2990_names[h2990_grade] if fixed6 else \"maximum\" if game_fixed else \"strong\""],["tools/m0_wl_public_normal_e2e.py","  from m0_h2975_wl_audit import Capture\n  h2975_capture=Capture(out,unix,routed_topology)\n  h2975_capture.start(ready)","  # Existing routed topology only; no packet trace for throughput."],["tools/m0_wl_public_normal_e2e.py"," if h2975_capture is not None:report[\"h2975_numbered_udp\"]=h2975_capture.run(root,server_cmd,ready,linux_app4)"," if h2975_audit:\n  from m0_h2990_grade_download import run_mode\n  report[\"h2990_download\"]=run_mode(root,out,server_cmd,unix,ready,w,s,linux_app4)"],["tools/m0_wl_public_modes_e2e.py"," if env.get(\"WBD_H2953_REAL_MIXED\")==\"1\":mode_seconds=1000"," if env.get(\"H2990_GRADE\") is not None:mode_seconds=360\n if env.get(\"WBD_H2953_REAL_MIXED\")==\"1\":mode_seconds=1000"]]
for name,old,new in ops:
    p=Path(name);s=p.read_text()
    assert s.count(old)==1,(name,old,s.count(old))
    s=s.replace(old,new)
    ast.parse(s);p.write_text(s,encoding="utf-8",newline="\n")
p=Path("tools/m0_wl_public_normal_e2e.py")
s=p.read_text()
pattern=r'"((?:WBD_WINDOWS_FEC2_INSTALLED mode=fec-fixed|V4_PUBLIC_PER_CLIENT_NORMAL_FEC_READY mode=fixed|V4_PUBLIC_MULTI_NATIVE_FEC_EFFECTIVE role=server mode=fixed|V4_PUBLIC_FEC2_READBACK role=server mode=fixed)[^"\n]*profile=6[^"\n]*)"'
s,n=re.subn(pattern,lambda m:'f"'+m[1].replace("profile=6","profile={h2990_grade}")+'"',s)
assert n==8,n
ast.parse(s);p.write_text(s,encoding="utf-8",newline="\n")
