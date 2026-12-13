# H2821 — veth actual drops, short causal diagnostic

H2820 18 exact path-qualified arms, 2 incomplete, 4 not run. Kernel l4router0 tx_dropped matches wan0 rx_dropped and exact tuple forward-minus-wan difference within two packets in all exact arms. Do not add tx/rx peer counters. Normal XDP published→eth0 essentially exact, Fixed has a separate gap. No injected qdisc drops. H2819 sixth failed pre-business, log 404, original 20 exact preserved. See docs/evidence/M0/20261213-H2820-WIN-GE0-PATH-RESULT.json.

Four exact Fixed forward arms first RTO observed at 8/10/8/11s relative to first TCP probe; Normal forward 34/61/51/184/19/21s. Use 90s diagnostic per arm (four arms, 6 minutes vs 20 minutes business), retain full hash/EOF/Stop and 120s existing drain maximum, 300s qualification for long-tail claims; short zero RTO not proof absence. No skipping setup identity. Six same pinned binary groups, three Fixed/P2 and three Normal, forward-only jitter20, reverse constant, Recovery OFF, 500M app uncapped. Only WSL guest net.core.netdev_max_backlog original vs8192, actual readback and restoration; isolated hosted fixture intervention, not production queue tuning. Collect kernel version, per-CPU softnet processed/dropped/time_squeeze, veth stats and existing boundary counts. This tests whether the actual veth discard is downstream backlog pressure; no claim confirmed until intervention. A negative result leads to NAPI/ptr_ring or alternate topology attribution. Independent no-Middle-TCP GE0 same-product UDP fixture still pending, not conflated. Preserve historical ZIP limitation and no physical validation. No product changes or new controller.

```feature-impact
{"kind":"none","ids":[],"reason":"Benchmark-only short causal WSL backlog intervention and evidence."}
```
