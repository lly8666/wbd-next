# H3196 P0: actual ring kick sites and bounded measurement

H3195 complete decision: preserve H3188 sparse Elastic32 experimentally and reject wider Fixed6. New architecture P0: cold opt-in `WBD_H3196_KICK_PROFILE=1`, exact existing shared Linux XSK ring. No new publication/ring/PN/crypto/FEC/driver behavior. Distinguish owner_credit, pre_submit, publish, Stop real NEED_WAKEUP checks, real sendto return (errno captured immediately), physical producer/free/CQ diagnostic snapshots, actual requested/published rows, subsequent genuine CQ reap, rotating per-site 1/32 CPU/wall samples, bucketed publish sizes. Per-ring Stop emits one line/site `H3196_KICK_SITE`, not per packet; totals ring_published/completed/kicks/pending repeated per line, never add across site rows. Subsequent CQ association is proximity only, not inferred causality. Unknown errno preserved as last fatal, no altered fatal treatment. Default off. Same source pair Normal OFF/Fixed6 plus Game2/4 Off/Fixed6 real business profiling, not assume Game multiplication or physical device results. Independent detached 16d2791b1ccd0b0985d815f731323419c850a731. Native qualification and actual measurements pending.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Optional exact actual shared XSK ring kick site telemetry without modifying ownership, wakeup, validation, receipt or defaults."}
```
