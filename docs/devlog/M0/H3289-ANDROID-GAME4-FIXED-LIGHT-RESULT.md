# H3289 Android Game4 Fixed6 lighter-load independent follow-up

Exact same product `5c442db82eec378586dc5984f1a8d97c2531e489`; same immutable native build 51974544085 no test-probe. New fixture `5cec709e2384e490de19aa9eb2f055cd6770da17`, [run51977260150](https://github.com/lly8666/wbd-next/actions/runs/51977260150), job160705377799 success, raw artifact17923289625. User-authorized distinct lighter actual workload on one reused API36 AVD: **one unlimited TCP flow, 2000pps same-size 192B bulk UDP, 100pps 192B voice UDP, 60s formal**, no product bandwidth limit, both D0 and D1 on both sides with genuine small-strict rank2, UP D0→D1, DOWN D1→D0. Four actual legs exact TCP SHA/EOF, full 60 positive receiver bins, actual Fixed6 and 4 protected original lanes, current ordinary UID source/TUN/RAW/L4 ownership and original Stop verified. Original two-TCP/4kpps D1 overload failed and later preproduct network issues are preserved in the [original report](https://github.com/lly8666/wbd-next/blob/2100fb370accd7efbc3aefb67b0ae55c42f58d57/docs/devlog/M0/H3289-ANDROID-SPARSE-QOS-ORIGINAL-RESULT.md).

## Actual pairs (D0→D1)
All legs offered exactly 6000 voice and 120000 bulk datagrams. Sender late over10ms count 0 for both voice and bulk in all legs. Paired offer/steady and TCP formal checks pass.
| Direction | TCP actual receiver Mbps | Voice primary received / 6000 | Voice primary loss % | Voice echo return | Voice echo p99 ms | Bulk loss % | Gateway Ping success /60; p99 |
|---|---:|---:|---:|---:|---:|---:|---|
| UP | 49.646→47.837 | 5983→6000 | 0.283→0 | 5975→5995 | 144.70→146.13 | 0.369→0.503 | 60→60; 154→75.2ms |
| DOWN | 34.430→33.301 | 6000→5997 | 0→0.050 | 6000→5997 | 19.77→60.94 | 0.0017→0.0358 | 60→60; 59.4→57ms |

Client UP D1 actual source protected admitted/served5978/5978, maximum protected occupancy2/8, reclaimed15, refused0, invariant_errors0 and consistent=true. Source queue128/128 both arms, total Elastic refused/evicted196/262→292/300 (all UDP, not voice-specific); UP voice primary loss 17→0, but bulk 443→604 losses, TCP ~-3.64%, echo p99 +1.4ms. Server DOWN D1 protected5974/5974, peak1/8, no protected refusals/invariant errors, consistent=true; source queue peak43→46 of128 and Elastic refusal/eviction0 in both arms. DOWN voice low loss (3 extra), TCP ~-3.28%, significant echo p99 19.77→60.94ms; candidate cannot be called a general latency improvement. Both baselines already <=0.5% primary voice loss, so classifications HEALTHY_BASELINE_NO_LOSS_IMPROVEMENT_CLAIM. Actual D source function exercised both ways; no proof of severe pressure performance improvement in this lighter workload.

## CPU and receive path boundaries
Process CPU cores client/server actual raw tick deltas / observed elapsed (Android conventional USER_HZ100; raw values retained). Guest two-core busy, system+IRQ+softIRQ: captured interval.
| Direction | C/S CPU cores D0→D1 | Guest busy0/1 % D0→D1 | Guest systemIRQ0/1 % D0→D1 |
|---|---|---|---|
| UP | 0.784/0.512→0.763/0.505 | 89.3/92.3→85.4/92.5 | 65.3/88.0→62.7/88.7 |
| DOWN | 0.520/0.493→0.510/0.467 | 59.9/93.1→59.6/92.5 | 38.2/90.3→38.2/89.7 |

All four Android RAW lane recovery attempts/reopened=0. Both origin and guest UDP SNMP RcvbufErrors/SndbufErrors/InErrors delta0, and measured server physical wan0 / guest wlan0 RX/TX dropped/error delta0 in every leg. These specific counters exclude socket overflow/link counter loss only, not all emulator/RAW/FEC path loss. Actual primary receiver FEC counters:
- UP Linux server invalid0→0, conflict12616→15346, capacity0→0; Android sending-side parity copied543767→528636.
- DOWN Android client invalid8574→8260, conflict103759→99608, capacity0→0; Linux sending-side parity copied454599→446035.
Large conflict aggregates coexist with near-perfect exact business delivery, supporting caution against equating late multilanes/repair duplicates with an independent math error or lost voice. Aggregate FEC counters do not identify particular voice packets.

## Actual per-leg Network refresh
All four actual app UID10150 instrumentation phase=network receipts PASS, same genuine active WIFI wlan0 IPv4 10.248.79.3, capInternet true, validated false, actual handle437197393933 (unchanged within new AVD). No fabricated handle, no alternate route/network, no product relaxation. Original failure's handle432902426637 belonged to previous AVD; refreshed reads avoid reuse of a stale handle and prove current bind eligibility before each leg, not that earlier invalidation's cause was definitively fixture alone. Real native per-leg startup succeeded, generation5 four protected lanes, Stop succeeded.

## Engineering decision boundary
All seven modes have real both-direction Android native small-strict D selection/owner/Stop and complete business evidence when combining 24 original valid legs plus 4 lighter Game4 Fixed6 legs. Original heavy Game4 Fixed6 UP D1 is still a failure with 2 TCP reset under near-total guest CPU/IRQ saturation and actual voice roundtrip loss, and its other three arms never reached product due stale/unavailable selected Network. Do not merge these workloads, claim all-mode heavy pressure or user device parity, or interpret dormant source/healthy-baseline variations as D improvement. Strongest heavy Android source benefit remains Game2 Fixed6 UP and Game4 Off UP; ordinary low-load Game4 Fixed6 function coverage is established, but DOWN p99 regression and original overload warrant caution. D should remain tied to actual authenticated small-strict selection, not globally change flow-fair; evidence permits correctness/activation coverage but no unconditional all-mode QoS/throughput victory. No further experiment launched.
