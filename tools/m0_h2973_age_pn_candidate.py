#!/usr/bin/env python3
"""CI-only exact two-constant candidate. Not an installed product flag."""
from pathlib import Path
import json
root=Path(__file__).resolve().parents[1]
def replace(path,old,new,count):
    p=root/path
    s=p.read_text()
    assert s.count(old)==count,(path,old,s.count(old))
    p.write_text(s.replace(old,new),encoding="utf-8",newline="\n")
replace("crates/wbd-engine/src/v4_fec2_live_rx.rs",
        "const MAX_BLOCK_AGE_NS:u64=150_000_000;",
        "const MAX_BLOCK_AGE_NS:u64=400_000_000;",1)
replace("crates/wbd-engine/src/v4_game_lane.rs",
        "ReplayWindowConfig{pn_per_second:2000,",
        "ReplayWindowConfig{pn_per_second:8000,",2)
# 8000/s * (200+2*100) ms * 1.25 = 4000 -> 4096 PNs.
(root/"h2973-candidate.json").write_text(json.dumps(
    {"diagnostic_only":True,"fec_age_ms":400,"game_pn_per_second":8000,
     "game_expected_window_pn":4096,"baseline_fec_age_ms":150,"baseline_game_window_pn":1024},
    indent=2)+"\n")
