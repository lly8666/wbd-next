# H3354 — passive authenticated outer quality and compact clients

Date: 2026-12-30. Base: H3353 `838db815cd2224103711f5f5fd17cd01315698e2`. Exact final tested native and UI source: `05d27960eb37a03f98b343cedc72b502fb272932`. The selected tree additionally contains this evidence/catalog and a one-line Windows help-text clarification only (real outer packet loss includes local send/receive; not business loss). No claim that this wording clarification was a new separately tested binary. Main unchanged.

## Semantics and design

* Keep the existing authenticated Health message kind, 10-byte original prefix, original optional suffix limit 64 bytes, idle/liveness/retirement/FEC/Auto behavior, and configured interval. A versioned optional 52-byte suffix provides monotonically cumulative actual TX committed, authenticated RX physical attempts, uncertain TX, sample ID and echoed sample ID+peer monotonic dwell. If the payload budget cannot hold the suffix, keep normal Health. No separate probe, thread, timer, socket, new wire message kind, or per-packet clock/atomic. Existing batch receipts/counters are reused. Old/unavailable telemetry stays unknown, not zero.
* The numerator and denominator are physical record-bearing attempts: only positively submitted M4 sends and post-AEAD valid physical receives, including repeated same-PN attempts (delivered, duplicate, retired). Exclude appearance-only plain ACKs, cold bootstrap/handshake traffic, unsubmitted work, and FEC-synthesized source packets. Real frozen outer retransmissions count on both endpoints; they are neither treated as extra phantom loss nor counted as recovered first delivery. This is an approximate endpoint-to-endpoint outer physical-attempt loss estimate; local transmit/receive queue/driver loss can contribute. Not identical to qdisc counting every outer IP packet, not first-attempt loss, not business/FEC residual loss. Optional telemetry introduces no separate wire format beyond Health suffix.
* UP and DOWN independently derived from differences between cumulative snapshots. Missing sample IDs do not declare packets lost: later cumulative reports recover the interval. Too-small samples, uncertain sends, impossible mismatches and unavailable telemetry are labelled explicitly. Allow minor asynchronous snapshot boundary skew rather than fake precision. 720 snapshots with 5s downsampling bound the 60-minute history even on frequent Health. 5/30/60min windows display available partial coverage immediately, low sample count, last update age and unknown when appropriate; do not wait the requested full interval. Owned session/rotated generation boundaries are not subtracted across unrelated counters; Game remains one logical session across lanes. RTT is estimated with local monotonic elapsed minus peer residence from echoed Health; no clock synchronization and no claim of independent one-way latency. The P95 is a sparse Health RTT tail, including genuine scheduling/retransmission effects, not business ping P99.
* Auto initially produced only two cold samples because existing Auto controls also reset the normal Health schedule. Coalesce a fresh quality report onto existing Auto controls when due (configured interval, capped at 15 seconds for this piggyback); no new sends, no change to the existing liveness/Auto state. The final source actually fixes the observed Auto stagnation.
* WinForms compact outer quality table and Android home card display separate UP/DOWN estimate and RTT P50/P95, coverage/age. Native `WBD_CLIENT_OUTER_QUALITY_V1` structured log uses the existing owned pipe/log reader. Old FEC display remains separate.

## Build and test receipts

