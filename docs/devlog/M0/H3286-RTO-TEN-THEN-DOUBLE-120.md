# H3286 user revised ordinary RTO: first ten intervals at base, then exponent capped 120s

Supersedes the constant-forever ordinary RTO candidate at 9a49e75c587122c5d3102375182b3ba7f38ad89f by explicit new user direction. Game per-lane RAW product changes stay byte-exact 7cab2d4a2d1af6d160e4df3f2491730077256556. Select exact RTO blobs from f993988b75065cac14f9ceb29718655a0cb8ade8.

- Ordinary established DATA/FIN timeout #1 through #10 has same latest valid measured/clamped base interval; after timeout #10, NEXT interval #11=2x base; then #12=4x, continuing multiplication by 2 and cap at 120 seconds in both estimator variants.
- Ordinary DATA/FIN maximum 15 attempts in both variants (original production Linux parity was 15; standard 8 increased to 15 because it could never reach interval #11). The 120s value is a ceiling, not a promise that every low-base flow reaches the cap before original finite bound. Retry limit then closes the flow, not an infinite resend. New cumulative ACK progress resets phase and fresh valid RTT updates estimator; Karn excludes ambiguous retransmitted samples.
- Preserve original SYN/SYNACK retry cap/backoff and zero-window/persist strategy; ordinary backoff reset independently from zero-window probes. No protocol/AEAD/PN/Health clock, copy-credit, SACK/RACK, congestion recovery changes. TcpInfo.backoff actual exponential level, separate consecutive_timeouts.
- [Exact no-probe core 51956121110](https://github.com/lly8666/wbd-next/actions/runs/51956121110) SUCCESS: 28 distinct tests, 29 executions, zero failures; real Conn clock deadlines in both directions/parities high+low base, actual high base 120s cap, finite close, valid ACK and estimator timing, FIN/SYN/zero-window/persist.
- Old candidate actual six-job run had already been dispatched before instruction changed; preserve genuine Game RAW evidence and unchanged first-ten timing where applicable, **do not accept old all-fixed candidate as final RTO policy**. New representative exact-source business validation pending.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Per user revision, ordinary established DATA/FIN first ten actual timeout intervals at base, next progressively doubles to 120s ceiling with finite 15 retries; handshake and zero-window/persist untouched."}
```
