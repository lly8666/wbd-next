#!/usr/bin/env python3
"""One actual native routed Windows/Linux HTTP request-response diagnostic."""
import ast
from pathlib import Path
ops=[
("tools/m0_wl_public_normal_e2e.py",
'  from m0_h2975_wl_audit import Capture\n  h2975_capture=Capture(out,unix,routed_topology)\n  h2975_capture.start(ready)',
'  # H2988 uses the existing owned routed topology, not the capture audit.'),
("tools/m0_wl_public_normal_e2e.py",
' if h2975_capture is not None:report["h2975_numbered_udp"]=h2975_capture.run(root,server_cmd,ready,linux_app4)',
' if h2975_audit:\n  from m0_h2988_http_upload import run_mode\n  report["h2988_http_upload"]=run_mode(root,out,server_cmd,unix,ready,w,s,linux_app4)'),
("tools/m0_wl_public_modes_e2e.py",
' if env.get("WBD_H2953_REAL_MIXED")=="1":mode_seconds=1000',
' if env.get("WBD_H2975_WIN_AUDIT")=="1":mode_seconds=360\n if env.get("WBD_H2953_REAL_MIXED")=="1":mode_seconds=1000'),
("tools/m0_w3_wsl_l4_path.py",
'("delay","200ms")) if loss_free',
'("delay","50ms")) if loss_free'),
("tools/m0_w3_wsl_l4_path.py",
'else {"delay":.2}',
'else {"delay":.05}'),
]
for name,old,new in ops:
    p=Path(name);s=p.read_text()
    assert s.count(old)==1,(name,old,s.count(old))
    s=s.replace(old,new);ast.parse(s)
    p.write_text(s,encoding="utf-8",newline="\n")
