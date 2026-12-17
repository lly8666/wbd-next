# H3009 — rerun only the four Windows pressure samples with a verified application clock

H3007 49960059023 exact product `b3c3b3eee003a7d19da0d28352d2bc088e6a0284`: 9 TCP application arms complete with exact hashes/EOF and Stop. Linux 5/5 UDP offer qualified. Each of the four Windows senders delivered only 3,840 out of planned 6,000 probes (64pps); do not compare these UDP results at 100pps. Keep the original valid TCP samples and GE counters. The unchanged high-resolution waitable timer was driven by Windows monotonic_ns scheduling; switch the fixture pacing deadlines and RTT to Python perf_counter_ns/QPC. Record timer identity and resolution, actual sent, and response count. No product or OS timing knob change.

Unaffected listener: original CLI and managed server default single IPv4 on the test dual-stack NIC; explicit IPv4/IPv6 use only selected address. Six real auth + Rust positives; 18 proven-reachable TCP negative cases; owned resources restored. H3007 artifact 17072383785.

Functional batch intent M0/M0-DUAL-RUST-TCP, experiment branch only, registered stage win-pressure / request `outer-win-pressure-base-<harness>`. Same H3003 products, binary_run 49956554776, four isolated WinXDP + WSL2 jobs with identical H3007 app scenario definitions. One sample each: IPv6 Normal clean upload and Fixed6 GE20/400ms up/down, Game2 Fixed6 GE20/400ms download. No Linux rerun, no repeated listener run. Config SHA and original artifacts exact. Store truthful successful echo p99 if >=95% offers and adequate timebase, otherwise generator-limited. Scope: controlled characterization, not an A/B or hardware claim; NOT_RUN at freeze.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Separate an application pressure-generator timing limitation from native transport behavior; preserve original measurement evidence."}
```
