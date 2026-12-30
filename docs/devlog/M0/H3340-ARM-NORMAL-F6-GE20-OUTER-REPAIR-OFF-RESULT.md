# H3340 actual ARM64 Normal Fixed6 sparse game UDP, outer retransmission disabled

2026-12-30 UTC. Three independent actual replicas, follow-up to H3339. No runtime/default changes.

```feature-impact
{"kind":"none","ids":[],"reason":"Archive H3340 actual stock ARM64 sparse UDP results with explicit outer retransmission OFF and same H3339 workload; no product runtime, wire, default or driver change."}
```

## Scope and isolation

[52670356028](https://github.com/lly8666/wbd-next/actions/runs/52670356028): 3/3 jobs SUCCESS, 3/3 strict actual qualifications. Stock selected source `8bc0eaff4e4435c23260bcac52d681e9e9c98231`, exact same existing no-probe ARM64 production [52477669988 artifact18126957599](https://github.com/lly8666/wbd-next/actions/runs/52477669988/artifacts/18126957599); fixture-only `dd0748cfe846b877e36252a9c7215df6006e1b24`. Existing Linux CLI `--outer-repair off` on BOTH client/server, no rebuild or runtime edit. FEC parity/receipt feedback still enabled. Real native stop confirms `repair_enabled=0`, `original_frozen_retransmitted=0`, accepted/uncertain repair wire bytes=0, both endpoints, all three replicas. Normal Fixed6 P2 FillFairGraded/H3319 row planner, flow-fair, AF_XDP both ends. Identical H3339 sample: one 128B payload client UDP request every20ms (50pps), server immediately echoes, 120s formal=6000 accepted per replica, 5s pre/post phases not included. True bidirectional GE20 netem on outer TCP443, 200ms each way nominal RTT400ms; no further TCP/UDP/ICMP formal competitors, no bandwidth/CPU cap. Independent draws/runners, not paired exact loss patterns.

## Actual business

| Replica | Measured GE UP/DOWN % | Requests | Server unique | Echo unique | Fwd loss % | Conditional reverse loss % | Roundtrip loss % | OWD P50/P95/P99 ms | RTT P50/P95/P99 ms | RTT max ms | Fwd/echo longest missing streak |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 | 20.519/20.845 | 6000 | 5461 | 5039 | 8.983 | 7.727 | 16.017 | 200.057/213.189/213.227 | 400.113/413.265/420.115 | 426.454 | 4/6 |
| 2 | 20.015/19.746 | 6000 | 5471 | 5106 | 8.817 | 6.671 | 14.900 | 200.168/213.341/213.407 | 400.330/413.557/420.318 | 426.781 | 6/7 |
| 3 | 19.594/20.388 | 6000 | 5479 | 5070 | 8.683 | 7.465 | 15.500 | 200.169/213.343/213.420 | 400.332/413.560/420.336 | 426.905 | 6/8 |

Aggregate inputs 18,000, server arrivals16,411, unique echoes15,215. Forward missing1,589=8.8278%, conditional reverse missing1,196/16,411=7.2878%, round-trip missing2,785=15.4722%. Forward/reverse successful original arrival <250ms in every sample; all successful RTT<427ms, **no second latency peak**. All successful RTT<450ms/500ms; therefore deadline miss at baseline+50/100/150ms equals actual missing for each direction. True interior first-arrival gap forward/echo rep1=113.149/139.996ms, rep2=153.186/166.895ms, rep3=140.054/193.179ms (excludes initial inherent path latency). Generator missed/blocked/socket drops=0; endpoint scoped loss-free aside from intended network simulator; owned packet-socket drops0.

## Repaired originals and CPU

| Replica | Client plan/generated/M4 | Server plan/generated/M4 | Native recovered UDP client/server (lifetime) | Formal CPU client/server core | Host sampled peak |
|---|---:|---:|---:|---:|---:|
| 1 | 13066/13066/13066 | 11906/11902/11902 | 775/724 | 0.00454/0.00370 | 3.00% |
| 2 | 13052/13050/13050 | 11922/11918/11918 | 759/764 | 0.01303/0.01185 | 8.57% |
| 3 | 13048/13046/13046 | 11924/11920/11920 | 781/721 | 0.01345/0.01227 | 9.09% |

Total configured repair plan74,918, generated=actual M4 submitted74,902=99.9786%. Missing16 expired flight rows, no pressure jobs, no M4 shortfall among generated. These whole-session native counters include setup and 5s pre/post; not delivery count. Client source/repair copied6533/13066,6526/13050,6524/13046; server5953/11902,5961/11918,5962/11920. Approximately two repairs per source, consistent with mostly k1 short groups; no exact per-size histogram in stock. Native recovered client UDP2315/server2209; native decoder rejection0 all six endpoints. Neither local CPU saturation nor missing planned FEC repairs explain the 8.83% forward loss.

## Prior H3339 comparison

Original [H3339](../M0/H3339-ARM-NORMAL-F6-GE20-SPARSE-UDP-RESULT.md), [52663685005](https://github.com/lly8666/wbd-next/actions/runs/52663685005). Same workload/count, independent different GE draws slightly lower original upstream18.25–19.56% vs new19.59–20.52%. No exact per-record pairing across runs.

| Metric | H3339 outer repair ON | H3340 outer repair OFF |
|---|---:|---:|
| Forward final missing | 523/18000 (2.906%) | 1589/18000 (8.828%) |
| Conditional reverse missing | 448/17477 (2.563%) | 1196/16411 (7.288%) |
| Echo final missing | 971/18000 (5.394%) | 2785/18000 (15.472%) |
| Fwd missing or >idle OWD+50/100/150ms | 1374/18000 (7.633%) | 1589/18000 (8.828%) |
| Echo missing or >idle RTT+50/100/150ms | 2527/18000 (14.039%) | 2785/18000 (15.472%) |
| Successful echo P95 | 860.34–860.63ms | 413.27–413.56ms |
| Successful echo P99 | 893.55–900.54ms | 420.12–420.34ms |
| Max successful echo RTT | 1374.96ms | 426.91ms |
| Actual outer frozen ciphertext repeat (lifetime) | 9644 | 0 |
| Actual generated and M4 submitted/planned repair | 77015/77051 (99.953%) | 74902/74918 (99.979%) |

With actual outer retransmission disabled, late OWD≥550ms peak disappears entirely in both directions. This is strong controlled-intervention evidence that the old late extra peak was due to outer frozen replay, not FEC closure or local congestion. H3339 delivered 851 forward and1556 RTT late successes in formal phase; actual game-deadline loss remains much higher than final loss. Exact per-PN attribution of each H3339 late arrival remains unavailable. OFF increases ultimate missing business; lower P99 is conditional on returned replies and cannot by itself establish better quality. Formal combined process CPU13.02→7.00s and endpoint cumulative outer I/O56.48→50.72MB, CPU seconds per endpoint I/O GiB247.51→148.20; independent host samples/traffic mix, not a strict same-runner CPU comparison.

## Explanation and conclusion

This is not an FEC-generation/submit or CPU bottleneck. At 50pps with two interleaved groups per size class and stock short deadlines, most original singleton groups have two configured repairs. With GE's per-packet Markov parameters p=7.10714%, r=25%, bad-state drop90%, good-state drop0.1%, exact stationary probability for three consecutive all-lost attempts is approximately9.084%, unlike independent .2^3=0.8%. The actual 8.83% forward missing is compatible with that model; actual exact spacing/other traffic means this is an illustrative explanation, not proof of precise per-packet sequence. FEC recovers many losses but the sparse short group protection is limited under correlated bursts.

A future separate experiment could keep original immediate while staggering/interleaving its repair rows across later independent packet opportunities within a small, explicit UDP deadline. Merely waiting in silence does not advance packet-driven GE state, so true interleaving matters. Do not force sparse game traffic to wait for full16 source or alter default outer replay from this one measurement. No such additional experiment or product edit in H3340. Main untouched; selected runtime H3331 remains unchanged.

Full raw actual receipts and compact H3339/H3340 comparison retained alongside report. Artifacts: replica1 [18207068033](https://github.com/lly8666/wbd-next/actions/runs/52670356028/artifacts/18207068033), replica2 [18207881120](https://github.com/lly8666/wbd-next/actions/runs/52670356028/artifacts/18207881120), replica3 [18207767340](https://github.com/lly8666/wbd-next/actions/runs/52670356028/artifacts/18207767340).
