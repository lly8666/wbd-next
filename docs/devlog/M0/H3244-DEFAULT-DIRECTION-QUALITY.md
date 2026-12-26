# H3244 — bidirectional mixed-flow diagnostic (probe-on; superseded as baseline)

- Product SOURCE: `1769f1f27cd1254264ccee7cb06d5440a265211b`, unmodified H3243 build artifacts from [51883279232](https://github.com/lly8666/wbd-next/actions/runs/51883279232).
- Fixture: `6336bc19afe8b9221ade4a5b93f58fae84fbada3`, [run 51887491558](https://github.com/lly8666/wbd-next/actions/runs/51887491558).
- Four same-host jobs, each direction 8 TCP + 2 Mbps UDP 192-byte payload + actual gateway ICMP at 100 ms RTT (50 ms each direction). No outer rate, app cap, TBF/HTB/CAKE; original FEC grades and default candidate switches. UDP 52,083 transmitted each formal window; sequence and receiver socket accounting, per-packet monotonic timestamp sampling, exact TCP hash/EOF and owned Stop receipts. Normal modes Off GE0, Fixed6 GE20, Auto GE20; Game2/Game4 each Off GE0 and Fixed6 GE20. 14 pairs / 28 business legs.

## Critical correction

This fixture inherited `WBD_M0_ACK_PROBE=2` from H3234. It periodically walks all client TCP flows inside the hot owner. The elapsed-time entries in original client logs directly establish substantial non-production work: Game2 Off UP x64 median 19.294 ms (max 22.1 ms), ARM 6.2 ms (max 6.5 ms). At 1,302 UDP packets/s these stalls allow roughly 25 and 8 arrivals per stall. Observed x64 UP loss 870 (21.75/s, longest contiguous loss 27), ARM 173 (4.33/s, longest 7), consistent with this artificial source queue occupancy. Other cases also suffer, some exceeding directly predicted stalls (e.g. Game4 Fixed6); sustained pressure cannot be isolated from probe-induced secondary backlog. **Do not interpret these as uninstrumented product defaults or select an optimization from these data alone.** H3251 removes probe and explicitly verifies its absence in both endpoints.

## Probe-on diagnostic data
Loss percentages UP/DOWN and source Elastic refused+evicted UP/DOWN where extracted. UDP receiver socket drops zero in all checked pairs. Normal clients generally avoid Elastic drops despite full shared credit due existing reserve/sparse path; Game client source 128-capacity saturated to 128 in all checked upload cases. This localizes observed probe-on losses, not their uninstrumented cause.

| Mode | arch | UDP missing UP/DOWN | UDP loss % UP/DOWN | artifact |
|---|---|---:|---:|---:|
| Normal Off | x64 | 0/0 | 0/0 | 17888276718 |
| Normal Off | arm64 | 0/7 | 0/.0134 | 17888227472 |
| Normal Fixed6 | x64 | 108/288 | .207/.553 | 17887999940 |
| Normal Fixed6 | arm64 | 20/42 | .0384/.0806 | 17887619977 |
| Normal Auto | x64 | 75/195 | .144/.374 | 17888721541 |
| Normal Auto | arm64 | 46/45 | .0883/.0864 | 17888890705 |
| Game2 Off | x64 | 870/48 | 1.670/.0922 | 17887339543 |
| Game2 Off | arm64 | 173/0 | .332/0 | 17888347232 |
| Game2 Fixed6 | x64 | 1462/124 | 2.807/.238 | 17887942994 |
| Game2 Fixed6 | arm64 | 1119/63 | 2.148/.121 | 17888288637 |
| Game4 Off | x64 | 1215/1010 | 2.333/1.939 | 17888781837 |
| Game4 Off | arm64 | 304/23 | .584/.0442 | 17887778677 |
| Game4 Fixed6 | x64 | 2812/161 | 5.399/.309 | 17888577056 |
| Game4 Fixed6 | arm64 | 1626/26 | 3.122/.0499 | 17887749069 |

For Game4 Fixed6 x64 upload refused 2725 and evicted 87 = 2812; ARM upload refused 1624 of 1626 missing. Probe medians x64 UP 21.31 ms, ARM UP 6.282 ms, vs 17.49/5.397 ms in downloads. Game4 Fixed6 delivered UDP p99 x64 UP 60.39/DOWN 64.38 ms, ARM 57.62/58.33 ms. Ping p99 x64 UP150/DOWN111 ms (37/40 vs 40/40), ARM 114/107 (40/40 each). These are conditional on successful delivery; collisions and misses separately accounted.

Normal Auto p99 UDP UP/DOWN: x64 68.60/76.35 ms, ARM67.50/69.87 ms; ping p99 x64 146/122, ARM149/125. Normal Fixed6 p99 UDP x64 68.82/78.63, ARM67.66/70.09; ping p99 x64 151/123, ARM132/120. Do not infer true ping asymmetry until the corrected run.

## Decision
No source change, no promotion, no rate cap. H3251 is the low-observer-effect confirmation, Game2 Off/Fixed6 two architectures, same-host UP/DOWN crossed reserve0/reserve32, hard probe absence, actual source queue capacity 128/160. If actual baseline is already sound, do not promote reserve32 solely to mitigate diagnostics. Game4 Fixed6 warrants a correspondingly clean confirmation if requested due most pronounced probe-on losses; evaluate actual loss, latency, throughput, CPU and FEC deadlines. 
