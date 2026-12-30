# H3348 Game server ready fairness actual ARM evidence

Product `9fff1bad69895118aff263c2911e8d8bed9b6aac`; Actions [52735867641](https://github.com/lly8666/wbd-next/actions/runs/52735867641); five completed strict actual jobs, all 15 arms. A baseline, B round-robin only, C RR+low-water; FEC6, eight TCP download, mixed UDP/Ping/short. Existing selected H3319, paired DATA mechanism retained; H3342 enhancement and H3349 capacity changes off. Fixed offer exactly 160 Mbps. Same-runner within pairs, reverse order G2. Across jobs not compare absolute throughput. All arms exact service scope, physical source/repair, Stop, endpoint link and offer qualification. 

| scenario | arm | TCP Mb/s | min..max flow | Jain | all-flow active seconds | sum zero seconds | longest gap ms | short P99 ms | native CPU s | CPU s/unique TX GiB | voice max loss % | voice max RTT P99 ms |
|---|---|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| G2 GE0 ABC unlimited | A | 307.01 | 0.24..101.16 | 0.507122 | 5 | 325 | 18407.3 | 3112.4 | 118.67 | 10.30 | 0.000 | 1.57 |
| G2 GE0 ABC unlimited | B | 306.51 | 38.27..38.35 | 1.000000 | 60 | 0 | 15.5 | 27.0 | 118.59 | 10.31 | 0.000 | 1.44 |
| G2 GE0 ABC unlimited | C | 305.58 | 38.10..38.26 | 0.999998 | 60 | 0 | 19.2 | 31.8 | 118.41 | 10.33 | 0.000 | 1.52 |
| G2 GE0 CBA unlimited | A | 193.23 | 0.23..76.57 | 0.473914 | 4 | 329 | 17156.2 | 6738.6 | 115.42 | 15.78 | 0.000 | 2.87 |
| G2 GE0 CBA unlimited | B | 193.18 | 24.13..24.16 | 1.000000 | 60 | 0 | 35.0 | 48.8 | 116.05 | 15.87 | 0.000 | 3.04 |
| G2 GE0 CBA unlimited | C | 199.00 | 24.85..24.90 | 0.999999 | 60 | 0 | 27.1 | 46.1 | 116.71 | 15.50 | 0.000 | 2.68 |
| G4 GE0 ABC unlimited | A | 91.06 | 2.18..19.22 | 0.858341 | 2 | 278 | 31613.6 | 7185.0 | 114.32 | 16.13 | 0.000 | 4.24 |
| G4 GE0 ABC unlimited | B | 90.81 | 11.35..11.37 | 1.000000 | 60 | 0 | 72.7 | 92.1 | 113.62 | 16.08 | 0.000 | 4.26 |
| G4 GE0 ABC unlimited | C | 91.07 | 11.37..11.39 | 1.000000 | 60 | 0 | 111.2 | 115.0 | 113.46 | 16.00 | 0.000 | 4.42 |
| G2 GE0 ABC fixed160 | A | 160.00 | 20.00..20.00 | 1.000000 | 60 | 0 | 24.2 | 6.7 | 103.32 | 16.54 | 0.000 | 3.07 |
| G2 GE0 ABC fixed160 | B | 160.00 | 20.00..20.00 | 1.000000 | 60 | 0 | 14.0 | 7.7 | 104.32 | 16.70 | 0.000 | 3.20 |
| G2 GE0 ABC fixed160 | C | 160.00 | 20.00..20.00 | 1.000000 | 60 | 0 | 12.1 | 5.9 | 104.45 | 16.73 | 0.000 | 3.15 |
| G2 GE20 ABC unlimited | A | 163.30 | 19.35..21.47 | 0.998891 | 90 | 0 | 820.4 | 873.9 | 167.80 | 17.14 | 0.167 | 410.43 |
| G2 GE20 ABC unlimited | B | 161.88 | 19.62..21.39 | 0.999112 | 90 | 0 | 807.8 | 876.2 | 169.97 | 17.38 | 0.267 | 410.62 |
| G2 GE20 ABC unlimited | C | 158.36 | 19.22..20.71 | 0.999537 | 90 | 0 | 822.2 | 886.6 | 168.63 | 17.74 | 0.200 | 410.63 |

CPU normalization uses actual native client+server interface TX bytes (one direction counted at each sender; not double-count RX, not logical accepted bytes). For GE20 receiver bytes intentionally lower than sender bytes. No cross-host throughput averaging. P99 short 8 samples empirical near-upper quantile, max in raw receipts. G2 clean A suffered 325/329 aggregate zero receive seconds and min flow ~0.24Mbps; B restores ~equal rates without throughput loss. G4 A suffered 278 zero seconds; B restores all. Fixed160 is already evenly formed in A; B small CPU increase and gap improvement. GE20 A already has all-active flows; B small throughput decline, comparable RTT/gaps, client pair duplicate receipts lower. C has no consistent incremental advantage and worsens some short-tail/GE20 throughput. Select B only for Linux Game server, low-water remains opt-in; no ACK drain or BBR change.

## Per-flow/physical/CPU details

```json
[
 {
  "scenario": "G2 GE0 ABC unlimited",
  "arm": "A-base",
  "tcp": 307.0115728,
  "min": 0.24065013333333332,
  "max": 101.16339626666667,
  "jain": 0.5071220111442047,
  "active": 5,
  "zero": 325,
  "gap": 18407.342358,
  "short": 3112.443,
  "cpu": 118.67,
  "tx": 12373555520,
  "outerCPU": 10.2978438208907,
  "loss": 0,
  "voiceRTT": 1.57,
  "rates": [
   52.692274133333335,
   0.24210613333333333,
   87.24985013333334,
   0.24065013333333332,
   48.19245226666666,
   0.27968746666666666,
   101.16339626666667,
   16.951156266666665
  ],
  "flow_gaps": [
   18005.524288,
   18405.638499,
   18030.733244,
   18396.775064,
   13462.915921,
   18407.342358,
   10742.507955,
   18046.852054
  ],
  "physical": [
   [
    1834487,
    2304937
   ],
   [
    1834487,
    2304937
   ],
   [
    0,
    0
   ],
   [
    0,
    0
   ]
  ],
  "pair": [
   "H3302_PAIR_RX_STOP decoded=936 invalid=0 admitted=468 suppressed=416 rejected=52 tracked=468 capacity_fail_open=0 expired=438 recommit=0 live=30 peak=425 limit=32768 ttl_ms=2000 consistent=true carrier=game role=client generation=3"
  ],
  "service": [],
  "workerPeak": {
   "server:wbd-v4-server:2265": 0,
   "server:wbd-v4-server:2267": 1.0000018750035156,
   "server:wbd-v4-server:2268": 0,
   "server:wbd-v4-server:2269": 0,
   "server:wbd-v4-server:2270": 1.0000174853057306,
   "server:wbd-v4-server:2273": 0,
   "server:wbd-v4-shared-t:2281": 2.0001444104264325,
   "server:wbd-v4-server:2287": 0.9999964300127447,
   "server:wbd-v4-server:2308": 0,
   "server:wbd-route-link-:2313": 0,
   "server:wbd-idle-reclai:2324": 0,
   "server:wbd-v4-game-tx:2325": 84.99974746575027,
   "server:wbd-v4-game-rx-:2326": 8.999879410615778,
   "server:wbd-v4-game-rx-:2327": 10.000126031588376,
   "client:wbd-v4-client:2290": 0,
   "client:wbd-v4-client:2292": 1.0000126031588377,
   "client:wbd-v4-client:2293": 0,
   "client:wbd-v4-client:2294": 0,
   "client:wbd-v4-client:2295": 0,
   "client:wbd-v4-shared-t:2303": 6.000433231279298,
   "client:wbd-v4-client:2304": 0,
   "client:wbd-v4-client:2305": 0.9999866011795309,
   "client:wbd-v4-client:2306": 1.0000126031588377,
   "client:wbd-v4-client:2307": 0.9999866011795309,
   "client:wbd-route-link-:2317": 0,
   "client:wbd-idle-reclai:2333": 0,
   "client:wbd-v4-game-tx:2334": 48.00080545351551,
   "client:wbd-v4-game-rx-:2335": 29.00341062706928,
   "client:wbd-v4-game-rx-:2336": 22.000142296920377,
   "client:wbd-v4-client:2337": 0
  },
  "coresGE95": {
   "cpu0": 0,
   "cpu1": 59,
   "cpu2": 0,
   "cpu3": 0
  }
 },
 {
  "scenario": "G2 GE0 ABC unlimited",
  "arm": "B-base",
  "tcp": 306.5082048,
  "min": 38.26638186666667,
  "max": 38.35062506666667,
  "jain": 0.999999575957796,
  "active": 60,
  "zero": 0,
  "gap": 15.535216,
  "short": 27.034,
  "cpu": 118.59,
  "tx": 12349622186,
  "outerCPU": 10.310845221849121,
  "loss": 0,
  "voiceRTT": 1.44,
  "rates": [
   38.26638186666667,
   38.29914826666666,
   38.32289333333333,
   38.30753813333333,
   38.35062506666667,
   38.344832,
   38.30541706666667,
   38.31136906666667
  ],
  "flow_gaps": [
   15.190254,
   15.535216,
   15.381515,
   15.131396,
   15.518724,
   14.998737,
   15.126342,
   14.856431
  ],
  "physical": [
   [
    1830264,
    2299587
   ],
   [
    1830264,
    2299587
   ],
   [
    0,
    0
   ],
   [
    0,
    0
   ]
  ],
  "pair": [
   "H3302_PAIR_RX_STOP decoded=304 invalid=0 admitted=152 suppressed=152 rejected=0 tracked=152 capacity_fail_open=0 expired=148 recommit=0 live=4 peak=28 limit=32768 ttl_ms=2000 consistent=true carrier=game role=client generation=3"
  ],
  "service": [
   {
    "server": "true",
    "generation": 3,
    "lanes": 2,
    "rr": "true",
    "low": "false"
   },
   {
    "server": "true",
    "generation": 3,
    "lanes": 2,
    "rr": "true",
    "low": "false",
    "services": 26638,
    "low_services": 0
   }
  ],
  "workerPeak": {
   "server:wbd-v4-server:2846": 0,
   "server:wbd-v4-server:2848": 0.999999730000073,
   "server:wbd-v4-server:2849": 0,
   "server:wbd-v4-server:2850": 0,
   "server:wbd-v4-server:2851": 1.000005061025614,
   "server:wbd-v4-server:2854": 0,
   "server:wbd-v4-shared-t:2861": 2.0000018840017746,
   "server:wbd-v4-server:2867": 1.0000051740267704,
   "server:wbd-v4-server:2890": 0,
   "server:wbd-route-link-:2896": 0,
   "server:wbd-idle-reclai:2907": 0,
   "server:wbd-v4-game-tx:2908": 85.00296541345142,
   "server:wbd-v4-game-rx-:2909": 8.00056703218784,
   "server:wbd-v4-game-rx-:2910": 9.999981680033564,
   "client:wbd-v4-client:2871": 0,
   "client:wbd-v4-client:2873": 1.0000051740267704,
   "client:wbd-v4-client:2874": 0,
   "client:wbd-v4-client:2875": 0,
   "client:wbd-v4-client:2876": 0,
   "client:wbd-v4-shared-t:2884": 5.999978604076298,
   "client:wbd-v4-client:2885": 1.0000097960959624,
   "client:wbd-v4-client:2886": 0,
   "client:wbd-v4-client:2887": 1.0000039150153273,
   "client:wbd-v4-client:2888": 0,
   "client:wbd-v4-client:2889": 0,
   "client:wbd-v4-client:2891": 0,
   "client:wbd-route-link-:2900": 0,
   "client:wbd-idle-reclai:2916": 0,
   "client:wbd-v4-game-tx:2917": 48.00003792002995,
   "client:wbd-v4-game-rx-:2918": 29.000530390700316,
   "client:wbd-v4-game-rx-:2919": 22.000036036059026
  },
  "coresGE95": {
   "cpu0": 0,
   "cpu1": 59,
   "cpu2": 0,
   "cpu3": 0
  }
 },
 {
  "scenario": "G2 GE0 ABC unlimited",
  "arm": "C-base",
  "tcp": 305.5756512,
  "min": 38.10238186666667,
  "max": 38.2579248,
  "jain": 0.999998371577778,
  "active": 60,
  "zero": 0,
  "gap": 19.208513,
  "short": 31.786,
  "cpu": 118.41,
  "tx": 12312529795,
  "outerCPU": 10.326210088155161,
  "loss": 0,
  "voiceRTT": 1.522,
  "rates": [
   38.248173333333334,
   38.17630666666666,
   38.2579248,
   38.24364586666667,
   38.10238186666667,
   38.16516213333333,
   38.18684906666667,
   38.195207466666666
  ],
  "flow_gaps": [
   14.8456,
   14.888952,
   15.302651,
   15.310703,
   18.835156,
   19.208513,
   14.805806,
   15.038226
  ],
  "physical": [
   [
    1824539,
    2292428
   ],
   [
    1824539,
    2292428
   ],
   [
    0,
    0
   ],
   [
    0,
    0
   ]
  ],
  "pair": [
   "H3302_PAIR_RX_STOP decoded=412 invalid=0 admitted=206 suppressed=206 rejected=0 tracked=206 capacity_fail_open=0 expired=182 recommit=0 live=24 peak=71 limit=32768 ttl_ms=2000 consistent=true carrier=game role=client generation=3"
  ],
  "service": [
   {
    "server": "true",
    "generation": 3,
    "lanes": 2,
    "rr": "true",
    "low": "true"
   },
   {
    "server": "true",
    "generation": 3,
    "lanes": 2,
    "rr": "true",
    "low": "true",
    "services": 26609,
    "low_services": 17471
   }
  ],
  "workerPeak": {
   "server:wbd-v4-server:3437": 0,
   "server:wbd-v4-server:3439": 1.0000040680165487,
   "server:wbd-v4-server:3440": 0,
   "server:wbd-v4-server:3441": 0,
   "server:wbd-v4-server:3442": 0,
   "server:wbd-v4-server:3445": 0,
   "server:wbd-v4-shared-t:3452": 1.0000054280294635,
   "server:wbd-v4-server:3458": 1.0000018610034633,
   "server:wbd-v4-server:3480": 0,
   "server:wbd-route-link-:3486": 0,
   "server:wbd-idle-reclai:3497": 0,
   "server:wbd-v4-game-tx:3499": 85.00046138250438,
   "server:wbd-v4-game-rx-:3501": 8.000070944629137,
   "server:wbd-v4-game-rx-:3503": 10.000022960052716,
   "client:wbd-v4-client:3462": 0,
   "client:wbd-v4-client:3464": 0.9999981830033015,
   "client:wbd-v4-client:3465": 0,
   "client:wbd-v4-client:3466": 0,
   "client:wbd-v4-client:3467": 0,
   "client:wbd-v4-client:3472": 0,
   "client:wbd-v4-shared-t:3476": 5.999962788230787,
   "client:wbd-v4-client:3477": 0,
   "client:wbd-v4-client:3478": 0.9999936300405767,
   "client:wbd-v4-client:3479": 0.9999934720426146,
   "client:wbd-v4-client:3485": 0,
   "client:wbd-route-link-:3490": 0,
   "client:wbd-idle-reclai:3498": 0,
   "client:wbd-v4-game-tx:3500": 48.00030724996671,
   "client:wbd-v4-game-rx-:3502": 29.00025717428062,
   "client:wbd-v4-game-rx-:3504": 22.000119416648193
  },
  "coresGE95": {
   "cpu0": 0,
   "cpu1": 59,
   "cpu2": 0,
   "cpu3": 0
  }
 },
 {
  "scenario": "G2 GE0 CBA unlimited",
  "arm": "A-base",
  "tcp": 193.22764533333336,
  "min": 0.2267488,
  "max": 76.5739408,
  "jain": 0.4739139192788823,
  "active": 4,
  "zero": 329,
  "gap": 17156.215955,
  "short": 6738.579,
  "cpu": 115.42,
  "tx": 7854049196,
  "outerCPU": 15.779285083826206,
  "loss": 0,
  "voiceRTT": 2.87,
  "rates": [
   76.5739408,
   0.24140746666666668,
   27.7811232,
   18.878104533333335,
   49.732896,
   19.5642064,
   0.22921813333333332,
   0.2267488
  ],
  "flow_gaps": [
   12069.658127,
   17128.19884,
   12931.393963,
   17131.257994,
   17156.215955,
   17131.716644,
   17130.228012,
   17143.933811
  ],
  "physical": [
   [
    1169917,
    1476733
   ],
   [
    1169917,
    1476733
   ],
   [
    0,
    0
   ],
   [
    0,
    0
   ]
  ],
  "pair": [
   "H3302_PAIR_RX_STOP decoded=422 invalid=0 admitted=211 suppressed=211 rejected=0 tracked=211 capacity_fail_open=0 expired=188 recommit=0 live=23 peak=162 limit=32768 ttl_ms=2000 consistent=true carrier=game role=client generation=3"
  ],
  "service": [],
  "workerPeak": {
   "server:wbd-v4-server:3567": 0,
   "server:wbd-v4-server:3569": 1.9999977860024512,
   "server:wbd-v4-server:3570": 0,
   "server:wbd-v4-server:3571": 0,
   "server:wbd-v4-server:3572": 1.0000032460105366,
   "server:wbd-v4-server:3575": 0,
   "server:wbd-v4-shared-t:3582": 1.0000294688683886,
   "server:wbd-v4-server:3588": 1.0000277047675328,
   "server:wbd-v4-server:3610": 0,
   "server:wbd-route-link-:3616": 1.0000032460105366,
   "server:wbd-idle-reclai:3627": 0,
   "server:wbd-v4-game-tx:3628": 83.00244591607625,
   "server:wbd-v4-game-rx-:3629": 8.000235750947109,
   "server:wbd-v4-game-rx-:3630": 11.000022440045779,
   "client:wbd-v4-client:3590": 0,
   "client:wbd-v4-client:3593": 2.0000052540138022,
   "client:wbd-v4-client:3594": 0,
   "client:wbd-v4-client:3595": 0,
   "client:wbd-v4-client:3596": 0,
   "client:wbd-v4-client:3599": 0,
   "client:wbd-v4-shared-t:3605": 5.000056995649693,
   "client:wbd-v4-client:3606": 1.9999909260411688,
   "client:wbd-v4-client:3607": 1.0000113991299386,
   "client:wbd-v4-client:3608": 1.0000008690007551,
   "client:wbd-v4-client:3609": 0.999998848001327,
   "client:wbd-v4-client:3611": 0,
   "client:wbd-route-link-:3620": 0.9999999640000012,
   "client:wbd-idle-reclai:3636": 0,
   "client:wbd-v4-game-tx:3637": 53.00018528864777,
   "client:wbd-v4-game-rx-:3638": 23.999882184578354,
   "client:wbd-v4-game-rx-:3639": 18.999906729457866
  },
  "coresGE95": {
   "cpu0": 0,
   "cpu1": 59,
   "cpu2": 0,
   "cpu3": 0
  }
 },
 {
  "scenario": "G2 GE0 CBA unlimited",
  "arm": "B-base",
  "tcp": 193.17738186666668,
  "min": 24.127603733333334,
  "max": 24.163093333333332,
  "jain": 0.999999769520954,
  "active": 60,
  "zero": 0,
  "gap": 34.995445,
  "short": 48.819,
  "cpu": 116.05000000000001,
  "tx": 7854192487,
  "outerCPU": 15.865124120836946,
  "loss": 0,
  "voiceRTT": 3.039,
  "rates": [
   24.157837866666668,
   24.1455856,
   24.163093333333332,
   24.148751466666663,
   24.158186133333334,
   24.133904,
   24.127603733333334,
   24.142419733333334
  ],
  "flow_gaps": [
   24.632412,
   34.995445,
   24.202603,
   23.752346,
   24.006659,
   28.178341,
   28.269572,
   27.544463
  ],
  "physical": [
   [
    1168708,
    1475128
   ],
   [
    1168708,
    1475128
   ],
   [
    0,
    0
   ],
   [
    0,
    0
   ]
  ],
  "pair": [
   "H3302_PAIR_RX_STOP decoded=238 invalid=0 admitted=119 suppressed=119 rejected=0 tracked=119 capacity_fail_open=0 expired=118 recommit=0 live=1 peak=91 limit=32768 ttl_ms=2000 consistent=true carrier=game role=client generation=3"
  ],
  "service": [
   {
    "server": "true",
    "generation": 3,
    "lanes": 2,
    "rr": "true",
    "low": "false"
   },
   {
    "server": "true",
    "generation": 3,
    "lanes": 2,
    "rr": "true",
    "low": "false",
    "services": 20161,
    "low_services": 0
   }
  ],
  "workerPeak": {
   "server:wbd-v4-server:2984": 0,
   "server:wbd-v4-server:2986": 1.0000121841484517,
   "server:wbd-v4-server:2987": 0,
   "server:wbd-v4-server:2988": 0,
   "server:wbd-v4-server:2989": 0,
   "server:wbd-v4-server:2990": 1.9999959420082336,
   "server:wbd-v4-shared-t:2999": 1.9999975340030405,
   "server:wbd-v4-server:3005": 1.0000121841484517,
   "server:wbd-v4-server:3026": 0,
   "server:wbd-route-link-:3033": 0.9999979710041168,
   "server:wbd-idle-reclai:3043": 0,
   "server:wbd-v4-game-tx:3044": 83.00101128432149,
   "server:wbd-v4-game-rx-:3045": 9.001325688243387,
   "server:wbd-v4-game-rx-:3046": 10.999952337206524,
   "client:wbd-v4-client:3008": 0,
   "client:wbd-v4-client:3010": 1.9999854721055308,
   "client:wbd-v4-client:3011": 0,
   "client:wbd-v4-client:3012": 0,
   "client:wbd-v4-client:3013": 0,
   "client:wbd-v4-shared-t:3021": 5.002317578736546,
   "client:wbd-v4-client:3022": 1.000001664002769,
   "client:wbd-v4-client:3023": 0,
   "client:wbd-v4-client:3024": 1.0004635157473092,
   "client:wbd-v4-client:3025": 0.9999972220077172,
   "client:wbd-v4-client:3027": 0,
   "client:wbd-v4-client:3028": 1.000006560043034,
   "client:wbd-route-link-:3037": 1.0000069170478452,
   "client:wbd-idle-reclai:3053": 0,
   "client:wbd-v4-game-tx:3054": 54.00795412946032,
   "client:wbd-v4-game-rx-:3055": 24.00353516864903,
   "client:wbd-v4-game-rx-:3056": 18.000474708519015
  },
  "coresGE95": {
   "cpu0": 0,
   "cpu1": 59,
   "cpu2": 0,
   "cpu3": 0
  }
 },
 {
  "scenario": "G2 GE0 CBA unlimited",
  "arm": "C-base",
  "tcp": 198.99949413333331,
  "min": 24.849274933333334,
  "max": 24.8981728,
  "jain": 0.9999993679193762,
  "active": 60,
  "zero": 0,
  "gap": 27.09765,
  "short": 46.12,
  "cpu": 116.71,
  "tx": 8085447735,
  "outerCPU": 15.499006658168694,
  "loss": 0,
  "voiceRTT": 2.678,
  "rates": [
   24.857490666666667,
   24.868698133333332,
   24.849274933333334,
   24.849449066666665,
   24.8981728,
   24.888421333333334,
   24.897824533333335,
   24.89016266666667
  ],
  "flow_gaps": [
   23.115152,
   22.086579,
   22.620044,
   22.900259,
   27.09765,
   23.135618,
   23.898273,
   25.425296
  ],
  "physical": [
   [
    1202195,
    1517004
   ],
   [
    1202195,
    1517004
   ],
   [
    0,
    0
   ],
   [
    0,
    0
   ]
  ],
  "pair": [
   "H3302_PAIR_RX_STOP decoded=234 invalid=0 admitted=117 suppressed=117 rejected=0 tracked=117 capacity_fail_open=0 expired=116 recommit=0 live=1 peak=84 limit=32768 ttl_ms=2000 consistent=true carrier=game role=client generation=3"
  ],
  "service": [
   {
    "server": "true",
    "generation": 3,
    "lanes": 2,
    "rr": "true",
    "low": "true"
   },
   {
    "server": "true",
    "generation": 3,
    "lanes": 2,
    "rr": "true",
    "low": "true",
    "services": 20457,
    "low_services": 11380
   }
  ],
  "workerPeak": {
   "server:wbd-v4-server:2387": 0,
   "server:wbd-v4-server:2389": 1.0000116491357007,
   "server:wbd-v4-server:2390": 0,
   "server:wbd-v4-server:2391": 0,
   "server:wbd-v4-server:2392": 0,
   "server:wbd-v4-server:2393": 1.9999976060028657,
   "server:wbd-v4-shared-t:2403": 1.9999993280002257,
   "server:wbd-v4-server:2409": 0.9999988030014328,
   "server:wbd-v4-server:2431": 0,
   "server:wbd-route-link-:2437": 0,
   "server:wbd-idle-reclai:2448": 0,
   "server:wbd-v4-game-tx:2449": 83.03103135340977,
   "server:wbd-v4-game-rx-:2450": 8.999950617270963,
   "server:wbd-v4-game-rx-:2451": 10.001147291612705,
   "client:wbd-v4-client:2412": 0,
   "client:wbd-v4-client:2414": 2.000001040000541,
   "client:wbd-v4-client:2415": 0,
   "client:wbd-v4-client:2416": 1.0000053900290522,
   "client:wbd-v4-client:2417": 0,
   "client:wbd-v4-client:2420": 0,
   "client:wbd-v4-shared-t:2426": 5.0005736458063526,
   "client:wbd-v4-client:2427": 1.9999993280002257,
   "client:wbd-v4-client:2428": 1.0000788542174974,
   "client:wbd-v4-client:2429": 0,
   "client:wbd-v4-client:2430": 0,
   "client:wbd-v4-client:2435": 1.0000760497831298,
   "client:wbd-route-link-:2441": 1.0000048310233387,
   "client:wbd-idle-reclai:2455": 0,
   "client:wbd-v4-game-tx:2456": 54.99969821665589,
   "client:wbd-v4-game-rx-:2457": 24.00275349987049,
   "client:wbd-v4-game-rx-:2458": 18.999961867076532
  },
  "coresGE95": {
   "cpu0": 0,
   "cpu1": 59,
   "cpu2": 0,
   "cpu3": 0
  }
 },
 {
  "scenario": "G4 GE0 ABC unlimited",
  "arm": "A-base",
  "tcp": 91.06252746666667,
  "min": 2.183457066666667,
  "max": 19.222817066666668,
  "jain": 0.8583414563877384,
  "active": 2,
  "zero": 278,
  "gap": 31613.640907,
  "short": 7184.965,
  "cpu": 114.32,
  "tx": 7608810093,
  "outerCPU": 16.132636222923797,
  "loss": 0,
  "voiceRTT": 4.244,
  "rates": [
   9.6321776,
   13.555251199999999,
   9.6916032,
   11.979949333333334,
   2.183457066666667,
   9.958274666666666,
   19.222817066666668,
   14.838997333333333
  ],
  "flow_gaps": [
   30769.779377,
   17404.861789,
   12795.111447,
   31613.640907,
   30061.60332,
   17420.973119,
   21081.162856,
   17441.126849
  ],
  "physical": [
   [
    575245,
    736653
   ],
   [
    574902,
    736263
   ],
   [
    574437,
    735640
   ],
   [
    573976,
    735114
   ]
  ],
  "pair": [
   "H3302_PAIR_RX_STOP decoded=1107 invalid=0 admitted=555 suppressed=550 rejected=2 tracked=555 capacity_fail_open=0 expired=551 recommit=0 live=4 peak=246 limit=32768 ttl_ms=2000 consistent=true carrier=game role=client generation=5"
  ],
  "service": [],
  "workerPeak": {
   "server:wbd-v4-server:2371": 0,
   "server:wbd-v4-server:2373": 2.000022068243501,
   "server:wbd-v4-server:2374": 0,
   "server:wbd-v4-server:2375": 0,
   "server:wbd-v4-server:2376": 1.0000360993031128,
   "server:wbd-v4-server:2379": 0,
   "server:wbd-v4-shared-t:2387": 2.0000047400112337,
   "server:wbd-v4-server:2393": 1.0000201884075637,
   "server:wbd-v4-server:2417": 0,
   "server:wbd-route-link-:2426": 0,
   "server:wbd-idle-reclai:2444": 0,
   "server:wbd-v4-game-tx:2445": 83.01722159055008,
   "server:wbd-v4-game-rx-:2446": 6.999976788076971,
   "server:wbd-v4-game-rx-:2447": 5.000044310392679,
   "server:wbd-v4-game-rx-:2448": 5.000106157253825,
   "server:wbd-v4-game-rx-:2449": 5.000030845190284,
   "client:wbd-v4-client:2397": 0,
   "client:wbd-v4-client:2399": 2.0000403768151274,
   "client:wbd-v4-client:2400": 0,
   "client:wbd-v4-client:2401": 1.0000193063727287,
   "client:wbd-v4-client:2402": 0,
   "client:wbd-v4-client:2405": 1.000052849792953,
   "client:wbd-v4-shared-t:2411": 3.000622467128316,
   "client:wbd-v4-client:2412": 0,
   "client:wbd-v4-client:2413": 1.0000183363362152,
   "client:wbd-v4-client:2414": 1.0000193063727287,
   "client:wbd-v4-client:2415": 1.0000360993031128,
   "client:wbd-v4-client:2416": 1.0000110341217505,
   "client:wbd-v4-client:2422": 1.0000171782950888,
   "client:wbd-route-link-:2429": 1.000274497328106,
   "client:wbd-idle-reclai:2453": 0,
   "client:wbd-v4-game-tx:2454": 53.00191326306497,
   "client:wbd-v4-game-rx-:2455": 14.003842962593481,
   "client:wbd-v4-game-rx-:2456": 10.000494424444344,
   "client:wbd-v4-game-rx-:2457": 10.000097900958451,
   "client:wbd-v4-game-rx-:2458": 10.000098280965906
  },
  "coresGE95": {
   "cpu0": 0,
   "cpu1": 59,
   "cpu2": 0,
   "cpu3": 0
  }
 },
 {
  "scenario": "G4 GE0 ABC unlimited",
  "arm": "B-base",
  "tcp": 90.80577120000001,
  "min": 11.345074133333332,
  "max": 11.366381333333335,
  "jain": 0.9999996175066845,
  "active": 60,
  "zero": 0,
  "gap": 72.671391,
  "short": 92.144,
  "cpu": 113.62,
  "tx": 7588560166,
  "outerCPU": 16.076639490780575,
  "loss": 0,
  "voiceRTT": 4.257,
  "rates": [
   11.3468784,
   11.353115733333333,
   11.366381333333335,
   11.3454224,
   11.345833599999999,
   11.345074133333332,
   11.356187199999999,
   11.3468784
  ],
  "flow_gaps": [
   55.548842,
   55.176483,
   58.13346,
   65.818955,
   72.671391,
   59.957122,
   56.323547,
   55.638934
  ],
  "physical": [
   [
    572839,
    733507
   ],
   [
    572232,
    732791
   ],
   [
    571390,
    731621
   ],
   [
    571131,
    731380
   ]
  ],
  "pair": [
   "H3302_PAIR_RX_STOP decoded=1341 invalid=0 admitted=673 suppressed=668 rejected=0 tracked=673 capacity_fail_open=0 expired=671 recommit=0 live=2 peak=210 limit=32768 ttl_ms=2000 consistent=true carrier=game role=client generation=5"
  ],
  "service": [
   {
    "server": "true",
    "generation": 5,
    "lanes": 4,
    "rr": "true",
    "low": "false"
   },
   {
    "server": "true",
    "generation": 5,
    "lanes": 4,
    "rr": "true",
    "low": "false",
    "services": 21245,
    "low_services": 0
   }
  ],
  "workerPeak": {
   "server:wbd-v4-server:3067": 0,
   "server:wbd-v4-server:3069": 1.0000265917071,
   "server:wbd-v4-server:3070": 1.000005625031641,
   "server:wbd-v4-server:3071": 0,
   "server:wbd-v4-server:3072": 0,
   "server:wbd-v4-server:3075": 0,
   "server:wbd-v4-shared-t:3082": 1.0000480343071838,
   "server:wbd-v4-server:3088": 2.000024516300521,
   "server:wbd-v4-server:3112": 0,
   "server:wbd-route-link-:3121": 0.9999961100151321,
   "server:wbd-idle-reclai:3138": 0,
   "server:wbd-v4-game-tx:3139": 83.00343576121647,
   "server:wbd-v4-game-rx-:3140": 6.0001727449733275,
   "server:wbd-v4-game-rx-:3141": 4.999935790824574,
   "server:wbd-v4-game-rx-:3142": 4.999952210456773,
   "server:wbd-v4-game-rx-:3143": 5.0002069735672565,
   "client:wbd-v4-client:3091": 0,
   "client:wbd-v4-client:3093": 2.000112228297242,
   "client:wbd-v4-client:3094": 0,
   "client:wbd-v4-client:3095": 1.0000134151799647,
   "client:wbd-v4-client:3096": 0,
   "client:wbd-v4-client:3099": 1.000005625031641,
   "client:wbd-v4-shared-t:3105": 3.000168342445863,
   "client:wbd-v4-client:3106": 0,
   "client:wbd-v4-client:3107": 1.0000480343071838,
   "client:wbd-v4-client:3108": 1.0000265917071,
   "client:wbd-v4-client:3109": 1.000042060769034,
   "client:wbd-v4-client:3110": 1.0000413947134512,
   "client:wbd-v4-client:3111": 1.0000122581502604,
   "client:wbd-v4-client:3117": 1.000028790828888,
   "client:wbd-route-link-:3124": 1.0000159092531002,
   "client:wbd-idle-reclai:3150": 0,
   "client:wbd-v4-game-tx:3151": 52.999591320151325,
   "client:wbd-v4-game-rx-:3152": 14.000138755375206,
   "client:wbd-v4-game-rx-:3153": 10.000153352351658,
   "client:wbd-v4-game-rx-:3154": 10.00056114148621,
   "client:wbd-v4-game-rx-:3155": 9.000259117459992
  },
  "coresGE95": {
   "cpu0": 0,
   "cpu1": 59,
   "cpu2": 0,
   "cpu3": 0
  }
 },
 {
  "scenario": "G4 GE0 ABC unlimited",
  "arm": "C-base",
  "tcp": 91.0651312,
  "min": 11.3709088,
  "max": 11.392595733333332,
  "jain": 0.9999996038209603,
  "active": 60,
  "zero": 0,
  "gap": 111.20581,
  "short": 115.007,
  "cpu": 113.46000000000001,
  "tx": 7614989424,
  "outerCPU": 15.998281884290114,
  "loss": 0,
  "voiceRTT": 4.418,
  "rates": [
   11.383098133333332,
   11.3771776,
   11.387688533333334,
   11.392595733333332,
   11.392247466666667,
   11.3774944,
   11.3709088,
   11.383920533333333
  ],
  "flow_gaps": [
   76.432311,
   78.826271,
   72.717747,
   62.539234,
   69.825797,
   52.186661,
   111.20581,
   62.238798
  ],
  "physical": [
   [
    575358,
    736458
   ],
   [
    575069,
    736106
   ],
   [
    574579,
    735563
   ],
   [
    574097,
    734943
   ]
  ],
  "pair": [
   "H3302_PAIR_RX_STOP decoded=1182 invalid=0 admitted=592 suppressed=590 rejected=0 tracked=592 capacity_fail_open=0 expired=586 recommit=0 live=6 peak=324 limit=32768 ttl_ms=2000 consistent=true carrier=game role=client generation=5"
  ],
  "service": [
   {
    "server": "true",
    "generation": 5,
    "lanes": 4,
    "rr": "true",
    "low": "true"
   },
   {
    "server": "true",
    "generation": 5,
    "lanes": 4,
    "rr": "true",
    "low": "true",
    "services": 20808,
    "low_services": 4835
   }
  ],
  "workerPeak": {
   "server:wbd-v4-server:3837": 0,
   "server:wbd-v4-server:3839": 1.0000353332483944,
   "server:wbd-v4-server:3840": 0,
   "server:wbd-v4-server:3841": 0,
   "server:wbd-v4-server:3842": 1.0000069380481362,
   "server:wbd-v4-server:3845": 0,
   "server:wbd-v4-shared-t:3852": 1.0000536438775114,
   "server:wbd-v4-server:3859": 2.00006105386373,
   "server:wbd-v4-server:3883": 0,
   "server:wbd-route-link-:3891": 0.9999951500235224,
   "server:wbd-idle-reclai:3909": 0,
   "server:wbd-v4-game-tx:3912": 83.00137483477276,
   "server:wbd-v4-game-rx-:3913": 7.0000028420011535,
   "server:wbd-v4-game-rx-:3915": 5.000029835178027,
   "server:wbd-v4-game-rx-:3916": 5.000082821371853,
   "server:wbd-v4-game-rx-:3918": 5.000127783265629,
   "client:wbd-v4-client:3862": 0,
   "client:wbd-v4-client:3864": 2.0000247963074247,
   "client:wbd-v4-client:3865": 0,
   "client:wbd-v4-client:3866": 1.0000001770000313,
   "client:wbd-v4-client:3867": 0,
   "client:wbd-v4-shared-t:3875": 4.000049592614849,
   "client:wbd-v4-client:3876": 1.000005958035498,
   "client:wbd-v4-client:3877": 0.9999995940001648,
   "client:wbd-v4-client:3878": 1.0000536438775114,
   "client:wbd-v4-client:3879": 0.9999981080035797,
   "client:wbd-v4-client:3880": 1.0000123981537123,
   "client:wbd-v4-client:3881": 1.0000043790191757,
   "client:wbd-v4-client:3882": 1.0000444879790922,
   "client:wbd-route-link-:3894": 1.000003563012695,
   "client:wbd-idle-reclai:3910": 0,
   "client:wbd-v4-game-tx:3911": 52.00064470399304,
   "client:wbd-v4-game-rx-:3914": 14.00009170060064,
   "client:wbd-v4-game-rx-:3917": 10.000255566531258,
   "client:wbd-v4-game-rx-:3919": 10.000536438775113,
   "client:wbd-v4-game-rx-:3920": 10.00008935079835
  },
  "coresGE95": {
   "cpu0": 0,
   "cpu1": 59,
   "cpu2": 0,
   "cpu3": 0
  }
 },
 {
  "scenario": "G2 GE0 ABC fixed160",
  "arm": "A-base",
  "tcp": 160,
  "min": 20,
  "max": 20,
  "jain": 1,
  "active": 60,
  "zero": 0,
  "gap": 24.195526,
  "short": 6.661,
  "cpu": 103.32,
  "tx": 6706769248,
  "outerCPU": 16.54134817427373,
  "loss": 0,
  "voiceRTT": 3.067,
  "rates": [
   20,
   20,
   20,
   20,
   20,
   20,
   20,
   20
  ],
  "flow_gaps": [
   23.435176,
   17.546613,
   22.62803,
   13.854875,
   11.20313,
   14.322729,
   24.195526,
   22.947353
  ],
  "physical": [
   [
    1005082,
    1266903
   ],
   [
    1005082,
    1266903
   ],
   [
    0,
    0
   ],
   [
    0,
    0
   ]
  ],
  "pair": [
   "H3302_PAIR_RX_STOP decoded=74 invalid=0 admitted=37 suppressed=37 rejected=0 tracked=37 capacity_fail_open=0 expired=35 recommit=0 live=2 peak=16 limit=32768 ttl_ms=2000 consistent=true carrier=game role=client generation=3"
  ],
  "service": [],
  "workerPeak": {
   "server:wbd-v4-server:2370": 0,
   "server:wbd-v4-server:2372": 1.000005473029954,
   "server:wbd-v4-server:2373": 0,
   "server:wbd-v4-server:2374": 0,
   "server:wbd-v4-server:2375": 0,
   "server:wbd-v4-server:2376": 1.0003660839684283,
   "server:wbd-v4-shared-t:2386": 1.0003660839684283,
   "server:wbd-v4-server:2392": 1.0003660839684283,
   "server:wbd-v4-server:2414": 0,
   "server:wbd-route-link-:2420": 0.9999984850022954,
   "server:wbd-idle-reclai:2431": 0,
   "server:wbd-v4-game-tx:2433": 72.99995824402389,
   "server:wbd-v4-game-rx-:2435": 8.000195676786058,
   "server:wbd-v4-game-rx-:2437": 9.000487376391431,
   "client:wbd-v4-client:2395": 0,
   "client:wbd-v4-client:2397": 1.9999913760371866,
   "client:wbd-v4-client:2398": 0,
   "client:wbd-v4-client:2399": 0,
   "client:wbd-v4-client:2400": 0,
   "client:wbd-v4-shared-t:2408": 5.000270764661907,
   "client:wbd-v4-client:2409": 1.0000050170251704,
   "client:wbd-v4-client:2410": 0,
   "client:wbd-v4-client:2411": 1.0000541529323812,
   "client:wbd-v4-client:2412": 1.0000227685183936,
   "client:wbd-v4-client:2413": 1.0000244595982573,
   "client:wbd-v4-client:2415": 0,
   "client:wbd-route-link-:2424": 0.9999979330042724,
   "client:wbd-idle-reclai:2432": 0,
   "client:wbd-v4-game-tx:2434": 51.001247439511125,
   "client:wbd-v4-game-rx-:2436": 21.007687763336993,
   "client:wbd-v4-game-rx-:2438": 17.00622342746328
  },
  "coresGE95": {
   "cpu0": 0,
   "cpu1": 0,
   "cpu2": 0,
   "cpu3": 0
  }
 },
 {
  "scenario": "G2 GE0 ABC fixed160",
  "arm": "B-base",
  "tcp": 160,
  "min": 20,
  "max": 20,
  "jain": 1,
  "active": 60,
  "zero": 0,
  "gap": 13.96017,
  "short": 7.72,
  "cpu": 104.32,
  "tx": 6707500452,
  "outerCPU": 16.69962572216909,
  "loss": 0,
  "voiceRTT": 3.196,
  "rates": [
   20,
   20,
   20,
   20,
   20,
   20,
   20,
   20
  ],
  "flow_gaps": [
   13.614829,
   12.064971,
   11.999307,
   13.96017,
   10.938044,
   12.359081,
   13.047972,
   12.209249
  ],
  "physical": [
   [
    1005020,
    1267625
   ],
   [
    1005020,
    1267625
   ],
   [
    0,
    0
   ],
   [
    0,
    0
   ]
  ],
  "pair": [
   "H3302_PAIR_RX_STOP decoded=52 invalid=0 admitted=26 suppressed=26 rejected=0 tracked=26 capacity_fail_open=0 expired=23 recommit=0 live=3 peak=8 limit=32768 ttl_ms=2000 consistent=true carrier=game role=client generation=3"
  ],
  "service": [
   {
    "server": "true",
    "generation": 3,
    "lanes": 2,
    "rr": "true",
    "low": "false"
   },
   {
    "server": "true",
    "generation": 3,
    "lanes": 2,
    "rr": "true",
    "low": "false",
    "services": 103774,
    "low_services": 0
   }
  ],
  "workerPeak": {
   "server:wbd-v4-server:2962": 0,
   "server:wbd-v4-server:2964": 1.0000104811098525,
   "server:wbd-v4-server:2965": 0,
   "server:wbd-v4-server:2966": 0,
   "server:wbd-v4-server:2967": 0,
   "server:wbd-v4-server:2968": 1.0001064753357902,
   "server:wbd-v4-shared-t:2977": 2.0000220042420906,
   "server:wbd-v4-server:2983": 1.0000058140338028,
   "server:wbd-v4-server:3005": 0,
   "server:wbd-route-link-:3011": 0,
   "server:wbd-idle-reclai:3022": 0,
   "server:wbd-v4-game-tx:3023": 74.00080076266505,
   "server:wbd-v4-game-rx-:3024": 8.000851802686322,
   "server:wbd-v4-game-rx-:3025": 10.000228735231861,
   "client:wbd-v4-client:2986": 0,
   "client:wbd-v4-client:2988": 1.0005924237581116,
   "client:wbd-v4-client:2989": 0,
   "client:wbd-v4-client:2990": 0.9999851632201334,
   "client:wbd-v4-client:2991": 0,
   "client:wbd-v4-shared-t:2999": 5.000764201783024,
   "client:wbd-v4-client:3000": 1.0000058140338028,
   "client:wbd-v4-client:3001": 1.0000150882276513,
   "client:wbd-v4-client:3002": 1.0000044750200257,
   "client:wbd-v4-client:3003": 1.0000006510004238,
   "client:wbd-v4-client:3004": 1.0000110021210453,
   "client:wbd-v4-client:3006": 0,
   "client:wbd-route-link-:3015": 0.999942776274742,
   "client:wbd-idle-reclai:3031": 0,
   "client:wbd-v4-game-tx:3032": 50.00019110073039,
   "client:wbd-v4-game-rx-:3033": 21.998741078044326,
   "client:wbd-v4-game-rx-:3034": 17.000183958990622
  },
  "coresGE95": {
   "cpu0": 0,
   "cpu1": 0,
   "cpu2": 0,
   "cpu3": 0
  }
 },
 {
  "scenario": "G2 GE0 ABC fixed160",
  "arm": "C-base",
  "tcp": 159.99971146666667,
  "min": 19.999711466666664,
  "max": 20,
  "jain": 0.9999999999772359,
  "active": 60,
  "zero": 0,
  "gap": 12.119117,
  "short": 5.921,
  "cpu": 104.45,
  "tx": 6705232359,
  "outerCPU": 16.726092029646843,
  "loss": 0,
  "voiceRTT": 3.154,
  "rates": [
   20,
   20,
   20,
   19.999711466666664,
   20,
   20,
   20,
   20
  ],
  "flow_gaps": [
   11.279723,
   12.119117,
   10.758959,
   11.842392,
   11.498223,
   10.444553,
   11.205818,
   12.049896
  ],
  "physical": [
   [
    1004715,
    1265664
   ],
   [
    1004715,
    1265664
   ],
   [
    0,
    0
   ],
   [
    0,
    0
   ]
  ],
  "pair": [
   "H3302_PAIR_RX_STOP decoded=22 invalid=0 admitted=11 suppressed=11 rejected=0 tracked=11 capacity_fail_open=0 expired=8 recommit=0 live=3 peak=3 limit=32768 ttl_ms=2000 consistent=true carrier=game role=client generation=3"
  ],
  "service": [
   {
    "server": "true",
    "generation": 3,
    "lanes": 2,
    "rr": "true",
    "low": "true"
   },
   {
    "server": "true",
    "generation": 3,
    "lanes": 2,
    "rr": "true",
    "low": "true",
    "services": 166767,
    "low_services": 79667
   }
  ],
  "workerPeak": {
   "server:wbd-v4-server:3542": 0,
   "server:wbd-v4-server:3544": 1.0007685231743069,
   "server:wbd-v4-server:3545": 0,
   "server:wbd-v4-server:3546": 0,
   "server:wbd-v4-server:3547": 1.000079360297557,
   "server:wbd-v4-server:3550": 0,
   "server:wbd-v4-shared-t:3557": 2.000070188463124,
   "server:wbd-v4-server:3563": 1.0000188643558572,
   "server:wbd-v4-server:3586": 0,
   "server:wbd-route-link-:3592": 1.0000010100010202,
   "server:wbd-idle-reclai:3603": 0,
   "server:wbd-v4-game-tx:3604": 75.0158248883235,
   "server:wbd-v4-game-rx-:3605": 8.002237985897516,
   "server:wbd-v4-game-rx-:3606": 9.999937540390121,
   "client:wbd-v4-client:3567": 0,
   "client:wbd-v4-client:3569": 1.9999825321525644,
   "client:wbd-v4-client:3570": 1.000015222231713,
   "client:wbd-v4-client:3571": 0,
   "client:wbd-v4-client:3572": 0,
   "client:wbd-v4-shared-t:3580": 5.000175471157809,
   "client:wbd-v4-client:3581": 1.0000004820002324,
   "client:wbd-v4-client:3582": 1.0000108171170088,
   "client:wbd-v4-client:3583": 1.0000448970156515,
   "client:wbd-v4-client:3584": 0,
   "client:wbd-v4-client:3585": 0,
   "client:wbd-v4-client:3590": 0,
   "client:wbd-route-link-:3596": 1.0000000210000004,
   "client:wbd-idle-reclai:3612": 0,
   "client:wbd-v4-game-tx:3613": 49.01033892703801,
   "client:wbd-v4-game-rx-:3614": 21.001666566248698,
   "client:wbd-v4-game-rx-:3615": 17.00006854427637
  },
  "coresGE95": {
   "cpu0": 0,
   "cpu1": 0,
   "cpu2": 0,
   "cpu3": 0
  }
 },
 {
  "scenario": "G2 GE20 ABC unlimited",
  "arm": "A-base",
  "tcp": 163.30444995555555,
  "min": 19.35274968888889,
  "max": 21.47293848888889,
  "jain": 0.9988905823558348,
  "active": 90,
  "zero": 0,
  "gap": 820.41107,
  "short": 873.863,
  "cpu": 167.8,
  "tx": 10509464494,
  "outerCPU": 17.143963726226374,
  "loss": 0.16666666666666666,
  "voiceRTT": 410.431,
  "rates": [
   21.344972622222222,
   19.35274968888889,
   20.47753671111111,
   20.065086222222224,
   20.328396444444444,
   21.47293848888889,
   20.515601422222222,
   19.747168355555555
  ],
  "flow_gaps": [
   820.41107,
   813.76127,
   808.041867,
   805.345405,
   807.58599,
   699.919089,
   808.428599,
   799.475645
  ],
  "physical": [
   [
    1479159,
    1865637
   ],
   [
    1479159,
    1865637
   ],
   [
    0,
    0
   ],
   [
    0,
    0
   ]
  ],
  "pair": [
   "H3302_PAIR_RX_STOP decoded=432 invalid=0 admitted=216 suppressed=216 rejected=0 tracked=216 capacity_fail_open=0 expired=213 recommit=0 live=3 peak=117 limit=32768 ttl_ms=2000 consistent=true carrier=game role=client generation=3"
  ],
  "service": [],
  "workerPeak": {
   "server:wbd-v4-server:2403": 0,
   "server:wbd-v4-server:2405": 1.000069944891946,
   "server:wbd-v4-server:2406": 0,
   "server:wbd-v4-server:2407": 0,
   "server:wbd-v4-server:2408": 0.9999977440050896,
   "server:wbd-v4-server:2409": 1.9999131157745984,
   "server:wbd-v4-shared-t:2419": 2.000012522078401,
   "server:wbd-v4-server:2425": 1.000012120146896,
   "server:wbd-v4-server:2447": 0,
   "server:wbd-route-link-:2453": 1.000286071813678,
   "server:wbd-idle-reclai:2464": 0,
   "server:wbd-v4-game-tx:2465": 80.99437016232439,
   "server:wbd-v4-game-rx-:2466": 11.00483166033564,
   "server:wbd-v4-game-rx-:2467": 13.005710144033028,
   "client:wbd-v4-client:2428": 0,
   "client:wbd-v4-client:2430": 2.000059371762451,
   "client:wbd-v4-client:2431": 1.0000062610392004,
   "client:wbd-v4-client:2432": 0,
   "client:wbd-v4-client:2433": 0,
   "client:wbd-v4-client:2437": 0,
   "client:wbd-v4-shared-t:2442": 6.000027084122258,
   "client:wbd-v4-client:2443": 1.0004392418486945,
   "client:wbd-v4-client:2444": 1.0000542229399678,
   "client:wbd-v4-client:2445": 1.000073139348973,
   "client:wbd-v4-client:2446": 0.9999959740162085,
   "client:wbd-v4-client:2449": 1.0002070928785805,
   "client:wbd-route-link-:2457": 1.0000699018859323,
   "client:wbd-idle-reclai:2471": 0,
   "client:wbd-v4-game-tx:2472": 54.99612761266254,
   "client:wbd-v4-game-rx-:2473": 21.00010563053132,
   "client:wbd-v4-game-rx-:2474": 19.004951150868873
  },
  "coresGE95": {
   "cpu0": 0,
   "cpu1": 86,
   "cpu2": 0,
   "cpu3": 0
  }
 },
 {
  "scenario": "G2 GE20 ABC unlimited",
  "arm": "B-base",
  "tcp": 161.8814727111111,
  "min": 19.624875199999998,
  "max": 21.38799733333333,
  "jain": 0.9991115751435966,
  "active": 90,
  "zero": 0,
  "gap": 807.786896,
  "short": 876.232,
  "cpu": 169.97,
  "tx": 10499770135,
  "outerCPU": 17.381704121018835,
  "loss": 0.26666666666666666,
  "voiceRTT": 410.622,
  "rates": [
   19.7777872,
   20.11955768888889,
   20.063831288888892,
   20.086970311111113,
   21.07210168888889,
   19.624875199999998,
   21.38799733333333,
   19.748352
  ],
  "flow_gaps": [
   806.76273,
   697.960604,
   807.786896,
   801.682935,
   501.74685,
   796.256953,
   806.874766,
   702.887844
  ],
  "physical": [
   [
    1467276,
    1850291
   ],
   [
    1467276,
    1850291
   ],
   [
    0,
    0
   ],
   [
    0,
    0
   ]
  ],
  "pair": [
   "H3302_PAIR_RX_STOP decoded=186 invalid=0 admitted=93 suppressed=93 rejected=0 tracked=93 capacity_fail_open=0 expired=79 recommit=0 live=14 peak=21 limit=32768 ttl_ms=2000 consistent=true carrier=game role=client generation=3"
  ],
  "service": [
   {
    "server": "true",
    "generation": 3,
    "lanes": 2,
    "rr": "true",
    "low": "false"
   },
   {
    "server": "true",
    "generation": 3,
    "lanes": 2,
    "rr": "true",
    "low": "false",
    "services": 30264,
    "low_services": 0
   }
  ],
  "workerPeak": {
   "server:wbd-v4-server:3082": 0,
   "server:wbd-v4-server:3084": 1.0003927551960827,
   "server:wbd-v4-server:3085": 0,
   "server:wbd-v4-server:3086": 0,
   "server:wbd-v4-server:3087": 1.0000764568452023,
   "server:wbd-v4-server:3090": 0,
   "server:wbd-v4-shared-t:3097": 2.0001074897767155,
   "server:wbd-v4-server:3103": 1.0000304139249787,
   "server:wbd-v4-server:3125": 0,
   "server:wbd-route-link-:3131": 1.0000030650093943,
   "server:wbd-idle-reclai:3142": 0,
   "server:wbd-v4-game-tx:3143": 78.0002754189725,
   "server:wbd-v4-game-rx-:3144": 11.999963904108577,
   "server:wbd-v4-game-rx-:3145": 13.999954388148604,
   "client:wbd-v4-client:3106": 0,
   "client:wbd-v4-client:3108": 1.9999450335106987,
   "client:wbd-v4-client:3109": 0,
   "client:wbd-v4-client:3110": 1.0000309499578703,
   "client:wbd-v4-client:3111": 0,
   "client:wbd-v4-shared-t:3119": 6.000034278195831,
   "client:wbd-v4-client:3120": 1.0001727118242232,
   "client:wbd-v4-client:3121": 1.0000932126877953,
   "client:wbd-v4-client:3122": 1.9999045865520804,
   "client:wbd-v4-client:3123": 0,
   "client:wbd-v4-client:3124": 1.0000013640018603,
   "client:wbd-v4-client:3130": 0,
   "client:wbd-route-link-:3135": 1.0000537448883577,
   "client:wbd-idle-reclai:3150": 0,
   "client:wbd-v4-game-tx:3151": 56.00011816024932,
   "client:wbd-v4-game-rx-:3152": 20.003454236484465,
   "client:wbd-v4-game-rx-:3153": 19.000092511450436
  },
  "coresGE95": {
   "cpu0": 0,
   "cpu1": 86,
   "cpu2": 0,
   "cpu3": 0
  }
 },
 {
  "scenario": "G2 GE20 ABC unlimited",
  "arm": "C-base",
  "tcp": 158.35726684444447,
  "min": 19.218734755555555,
  "max": 20.710834844444445,
  "jain": 0.9995367147108006,
  "active": 90,
  "zero": 0,
  "gap": 822.239073,
  "short": 886.643,
  "cpu": 168.63,
  "tx": 10208701239,
  "outerCPU": 17.736348585597,
  "loss": 0.2,
  "voiceRTT": 410.627,
  "rates": [
   19.665260266666667,
   20.710834844444445,
   19.43733031111111,
   20.0434944,
   19.977101155555555,
   19.623587377777778,
   19.680923733333334,
   19.218734755555555
  ],
  "flow_gaps": [
   506.254317,
   800.902206,
   816.795967,
   822.239073,
   701.61555,
   600.309833,
   810.222736,
   803.885045
  ],
  "physical": [
   [
    1437308,
    1812803
   ],
   [
    1437308,
    1812803
   ],
   [
    0,
    0
   ],
   [
    0,
    0
   ]
  ],
  "pair": [
   "H3302_PAIR_RX_STOP decoded=228 invalid=0 admitted=114 suppressed=114 rejected=0 tracked=114 capacity_fail_open=0 expired=94 recommit=0 live=20 peak=36 limit=32768 ttl_ms=2000 consistent=true carrier=game role=client generation=3"
  ],
  "service": [
   {
    "server": "true",
    "generation": 3,
    "lanes": 2,
    "rr": "true",
    "low": "true"
   },
   {
    "server": "true",
    "generation": 3,
    "lanes": 2,
    "rr": "true",
    "low": "true",
    "services": 31496,
    "low_services": 7386
   }
  ],
  "workerPeak": {
   "server:wbd-v4-server:3798": 0,
   "server:wbd-v4-server:3800": 1.9999764522772507,
   "server:wbd-v4-server:3801": 0,
   "server:wbd-v4-server:3802": 0,
   "server:wbd-v4-server:3803": 0,
   "server:wbd-v4-server:3804": 1.0000665074229431,
   "server:wbd-v4-shared-t:3813": 2.000084287552046,
   "server:wbd-v4-server:3819": 2.000032416525407,
   "server:wbd-v4-server:3841": 0,
   "server:wbd-route-link-:3847": 1.0000213304549785,
   "server:wbd-idle-reclai:3858": 0,
   "server:wbd-v4-game-tx:3860": 80.99977012265241,
   "server:wbd-v4-game-rx-:3862": 11.999852053824029,
   "server:wbd-v4-game-rx-:3863": 13.004037961851763,
   "client:wbd-v4-client:3822": 0,
   "client:wbd-v4-client:3824": 2.00000498201241,
   "client:wbd-v4-client:3825": 0,
   "client:wbd-v4-client:3826": 0,
   "client:wbd-v4-client:3827": 0,
   "client:wbd-v4-shared-t:3835": 6.000021018073626,
   "client:wbd-v4-client:3836": 1.9999916000352798,
   "client:wbd-v4-client:3837": 1.0000438549231698,
   "client:wbd-v4-client:3838": 1.000005352028644,
   "client:wbd-v4-client:3839": 1.0000573102842805,
   "client:wbd-v4-client:3840": 1.0000622408736852,
   "client:wbd-v4-client:3842": 1.0000107521156067,
   "client:wbd-route-link-:3851": 1.0003106124501355,
   "client:wbd-idle-reclai:3859": 0,
   "client:wbd-v4-game-tx:3861": 55.002412020774344,
   "client:wbd-v4-game-rx-:3864": 20.00621224900271,
   "client:wbd-v4-game-rx-:3865": 18.00559102410244
  },
  "coresGE95": {
   "cpu0": 0,
   "cpu1": 86,
   "cpu2": 0,
   "cpu3": 0
  }
 }
]
```

## Exact raw compact Actions log lines
- Job 163216749689: blob `4d2a0dabe63074038d7aa576bf3692f5c45cb068` (523131 characters); path `docs/devlog/M0/evidence/H3348/job-163216749689.jsonl`.
- Job 163216749698: blob `6a9b2f62854cc40bd02d007f48583db3c62164bd` (502956 characters); path `docs/devlog/M0/evidence/H3348/job-163216749698.jsonl`.
- Job 163216749899: blob `869ae1185950d1553ca7b84e5bd9a723c0bf6714` (643910 characters); path `docs/devlog/M0/evidence/H3348/job-163216749899.jsonl`.
- Job 163216749917: blob `7882e3396d11e7eeb1529ab2ffa6a5b5a2f8c134` (556952 characters); path `docs/devlog/M0/evidence/H3348/job-163216749917.jsonl`.
- Job 163216750045: blob `aa048677d471dbe11cec7d509dcd2bd97ffc1c6a` (505570 characters); path `docs/devlog/M0/evidence/H3348/job-163216750045.jsonl`.
