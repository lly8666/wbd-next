# H3175 SACK compression timer ceiling isolation

Existing per-flow cap1ms, observed eight-flow middle client timer ACK 76–80k vs two-flow 15–16k for same actual total160. Reduce avoidable timer feedback experimentally by changing only the existing compression deadline ceiling to 2ms on opt-in WBD_H3175_SACK2MS=1 for Linux parity Middle SACK compression. Original RTT-relative bound, first three gap ACKs, max44, urgent duplicate/DSACK/FIN/ECN/fill-hole/window feedback, original SACK block preservation and preflush/no-reregister, cumulative ACK ratio and RTO/backoff/recovery remain unchanged. No generated ACK filtering or ACK fusion, no wire or queue/authentication changes. Default1ms unchanged. This is an isolated diagnostic, not selected product policy; do not combine with H3174 or H3172 during attribution. Measure exact duplex hash/EOF, actual UDP and local admission, per-flow ACK cause and preserved SACK evidence, full CPU and relative policy timing. H2467 historical compression reduced ACK/CPU but weaker 5% throughput tradeoff; cannot assume free gain.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Opt-in isolated extension of only existing SACK compression deadline ceiling to test per-flow timer-induced ACK volume while preserving all urgent feedback."}
```
