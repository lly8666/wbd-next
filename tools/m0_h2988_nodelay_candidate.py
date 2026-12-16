#!/usr/bin/env python3
"""CI-only candidate; change Middle TCP NODELAY, never local or outer TCP-like."""
import hashlib,json
from pathlib import Path
p=Path("crates/wbd-engine/src/v4_rust_tcp/flow.rs")
old="            nodelay: !parity,"
new="            nodelay: middle || !parity,"
s=p.read_text()
assert s.count(old)==1
before=hashlib.sha256(p.read_bytes()).hexdigest()
p.write_text(s.replace(old,new),encoding="utf-8",newline="\n")
Path("h2988-nodelay.json").write_text(json.dumps({"scope":"Middle endpoints only; Linux parity, pacing, congestion, FEC, and all outer wire unchanged","baseline":"59d40c4a53c6a7c0cf75033eb71a3eda14a9a74d","before_sha256":before,"after_sha256":hashlib.sha256(p.read_bytes()).hexdigest()},indent=2)+"\n")
