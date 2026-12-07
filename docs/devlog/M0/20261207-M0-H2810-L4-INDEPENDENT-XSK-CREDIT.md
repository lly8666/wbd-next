# H2810 — independent L4 + L7 credit contrast

User grants read/write and asks whether L7's large TCP gain survives without L3. Refreshed main 4d1f32f, PR80 b4d9cfb, H2809 run47809239611 in progress (three builds PASS, four business jobs running); leave its intent/results untouched. H2808 L7 compared L5 against L5+credit, not standalone L4. x86 16 slots TCP330.43->424.39M, missing78->3, but unit CPU30.769->40.267 and steady upstream p99 228.62->283.10ms; outer TX389->776M. ARM UDP loss moved exactly to TUN. 256 slots no actual credit limit and no useful gain. Distinguish short-prefix source/parity avoidance from direct-reader starvation and increased repair work; do not claim equal-wire efficiency.

One source change: existing client native XSK-credit gate independent of L3, no new product setting, queue, worker, feedback controller, timer, or protocol. Existing owner credit/M4 cap and unsealed FIFO reused; Shared-TUN reader remains in both arms. No new credit gate on reader, no L6, no server, Windows, MTU, FEC, TCP-like/TLS-like, TLS1.3 or outer repair change. Existing L5+L7 opt-in still available, defaults unchanged.

H2810 same binary L4 B vs L4+L7 C, sender-only, frozen H2780 peer, Fixed Maximum P2 400ms zero injection, EDT off both. x86 256 and16 real slots mixed uncapped TCP+128B100pps UDP, ARM16 mixed plus 400M pure UDP (distinguish previous ARM loss and workload). Existing ABBA/BAAB, actual marker must show no L3 in either arm, L7 only C, real COPY size and CQ/Stop, crossed bytes/hash/EOF, UDP offer/account/tail, unit CPU, actual source/parity and outer load, shared-TUN/TUN/kernel drops. No default promotion or physical qualification. Source NOT_RUN; receive H2809 separately, no repeat of L5/L7 comparison or Windows tests.

```feature-impact
{"kind":"updated","ids":["linux-raw-tun"],"reason":"Isolate existing real XSK credit/M4 turn from direct-reader candidate, no new production mechanism or default change."}
```
