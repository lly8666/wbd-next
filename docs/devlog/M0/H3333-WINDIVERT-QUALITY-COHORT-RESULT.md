# H3333 Game4 quality-first cohort work result

Selected baseline: H3331 runtime `8bc0eaff4e4435c23260bcac52d681e9e9c98231`, central `e80e9ff97b06a13b9efbee469ba76a84101f8fae`. **Not selected.** User explicitly clarified that Game's purpose is weak-network quality, not inner TCP extreme speed.

2026-12-29 UTC. 
```feature-impact
{"kind":"none","ids":[],"reason":"Archive H3333 cohort and same-offered H3332/H3333 comparison; selected H3331 unchanged, no runtime, default, wire or driver change."}
```

## Acceptance and source

Prioritize high offered-load MTU groups of 16, configured repair r(k) for each actual group (low-rate small groups must close promptly), all intended eligible lane copies actually submitted, small-flow loss and P99, and outer traffic CPU/GiB/PPS with CPU resource utilization. Business throughput is an observation, not a reason to excuse protection or latency deficits. Real M4 positive is submission, not peer receipt or proof of on-time delivery. Independently recompute plan from hist k (Fixed6 ceil(20k/16)); report pressure/unknown, skipped, expired, Stop future and lane receipt separately; do not use already-generated denominator for complete physical fulfillment.

H3332 only forecast near 5ms physical demand, empirically ~2 copies; production Game4 uses 0/4/50/140ms stagger and individual 5ms after-due lifetime. H3333 reserves the whole actual interleaved cohort (32 MTU sources for two groups) and configured repairs at actual first admission, accounts all active copy ranks over their true release horizon; bounded earliest-due selection of at most four FIFO heads, no same-lane reorder. No new payload queue/thread, fixed bitrate or wire/FEC deadline change. New bulk cannot evict prior obligations; open groups can fill, control/sparse existing opportunity remains. Weighted measured natural batch costs and actual terminal missing feedback, not lifetime Mbps tuning. Move optional extra RX after repair.

