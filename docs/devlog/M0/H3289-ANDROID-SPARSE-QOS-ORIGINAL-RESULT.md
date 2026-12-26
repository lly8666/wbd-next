# H3289 Android native sparse QoS original heavy qualification — final

Product exact `5c442db82eec378586dc5984f1a8d97c2531e489`, native build [51974544085](https://github.com/lly8666/wbd-next/actions/runs/51974544085) Linux/Android x64/ARM64 4/4 green, no test probe. Fixture `9fa47b0c68f1f75bbb52dbb6c674b5161f86d749`, [actual API36 run 51975413133](https://github.com/lly8666/wbd-next/actions/runs/51975413133), 3/4 jobs pass: 24/28 formal legs and 12 entire D0/D1 pairs valid. Each same AVD paired direction and mode, actual ordinary UID, actual protected Root CLI, same immutable native bytes, both modes explicit authenticated small-strict priority 2, D0 versus D1 on both endpoints, full TCP hash/EOF and owned native Stop/FEC/4 or 2 protected lane receipt as appropriate. Root CLI data plane, not a GUI Save/Reload proof. Formal 60 seconds, two unlimited TCP flows + voice-like independent directional 192B UDP at 100pps + **same-size** 192B high PPS bulk UDP at 4000pps, voice-only echo RTT, gateway ICMP. No outer cap, no probe. Each valid leg offered 6000 voice datagrams and between 239993 and 240000 bulk datagrams; paired observed offered count/jitter/45s steady qualification passed. Raw artifacts: Normal Off/Fixed 17922678586, Normal Auto/Game2 Off 17923485902, Game2 Fixed/Game4 Off 17922569013; failed Game4 Fixed 17922234083.

## Full valid pairs (D0→D1, measured data)

TCP is receiver formal Mbps, not application queued tail. Voice and tiny bulk loss are primary-direction application sequence loss, RTT is echo roundtrip only (ms). Source D1 admitted/served from actual serving role; enabled owner with zero protected service is **dormant**, not measured benefit.
| Mode / direction | TCP Mbps | Voice loss % | Voice echo p99 ms | Same-size bulk UDP loss % | Inner gateway Ping | D1 source |
|---|---:|---:|---:|---:|---:|---|
| Normal Off UP | 163.31 → 182.82 | 10.467 → 5.717 | 9.9 → 10.5 | 9.632 → 6.463 | 53→56/60 | active 5961/5961 |
| Normal Off DOWN | 220.42 → 234.07 | 3.117 → 6.350 | 14.6 → 19.5 | 3.422 → 6.224 | 56→56/60 | dormant 0/0 |
| Normal Fixed6 UP | 86.73 → 75.36 | 7.883 → 9.283 | 14.7 → 14.3 | 7.768 → 8.186 | 56→55/60 | dormant 0/0 |
| Normal Fixed6 DOWN | 131.29 → 125.04 | 5.633 → 3.633 | 18.9 → 17.7 | 5.420 → 3.670 | 55→59/60 | dormant 0/0 |
| Normal Auto UP | 81.61 → 68.25 | 6.883 → 2.033 | 15.6 → 15.5 | 5.673 → 2.382 | 58→60/60 | dormant 0/0 |
| Normal Auto DOWN | 83.67 → 100.52 | 2.700 → 8.217 | 18.2 → 21.8 | 2.663 → 7.306 | 59→55/60 | dormant 0/0 |
| Game2 Off UP | 88.10 → 91.38 | 0.900 → 0.800 | 87.6 → 105.4 | 1.307 → 1.637 | 59→53/60 | active 5979/5979 |
| Game2 Off DOWN | 59.47 → 62.60 | 2.900 → 1.783 | 85.6 → 36.3 | 2.663 → 1.632 | 59→60/60 | active 3111/3111 |
| Game2 Fixed6 UP | 23.23 → 28.56 | 19.550 → 0.183 | 115.1 → 147.4 | 30.944 → 20.491 | 56→55/60 | active 5987/5987 |
| Game2 Fixed6 DOWN | 27.69 → 28.34 | 11.333 → 11.100 | 147.4 → 131.1 | 10.774 → 10.730 | 56→51/60 | active 5082/5082 |
| Game4 Off UP | 34.02 → 31.70 | 6.200 → 0.117 | 197.2 → 176.0 | 8.627 → 7.855 | 55→51/60 | active 5976/5976 |
| Game4 Off DOWN | 12.84 → 12.91 | 2.333 → 2.650 | 156.1 → 154.7 | 2.206 → 2.348 | 53→57/60 | active 5984/5985 |

## CPU, source queue and voice receive/echo raw evidence

Process CPU average cores C(client Android raw ticks divided by conventional 100Hz)/S(Linux real SC_CLK_TCK); raw samples in artifacts. Guest CPU busy and sum of system+IRQ+softIRQ as % of each two-core total over captured interval including setup/drain (not timestamped formal-only values). Sender Elastic refusal/eviction aggregates **all** UDP traffic, not voice attribution. Peak is actual sender WorkMailbox occupancy; Normal base1024 plus its original reserve; Game scopes retain existing caps. Primary receiver unique voice count / source unique echo returned (out of 6000); UP origin receives primary and returns echo to app; DOWN app receives primary and returns echo to origin. No one-way timestamps.
| Mode/direction | C/S CPU cores | Guest busy core0/1 % | Guest system+IRQ core0/1 % | Sender Elastic refused/evicted | Sender queue peak | Voice receiver/echo returned |
|---|---|---|---|---|---|---|
| Normal Off UP | 0.57/0.28 → 0.62/0.31 | 76.4/77.6 → 83.3/83.9 | 43.4/67.7 → 46.7/74.9 | 0/0 → 0/0 | 1054 → 1055 | 5372/5372 → 5657/5657 |
| Normal Off DOWN | 0.58/0.40 → 0.61/0.43 | 84.2/91.3 → 87.3/92.2 | 42.6/88.1 → 45.5/88.5 | 0/0 → 0/0 | 180 → 172 | 5813/5813 → 5619/5619 |
| Normal Fixed6 UP | 0.60/0.29 → 0.58/0.28 | 82.7/81.6 → 80.9/80.2 | 47.3/72.5 → 47.3/69.8 | 0/0 → 0/0 | 230 → 228 | 5527/5527 → 5443/5443 |
| Normal Fixed6 DOWN | 0.57/0.45 → 0.57/0.43 | 80.6/92.5 → 81/93.3 | 40.2/89.9 → 40.1/91.1 | 0/0 → 0/0 | 114 → 100 | 5662/5662 → 5782/5782 |
| Normal Auto UP | 0.63/0.38 → 0.63/0.37 | 82.7/82.8 → 69.8/90.4 | 45.8/73 → 40.8/73.7 | 0/0 → 0/0 | 239 → 279 | 5587/5587 → 5878/5878 |
| Normal Auto DOWN | 0.54/0.51 → 0.57/0.55 | 76.3/92.5 → 77.8/92.7 | 37.1/89.1 → 37.6/88.9 | 0/0 → 0/0 | 87 → 85 | 5838/5838 → 5507/5507 |
| Game2 Off UP | 0.68/0.46 → 0.69/0.43 | 89.4/91.6 → 91/91.6 | 58.1/86.9 → 58.8/85.9 | 642/625 → 1218/1092 | 128 → 128 | 5946/5684 → 5952/5604 |
| Game2 Off DOWN | 0.59/0.47 → 0.60/0.46 | 70.4/93.9 → 73.5/92.8 | 41.1/89.6 → 42.4/88.5 | 0/0 → 0/0 | 99 → 85 | 5826/5826 → 5893/5893 |
| Game2 Fixed6 UP | 0.68/0.40 → 0.73/0.45 | 68.3/92.9 → 91.3/92.2 | 47.8/79.5 → 63.6/84.2 | 51226/23652 → 29508/19320 | 128 → 128 | 4827/4632 → 5989/5613 |
| Game2 Fixed6 DOWN | 0.57/0.59 → 0.58/0.61 | 70/93.4 → 70.6/93.7 | 39.7/87.3 → 39.7/87.5 | 0/0 → 0/0 | 84 → 83 | 5320/5319 → 5334/5334 |
| Game4 Off UP | 0.74/0.51 → 0.73/0.50 | 92.2/92.4 → 91.8/92.2 | 67.3/83.2 → 64.5/83.3 | 10890/9900 → 9536/8816 | 128 → 128 | 5628/5169 → 5993/5689 |
| Game4 Off DOWN | 0.61/0.54 → 0.61/0.54 | 79.6/95 → 78.9/94.6 | 50.8/90.2 → 51.3/90 | 0/0 → 0/0 | 103 → 93 | 5860/5860 → 5841/5841 |

Across all 24 valid legs, measured server physical `wan0` and guest `wlan0` RX/TX dropped/error counters have zero before/after deltas, and origin/guest UDP SNMP RcvbufErrors delta zero. This excludes those particular counters only; no assertion of zero packet loss in emulator virtio/RAW paths. Normal Off physical direct Wi-Fi before/after bookends are independently verified by original fixture, not a simultaneous loaded direct comparator. Inner gateway ping values above are real ordinary UID `/system/bin/ping -I lease` under load; not a direct underlay RTT measurement.

### RAW and FEC receipts (D0→D1)
| Mode/direction | Android client RAW stall recovery attempts (all reopened) | Normal primary receiver FEC reject invalid/conflict/capacity | Game primary receiver FEC invalid/conflict/capacity |
|---|---|---|---|
| Normal Off UP | 2→1 | —→— | —→— |
| Normal Off DOWN | 0→0 | —→— | —→— |
| Normal Fixed6 UP | 2→2 | 0/0/0→0/0/0 | —→— |
| Normal Fixed6 DOWN | 0→0 | 10129/2541/0→11422/2521/0 | —→— |
| Normal Auto UP | 1→0 | 0/0/0→0/0/0 | —→— |
| Normal Auto DOWN | 0→0 | 9749/2975/0→9572/2892/0 | —→— |
| Game2 Off UP | 0→0 | —→— | —→— |
| Game2 Off DOWN | 0→0 | —→— | —→— |
| Game2 Fixed6 UP | 0→0 | —→— | 0/15/0→0/29/0 |
| Game2 Fixed6 DOWN | 0→0 | —→— | 9197/6541/0→8555/6963/0 |
| Game4 Off UP | 0→0 | —→— | —→— |
| Game4 Off DOWN | 0→0 | —→— | —→— |

Normal Auto UP client actual receiver profile effective 5 on Linux side in both arms, DOWN server effective profile6 in both; actual per-role readbacks and FEC proof remain in original logs. Normal Fixed6/Auto sender Elastic refused/evicted both zero and source peak ≤279/actual capacity, D1 protected served=0 across both directions. Remaining end-to-end loss therefore cannot be explained by D's source isolation refusing voice (other-stage delivery pressure remains). DOWN Android FEC decoder_rejected: Fixed6 12670→13943 (invalid 10129→11422, conflict 2541→2521); Auto 12724→12464 (invalid 9749→9572, conflict 2975→2892). TUN failed=0; receiver capacity rejects=0; kernel UDP socket overflow counters zero. These are concrete aggregate non-source evidence, not sequence attribution or proof of a codec math error. Normal Fixed6 UP client RAW recovery 2/2 on both arms; Auto UP 1/1→0; all normal DOWN 0; all tested Game raw lane recovery 0. Normal Off UP sender queue peaked 1054→1055 and D admitted/served5961, despite aggregate source refusal/eviction 0; RAW reopens2→1 and processing differences mean cannot attribute all voice delta solely to D.

Game2 Fixed6 UP and Game4 Off UP have the strongest client sender real D protection evidence: large dramatic primary voice loss reduction with same offered workload, actual source protected 5987 and 5976 served respectively, and real source Elastic refusals/evictions materially changed. Game2 Fixed6 UP TCP +23% with increased guest use; Game4 Off UP TCP -6.8% with similar CPU; Game2 Fixed6 echo p99 worsened 115→147ms, Game4 Off p99 improved 197→176ms. Other Game valid directions source protection executes but does not guarantee large end-to-end quality improvements; Game4 Off DOWN small voice loss worsens, Game2 Fixed6 DOWN essentially unchanged. D source activity in all six successful Game directional pairs is confirmed (not necessarily source pressure drops in DOWN). Overall seven source-active pairs, five dormant. No all-mode quality parity claim, no default recommendation based solely on non-D end-to-end variations.

## Game4 Fixed original overload is a real negative outcome

First UP D1 arm reached actual protected TLS Native Game4 Fixed6, 4 lanes and active source D. Actual app sent 6000 voice/240000 tiny bulk; voice echo returned 4948 (17.53% **roundtrip** loss, no independent origin terminal set), Ping50/60. D client admitted/served5978, reclaimed752, server admitted/served4951, invariant_errors0 and consistent true; client Elastic refused34975 and evicted19243. App TCP streams accepted85.13MB and75.19MB yet both EOF=false / ConnectionResetException (both stopped progress near 50s). Independent origin terminal report absent because it did not complete within 20 seconds after app finished; we cannot qualify full delivery or reconstruct primary voice/high UDP loss. Overload guest two cores near99.8% busy, system+IRQ/softIRQ ~73%/93%; host three cores96–97%. Client Health accepted10/failed0/blocked0; all four RAW lanes recovery0; server Health accepted11/failed1. Native actual client FEC source323636/parity copied358826, RX conflict19155, invalid21869; server conflict8751. Multi-lane late arrival after recovery can cause conflict, insufficient to call codec math wrong or prove unique TCP reset cause. Native Stop and owned route/TUN cleanup were observed. This is not erased by lighter follow-up.

Following three Game4 Fixed legs never reached TUN/authenticated D: actual Android `V4_PUBLIC_ANDROID_PRE_TUN_FAILED class=SCOPE_BIND` and “Android selected Network rejected socket binding: machine is not on the network”. Original fixture acquired handle432902426637 once and reused for every later leg; initial ordinary UID network wlan0/IP10.248.79.3/active=true/validated=false, DHCP only initial acquisition. First native Stop removed owned route/TUN. No post-stop actual ConnectivityManager handle receipt in original fixture; cannot prove whether Android/AVD default Network expired independently or product teardown affected it. No later valid traffic. Separate explicit lighter qualification uses fresh preleg active ordinary UID Network readback and same immutable product, 1 TCP +2kpps same-size bulk, not a rerun of a valid original pair or evidence that the previous overload succeeded. 
