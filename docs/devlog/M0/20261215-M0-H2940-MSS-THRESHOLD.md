# H2940 — exact MSS thresholds, no unmeasured performance claim

H2938 source 2200c88bfd9257c041e406a129a2f7bd514e540e run49541762268: both native ISAs 407/408 core pass, exact new 63-MSS below wide-pressure test fails identically. Long matrix skipped; no artifacts/no measured TCP300. docs/evidence/M0/20261215-H2938-MSS-THRESHOLD-FAILURE.json preserves original evidence. Root cause: Conn.mss is u16; multiplication saturates at 65535 before as u32. H2931 nominal 256-MSS head-delay and window-pressure tests therefore already saturate for typical MSS; region scan threshold uses u32 and is not affected. At MSS1400 old actual head-delay and pressure threshold 65535 (~47 MSS), requested new threshold 89600 (64 MSS). Thus corrected candidate is not uniformly earlier than actual old baseline at that transition. Frozen B stays actual H2931, do not rewrite history or silently fix control.

Fix only three candidate threshold expressions (widen before multiply), add exact SACK byte assertions for 63/64; preserve 8/64 gates, RTT/8 and RTT/16, 15/31 limits, 31-slot snapshots, budget10%, native grant, eight waves, ordinary RTO and normal recurring base-RTO/2. Existing same test and all other core tests still required. Retry same Linux two builds + ten 4x300s crossovers, no new product fixture or Windows matrix. Same exact source B, candidate rebuilt once per ISA, both selectors unset. H2938 failed evidence retained; H2940 NOT_RUN. No main or physical change.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Correct pre-widening MSS threshold saturation exposed by candidate exact boundary test; repeat only requested aggressive crossover."}
```
