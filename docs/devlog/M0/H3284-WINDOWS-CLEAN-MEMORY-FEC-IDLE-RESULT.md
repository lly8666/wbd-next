# H3284 Windows native clean memory/FEC idle acceptance

[Action51933705642](https://github.com/lly8666/wbd-next/actions/runs/51933705642) **3/3 jobs SUCCESS**, fixture `c4460ca51609830d705745e76c05984f45fc1415`. Baseline exact native H3282 product `5715585dd3c9738f6aac12fa77f8e6893c3c3043` (build51924040223); both candidate modes exact H3284 `5df8f4743b7e2fdcb7dcea145cb7db7d019d3632` (build51933601711). Three separate Windows runners, so the baseline-to-candidate comparison is not a same-runner or pressure throughput A/B.

Actual native Wintun/WinXDP and WSL native Linux. Fixture-only scoped isolation preserves authenticated 10.66.0.1 access, isolates background traffic from owned test lease and adapter, confirms actual routes/cleanup. Both process logs have **zero WBD_M0_TCP_INFO and zero WBD_M0_TCP_PROBE_COST** in all 3 runs. H3283 old diagnostic-on evidence is superseded for normal controlled scope; no claim about its unqualified full-load tests. Each exact original functional UDP/TCP passes, new 1MiB paced single TCP preflight passes, then same client/server PIDs three 64MiB single uplink transfers at 20Mbps app-pacing and 128B/20pps real UDP echo. Each complete TCP SHA/EOF before idle. Connection warm baseline30s, idle30/30/120s, real owned Stop then 30s system/process observation. No artificial heap purge, no fixed bandwidth policy in product. This is controlled low-to-moderate load, not full saturation/weak network.

## Native owner-level FEC idle return

| Candidate mode | Scope | Logical generation | Idle retired blocks (cumulative) | Idle reclaimed bytes (cumulative actual stored payload ledger) | Final remaining active blocks/bytes |
|---|---|---:|---:|---:|---:|
| Fixed6 | Windows client | 1 | 5021 | 570178 | 0/0 |
| Fixed6 | WSL Linux server | 1 | 1001 | 12417931 | 0/0 |
| Game4 Fixed6 | Windows client | 5 | 5339 | 1193302 | 0/0 |
| Game4 Fixed6 | WSL Linux server | 5 | 170 | 838885 | 0/0 |

These are actual `H3284_FEC_IDLE_STOP` receipts independently read from both original logs. Exactly one terminal logical receive owner marker per process in these samples; final idle contains no remaining stored active FEC blocks/bytes. Cumulative bytes are owner-level freed cache storage over the run, not concurrent RSS drop or heap-commit savings. All original FEC mode/profile, auth, TCP/UDP and Stop checks preserved.

## Process memory, MiB

Baseline and idle: last five 1Hz samples median. Peak: max sampled active-load interval. Windows PrivateUsage equals process commit in every sample; WS is independent resident working set. Linux RSS/PSS/Anonymous from actual /proc/pid/smaps_rollup. Order in each 3-value list is rounds 1/2/3; each row has exactly one PID per OS through all loads and idle.

| Mode | Artifact ZIP | Same Win/WSL PID | Win baseline Private/WS | Win each load peak Private/WS | Win each idle-end Private/WS | Linux baseline RSS/PSS/Anon | Linux each load peak RSS/PSS/Anon | Linux each idle-end RSS/PSS/Anon |
|---|---:|---|---|---|---|---|---|---|
| H3282 Fixed6 baseline | 17907285290 | 8544/477 | 87.58/92.05 | 87.66/92.3; 88.67/91.72; 88.96/88.47 | 87.05/91.52; 88.96/88.45; 88.62/57.04 | 21.69/19.63/9.46 | 22.12/20.05/9.86; 22.57/20.5/10.3; 22.72/20.65/10.45 | 22.13/20.07/9.86; 22.57/20.51/10.3; 22.66/20.6/10.38 |
| H3284 Fixed6 | 17906413161 | 2004/406 | 87.48/91.76 | 87.5/92.02; 88.37/92.94; 88.68/88.45 | 86.66/91.24; 88.68/88.43; 88.68/62.23 | 21.79/19.72/9.41 | 22.12/20.05/9.75; 22.96/20.89/10.55; 23/20.92/10.59 | 22.12/20.06/9.75; 22.96/20.9/10.56; 23.07/21.01/10.67 |
| H3284 Game4 Fixed6 | 17906523958 | 7828/412 | 117.54/121.48 | 117.91/121.89; 119.48/121.28; 119.5/109.91 | 118.12/122.05; 119.4/110.68; 119.54/71.64 | 45.72/43.69/33.32 | 46.06/44.01/33.65; 47.12/45.08/34.71; 47.3/45.26/34.89 | 46.06/44.03/33.66; 47.12/45.09/34.71; 46.98/44.95/34.57 |

After real Stop both native processes were absent in all 30 post-stop samples per OS and per mode. Global counters below are median last5, are mixed-host/guest totals and **not driver or WBD-specific attribution**. Windows fields: host commit/nonpaged/paged/physical available; WSL fields: Committed_AS/SUnreclaim/Slab/MemAvailable.

| Mode | Win baseline system MiB | Win last idle system MiB | Win post-Stop system MiB | WSL baseline system MiB | WSL last idle system MiB | WSL post-Stop system MiB |
|---|---|---|---|---|---|---|
| H3282 Fixed6 baseline | 4206.03/254.79/188.52/12069.2 | 4184.57/257.7/192.23/12063.64 | 3694.13/248.64/192.2/12517.61 | 520.32/36.64/55.41/7473.23 | 521.52/36.85/55.72/7480.92 | 385.67/36.02/47.73/7517.32 |
| H3284 Fixed6 | 4281.64/270.34/192.2/12066.75 | 4185.67/274.87/198.33/11950.71 | 3711.48/266.05/198.21/12830.18 | 514.54/36.93/55.78/7467.19 | 515.93/37.03/55.91/7475.26 | 378.04/36.23/47.77/7497.46 |
| H3284 Game4 Fixed6 | 4235.92/254.59/188.93/12057.75 | 4219.68/257.67/192.74/11938.52 | 4089.48/248.7/192.61/12070.5 | 550.02/36.57/55.34/7457.61 | 551.56/36.83/55.74/7452.2 | 378.41/36.36/55.25/7495.29 |

## Actual business integrity

Each round exactly 67,108,864 application bytes delivered; original separate functional TCP and UDP and new preflight passed. UDP received/sent at Windows echo verifier, independently Linux echo received/sent same. No unexpected or corrupt UDP. Three per-mode TCP SHA256 values independently match the sender and receiver, exact EOF.

| Mode | Delivered TCP Mbps (three) | UDP exact echo (three) | TCPSHA256 (three) |
|---|---|---|---|
| H3282 Fixed6 baseline | 20.012/20.012/20.012 | 536/536; 537/537; 537/537 | `bca2875717ae36a6ef623db79f2435fe35af22bf248f1c26b4935ae20f619058`; `35e646222c75776b782fb0af4f93d07a2b95e60fe1ab3e8fe963a141e521cbda`; `346b2452637f88be837c566c07cee44e91764737c38de19d5c3464fa75d5d29d` |
| H3284 Fixed6 | 20.012/20.012/20.023 | 536/536; 536/536; 536/536 | `e689f899e62e47b5faf65916dee2f912bdbdd0473948794bfd4e0703e0daf7ee`; `d1ae17767929edb6cfd4b2e6bcb70c6b5edb286b2ee7ff13dec0fa4218540549`; `159cd2fdc759d39f6ad06fbb1ca15faf6ba0155bf9068f74a21109a7323d027f` |
| H3284 Game4 Fixed6 | 20.012/20.012/20.024 | 536/536; 536/536; 536/536 | `1f44e273c977c33b88585f7216576cb61bba61a5bb81cf6d1b6900b848be215a`; `d434102c5c09df85b2feb256149f68632703091576a95fd73937eaa4452c00a2`; `0c84133947e5b5cedf17616d0257ca04bc6e9bea1d772551b1d2c2617b5e2846` |

Conclusion: H3284 fixes a verified owner-level FEC idle cache retention mechanism in both actual Windows runtime paths and Linux peer. At this controlled workload, baseline and candidate PrivateUsage are broadly stable across three same-session repetitions (baseline +1.04, candidate Fixed +1.20, candidate Game4 +2.00MiB at final idle); working sets naturally fall significantly without the rejected heap purge. No evidence here supports a large progressive memory leak under this controlled condition, nor does it certify sustained maximum-throughput or weak-network memory recovery. Driver UMEM fixed resources are not purged while registered; physical device/driver attribution and all modes/full-load workloads are unverified. The separately tested Windows System heap cache hint offered only 1.35–1.79MiB in the standalone oracle and was intentionally not integrated.
