# H2738 Windows FEC direct source arena (2026-12-05)

H2737 actual original Action47493066682 native Linux dual ISA and Windows build PASS, 16/16 real Windows/WSL business MEASURED_EXACT. Independent SHA256/CRC on four business ZIPs, compare crossed TCP bytes/hash/EOF with independent peer, UDP accounting/Stop. Evidence docs/evidence/M0/20261205-H2737-WINDOWS-P2-SLOT-TUNE-RESULT.json. Old vs new P2 slots same host and same Linux peer: Windows CPU/GiB79.6631→78.1644, both216.9408→215.5281, UDP .287922→.244864%, p99 443.298→441.356ms, wire132.145→133.588Mbps. Small improvement; retain16 slots, no broad performance promotion. P0/P2 Fixed GE20 residual1.937889→.260108%, Auto3.190263→.225457%, but Windows CPU/GiB +13.2/+10.8%; clean Fixed +20.0%. No descriptor credit/completion wait; previous down21.7M not reproduced. Do not grow queue.

Next real source cost: Windows stage_fixed_source_entry encoded each source into a stack2048 then copied it into the existing M1 arena, and reparsed the just-produced source. Linux already writes source_into directly into the original M1 arena. H2738 uses that same codec and direct arena write; extract shared original symbol-slab sealer so external ABI and internal source retain exact M1/AEAD/PN/sequence, immutable pending and actual driver proof. Existing ingress scope, size, revision, public ABI parse, receive validation unchanged; no additional allocation, queue, thread, retry, defensive layer, wire, TLS, HOL, MTU or config. P0, P2 and Auto share native source path; Linux and Game unchanged. Add existing real owner fixed6 same-block unit to Windows native test suite (simulated driver callback only). New SOURCE NOT_RUN.

Repeat same-source clean/GE20 Fixed and GE20 Auto four arms, plus fixed-p2-tune-l20 frozen H2737 vs H2738 same Linux peer both P2: baseline run47493066682 artifact15921008343, exact binary identity. Real business and copied M4, CPU/wire, no cross-runner causality. Existing random impairment not seeded. No default/physical/NPF promotion.

Governance: H2737 feature card exceeded16KiB; archive exact three preceding cards docs/devlog/M0/20261205-H2737-FEATURE-CARD-HISTORY.md then keep concise active verification/limits plus history link. Maintain exact-source cursor only, no validator/limit change. Original governance failure retained, not claimed passed.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp","fec-auto","fec-fixed"],"reason":"H2737 scoped 16/16 original business audit; H2738 direct Windows source arena candidate and bounded feature card history; no default or wire change, NOT_RUN."}
```
