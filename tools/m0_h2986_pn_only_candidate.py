#!/usr/bin/env python3
"""CI-only Game PN window candidate; no product flag, FEC age stays 150ms."""
from pathlib import Path
import hashlib,json
p=Path("crates/wbd-engine/src/v4_game_lane.rs")
r=Path("crates/wbd-engine/src/v4_fec2_live_rx.rs")
old="ReplayWindowConfig{pn_per_second:2000,"
new="ReplayWindowConfig{pn_per_second:8000,"
s=p.read_text()
assert s.count(old)==2
assert "const MAX_BLOCK_AGE_NS:u64=150_000_000;" in r.read_text()
before=hashlib.sha256(p.read_bytes()).hexdigest()
p.write_text(s.replace(old,new),encoding="utf-8",newline="\n")
Path("h2986-pn-only.json").write_text(json.dumps({"scope":"Game initial and rekey replay window only","baseline_pn_per_second":2000,"candidate_pn_per_second":8000,"baseline_window_pn":1024,"candidate_window_pn":4096,"fec_age_ms":150,"lane_before_sha256":before,"lane_after_sha256":hashlib.sha256(p.read_bytes()).hexdigest(),"unchanged_fec_rx_sha256":hashlib.sha256(r.read_bytes()).hexdigest()},indent=2)+"\n")
