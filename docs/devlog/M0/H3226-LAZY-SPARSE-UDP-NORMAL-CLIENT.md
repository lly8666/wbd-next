# H3226 — lazy sparse UDP admission, Normal client selection

Base H3223 at `91f42b825015d68ebb7391efe45e19d1ae5f9918`; separate development branch `experiment/h3226-sparse-udp`. H3221 already protects independent low-occupancy validated IPv4 UDP tuples from repeated bulk UDP on an existing admission-pressure denial/authorized eviction. No new seats, no TCP eviction, no same-flow reordering, no FEC grade or auth change. Does not solve external WAN bottleneck, does not claim total source capacity increase.

## Implementation

`crates/wbd-engine/src/v4_ingress_fair.rs` lazy exact occupancy (`a7642b45bc3f85a5a32508851372d0bce0c5592f`, blob `6a61a7a9664e41d654eaa42acede11366a5c9376`):
* No occupancy hash updates or map allocation while dormant. On original full/credit-pressure path, under the existing exact mailbox lock, rebuild once from existing Elastic queue before choosing/removing a candidate. Maintain exact occupancy until Elastic fully empties, then dormant. No newly rejected class or extra source quota.
* Original H3221 bounded tail-victim semantics unchanged; malformed/unknown/fragment conservatively excluded from extra policy, original authorized victim fallback unchanged. Existing FIFO survivors preserved.
* New activation/scanned counters, zero-errors and exact active occupancy witnesses, test includes two dormant→pressure→drain cycles; all 22 mailbox/unit tests pass both architectures.
* Final selector `crates/wbd-engine/src/v4_embedded_go.rs` `fbea1404d4b8123496a60b26d072137aa62a1cc1` blob `3b24be4bf4cb729ec43ecee5d4d1eaedf40001f7`: only shared-TUN Normal **client** Linux/Android unset enables, explicit1 opt-in, explicit0/other value disables. Server unaffected; Game remains opt-in only, Windows unchanged. Selection requires actual unset receipts (see below).

## Exact frozen baseline H3221 across modes

