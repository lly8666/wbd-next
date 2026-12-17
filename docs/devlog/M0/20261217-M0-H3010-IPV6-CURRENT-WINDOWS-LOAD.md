# H3010 — replay Windows pressure on the current candidate products

H3007 49960059023: authenticated app TCP integrity and Stop in 9/9, five Linux UDP loads fully offered; four Windows loads yielded exactly 3840 of intended 6000 probes. Linux listener 6 true positives and 18 reachable negative cases, no default binding changes. Detailed provenances/metrics in the H3007 evidence. H3009 49960729851 failed at exact current product check on all four jobs; the intervening H3008 source changed the Go/Rust owners. No UDP retest ran; preserve the failure and keep the exact candidate check.

Functional batch intent M0/M0-DUAL-RUST-TCP, experiment ref only, registered 422279122 stage win-pressure, request `outer-win-pressure-base-<S>` supersedes H3009. Harness S is this commit; product 91c030c45963edb0d75ff49143f81e8f51aad8cb from native build 49960422316; copy exact Windows EXE, DLL and Linux artifact, verify SHA and unchanged product-tree differences at runtime. Four IPv6 scenarios: Normal clean up, Fixed6 GE20/400ms up and down, Game2 Fixed6 GE20/400ms down. Same-runner WinXDP and WSL2, original app 60s, actual offered count and QPC echo RTT. The repeated Windows measurement now tests the corrected product; H3007 Linux measurements remain b3c3b3eee. No performance change inference comparing different products/harnesses/runner CPU. NOT_RUN until exact Actions complete.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"H3010 — replay Windows pressure on the current candidate products"}
```
