# H3412 real XOR performance A/B (2027-01-02)

User asked to measure actual simulated workloads, not codec-only microbenchmarks.

- Same source production Linux bundle, one build per native ISA. x86_64 and ARM64 each run independently, no cross-runner CPU attribution.
- One same-VM ABBA per scenario: healthy Normal/off; RTT 200 ms + independent 2% random loss per direction for Normal/off, Normal/Fixed6 and Normal/Auto. Each has true application TCP four-flow UP/DOWN and 1200 B rate-controlled UDP UP/DOWN; concurrent 80 B/20 ms socket echo measures returned RTT and loss, not one-way.
- Actual verified TLS/admission cipher 1 versus cipher 4, actual client/server processes and four isolated namespaces, exact TCP/UDP hash preflight and owned Stop. Actual received bytes, goodput, product process CPU seconds/GiB per end, runner metadata, qdisc receipts, and FEC-applied readback. Different seeds are not rerun to select favorable outcomes; record seed support.
- No protocol/product source changes. No physical handset, WinDivert, or cross-runner performance claims. Results remain pending until Action completes.

```feature-impact
{"kind":"none","ids":[],"reason":"Adds isolated actual business measurement fixture and scoped workflow only; no product implementation, behavior, protocol, configuration, or defaults changed."}
```
