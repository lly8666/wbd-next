#!/usr/bin/env python3
"""CI-only exact Linux parity shadow exclusion, no product knob."""
import hashlib,json,pathlib
p=pathlib.Path("crates/wbd-engine/src/v4_embedded_go.rs")
old="            let selected=allow_repair&&v3_admit_shadow(meta.pn.0,meta.lane,now);"
new="            // Exclude Fixed/Auto parity BEFORE sampling/index/snapshot.\n            // Use existing monotonically sealed PN/kind metadata, no extra table.\n            let parity=e.fec2_staged_pns.binary_search_by_key(&meta.pn.0,|x|x.0)\n                .is_ok_and(|i|e.fec2_staged_pns[i].1==3);\n            let selected=allow_repair&&!parity&&v3_admit_shadow(meta.pn.0,meta.lane,now);"
s=p.read_text()
assert s.count(old)==1
before=hashlib.sha256(p.read_bytes()).hexdigest()
p.write_text(s.replace(old,new),encoding="utf-8",newline="\n")
pathlib.Path("h2982-parity-policy.json").write_text(json.dumps({"baseline_blob_sha256":before,"candidate_blob_sha256":hashlib.sha256(p.read_bytes()).hexdigest(),"parity":"untracked sequence advance only; no shadow sampler, tracked ACK node, ciphertext snapshot, repair candidate; genuine first-copy ledger retained"},indent=2)+"\n")