Detached `b6ef9b59be7a7d2740541a2e31794b9133caed51` build-only run [52501213654](https://github.com/lly8666/wbd-next/actions/runs/52501213654), then independent review found pre-math clock stale during post-math physical stage. Corrected experimental B-only stage monotonic, original expiry unchanged, MTU skips included in quality feedback; exact `d005c71d77297215c446962ce04e16942b2d7245` build [52501743784](https://github.com/lly8666/wbd-next/actions/runs/52501743784) PASS 3 cohort+6 former+2 shared ledger tests, ABI99/99. A cold selected old H3317; B cold H3333 only. Both share observation and actual physical ledger. Normal/Off/WinXDP/default remain unchanged.

## Maximum offered load, same runner

[52502835623](https://github.com/lly8666/wbd-next/actions/runs/52502835623), [artifact 18138320163](https://github.com/lly8666/wbd-next/actions/runs/52502835623/artifacts/18138320163), 35s formal, two long TCP, UDP/voice and gateway Ping. Order healthy A/B then hard absolute CPU cap B/A. All four actual SHA/EOF and owned Stop PASS. Workflow red solely because post-observer incorrectly asserted single-cohort peak reservation >= lifetime cumulative reservation. Offline correct inequality recovered actual receipts, not a rerun, and original error retained. Scope true path zero actual drops; global guest softnet squeeze separately observed. Hard quota may suspend whole process >100ms; this cannot be excused as healthy result, and 5ms cannot be guaranteed during OS suspension.

| Metric | Healthy A → H3333 | CPU cap A → H3333 |
|---|---:|---:|
| Win CPU cores | 1.031 → 0.708 | 0.5875 → 0.5679 |
| TCP formal Mbps | 26.329 → 19.577 | 8.390 → 15.944 |
| Win CPU seconds/actual outer GiB | 29.04 → 28.04 | 47.62 → 29.16 |
| MTU full % | 43.79 → 90.62 | 1.07 → 85.74 |
| Configured mathematical generation % | 96.335 → 94.894 | 98.239 → 93.438 |
| Configured first actual M4 % | 96.335 → 94.821 | 98.239 → 93.317 |
| Entire configured 4-lane physical M4 % | 96.213 → 94.617 | 86.951 → 86.497 |
| Voice100 RTT P99 (ms) | 93.184 → 4204.307 | 225.445 → 1208.686 |
| Voice100 >50ms misses | 92 → 3475 | 1025 → 3358 |
| Ping | 35/35 → only 1 reply before cutoff (54ms, NOT representative P99) | 34/35 → 21 replies before cutoff; successful P99 176→437ms |

Healthy configured repair plan 172010→123064; lane physical positive/complete configured plan A 96.335/96.253/96.078/96.185%, B 94.890/94.594/94.457/94.526%. B voice100 forward 106/3499 lost, echo missing157; voice50 P99 4203.790ms / forward54 missing; small/large UDP missing118/133. Direct 175/175 B P99 4.971ms; host every core peak A95.5–97.8% versus B69.9–75.3%; whole runner ~85.47→62.76%, peer actual cores1.445→.674. Formal outer path 1.3335→.9484GB, 1,286,338→856,532 packets. Win tunnel_peak32→47, pressure scans/deferrals28→442, local_peak22→19, Middle ingress_full zero both, source/arena/owner/submit refusal zero. Old relay limited/zero2000/0→0/0 (B not old relay policy). B peer Middle refused [0,0,48], UDP evictions17. Independent RX FEC systemic candidates/decoder/late/recovered and physical M4 are separate; no per-lane peer wire receipt proof.

Healthy B stage clock refresh max0.3814ms, cap B114.5238ms (>5ms once). Therefore massive healthy small-flow delay is intrinsic to the candidate with CPU headroom and direct witness healthy, not workload saturation. No GE20 or other platform rollout.

## Equal application-offered load discriminator

User shared useful independent critique: H3332 extreme throughput experiment had host saturation, so compare offered application bytes before attributing P99 deterioration to scheduling. [52504135178](https://github.com/lly8666/wbd-next/actions/runs/52504135178). Same exact d005 binary, A old / B H3332 policy / C H3333 policy, no outer shaping, no CPU cap; two TCP flows each target 5/10M, same runner each rate, order A/B/C at10 and C/B/A at20. Existing app cumulative pacing; catch-up bursts are possible. Compare actual accepted rate 95–105% target and pair min/max≥95%, with formal delivered bytes and tail separately. Six real business arms SHA/EOF/owned Stop PASS. C post-observer red same peak/cumulative assertion; offline recovery no rerun. Artifacts [10M 18138227238](https://github.com/lly8666/wbd-next/actions/runs/52504135178/artifacts/18138227238), [20M 18136623646](https://github.com/lly8666/wbd-next/actions/runs/52504135178/artifacts/18136623646).

| Config / metric | A old | B H3332 | C H3333 |
|---|---:|---:|---:|
| 10M actual offered Mbps | 9.377 **not qualified** | 10.006 | 10.006 |
| 10M formal TCP Mbps | 5.040 | 10.006 | 10.006 |
| 10M Win cores | .6342 | .5451 | .5815 |
| 10M actual outer CPU/GiB | 62.00 | 37.57 | 39.33 |
| 10M math % | 99.835 | 96.946 | 99.064 |
| 10M all configured physical % | 99.788 | 96.562 | 98.866 |
| 10M MTU full % | .109 | 35.55 | 39.65 |
| 10M voice100 P99 ms | 11.431 | 86.857 | 36.931 |
| 10M voice100 >50ms misses | 3 | 77 | 11 |
| 10M Ping | 35/35, 5ms | 35/35, 66ms | 34/35, 39ms |
| 20M actual offered Mbps | 19.743 | 20.013 | 18.021 **not qualified** |
| 20M formal TCP Mbps | 16.650 | 20.001 | 14.442 |
| 20M Win cores | 1.013 | .956 | .705 |
| 20M actual outer CPU/GiB | 42.46 | 36.40 | see raw |
| 20M math % | 96.685 | 96.493 | 88.237 |
| 20M all configured physical % | 96.485 | 96.087 | 87.676 |
| 20M MTU full % | 1.72 | 42.24 | 82.95 |
| 20M voice100 P99 ms | 32.980 | 48.352 | 1220.285 |
| 20M voice100 >50ms misses | 15 | 36 | 3414 |
| 20M Ping | 35/35, 40ms | 35/35, 35ms | only 13 replies before cutoff |

10M A accepted below strict target, then ~18.97MB delivered after business window. B/C identical accepted and prompt delivery; C improves repair quality and voice tail over B, cost +4.7%, no forward/echo voice loss, UDP0; B generator missed35, actual emitted voice3465 all received and echoed. 10M cannot compare A/C as equal offer. Low offered groups are not artificially padded or stalled for 16. 20M A/B valid same offered, A ~13.53MB late tail versus B only 51KB. B CPU/GiB−14.3%, voice modest +15.37ms and 8/3500 echo missing, zero forward/UDP missing, full rises, but does not meet repair target. C accepts less than required and has >1s voice P99 even at lower host CPU (~70–72%); this is structural quality failure. Useful discrimination of H3332 and low-load H3333, not permission to default either.

## Design diagnosis and next step

Static review found definite HOL coupling. Runtime L874–878 globally freezes Local→Middle stream relay on cohort wait, L1103–1110 blocks already-generated bulk head, and Win `NormalTcp::can_accept` L521–523 requires generated FIFO below BATCH plus local room. Same predicate gates Wintun, Middle RX consumption, service/timers L701–717,774. Existing buffered Middle data can still generate while relay is closed: flow.rs relay credit only gates stream copy, not true first DATA generation. The gate and FIFO are not the same budget: q.next may open while real math/room still blocks source. This is a concrete architecture defect, not proof of every packet's exact wait location. Under 20M and full load lower CPU with very large queue tail corroborates; at low offered 10M the gate does not reproduce the same severe symptoms.

The next minimal research direction is a single local per-natural-owner-turn actual Middle first-DATA grant, no complex cross-end rate controller or per-flow GCRA/DRR. Allow already-generated FIFO to drain with real physical capacity, count actual new payload/MTU seat at generation, not after queue arrival. Preserve ACK/retx/FIN, sparse UDP/ICMP and limited short-flow opportunity; no global Local→Middle pause or second bulk-head gate. Use existing owner service wake and genuine deadline, not fixed retry loops. No codec/wire or default change until actual strict quality test. Current H3333 not selected, no GE20/other platform rollout.
