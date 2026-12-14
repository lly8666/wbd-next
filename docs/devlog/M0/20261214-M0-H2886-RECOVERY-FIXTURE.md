# H2886 — recover H2884 paired fixture without product rebuild

H2884 run 49228342497: both native builds PASS, all eight ABBA/BAAB periods INCOMPLETE before business. Job logs 151448130529 and 151448130559 show both endpoint wan0 qdiscs noqueue and bare AssertionError; harness checks fq immediately after reading those receipts. h.make only sets endpoint fq under legacy EDT or DUAL_TCP_MODE_SMOKE; H2884 explicitly clears EDT after carrier retirement. Install the same fq in both isolated fixture namespaces explicitly, not via retired product selector. Keep qdisc assertion, same product SHA 20f10034f5071d04e51865b21310a7b63b89db21, reuse run 49228342497 dual-ISA bundles (16723784974 / 16722984582), keep mode/offer/loss/order and exact hashes; no product modification. Prior FAIL remains, new result NOT_RUN at commit. No claim of measured Recovery effect or matched random loss realization.

H2883 run 49228039981 six jobs PASS (dual-ISA build and four Game handoff); H2882c Windows run 49227726481 Normal/Fixed/Auto PASS, four Game FAIL after READY; Game2 job 151446261328 actual UDP duplex win=8 linux=0. Separate Game data-plane investigation remains; do not revert W1Q or restore old carrier. H2884 generic Normal smoke sample completed 360316928 bytes and matching hash/EOF, UDP 600/600, then failed stale native_feedback_mode expectation; maintenance has historical fixture/blob assertions; no full acceptance. H2884 W1 pressure driver fetch failures separate. Main unchanged.

```feature-impact
{"kind":"none","ids":[],"reason":"Fixture-only correction and frozen artifact reuse; no product or default change."}
```
