# H3287: built-in QoS regression on the current integrated product

Product exact source `3f55da5a1a6f9b73e65ae6e6cf38f9aefeec72f1` (central documentation base e6094dd8). This is a qualification only, not a QoS tuning patch or a release. Original defaults remain client-priority normal and packet-scheduler flow-fair, dedicated RAW FQ off. Production binaries used the same no-probe features; user-requested package delivery was not part of H3287.

## Conclusion

Both original QoS mechanisms are still active in the measured actual paths:

* Client-declared authenticated low/normal/high rank is a server-egress, work-conserving prioritization. It is not an upload-priority setting, fixed rate, fixed bandwidth share, or SLA. Actual shared AF_XDP descriptor/CQ admission or RAW socket priorities on a participating qdisc retain the original ranking. The H3285/H3286 RAW socket recovery and Game rekey prepare fresh server socket priority before publication. L4 owner unregisters on drop; no rank bypass found by source review.
* Packet-scheduler flow-fair/small-strict is native ready scheduling on the two endpoints, not network shaping. It prioritizes ready inner small-packet flow heads without overtaking a same-flow predecessor. Linux/Android flow-fair can also reorder for byte fairness; its generic reorder counter need not be zero. Actual native small-strict order counters are nonzero in all tested directions. Windows counts strict pre-seal positions separately. This is functional proof, not universal latency benefit.

