# H3284 Android API34+ strong purge — real partial return, not selected

## Scope and source

2026-12-26 UTC. Android-only trial on frozen complete H3284 candidate 5df8f4743b7e2fdcb7dcea145cb7db7d019d3632; product source **9bf70aecbdc0c1e9cde0e8f28d1bf498107f7e30**, fixture **2b020001ecc16b001b0c7d0c88caca532149ebb1**. [Action 51936166581](https://github.com/lly8666/wbd-next/actions/runs/51936166581), Android x64 native artifact 17907930713; evidence artifact **17907394391**. Official NDK27.2 header confirmed M_PURGE=-101 and M_PURGE_ALL=-104; target/API26 native build and manifest passed. No Linux, Windows, Android arm64 rebuild or extra test.

One same-AOSP16 AVD/runner Normal Fixed6 paired comparison, old H3282 Android 5715585dd3c9738f6aac12fa77f8e6893c3c3043 (inputs equal central 01e34264), then new Android; both run against the same frozen old Linux x64 server. All allocator selectors unset, native PID/lease unchanged within each arm; 3 x 20s genuine ordinary foreground Android App two-TCP down + UDP/Ping, connected cooldown 60/60/120s. Original application integrity and Stop remained mandatory. This is native CLI memory with a separate ordinary app workload, not product GUI or physical handset.

Android-only experimental policy: API34+ default strong Bionic mallopt M_PURGE_ALL (API28–33 explicit opt-in conventional M_PURGE only, default no maintenance; 26–27 unsupported no-op). Android-only sampled sustained pressure >=3s marker, process-wide all-fresh quiet >=25s, 24MiB anonymous absolute floor, exactly one attempt per actual pressure epoch, no 16MiB delta threshold. Linux arithmetic/behavior unchanged. No forced GC, allocator tuning, or protocol/window/FEC grade changes.

## Live memory and actual reclaim

MiB, client RSS/PSS/Private Dirty/Anonymous. Connected baseline and cool values are last-five-second sample median; peak columns are independent observed maxima. 124 samples per arm, zero sampling errors.

| arm | baseline | peak1 | cold1 | peak2 | cold2 | peak3 | cold3 (120s) |
|---|---|---|---|---|---|---|---|
| Old |58.77/32.37/28.43/16.41|79.06/52.61/39.51/36.59|79.06/52.62/36.59/36.59|79.37/52.92/36.89/36.89|79.37/52.92/36.89/36.89|79.82/52.92/37.35/37.35|77.25/50.80/33.37/34.77|
| New |59.09/32.76/28.73/16.73|79.06/51.98/42.82/36.63|70.47/44.08/28.04/28.04|79.53/52.48/36.82/37.11|70.96/44.57/28.25/28.54|79.35/52.30/36.64/36.92|71.41/45.02/27.30/28.98|

Third 60s and 120s endpoints identical to rounding for both. Final paired improvement **PSS 5924 KiB (5.79MiB), Anon 5928 KiB (5.79MiB)**, below precommitted >=8192 KiB both. Scudo primary+secondary PSS old baseline6.50 -> cold1/2/3 26.62/26.62/24.45 MiB; new baseline6.47 ->17.72/17.91/18.30 MiB. This is genuine partial allocator residency relief, not all prior inflation recovered.

Actual candidate cold-event raw receipts, all connected_idle active_owners=1 busy_owners=0 result=1:

| Round | Anonymous before->after KiB | Returned KiB | Call elapsed us |
|---|---|---|---|
| 1 |36264->28700|7564|460|
| 2 |37188->29208|7980|499|
| 3 |36252->29660|6592|404|

Baseline no reclaim calls. No last-retire event before either CLI exited. Both native processes, server processes and TUNs cleaned with exit code 0. Strong trial demonstrates once-per-new-pressure rearming; no recurring idle-epoch polling purge.

## Real workload

6/6 exact TCP bytes/hash/EOF; original server peer and App routing guarded. Old formal TCP Mbps166.33/167.01/171.73 (mean168.36), new166.08/162.15/157.06 (mean161.76, -3.9%). Old client ticks/GiB3119/3009/2934 (mean3021), new3189/3359/3353 (mean3300,+9.2%). Guest CPU1 median100% on every arm/round, >=95% in18-20 of26 intervals. This is saturated AVD evidence, not a general throughput or latency conclusion. UDP uplink zero missing all rounds; down total99->85/3000 missing, ping58->60/60. Same frozen Linux server RSS/PSS baseline22.54/20.28 old and22.58/20.33 new; final cold61.76/59.51 vs62.44/60.19 MiB, not an independent server reclaim test.

## Decision

**Not selected for default Android allocator reclaim.** Run failed solely the precommitted third 120s PSS/Anon >=8MiB selection gate; build, real TCP/UDP/ICMP qualification, physical return, selector and Stop succeeded. The stronger official primitive really releases several MiB per pressured epoch without blocking business at the recorded idle times, but durable residual gain is below target and AVD throughput is not a clean improvement. Android allocator policy stays explicit-only in central H3284, no arm64 compile or more blind allocator variants. FEC idle reclaim remains a separate accepted product change.
