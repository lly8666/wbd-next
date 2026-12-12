 # H2815 — six Windows GE0 upload-only repeat, CPU attribution

User requests six new independent Windows upload groups, hypothesizes high FEC uplink capability and CPU saturation. Reuse exactly the accepted Windows GE0 workflow and pinned Windows/Linux diagnostic binaries, no product changes. Six ABBA/BAAB groups, uncapped single TCP300, Fixed6/P2, 400ms RTT, 20ms correlated jitter, actual zero qdisc drops. Each arm toggles Recovery only at actual sender. Capture existing process CPU samples, top thread lower bounds, host snapshots when available, server CPU, TCP last observed and FEC source/parity copies. Host snapshots may be absent; no fabricated saturation. Prior combined CPU metric is both product processes, NOT whole host. Preserve original same-binary identity, exact delivery and Stop gates. No forced CPU load or rate cap this repeat. Intent is explicitly new user-authorized six groups, not duplicate accidental dispatch. No default promotion.

```feature-impact
{"kind":"none","ids":[],"reason":"Benchmark-only Windows GE0 uplink repeat and existing sampled CPU receipts."}
```
