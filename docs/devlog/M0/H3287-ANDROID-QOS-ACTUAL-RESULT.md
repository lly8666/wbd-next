# H3287 — Android existing authenticated QoS actual replay

2026-12-26. **PASS_SCOPED (18 actual ordinary-app business legs, nine same-AVD paired scheduler comparisons); no product change.** This is a corrected interpretation of the immutable actual artifacts, not a claim that all original CI jobs were green. In each of all seven Android UP modes and the two representative DOWN modes, the selected native transmit-side small-strict ready scheduler actually reordered a positive number of ready turns. Both selector values were received by the actual endpoint owners and the Linux server's rank-2 L4 driver actually accepted high-ranked records. No claim of a fixed share or general latency improvement is made.

## Source, fixtures, and immutable evidence

Exact native product: **`3f55da5a1a6f9b73e65ae6e6cf38f9aefeec72f1`**, the product selected at central `e6094dd8ffd3281bf969c70dbe8618960a7b8be6`. Both native bundles from [51956423565](https://github.com/lly8666/wbd-next/actions/runs/51956423565) reused without rebuild: Android x64 `17914938712` (`h3286-hybrid-android-x64`, ZIP SHA256 d784af695ed1bb097e7e3d7562a383835a56d6390f9bbe52d8988c45fd927f64) and Linux x64 peer `17915622171` (`h3286-hybrid-linux-x64-peer`, ZIP SHA256 8f5ab3e73670f33b6fa600b1c1da62ae3d718dbd56a162f999deb684a50fa4cc). Actual runner verified product source manifest, SHA256SUMS, production release=true, test probe exports=false, and exact native features m0_v4_embedded_go/fec2_product_record/native_fec_acceleration. The product paths were not overlaid; only owned test fixture scripts were temporarily patched.

| Actual workflow and fixture | Job and scope | Original CI | Result ZIP ID / SHA256 |
|---|---|---|---|
| [51959066029](https://github.com/lly8666/wbd-next/actions/runs/51959066029), `3dfbeb07b07ae24ab26752560af54017850b3a6f` | [160647936826](https://github.com/lly8666/wbd-next/actions/runs/51959066029/job/160647936826) Normal UP | red: pre-product ADB root transport closed; zero valid business | 17916960135 / 6c13cb5b842ee178edaed4edbba5c4e363d443b83807d4c6bdac3658a6465441 |
| same original | [160647936491](https://github.com/lly8666/wbd-next/actions/runs/51959066029/job/160647936491) Game4 UP | red: same pre-product ADB root transport closed; zero valid business | 17916333019 / ab5d65e56d580abd41ac5492c5139d0d123ad254b30ed6e728ab0e58818f9276 |
| same original | [160647936694](https://github.com/lly8666/wbd-next/actions/runs/51959066029/job/160647936694) Game2 UP | red: four actual business legs complete, then wrong extra assertion for a Normal-only marker | 17916806307 / f7063af0481ebf40d1754984da40058edc8502769bdaa2a205503e23151501d3 |
| same original | [160647936721](https://github.com/lly8666/wbd-next/actions/runs/51959066029/job/160647936721) Normal Off + Game4 Fixed6 DOWN | red: Normal pair passed, Game4 pair had same marker assertion after actual business/Stop | 17916333555 / 5c611a4846d1b1d5843a55285d4e4469bdcbd9be4564986b23fb14781d867848 |
| [51959469788](https://github.com/lly8666/wbd-next/actions/runs/51959469788), `31bd965c650c20a6838b96c510d5810087326df0` | [160649193573](https://github.com/lly8666/wbd-next/actions/runs/51959469788/job/160649193573) Normal UP | **green**, six actual legs | 17917150430 / a741ba12769889a250433996b9ff810fa25af95a44a8adc66c6115a28c85515b |
| same targeted boot retry | [160649193924](https://github.com/lly8666/wbd-next/actions/runs/51959469788/job/160649193924) Game4 UP | red: four actual business legs complete then same marker assertion | 17916612766 / 273bc949a781f12b13ecc7f7dde62eb7935f45d337d5858e0f934ff276bc5dc3 |

Original two no-product jobs failed in stock AVD root startup with `RuntimeError: adb exited 1: adb: unable to connect for root: closed`. Only those two matrices were retried, with one bounded fixture-only retry that verifies intended stock adbd UID and Enforcing SELinux. No actual business leg was rerun. The other red jobs' `H3261_LEG_FAIL … AssertionError()` occurred **after** actual mixed TCP exact, real UDP/Ping and Stop. The added harness predicate required `V4_PUBLIC_CLIENT_QOS_AUTHENTICATED role=server … priority=2 scheduler=0|1`; this Normal-only standalone marker is not emitted in the mixed Game grouped path. The harness had already independently required the real dual-end `WBD_CLIENT_QOS_APPLIED` values. That assertion truncated the Game rows in outer result.json; the secondary verdict then set selectors/integrity false due to missing high-level result, not a received-data failure. The original red records remain immutable. Game evidence below is independently requalified from per-leg /h3246-up|down/receipt.json, exact native client and server logs, protected group lane IDs, L4 high-rank actual accepted counters, genuine mode and parity receipts, both native Stop and TUN reader teardown. This does not waive any integrity requirement. No new tests, source changes or retries were undertaken for this archive.

## Actual workload and semantics

Controlled same AOSP Android 16 x86_64 stock Wi-Fi TAP fixture, enforcing, actual root native Android RAW transport and Linux server L4, TCP/UDP ordinary foreground app UID through the assigned tunnel lease, not root-originated app traffic or a mocked scheduler. Same-host paired order alternates fair→strict and strict→fair by profile. Both arms set authenticated high rank (priority=2); only the protected scheduler selector changes: flow-fair=0, small-strict=1. Each leg offers two continuous TCP streams in the named UP or DOWN direction, 5,000 192-byte sequenced UDP echo datagrams at 250pps, real gateway ping to 10.66.0.1 20 times, 20-second formal receiver bins. Each arm has 2/2 exact TCP byte counts, SHA256 agreement and EOF, 20/20 positive receiver bins, and successful actual UDP/Ping. No WAN or application rate cap, no extra ACK or developer probes. All 18 legs ran genuine authenticated business; two initial boot failures are excluded, not silently scored.

Historical semantics: [H3024](20261217-M0-H3024-QOS-HOSTED-ACCEPTANCE.md) and [linux-client-qos](../../features/entries/linux-client-qos.json). Client-declared low/normal/high means actual authenticated server rank, weighted under competed L4 credit, not a fixed bandwidth contract. Both endpoints reorder *existing* ready inner packet heads before seal. Flow-fair uses per-flow bytes already queued in the ready turn and may legitimately reorder; small-strict prioritizes eligible <=256-byte IPv4 heads while preserving same-flow FIFO. Their counts are not directly comparable as amount of latency benefit. Nonloaded echo direction may correctly have strict reorder=0. This single-client-per-leg replay proves actual server rank selection and accepted high records, not competing high-vs-low shares. Independent rank-swap competition belongs to the separate H3287 server test.

Android GUI code exact 3f55: RootM0ConnectionOptions.java canonical profile keys; RootClientActivity.java 1434–1435 populates the persisted QoS extras; RootClientService.java 506–507 canonicalizes the selections and 653–654 supplies the same final native CLI arguments. This replay uses those real native root CLI flags and real ordinary-app UID business; GUI click/save/restart, physical mobile phone or cellular vendor firmware were not newly tested.

## All 18 actual legs

UDP column = origin received/app echo received out of 5,000 (forward missing=5000-origin, reverse missing=origin-app); successful echo RTT quantiles in ms. Ping is received out of 20, successful p50/p95/p99 in ms. TCP throughput is receiver formal Mbps, not eventual drain tail. Actual reorder counts are Android client/Linux server, including the legitimate flow-fair moves. CPU column is exact raw process ticks client/server over independently sampled elapsed seconds (includes fixture warm-up/drain, not a packet-worker saturation percentage; host CLK_TCK=100, Android raw ticks retained without asserting its rate). No causal performance inference from one pair/profile.

| Mode | Direction | Policy | TCP Mbps | Positive bins | UDP origin/echo | Echo p50/p95/p99 ms | Ping rx | Ping p50/p95/p99 ms | Reordered C/S | CPU seconds sampled | CPU ticks C/S |
|---|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Normal Off | UP | fair | 200.10 | 20/20 | 4774/4774 | 4.38/8.80/11.46 | 19/20 | 4.30/12.60/12.60 | 15032/4214 | 27.24 | 1500/830 |
| Normal Off | UP | strict | 213.01 | 20/20 | 4802/4802 | 4.41/8.57/11.31 | 20/20 | 3.53/8.00/8.01 | 2208/0 | 27.19 | 1528/838 |
| Normal Fixed6 | UP | fair | 115.80 | 20/20 | 4903/4903 | 4.89/16.50/25.72 | 19/20 | 3.87/18.60/18.60 | 18003/3299 | 26.91 | 1528/770 |
| Normal Fixed6 | UP | strict | 116.32 | 20/20 | 4950/4950 | 4.41/13.21/23.96 | 20/20 | 4.34/16.00/29.20 | 4374/0 | 26.76 | 1541/810 |
| Normal Auto | UP | fair | 129.80 | 20/20 | 4947/4947 | 5.10/13.12/24.16 | 19/20 | 4.96/23.90/23.90 | 17409/3693 | 27.22 | 1568/854 |
| Normal Auto | UP | strict | 132.29 | 20/20 | 4967/4967 | 4.63/10.94/22.90 | 20/20 | 4.29/12.00/24.60 | 4169/0 | 26.92 | 1561/808 |
| Game2 Off | UP | fair | 91.76 | 20/20 | 4928/4539 | 11.49/23.26/167.97 | 20/20 | 12.00/23.30/25.60 | 10858/102 | 26.18 | 1515/1097 |
| Game2 Off | UP | strict | 92.34 | 20/20 | 4906/4537 | 11.54/20.33/124.91 | 20/20 | 14.30/82.00/185.00 | 2464/0 | 26.15 | 1481/1081 |
| Game2 Fixed6 | UP | fair | 50.90 | 20/20 | 4972/4727 | 14.35/33.41/141.11 | 20/20 | 19.10/29.70/88.00 | 8527/183 | 26.52 | 1660/1121 |
| Game2 Fixed6 | UP | strict | 55.47 | 20/20 | 4952/4579 | 16.00/30.69/144.07 | 17/20 | 23.80/56.30/56.30 | 3062/0 | 26.39 | 1721/1160 |
| Game4 Off | UP | fair | 108.97 | 20/20 | 4996/4816 | 9.85/70.74/149.39 | 19/20 | 17.30/62.50/62.50 | 9521/48 | 25.96 | 1671/852 |
| Game4 Off | UP | strict | 109.70 | 20/20 | 4997/4757 | 9.84/122.95/150.51 | 19/20 | 21.80/109.00/109.00 | 2836/0 | 25.98 | 1725/908 |
| Game4 Fixed6 | UP | fair | 46.77 | 20/20 | 5000/5000 | 10.57/21.68/63.12 | 20/20 | 24.00/44.30/44.50 | 7332/34 | 27.19 | 1748/844 |
| Game4 Fixed6 | UP | strict | 47.58 | 20/20 | 4999/4999 | 9.66/19.68/61.43 | 20/20 | 28.60/61.20/67.40 | 3296/0 | 26.01 | 1766/807 |
| Normal Off | DOWN | fair | 221.58 | 20/20 | 5000/4727 | 7.40/11.69/95.22 | 18/20 | 6.92/15.90/15.90 | 8741/16432 | 26.52 | 1306/932 |
| Normal Off | DOWN | strict | 237.32 | 20/20 | 5000/4691 | 7.41/11.64/22.88 | 19/20 | 6.90/24.00/24.00 | 0/762 | 26.83 | 1232/1040 |
| Game4 Fixed6 | DOWN | fair | 29.23 | 20/20 | 5000/4969 | 13.00/61.35/120.00 | 20/20 | 15.20/107.00/142.00 | 4076/3112 | 26.33 | 1575/1284 |
| Game4 Fixed6 | DOWN | strict | 26.87 | 20/20 | 5000/4963 | 14.29/64.80/154.51 | 20/20 | 14.00/25.80/40.70 | 0/1171 | 26.04 | 1497/1268 |

## Actual selector, rank, parity, and teardown receipts

All native owners report Android RAW client and Linux L4 server with `priority=2 small=false|true` and the appropriate carrier. Normal additionally has explicit server Admission V3 authenticated marker (priority=2, scheduler=0/1). Game has protected TLS/actual M4 group commit for both endpoints and each required lane, followed by matching native selector and actual L4 rank acceptance (not an invented Normal log). In all 18 arms actual `WBD_M0_L4_QOS_STOP accepted_high>0`, low/normal accepted=0 for the isolated high lease, contended_ready_decisions=0, and `WBD_M0_ARCH_L4_STOP pending=0`. This proves rank accepted but not contention preference.

For Normal FEC the parity columns below are actual planned/driver-copied counters from WBD_H3066_FIXED_REPAIR_STOP; for Game FEC they are actual parity_offered/parity_copied counters from V4_PUBLIC_GAME_FEC_COUNTERS (different accounting boundaries, not comparable ratios). Off requires no parity. All FEC6 runs are authenticated applied on both endpoints with actual parity copies. Both Auto arms actually chose applied profile5 on both endpoints (requested=applied=1, pending=false), not a forced Fixed profile. Nonzero planned/copy difference under load is retained, not represented as full repair reception. No H3285 Health terminal/timeout was observed in any of the 18 native logs. Both endpoint Stop paths actually drained, client removed UID route, shared TUN reader joined, L4 pending=0. Game group server reports remaining_flows=0; client reports all requested lanes stopped. No claim of no FEC conflict/recovery or no network loss.

| Mode | Direction | Policy | Protected identity | Rank / scheduler | Server L4 accepted_high | Actual FEC | C parity plan-or-offer/copied | S parity plan-or-offer/copied | Stop / L4 pending |
|---|---|---|---|---:|---:|---|---:|---:|---|
| Normal Off | UP | fair | Admission V3 | 2 / 0 | 165360 | Off both | — | — | drained / 0 |
| Normal Off | UP | strict | Admission V3 | 2 / 1 | 160150 | Off both | — | — | drained / 0 |
| Normal Fixed6 | UP | fair | Admission V3 | 2 / 0 | 214369 | profile6 applied both | 336482/237544 | 118124/118116 | drained / 0 |
| Normal Fixed6 | UP | strict | Admission V3 | 2 / 1 | 213943 | profile6 applied both | 332081/244826 | 117838/117838 | drained / 0 |
| Normal Auto | UP | fair | Admission V3 | 2 / 0 | 223959 | profile5 applied both | 294622/227178 | 110966/110960 | drained / 0 |
| Normal Auto | UP | strict | Admission V3 | 2 / 1 | 188093 | profile5 applied both | 303363/230441 | 93047/93044 | drained / 0 |
| Game2 Off | UP | fair | 2/2 TLS lanes | 2 / 0 | 146778 | Off both | — | — | drained / 0 |
| Game2 Off | UP | strict | 2/2 TLS lanes | 2 / 1 | 144919 | Off both | — | — | drained / 0 |
| Game2 Fixed6 | UP | fair | 2/2 TLS lanes | 2 / 0 | 210389 | Fixed6 applied both | 144218/142210 | 53476/53476 | drained / 0 |
| Game2 Fixed6 | UP | strict | 2/2 TLS lanes | 2 / 1 | 215820 | Fixed6 applied both | 157397/153554 | 54884/54884 | drained / 0 |
| Game4 Off | UP | fair | 4/4 TLS lanes | 2 / 0 | 372968 | Off both | — | — | drained / 0 |
| Game4 Off | UP | strict | 4/4 TLS lanes | 2 / 1 | 375449 | Off both | — | — | drained / 0 |
| Game4 Fixed6 | UP | fair | 4/4 TLS lanes | 2 / 0 | 383642 | Fixed6 applied both | 126299/126275 | 48637/48637 | drained / 0 |
| Game4 Fixed6 | UP | strict | 4/4 TLS lanes | 2 / 1 | 391684 | Fixed6 applied both | 126444/126353 | 49735/49735 | drained / 0 |
| Normal Off | DOWN | fair | Admission V3 | 2 / 0 | 526580 | Off both | — | — | drained / 0 |
| Normal Off | DOWN | strict | Admission V3 | 2 / 1 | 565099 | Off both | — | — | drained / 0 |
| Game4 Fixed6 | DOWN | fair | 4/4 TLS lanes | 2 / 0 | 774162 | Fixed6 applied both | 79157/79157 | 101215/101215 | drained / 0 |
| Game4 Fixed6 | DOWN | strict | 4/4 TLS lanes | 2 / 1 | 704419 | Fixed6 applied both | 70055/70055 | 91814/91814 | drained / 0 |

**Conclusion:** existing Android QoS selectors continue to be applied by the real native client/server and small-strict actual ready scheduling is exercised on all seven tested UP profiles and the two representative DOWN profiles. No missing functionality is evidenced. These one-pair loads have mixed UDP/ICMP quality, especially Game, so they do not establish universal QoS benefit or capacity shares. No new product defaults, limits, loss patterns, or scheduler behavior were selected.

