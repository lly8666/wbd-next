# H3186: actual ready PN lookup and settlement allocation reuse

Stage H3178 measured actual TX settle ~10.85% steady main CPU. Existing actual ready-vector lookup is repeated per M4 receipt, padding and FEC staging. Experimental Linux Normal server `WBD_H3186_SETTLE_REUSE=1` creates one observed-order index; binary lower bound is only used for an actually nondecreasing >=8 record sequence, otherwise exact original linear first position. Duplicate positions, discarded/missing PNs, real copied prefix and uncertain slot preserve original semantics. No projection from staged queues. The already immutable frozen-record vector moves (no extra cloned Arcs) across synchronous settlement and its storage returns after original arena drain/drop boundary. FEC first-send metadata scratch retains original <=32 work-turn capacity, cleared before each use. No new queue, rate, FEC or wire change. Tests compare first matches, odd order/duplicates and all prefix lengths. Stop emits batches/indexed/records.

Independent H3185 `WBD_H3185_HP_CORE=1` exact ChaCha HP single-block API for normal counter range, reusing original exact max-counter implementation, only Linux opt-in, full associated-data/authentication and PN untouched. AES unchanged, default off. Native release independent 8192 comparisons, full seal/open both switch states and microbenchmark, not a claim about actual chosen suite or WBD throughput.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Exact optional actual-ready index and storage reuse on original M4 settle, and exact ChaCha header protection arithmetic without changing authenticated cryptographic record semantics."}
```
