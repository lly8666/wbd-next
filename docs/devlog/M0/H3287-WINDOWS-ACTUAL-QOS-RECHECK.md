# H3287 Windows original QoS recheck: actual clean no-probe product

## Scope and immutable inputs
- Exact final H3286 product SOURCE `3f55da5a1a6f9b73e65ae6e6cf38f9aefeec72f1`. No product code or default changes.
- Exact Win no-probe portable package [51958589726](https://github.com/lly8666/wbd-next/actions/runs/51958589726), artifact `17916112323`, `WBD-Windows-x64-H3286.zip`, 13,556,835 B, SHA256 `631d4193eee2ed951f09f950b39ae0f465b64e1dd02d64248de850c848946ae4`. 95/95 actual GetProcAddress, 468 GUI checks, no test probe exports. Exact same-source no-probe Linux x64 peer [51956423565](https://github.com/lly8666/wbd-next/actions/runs/51956423565), `h3286-hybrid-linux-x64-peer`; native manifest/hashes checked.
- Fixture commit `81e313690a6260cfbaab7f0ce52a394cbb6c32d0`, final [51959904582](https://github.com/lly8666/wbd-next/actions/runs/51959904582), **2/2 successful jobs, 4 actual legs**. Curated original artifacts Normal `17915834454`, Game4 Fixed6 `17916891891`. Same runner within each mode, fixed authenticated high client priority, flow-fair then small-strict selected through original CLI argv, 60s actual each, clean IPv6 physical underlay inside hosted WSL2, no external bandwidth limit. Real 128B and 1152B UDP nonce/sequence accounting and exact TCP SHA/EOF; socket drops measured independently. No per-flow synchronous TCP probe. Real native Windows ready scheduler before seal and Linux owner protected QoS readback (`priority=2 small=false/true carrier=normal/game4 backend=l4`). GUI packaging self-test is not itself a live QoS selection pass; live selection in these legs was original CLI.
- Preliminary run [51959316916](https://github.com/lly8666/wbd-next/actions/runs/51959316916) both stopped at fixture guard missing exact WBD_OUTER_PRODUCT_SOURCE; [51959585704](https://github.com/lly8666/wbd-next/actions/runs/51959585704) both stopped at historical source-locked fixture branch guard before native business. Both retained; neither a product QoS failure. Only fixture guards corrected; same binaries reused.

## Actual measured window and exact delivery

| Mode / policy | Actual small UDP accepted / missing (loss) | Actual large UDP accepted / missing (loss) | TCP receive Mbps | TCP bytes accepted=delivered | TCP max receive silence | Preseal reordered turns / moved positions |
|---|---:|---:|---:|---:|---:|---:|
| Normal Off flow-fair | 2,617,728 / 46,072 (1.760%) | 708,176 / 12,348 (1.744%) | 159.957 | 1,199,702,016 | 0.228s | 0 / 0 |
| Normal Off small-strict | 2,523,456 / 20,898 (0.828%) | 675,600 / 6,322 (0.936%) | 159.547 | 1,199,702,016 | 0.178s | 74,121 / 856,206 |
| Game4 Fixed6 flow-fair | 470,656 / 32,398 (6.884%) | 117,840 / 6,027 (5.115%) | 72.495 | 553,451,520 | 0.084s | 0 / 0 |
| Game4 Fixed6 small-strict | 460,896 / 24,995 (5.423%) | 112,984 / 7,683 (6.800%) | 63.199 | 484,114,432 | 0.162s | 23,436 / 276,086 |

All four TCP hashes/EOF exact, native paired Stop and Windows WAL restored, zero TCP/UDP formal-window zero-delivery seconds, zero Linux origin UDP socket drops; Win XDP actual published==completed, credit limited=0/completion waits=0; Linux L4 published==completed/pending=0. `flow-fair` 0/0 here is **the specific Windows small-strict preseal reorder counter**: source `NativeReadyScheduler::order` increments it only when the size-priority scheduler actually changes a ready turn. It does not assert the normal fair scheduler never reorders. Likewise positions moved are not unique packets delivered or a throughput guarantee.

Normal workload target 44kpps 128B + 12kpps 1152B + TCP160Mbps; actual accepted PPS 43,629→42,058 small and 11,803→11,260 large. UDP accepted totals matched within 7%, but strict had at least one middle-second lower than 70% target for both UDP generators, so `MEASURED_PRESSURE_LIMITED`. Actual small UDP loss fell 1.760→0.828%, large 1.744→0.936%; TCP formal throughput virtually unchanged (−0.26%). Small/large maximum receive silence 25.06/20.74→71.31/77.46ms, so no latency improvement claim.

Game4 Fixed6 workload targets 8kpps 128B + 2kpps 1152B + TCP80Mbps; actual accepted 7,844→7,682 small and 1,964→1,883 large, matched within 7% and sustained both targets ≥70% in middle 50s; actual FEC product and four lanes verified. `MEASURED_HELD_COMPETITION` in the offered workload, not a claim of persistent XDP descriptor credit exhaustion. Small UDP loss fell 6.884→5.423%, large grew 5.115→6.800%, formal TCP declined 72.495→63.199Mbps (−12.82%). Small/large maximum silence 59.33/93.53→60.64/63.39ms. All large flows continued; no guarantee of no starvation under other offered loads.

## CPU and interpretation

| Mode / policy | Win product CPU s / core-equivalent / s per delivered GiB | Linux product CPU s / equivalent / s per GiB | Win whole-host busy % / sample intervals ≥95% | WSL whole-guest busy % |
|---|---:|---:|---:|---:|
| Normal fair | 27.45 / .457 / 12.65 | 66.78 / 1.111 / 30.77 | 85.65 / 0 of 12 | 63.51 |
| Normal strict | 27.42 / .456 / 12.88 | 66.33 / 1.103 / 31.15 | 85.81 / 2 of 12 | 60.75 |
| Game4 fair | 44.58 / .741 / 65.70 | 116.35 / 1.935 / 171.47 | 97.29 / 11 of 12 | 82.44 |
| Game4 strict | 40.13 / .671 / 66.18 | 116.35 / 1.947 / 191.89 | 97.65 / 10 of 11 | 81.57 |

Read-only real process/host counters sampled every about 5s, 12–13 samples per arm, no sampling errors. Game4 host is heavily CPU saturated; cannot attribute the throughput trade-off solely to the algorithm or call it a universal QoS benefit. Normal strict also encountered brief host overload; not a clean causal throughput promotion. Nevertheless actual preseal scheduling changes in both modes, protected high-rank selection and both endpoints' native readback, real mixed traffic and exact owned closure establish that the original Windows QoS entry still functions. Rank is not tested by changing the sender's uplink throughput; server downlink rank competition is a separate test. Default remains flow-fair, rank normal, and no fixed bandwidth or lossless guarantee. No physical NIC, Android UI, or other mode qualification claimed by this Windows evidence. No new job after the final two actual pairs.

```feature-impact
{"kind":"updated","ids":["linux-client-qos"],"reason":"H3287 exact H3286 Windows live QoS recheck, two platform-scope A/B pairs; no product or default change"}
```
