# H3412 real XOR performance A/B (2027-01-02)

User asked to measure actual simulated workloads, not codec-only microbenchmarks.

- Same source production Linux bundle, one build per native ISA. x86_64 and ARM64 each run independently, no cross-runner CPU attribution.
- One same-VM ABBA per scenario: healthy Normal/off; RTT 200 ms + independent 2% random loss per direction for Normal/off, Normal/Fixed6 and Normal/Auto. Each has true application TCP four-flow UP/DOWN and 1200 B rate-controlled UDP UP/DOWN; concurrent 80 B/20 ms socket echo measures returned RTT and loss, not one-way.
- Actual verified TLS/admission cipher 1 versus cipher 4, actual client/server processes and four isolated namespaces, exact TCP/UDP hash preflight and owned Stop. Actual received bytes, goodput, product process CPU seconds/GiB per end, runner metadata, qdisc receipts, and FEC-applied readback. Different seeds are not rerun to select favorable outcomes; record seed support.
- No protocol/product source changes. No physical handset, WinDivert, or cross-runner performance claims. 

```feature-impact
{"kind":"none","ids":[],"reason":"Adds isolated actual business measurement fixture and scoped workflow only; no product implementation, behavior, protocol, configuration, or defaults changed."}
```

## Actual result (2027-01-02)

- Exact test SOURCE `9aec5f7ddf6bfac02e4e54e5a82affeb94490b58`; [Action 53262268835](https://github.com/lly8666/wbd-next/actions/runs/53262268835) success, 2/2 native production builds, 8/8 scenario jobs, 32/32 actual authenticated sessions / owned Stops and 128 actual workload observations. [Structured evidence](../../evidence/M0/H3412-XOR-REAL-PERFORMANCE-ABBA-20270102.json) retains per-runner metrics and artifact IDs.
- Product CPU seconds/GiB improved in 31/32 paired workload cells. ARM64 16/16: 8.91–29.77% saved, median 17.34%; x86_64 15/16: median 6.42%, one small regression 0.20% (healthy TCP upload). Runners differ (Neoverse V3/N2; AMD EPYC 7763/9V45; Intel Xeon 6973P-C); every % is matched within the same VM.
- TCP throughput (DOWN/UP): ARM healthy +17.76/+25.39%, weak Fixed6 +27.59/+17.74%, weak Auto +19.73/+16.29%; x86 healthy +3.59/+2.50%, weak Fixed6 +13.33/+8.03%, weak Auto +14.16/+6.71%. Weak Normal Off ARM -5.70/+0.72%, x86 -6.16/-13.40%; individual weak-Off A/B legs overlap, retain the measured negative means without attributing cause solely to cipher.
- UDP delivered throughput differences within ±0.054% relative; actual iperf3 receiver loss under weak Fixed6/Auto ≤0.0016% in arm means, weak Normal Off ~1.08–1.17%. The sender/receiver byte-window difference is not packet loss because receiver/sender intervals differ under RTT. Independent voice echoes 38,400 sends per cipher, ChaCha 266 missing, XOR 249 missing; weak Fixed6/Auto per arm loss ≤0.0833%, returned P99 ~210–221 ms. No consistent voice penalty in this scope.
- No product changes/default changes selected; simulated Linux native only, no cross-runner causal claims, no physically weak devices or explicit CPU quota / long soak / Windows / Android performance qualification.
