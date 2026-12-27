# H3305 Linux RAW credit actual result

Date: 2026-12-27 UTC. This report is limited to the original six-arm run; no new Actions or retest.

## Conclusion

**The healthy RAW path passed, but the RAW pressure controller was never active.** Both candidate arms had zero real partial sends, zero EAGAIN, no reduced grants, no blocked turns, no readiness checks, no ramp and no H3285 recovery. All actual app traffic/hashes/EOF and native Stop succeeded. A1 is not a causal demonstration of the credit/ramp, and does not justify promoting the selector/default. The independent L4 arm is AF_XDP **COPY** (actual_zerocopy=0), not zero-copy or a second RAW treatment.

## Provenance and setup

- Product and receipt source: `a33c80f0b4b58161bdd3e553d240437fe1a91d72`. Harness: `283ab1b43a31d9cebb8b2f8f3725c3642afcfc1f`.
- Native release build: [52126342577](https://github.com/lly8666/wbd-next/actions/runs/52126342577). Actual directional jobs: [52127161419](https://github.com/lly8666/wbd-next/actions/runs/52127161419), both completed SUCCESS. Evidence: [UP artifact 17982454503](https://github.com/lly8666/wbd-next/actions/runs/52127161419/artifacts/17982454503), [DOWN artifact 17983915502](https://github.com/lly8666/wbd-next/actions/runs/52127161419/artifacts/17983915502). Results and source-and-order/manifest matched across the two artifacts.
- Native ARM64 release manifest (real ISA-L, no test probe features): client SHA256 `f0df278776ea67ae49effd92f7efa6edd5dd68bf4179a519096efeb108121cbb`; server `2110095e9b792ccf4c0e3e4b93a12e745694e7befd074b8fa1b2d7548a1efd58`; engine SO `8d9e22bab6b504bf4dede6f473c7eddda3e74ba3a01fc6907e07b6fba7d8ccdf`. Both artifacts' SHA256SUMS equal the manifest.
- Normal Fixed6 (actual profile 6, depth 2, original TLS + Rust M4, flow-fair), GE20/400 ms, unlimited bandwidth. 15s prelude, 60s pressure, 10s recovery, two actual TCP streams in one direction only, four 50pps UDP flows, direct-underlay probe. Delayed retrans H3299=0.
- A0=client RAW gate0; A1=client RAW gate1; A2=client L4/COPY gate0 independently, server L4/COPY gate0 in all arms. UP order 0,1,2, DOWN order 2,1,0. The A2 arm is not paired as a treatment for the RAW selector.
- Four independent physical cores, no SMT; client owner masks [0,2], server [1], apps [3] with exact affinity and 60 samples. A/B is same runner within direction; UP and DOWN different runs. All receipts qualified, actual offer/capacity matched; all 6 client/server Stop RC=0, no receipt errors, TUN removed and namespaces cleaned. 12/12 bulk flows exact hashes/EOF, zero tx/rx errors; 48/48 short requests exact; no zero-receive seconds in bulk.

## Directional business and CPU

60s application-delivery TCP goodput (not bytes sent or late tail); logical retry is sum of end-of-flow `bytes_retrans / (bytes_sent - bytes_retrans)` on the bulk-sending endpoint, including short flows; it excludes outer FEC/repair and H3299 extras. CPU window 59s of 60 1Hz samples, actual delivered GiB denominator.

| Direction | Arm | TCP Mbps | logical retry % | bulk sender RTO | client CPU s / s/GiB | server CPU s / s/GiB | max bulk gap ms |
|---|---|---:|---:|---:|---:|---:|---:|
| DOWN | 0 | 295.96 | 0.08270 | 2 | 37.19 / 17.93 | 51.32 / 24.74 | 831.7 |
| DOWN | 1 | 307.34 | 0.20463 | 1 | 37.25 / 17.29 | 51.13 / 23.74 | 978.6 |
| DOWN | 2 | 284.87 | 0.09963 | 0 | 35.24 / 17.65 | 49.41 / 24.74 | 834.8 |
| UP | 0 | 259.45 | 0.01746 | 0 | 60.18 / 33.08 | 38.73 / 21.29 | 812.2 |
| UP | 1 | 266.44 | 0.01435 | 0 | 60.46 / 32.36 | 39.89 / 21.35 | 811.7 |
| UP | 2 | 271.09 | 0.01656 | 0 | 60.07 / 31.61 | 40.21 / 21.16 | 826.8 |

| Direction | A1 vs A0 goodput | client CPU absolute / unit | server CPU absolute / unit | independent L4 vs RAW0 throughput |
|---|---:|---:|---:|---:|
| UP | 2.70% | 0.47% / -2.16% | 3.00% / 0.30% | 4.49% |
| DOWN | 3.84% | 0.16% / -3.53% | -0.37% / -4.05% | -3.75% |

CPU saturation is material: UP the busy client original M4 worker P95 99% with 43/45/43 of 59 intervals ≥95% (A0/A1/A2); two client cores can migrate threads. DOWN server physical CPU1 P95 100%, ≥95% 44/44/40. CPU-unit differences partly reflect delivered GiB; no RAW pressure activation, so neither throughput changes nor retry/CPU changes establish a causal improvement. UP reverse server retry percentage is distorted by small 32768-byte application DATA: actual RTX bytes A0/A1/A2 = 0/1323/3969; not main bulk retry. Main bulk sender retries are very low on UP and low on DOWN; A1 DOWN actually has more retries than RAW0 (0.20463% vs .08270%).

## Actual RAW/FEC receipt conservation

| Direction | Arm | client engine submitted / copied | source copied C / S | repair copied C / S | repair generated minus proven copied C / S | post-FEC Middle early refusal C / S |
|---|---|---:|---:|---:|---:|---:|
| DOWN | 0 | 895083 / 895083 | 393403 / 1713413 | 501670 / 2145537 | 0 / 566 | 824 / 0 |
| DOWN | 1 | 901153 / 901153 | 396151 / 1776137 | 504991 / 2224939 | 0 / 465 | 3071 / 0 |
| DOWN | 2 | 935370 / 935370 | 411473 / 1644853 | 523887 / 2061910 | 0 / 312 | 1007 / 0 |
| UP | 0 | 3397639 / 3397639 | 1506619 / 536005 | 1891010 / 679823 | 46 / 0 | 0 / 0 |
| UP | 1 | 3464472 / 3464472 | 1536249 / 557977 | 1928210 / 707003 | 42 / 0 | 0 / 0 |
| UP | 2 | 3525559 / 3525559 | 1563607 / 567873 | 1961941 / 719440 | 111 / 0 | 0 / 0 |

The per-client `V4_PUBLIC_FEC2_M1_STAGE` attempted=queued=source copied, and source_m4_noncopy=parity_m4_noncopy=0 on all six arms (including L4 reference). `H3066_FIXED_REPAIR_STOP` generated minus driver copied describes generation without proven copy, not necessarily a submitted-driver failure (includes age/expired job bookkeeping); do not call it loss or assign it to H3305. Server L4 engine submitted minus copied was 1 for every arm, backpressure 0, all actual TCP M4-clock not_proven_copied 0. All FEC STOP queue/flight rows=0; client AF_PACKET RX drops=0. Downstream Middle admission refusals are distinct from RAW TX credit; A1 DOWN early refusal 3071 vs 824 (receiver consumes less promptly in that sample), not driver backpressure.

| Direction | candidate A1 FD attempted/copy | active owner turns | partial / zero EAGAIN | limited / zero grants | checks / waits / grows / error probes | min/end grant |
|---|---:|---:|---:|---:|---:|---:|
| DOWN | 970609 / 970609 | 618945 | 0 / 0 | 0 / 0 | 0 / 0 / 0 / 0 | 32 / 32 |
| UP | 3542240 / 3542240 | 167371 | 0 / 0 | 0 / 0 | 0 / 0 / 0 / 0 | 32 / 32 |

H3285 RAW recovery attempts/reopened=0 on A0 and A1 both directions; no blocked native-input service, nonpipeline floor, or POLLOUT recovery was needed. Backend evidence: A0/A1 explicitly backend=raw and server backend=l4. A2 client backend=l4 with actual_zerocopy=0, tx_only=1, ring slots=256; server same. L4 completion counts matched published, pending=0; copy-mode AF_XDP is not RAW, and not proof of zero-copy on real hardware.

## UDP, ping and short requests

This table uses the 60-second loaded UDP interval: forward received/3000 (50pps), each flow offered all 3000, socket drops=0. Direct-underlay is 5pps and intentionally experiences GE loss. Ping summary spans the cycle. Short request max is included because eight samples make P99 less informative.

| Direction | Arm | small UP / DOWN | 1152B UP / DOWN | direct /300 | ping recv/sent, p99/max ms | short ≤2s/exact, max ms |
|---|---|---:|---:|---:|---|---|
| DOWN | 0 | 2991 / 2954 | 2948 / 2991 | 226 | 170/173, 437/833 | 8/8, 831.2 |
| DOWN | 1 | 2996 / 2969 | 2958 / 2998 | 263 | 170/173, 438/1424 | 7/8, 2220.4 |
| DOWN | 2 | 2990 / 2951 | 2941 / 2995 | 238 | 170/172, 851/901 | 8/8, 826.3 |
| UP | 0 | 2952 / 2992 | 2998 / 2948 | 249 | 169/180, 439/1330 | 8/8, 835.4 |
| UP | 1 | 2955 / 2996 | 2999 / 2942 | 239 | 170/173, 422/856 | 8/8, 1343.7 |
| UP | 2 | 2945 / 2993 | 2999 / 2967 | 233 | 170/170, 420/848 | 8/8, 851.8 |

UDP loaded one-way P99 ~213–222ms across all tunnel flows, much smaller than gateway tail fluctuations; all four forward populations and direct-underlay qualified offer, no generator skips/socket drops. DOWN A1 7/8 short ≤2s and all eight ≤5s; other arms 8/8≤2s. All flows SHA256/EOF complete; short A1 tail increase not attributed to an inactive credit gate.

## Bulk terminal proof (complete application bytes including drain; hashes from each original receipt)

| Direction | Arm | flow | final bytes | pressure-window bytes | SHA256 |
|---|---|---:|---:|---:|---|
| DOWN | 0 | 0 | 1153499136 | 1147515127 | `88a398181f94aedd139de8bd8b32cf55f64691d54547d9bf986a2ad0ab101363` |
| DOWN | 0 | 1 | 1083244544 | 1072216886 | `427282e5cf8f8812927b6adb4e09d56bd7cfb14e65fec32cd26d59d9afb0eca9` |
| DOWN | 1 | 0 | 1120600064 | 1114422693 | `46c8bb34b913c36845ec1cda247e4853424fbd5f5dbc4417579a23e64763659f` |
| DOWN | 1 | 1 | 1196359680 | 1190617487 | `f38acb2ed902208ddb5c9c7d163acbf07fc47d5f69c7fe186ff321c360353770` |
| DOWN | 2 | 0 | 1591083008 | 1584064735 | `358d695dc8af12f16b8b3f0f98146bbf4cced6ae45404f21dd8b0bacfeefd7b4` |
| DOWN | 2 | 1 | 558235648 | 552480971 | `5e663dd2d04d127438596988e370708f012729c4b8e3fcc355096716a443b0e3` |
| UP | 0 | 0 | 974127104 | 970121896 | `110b54a992ea7830d1326aa41a602ed285940aa3f340d2f09dedf81083debb92` |
| UP | 0 | 1 | 995753984 | 975754627 | `1e494667903eec7a7ca13c3f753ab891fc814c860b60f0ddac2c966e2e16d087` |
| UP | 1 | 0 | 1021837312 | 1016334286 | `dbea361e8d4f9f3d4764c66f3fa362634600e7fbf5448836f7fe1ae8a182d4a8` |
| UP | 1 | 1 | 987299840 | 981990529 | `bfd09b8b9057c3d665da40df220e71c76dc73769bbe6f0efbb053f3fa616f633` |
| UP | 2 | 0 | 1065877504 | 1059675766 | `177a30aff4164095447c49116a267022fe6265e468fda25d60a02a8ab5b9e106` |
| UP | 2 | 1 | 979369984 | 973498192 | `02436205bac1363be8c7b4f4d6e3e70ff31809b5fc9b28f49729dc45967e6ef7` |

All rows `exact=true, tx_end=eof, rx_end=eof, tx_errors=[], rx_errors=[]`. No new default recommendation from this experiment; it is evidence of compatibility and low extra overhead in the healthy RAW path, not evidence of recovery efficacy under actual RAW pressure. Unmeasured pressure behavior remains an explicit qualification gap; do not silently substitute L4 reference or count CPU saturation as RAW EAGAIN.