| Final source qualification | Run | Result |
|---|---|---|
| Linux x64 + ARM64 no-probe builds and units | [52781917652](https://github.com/lly8666/wbd-next/actions/runs/52781917652) | 2/2 |
| Android x64 + ARM64 native builds, host Java parser | [52781917591](https://github.com/lly8666/wbd-next/actions/runs/52781917591) | 2/2 |
| Windows x64 native/GUIs | [52781917677](https://github.com/lly8666/wbd-next/actions/runs/52781917677) | PASS; 479 GUI assertions and 6 targeted Rust Health units |
| Android signed same Java/UI x64+ARM64 (prior native source f90a8730, before Auto fix only) | [52780161618](https://github.com/lly8666/wbd-next/actions/runs/52780161618) | x64 stock Android16 AVD installed, homepage 3 rows and labels verified; ARM64 signed native match; no connected Root UI or physical handset claim |

Long windows are exercised by unit tests spanning over one hour of synthetic time. Actual business samples are 120–150s; they test live partial history rather than a 1-hour live soak.

## Windows actual

[52783180809](https://github.com/lly8666/wbd-next/actions/runs/52783180809), final source at both endpoints, actual 150s 50pps owned Wintun UDP echo via independently impaired router, 200ms each way. Strict 9 completed actual cases PASS plus five-mode fixture preflight. The tenth planned Divert Game2 F6 DOWN replay-OFF arm remained in WSL import before business at evidence cutoff; neither pass nor product failure claimed. First run [52781325006](https://github.com/lly8666/wbd-next/actions/runs/52781325006) failed pre-business due to fixture text escaping; corrected fixture preflight [52782281281](https://github.com/lly8666/wbd-next/actions/runs/52782281281) passed. No relaxation of actual scope. All 9 actual stop receipts confirmed and healthy qdisc direction zero drops.

| Cell | Actual qdisc UP/DOWN % | Display UP/DOWN % | Health RTT P50/P95 ms | First both directions s |
|---|---:|---:|---:|---:|
| divert-game4-fec-up | 19.74 / 0.00 | 19.58 / 0.00 | 400 / 400 | 31.11 |
| xdp-normal-up-repair-on | 18.76 / 0.00 | 18.87 / 0.00 | 401 / 813 | 16.44 |
| divert-game2-fec-down-repair-on | 0.00 / 19.90 | 0.28 / 19.68 | 401 / 1352 | 15.43 |
| xdp-fixed-down | 0.00 / 19.82 | 0.30 / 19.58 | 400 / 1418 | 29.49 |
| divert-fixed-up | 20.41 / 0.00 | 20.04 / 0.05 | 400 / 1051 | 15.11 |
| xdp-game2-fec-up | 19.74 / 0.00 | 19.55 / 0.17 | 401 / 1192 | 16.38 |
| xdp-normal-up | 20.54 / 0.00 | 19.79 / 0.00 | 401 / 401 | 18.09 |
| xdp-game4-fec-down | 0.00 / 19.79 | 0.28 / 19.48 | 400 / 761 | 15.15 |
| divert-auto-down | 0.00 / 19.89 | 0.26 / 19.63 | 401 / 1057 | 17.52 |

All impaired-direction estimates within 0.75 percentage points of the qdisc comparator; healthy-direction estimated 0–0.30%, RTT median 400–401ms. First usable both-direction estimates 15–32s. Normal initial report as early as 65–83ms; RTT first usually ~2s, one Game4 case ~15s. Several Health samples genuinely show high tails (P95 up to 1418ms); no claim of precise business latency. 4 cells had missing report IDs and subsequently fresh cumulative reports. Actual positive outer replay test: WinXDP Normal Off UP with 577 client +75 server frozen retransmits measured 18.87% vs qdisc18.76%; Divert Game2 F6 DOWN with 2 client +6670 server frozen copies measured 19.68% vs qdisc19.90%. OFF counterpart WinXDP Normal measured19.79% vs qdisc20.54%. Replay-enabled directional estimates do not mistake extra physical copies for delivered unique source or phantom losses. Processes used Windows 0.008–0.073 core and WSL 0.023–0.109 core; no saturated runner causal claim. Full raw evidence and ZIP digests in H3354-WIN-COMPACT.json.

## Linux / Android actual

Independent router one direction GE20, opposite clean, RTT400ms, 120s actual 50pps. Five strict complete cases; two Android Normal legacy server terminal repair-readback markers missing, but actual offered/received business, native quality and qdisc observations preserved. All seven actual quality scopes correct; no conflation with full strict qualification.

| Client/mode | Actual UP/DOWN % | Display UP/DOWN % | RTT P50/P95 ms | Qualification |
|---|---:|---:|---:|---|
| Linux Normal Off XDP |18.35/0|18.91/0|400/403| strict |
| Linux Fixed6 RAW |0/20.72|0/20.72|400/400| strict |
| Linux Game4 Fixed6 RAW |19.49/0|19.51/0|400/400| strict |
| Linux Auto XDP final |0/20.78|0/20.77|400/403| strict, missing reports recovered |
| Android Normal Fixed6 |20.10/0|20.37/0|400/401| actual quality only; shared server Stop marker absent |
| Android Normal Auto final |19.63/0|19.45/0|400/400| actual quality only; shared server Stop marker absent |
| Android Game2 Fixed6 final |0/20.51|0.39/20.45|400/400| strict |

The three initial strictly valid Linux non-Auto cases used f90a8730 (matching final Off/Fixed/Game runtime); initial Auto produced only 2 cold reports, directly motivating the real final fix. Final Linux Auto [52783698470](https://github.com/lly8666/wbd-next/actions/runs/52783698470) and Android Auto/Game2 [52783181266](https://github.com/lly8666/wbd-next/actions/runs/52783181266) validated updated source. Initial Linux [52780993559](https://github.com/lly8666/wbd-next/actions/runs/52780993559) and Android Fixed6 [52780993311](https://github.com/lly8666/wbd-next/actions/runs/52780993311). There are **7** actual representative rows above (5 strict, 2 partial strict-scope); the 6-case consolidated collector excludes the initial Android Fixed6 row captured separately. Initial Android Game2 pre-business focus failure excluded. Linux/Android report gaps and early partial coverage in H3354-LINUX-ANDROID-FINAL-COMPACT.json; no raw qdisc claim based on inner UDP loss.

## Selection

Enable on the experimental integration branch for Linux/Android/Windows native authenticated clients and their servers, Normal and Game, RAW/AF_XDP/WinXDP/WinDivert. Scope is telemetry only; no BBR, retransmission, FEC, QoS, backpressure, M4 submission semantics or health cadence tuning. Test evidence is representative rather than per-grade/IPv6/physical-hardware exhaustive. No new distribution packages requested.

```feature-impact
{"kind":"updated","ids":["gui-config-feedback","android-root-client","idle-rotation-keepalive"],"reason":"H3354 passive authenticated Health outer quality and compact Windows/Android historical display, no new wire kind or heartbeat cadence."}
```