Run [51876053809](https://github.com/lly8666/wbd-next/actions/runs/51876053809), frozen `5c1927f86e02f1b29012a9dd229fcbada117591e`, 12/12 paired jobs 24/24 actual TCP exact EOF/UDP offered+socket-qualified/Stop. Normal Off 39.06kpps bulk plus distinct2M sparse and 4x5M TCP clean: CPU/GiB +1.89/+1.21% x64/ARM, no pressure. Normal weak Fixed50up250down GE20/100ms: no protection activation, mixed loss and CPU variation. Normal Auto source-pressure sparse loss x64 36.60→6.25%, ARM14.61→13.10%; TCP slightly lower (-1.02/-1.85%).
Game2 Fixed pressure sparse loss x64 50.79→13.81%, ARM43.75→19.82%, but bulk +1.66/+2.38pp and ping two fewer received each; Game4 Off clean network (client owner actually overloaded) sparse improves, but ping p99 worsens on both. Game4 Fixed weak no pressure: ARM ping 40→35/40. Game remain explicit opt-in; do not attribute weak-link random variation to a policy not activated.

## Lazy exact opt-in, Normal Linux same-host pairs

Build source `35c9852f239c2e6dd78986fae303d86a490a4e53`, runs [51876179538](https://github.com/lly8666/wbd-next/actions/runs/51876179538), [51876439111](https://github.com/lly8666/wbd-next/actions/runs/51876439111). Four platform native build jobs Linux and Android x64/ARM all PASS, 8/8 paired jobs, 16 real business legs, 100% TCP exact hashes/EOF, correct offers, socket0, Stop; all map consistency true/errors0. Paired arms below (off→lazy opt-in).

| Scenario | Arch | TCP Mbps | sparse UDP loss | bulk UDP loss | CPU sec/GiB | map activations |
|---|---|---:|---:|---:|---:|---:|
| Off clean 40M/128B bulk | x64 |20.010→20.010|0→0|0→0|272.84→275.66|0|
| Off clean 40M/128B bulk | ARM |20.010→20.010|0→0|0→0|192.95→195.26|0|
| Fixed weak GE20 | x64 |27.83→28.51|9.62→6.39|-|92.46→93.55|0|
| Fixed weak GE20 | ARM |28.30→28.05|8.29→8.79|-|62.86→63.04|0|
| Fixed 400M GE20 pressure | x64 |99.75→99.16|53.73→38.33|64.57→64.85|112.69→112.14|20|
| Fixed 400M GE20 pressure | ARM |158.53→156.41|14.43→14.95|20.94→21.23|64.34→64.89|26|
| Auto 400M GE20 pressure | x64 |92.81→101.63|55.61→44.99|66.37→62.27|121.17→110.73|19|
| Auto 400M GE20 pressure | ARM |96.33→104.43|45.73→8.48|65.98→64.29|122.40→114.37|6|

Normal clean UDP all zero and throughput unchanged, CPU/GiB +1.04/+1.20%, activations/scans0. Weak fixed (real 50M up/250M down, 100ms RTT, GE20) no activation both, so no fairness gain claim; CPU/GiB +1.18/+0.29%, TCP +2.44/−0.90%. Pressure Fixed ARM lower admission contention: only 5 newly admitted evictions +617 protected tails vs x64 3612+58834, so no guaranteed improvement in every case. Auto x64 p99 ping 254→383ms despite median197→161 and received39→40, not blanket no-latency-regression. Map does not by itself cure physical path saturation.

## Android exact real stock API36 runtime

Frozen same lazy candidate run [51876396755](https://github.com/lly8666/wbd-next/actions/runs/51876396755) Off/Auto PASS actual ordinary-app native TCP/UDP/Stop, client-only H3221 START/STOP consistent; initial Fixed artifact17882834287 actual normal-fixed4 ordinary app passed, two-end TCP SHA+EOF 65573/131101B and all four UDP hashes/echoes exact, client+server stop0 and TUN removed, activation0, native source/parity accepted. The endpoint's final FEC readback was **requested1/applied0/profile1/pending=true** at client Stop; Linux later confirmed requested1/applied1. Do not count initial Fixed qualification as PASS.
One strict frozen repeat using existing H3216 35s bounded still-live settle (no production change), branch `experiment/h3226-android-fixed-settle`, run [51877230632](https://github.com/lly8666/wbd-next/actions/runs/51877230632), artifact17883513312 PASS_SCOPED, both requested1/applied1/profile1/pending=false, actual app TCP hash+EOF and 4 UDP echo/hash qualified, client START/STOP map active=false/activations0/scans0/consistent=true/errors0; server no H3221 startup. No physical Android phone, cellular or representative phone CPU performance claim.

## Selected default receipt controls

Linux exact selector build source `a52547adbd734c6e5cb4b3c61571c85d0411ba4c`, run51877203280, both Linux native peer builds passed. Test-only harness path correction in replay [51877273368](https://github.com/lly8666/wbd-next/actions/runs/51877273368) uses same exact binary; original run erroneously invoked old explicit opt-in-only fixture, so exclude any false-negative default arms there. Replay explicitly unsets WBD_H3221_SPARSE_UDP_ADMISSION vs explicit0 and requires client-only START/STOP. Final Android+Linux selector identical Linux compiled condition; Android default exact source `78ffb7142c1d44a97fbf58450090468584234667`, run [51877648526](https://github.com/lly8666/wbd-next/actions/runs/51877648526), Android x64+ARM builds, one real API36 Fixed default-unset with original 35s settle and exact start/stop/ordinary app/terminal FEC gates. Linux replay two same-host paired jobs / four real exact legs all PASS: ARM Off clean 20.010→20.010 Mbps, both UDP 0 loss, all ping24/24, CPU/GiB197.28→196.59, unset activations0/scans0. x64 Fixed source pressure sparse46.88→23.48%, bulk60.12→60.63%, TCP113.44→112.20M, CPU/GiB98.16→97.34, ping40/40 both and p99 231→283ms; unset activations44/scans10848/protect70251/sparse evictions3019/invariant errors0. All explicit0 arms and servers show no sparse startup; both unset clients live START/STOP. The two original erroneous fixture jobs were red after actual default arm because the old explicit-only witness expected no START; corrected immutable replay green. Android final default receipt PASS: run51877648526 four jobs SUCCESS, exact artifact17884239911 independently inspected `PASS_SCOPED` with source78ffb7142; Android client requested1/applied1/profile1/pending=false, server requested1/applied1/profile1; ordinary app TCP dual hash/EOF and 4 UDP echo/hash exact, owned Stop; client-only START/STOP, activation0/scans0/map consistent/zero invariant errors; peak47/19 seats, 0 refused/evicted. Two Android native ISA builds and one exact Linux peer build passed; candidate selected Linux+Android Normal client default only. Physical Android phone/real carrier throughput and pressured Android fairness not measured.

Final Android native artifacts: amd64 17884990020, arm64 17884437842; signed test APKs not releases. Final Linux unset structured evidence `docs/evidence/M0/20261226-H3226-LINUX-DEFAULT-UNSET.json`. Raw structured results: `docs/evidence/M0/20261226-H3226-FROZEN-SPARSE-MATRIX.json`, `docs/evidence/M0/20261226-H3226-LAZY-SPARSE-MATRIX.json`. All source/test references exact; no release/deployment.
