# H3339 actual ARM64 Normal Fixed6 sparse game UDP under GE20

2026-12-30 UTC. Requested three independent same-scenario ARM Linux replicas; current product, no runtime/default modification.

```feature-impact
{"kind":"none","ids":[],"reason":"Archive H3339 three exact current ARM64 Normal Fixed6 GE20 sparse UDP actual results and offline evidence; no runtime, wire, default or driver change."}
```

## Scope

[52663685005](https://github.com/lly8666/wbd-next/actions/runs/52663685005) 3/3 jobs SUCCESS, all strict actual qualified. Original selected stock ARM64 source `8bc0eaff4e4435c23260bcac52d681e9e9c98231`, existing exact release/no-probe [52477669988 artifact18126957599](https://github.com/lly8666/wbd-next/actions/runs/52477669988/artifacts/18126957599), fixture-only `dd36530c7d1f7c465e20dd0fa80f1cb403c5f0f6`; no rebuild or product changes. Three independent ubuntu-24.04-arm runners, true L4 AF_XDP both sides, normal Fixed6 P2 FillFairGraded/H3319 row planner, default flow-fair. One 128B payload UDP request every20ms (50pps), server immediate echo; each120 formal seconds/6000 actually accepted. No formal TCP bulk/ICMP/other UDP. Setup ping and 5s pre+5s post game phase outside formal; native Stop/FEC counters include whole lifetime. GE20 correlated Gilbert-Elliott on actual outer TCP443 both directions, 200ms delay each way, independent native random draws, no physical bandwidth or CPU cap. Shared monotonic time namespace with zero offsets; OWD, RTT and conditional reverse matched original sequence at both endpoints. Generator missed0, blocked0, socket drops0, endpoint scoped loss free besides intended GE.

## 120s formal game results

| Replica | Actual GE UP/DOWN % | Actual sent | Server received | Echo received | Fwd loss % | Conditional reverse loss % | Roundtrip loss % | OWD P50/P95/P99 ms | RTT P50/P95/P99 ms | RTT max ms | Fwd/echo longest missing streak |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 | 18.25/20.06 | 6000 | 5840 | 5701 | 2.67 | 2.38 | 4.98 | 200.17/213.46/680.20 | 400.34/860.34/900.30 | 1373.50 | 5/5 |
| 2 | 19.56/19.25 | 6000 | 5845 | 5693 | 2.58 | 2.60 | 5.12 | 200.20/644.23/664.32 | 400.39/860.38/893.55 | 1340.36 | 3/4 |
| 3 | 19.54/21.06 | 6000 | 5792 | 5635 | 3.47 | 2.71 | 6.08 | 200.37/214.09/680.35 | 400.67/860.63/900.54 | 1374.95 | 4/5 |

**Aggregate 18,000 real requests**, 17,477 valid first arrivals, 17,029 unique echoes: forward missing523=2.906%, conditional reverse missing448/17,477=2.563%, roundtrip missing971=5.394%. Forward lost or arrived >idle ~200ms OWD baseline+50/100/150ms =1374/18000=7.633%; echo lost or RTT >idle ~400ms baseline+50/100/150ms =2527/18000=14.039%, same count for all three thresholds because real latency distribution has a gap. Among successful echoes 1556 are very late. Timely gameplay failure is much greater than final loss; never credit late repair as prompt recovery. Baseline is median of same GE link idle game phase. Exact offline matched-sequence maximum internal first arrival gap (exclude initial inherent path latency) replica1/2/3 375.93/184.07/464.09ms, echo389.15/184.03/426.70ms. Five unanswered consecutive 20ms send positions is100ms, not necessarily identical receive gap due to late arrivals.

## Actual FEC and CPU

| Replica | Client repair plan/generated/M4 | Server repair plan/generated/M4 | Actual native UDP recovered client/server | CPU client/server cores | Host sampled core peak |
|---|---:|---:|---:|---:|---:|
| 1 | 13048/13048/13048 | 12668/12658/12658 | 1010/879 | 0.014/0.013 | 5.00% |
| 2 | 13050/13050/13050 | 12691/12687/12687 | 941/891 | 0.016/0.015 | 4.08% |
| 3 | 13050/13042/13042 | 12544/12530/12530 | 999/896 | 0.028/0.023 | 8.74% |

Whole-session configured repair 77,051, generated=actual M4 77,015=99.953%, missing36 expired flight rows, no local pressure or native send deficit among generated. Not peer reception. RX reconstructed UDP server2666/client2950 whole-session, TUN failed0. Native FEC source/repair copied per replica client6524/13048,6525/13050,6525/13042; server6350/12658,6361/12687,6294/12530. Ratio agrees with expected mostly sparse short k1 groups but actual Normal class k histogram unavailable in stock, not a measured group-full percentage. RX decoder rejection includes duplicate/late, not unique missing business. Formal CPU both endpoints <.03 core, host no saturation, owned AF_PACKET/netdev drops0. Any host-global softnet squeeze separate. Actual outer TX each direction ~205–209pps, both TX+RX each endpoint ~370–377pps; raw stores exact byte/packet rates and CPU.

## Long-tail evidence

Full artifact sequence timestamps offline show two separated delay peaks. Successful fwd OWD <250ms / ≥550ms: replica1 5577/263, replica2 5539/306, replica3 5510/282. Conditional actual response OWD <250/≥550ms: 5456/245,5453/240,5371/264. **Zero** 250–550ms observations in all six directions. Fwd P99 664–680ms and reverse P99≈680ms; exact successful RTT>450 and >500ms 493/534/529, plus echo lost299/307/365. Late peak cannot be explained by Normal per-class closing4–24ms and quiet terminal repair opportunity+9ms in isolation.

Original native V4_PUBLIC_M2_OUTER actual immutable outer replay client/server: rep1 1529/1662, rep2 1669/1505, rep3 1586/1693 (9644 lifetime), outer repair enabled, authenticated_mature_gap, data_PTO=false, candidate attempt1, shadow sampling1/2, repair queue age≤3.431ms, timing_samples0/SRTT fallback600ms. This is actual outer replay, separate from FEC original repair and inner TCP. Strongly consistent with outer retransmission arriving roughly an RTT later and rescuing some originally lost packets. No per-sequence or PN attribution to particular original/repair row; precise causal attribution remains unverified. Correlated GE burst loss means source and original repairs may all be erased together; independent .2^3 not a valid measured prediction. CPU and near-100% repair submission do not account for the severe gameplay delay. No further test or runtime change; actual current sparse Normal F6 result documented. Future discriminator, if separately requested: same offered game workload with outer replay isolated, or temporally spaced short-group original repairs without delaying source, preserve configured repair count. Not performed.

Full raw three business receipts and offline matched-sequence summary/native stop/artifact digests retained in adjacent evidence. Main unchanged; selected runtime H3331.
