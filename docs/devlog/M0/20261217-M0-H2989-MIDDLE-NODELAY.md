# H2989 — select Middle NODELAY candidate after actual HTTP reproduction

H2988 run49851940228 3/3 success, actual job153618658621; frozen A H2963, B CI-only flow.rs replacement. 62/62 → 0/62 origin last-read gaps >=80ms, median99.171→0.073ms; 3.280→9.294Mbps, median request344→109ms, origin first-last100.874→2.790ms, 8MiB continuous93.466→107.374Mbps. Both exact body/hash and product mode/owned Stop PASS. User supplied CSV now read: 62 rows, median107.5515ms, 56 tails119B, 61/62 predicted size matches. Physical pcap not independently read. Application read boundaries differ from TCP segment boundaries.

Commit the exact previously tested single-line Middle-only change on existing PR80, no main merge. Local endpoint remains !parity; actual Middle BBR1, window/SWS, pacing, RACK/retransmissions, P2, FEC, TCP-like/TLS-like/TLS1.3, MTU unchanged. No new flag, timer, controller, or defensive development. Exact source builds x86/ARM and Windows, same existing HTTP fixture and scenario with reverse B/A, same frozen H2963 A. No CI source patch for B. Current source unverified at freeze; reverse pair is distinct order, not duplicate dispatch. Prior H2988 result retained. No claim of general throughput/CPU parity or physical Speedtest repair yet.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Enable Middle NODELAY only after real HTTP tail-wait reproduction; exact-source reverse comparison pending."}
```
