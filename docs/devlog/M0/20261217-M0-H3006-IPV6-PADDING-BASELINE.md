# H3006 — reproduce original startup-padding configuration failure

User requested latest real GUI, service bind, original padding switch and representative pressure across platforms. H3005 product `b3c3b3eee003a7d19da0d28352d2bc088e6a0284` remains immutable. Source audit found Windows Go original V3 split attach and Rust V3 both reject Fixed/Auto plus non-off startup padding after original protected admission; this predates IPv6. Normal has separate existing padding path. Linux enters the shared authenticated sender. Need frozen-product evidence before proposing/claiming a fix.

Functional batch intent: M0 / M0-DUAL-RUST-TCP, stage padding; experiment/m0-dual-rust-tcp only, no external endpoints. Reuse exact native build from 49956554776. Harness SHA = commit containing this entry. Workflow .github/workflows/m0-plan029-linux-dual-isa-native.yml, request `outer-padding-base-<harness>`, seed 0, one sample and one target per case. Native Linux x64/ARM64 IPv6 Normal flows and Fixed6 off/flows. Windows WinXDP with same-runner WSL2 Linux: IPv6 Normal off/flows and Fixed6 off/flows; IPv4 Fixed6 flows. No protocol edits. For successes require original auth/app UDP/TCP, exact Stop and authenticated sender's accepted padding counters (off zero, flows positive), beside actual Ethernet packet evidence and bounds. Raw captures never uploaded. Encrypted lengths alone cannot prove plaintext padding. Baseline NOT_RUN at source freeze. No promotion.

```feature-impact
{"kind":"updated","ids":["startup-flow-padding"],"reason":"Add the exact-source startup padding regression acceptance without modifying protocol or original product."}
```