Native algorithms: [exact no-probe Actions 51959070592](https://github.com/lly8666/wbd-next/actions/runs/51959070592), 55 Linux +25 Windows actual executions, 80/80 passed (79 platform-scoped distinct), including real scarcity grants/physical prefix/CQ, ready strict/fair/FIFO, native ownership and receipt/ACK, and H3285/H3286 regressions. [Independent report](https://github.com/lly8666/wbd-next/blob/155645f84949427dcedc3dc19ab9c7565d5dcce2/docs/devlog/M0/H3287-QOS-NATIVE-ALGORITHM-REGRESSION.md).

## True server-egress rank contention (Linux x64 and ARM64)

[Actual run 51959439103](https://github.com/lly8666/wbd-next/actions/runs/51959439103), [full immutable report](https://github.com/lly8666/wbd-next/blob/58febc954f4e4e38cd37c368b3787adbd644f07a/docs/devlog/M0/H3287-LINUX-ORIGINAL-QOS-ACTUAL-QUALIFICATION.md). Same-runner rank position swap with two original authenticated clients; 15 genuine rank arms, 30/30 eventual exact TCP. Actual x64 AF_XDP 16 slots and 620M UDP offered to each lease, TCP20M each:

| Actual rank arm | High UDP | Low UDP | Actual high/low mean granted seats | Successful UDP echo p99 high/low |
|---|---:|---:|---:|---:|
| high/low | 530.48M | 216.38M | 12/3 | 35.66/79.70ms |
| low/high | 551.40M | 235.96M | 12/3 | 29.40/76.88ms |
| normal/normal | 355.95M (first Normal) | 363.70M (second Normal) | equal-rank bypass | 18.09/12.42ms |

High/low real contended-ready decisions 305378 and 323657; actual accepted-prefix grant records and CQ complete/pending0 confirmed. All x64 TCP flows delivered each second at ~20M. Highest host core average 87.4% under mixed rank; cannot generalize exact throughput ratio, but actual resource grants and rank swap are direct functional evidence. ARM64 360M each, both ranks fully delivered, genuine contended grant high12/low3 with no remaining unmet demand. Low-load controls all delivered 4M TCP+8M UDP per lease, zero L4 contended-ready, same CPU/GiB x64 42.14→41.84, ARM26.06→26.06. RAW dedicated 60M TBF+fq actual high~48.2–48.4M, low~5.45–5.46M, equal ~27.2M each. Under RAW extreme contention low TCP had 16.69/20.41s gaps, eventual exact transport completion; H3025/H3028 had already documented this limit, not a new cause or low-rank service guarantee.

## True packet scheduler comparisons

Linux x64/ARM64, same-runner fair/strict mixed TCP, large UDP, 100pps small UDP echo, 24s each: Normal Off, Fixed6, Game2 Off, Game4 Fixed6, both UP/DOWN, 16/16 actual arms TCP hash/EOF, all offered large UDP and 2400/2400 small-probe replies, no receiver socket drops, each second TCP progress and owned Stop. Strict actual TX reorder up/down respectively 190/203, 180/159, 496/500, 89/117. Max average host core 38.3%, CPU/GiB changed -2.8% to +2.8%; throughput/loss no evident new side effect in this non-saturated workload. RTT changes small and mixed, not a universal improvement.

Android API36 x64 AVD, original Root app UID, actual native CLI with protected selectors, [51959066029](https://github.com/lly8666/wbd-next/actions/runs/51959066029) and the two pre-product ADB-only retry jobs [51959469788](https://github.com/lly8666/wbd-next/actions/runs/51959469788). Seven UP mode pairs plus Normal Off/Game4 Fixed6 DOWN pairs, total 18 arms of 20s, every arm two exact TCP/hash/EOF and 20/20 positive delivery seconds, correct effective modes/FEC and actual owned Stop. Client rank2 fixed across strict/fair, server and client effective selectors match. Strict TX actual reorder counts and measured UDP RTTp99:
| Direction/mode | strict reordered turns | fair→strict small UDP P99 | Delivered TCP fair→strict |
|---|---:|---:|---:|
| UP Normal Off |2208|11.462→11.314ms|200.10→213.01M|
| UP Normal Fixed6 |4374|25.722→23.964ms|115.80→116.32M|
| UP Normal Auto |4169|24.161→22.897ms|129.80→132.29M|
| UP Game2 Off |2464|167.97→124.91ms|91.76→92.34M|
| UP Game2 Fixed6 |3062|141→144ms|50.90→55.47M|
| UP Game4 Off |2836|149.4→150.5ms|108.97→109.70M|
| UP Game4 Fixed6 |3296|63.12→61.43ms|46.77→47.58M|
| DOWN Normal Off |762|95.22→22.88ms|221.58→237.32M|
| DOWN Game4 Fixed6 |1171|120→155ms|29.23→26.87M|

[Independent Android raw-artifact report with CPU and per-arm metrics](https://github.com/lly8666/wbd-next/blob/ec9e03c628a56502b0fc98746a615f48015caa85/docs/devlog/M0/H3287-ANDROID-QOS-ACTUAL-RESULT.md). Four actual business artifacts 17916806307, 17916333555, 17916612766, 17917150430. Android Normal UP all three pairs green; misleading original Game result red due added Normal-only authentication log assertion, despite actual protected TLS lanes, dual-side QoS APPLIED selectors, real rank2 L4 receipts and correct FEC parity. Original two boot failures before product ADB root closed, bounded retry only those two jobs. No rerun of real completed business arms. Android GUI flags-to-native CLI source audited; latest GUI tap/save was not separately exercised.

[Independent Windows actual report](https://github.com/lly8666/wbd-next/blob/9f16d1fc73046eaeacd43792e7d50e117252246f/docs/devlog/M0/H3287-WINDOWS-ACTUAL-QOS-RECHECK.md). Windows x64 production no-probe package [51958589726](https://github.com/lly8666/wbd-next/actions/runs/51958589726), same actual original CLI and peer [51959904582](https://github.com/lly8666/wbd-next/actions/runs/51959904582), 2/2 SUCCESS with 4 real 60s arms. Normal artifact17915834454, Game4 Fixed6 artifact17916891891. Both endpoint actual rank2/scheduler readback, hash/EOF, each second TCP progress, full native Stop; no WinXDP limited credit/late completion and no Linux-origin socket drops. 
| Mode | strict pre-seal reordered turns / positions | small UDP loss fair→strict | large UDP loss fair→strict | TCP fair→strict | Host CPU |
|---|---:|---:|---:|---:|---:|
| Normal Off |74121 / 856206|1.760→0.828%|1.744→0.936%|159.96→159.55M|85.6→85.8%|
| Game4 Fixed6 |23436 / 276086|6.884→5.423%|5.115→6.800%|72.50→63.20M|97.29→97.65%|

Normal Windows process CPU27.45→27.42 s, no noticeable throughput change. Some strict offer seconds below fixture's target; pressure-limited comparison not a proof of causal performance gain. Game4 runner CPU clearly saturated (~97%), mixed throughput/loss cost cannot be wholly attributed to QoS. Strict actual order and small-packet differentiation proven, no universal performance guarantee. Two prior Windows workflow attempts failed exclusively at pre-product historical fixture guard, corrected and reused same binaries. No repeat of valid arms.

## Evidence boundaries and CI status

Linux actual batch original 1/7 green, six red preserved; four summary checks erroneously treated flow-fair reorder as zero, two L4 readback count checks treated repeated same-generation same-rank scoped attachment as extra owner. Actual two leases/ring ownership, CQ, all data and Stops checked independently from raw ZIP digest/CRC; no product changes. The first jobless workflow invalid context was fixed before all real actual jobs. Android original CI likewise retained, as described above. Windows final 2/2 green and core 2/2 green. No default change, no product source or main change, no additional package requested. Mixed-mode cross-client Game rank bandwidth ratios, certain other platform×mode×direction combinations, physical NIC/phone and latest GUI persistence were not separately qualified. QoS under garbage links does not guarantee no latency, loss or starvation; current evidence shows mechanism functional.

```feature-impact
{"kind":"none","reason":"H3287 doc-only actual regression qualification, no product/default/feature behavior change."}
```
