# H3289 Linux D extension: actual sparse QoS in all targeted modes and both directions

## Immutable scope, source and raw result distinction

- Product **5c442db82eec378586dc5984f1a8d97c2531e489**, clean no-probe native [51974544085](https://github.com/lly8666/wbd-next/actions/runs/51974544085) 4/4 Linux x64/ARM and Android x64/ARM builds, actual manifests. Fixture **e67c3af58c3897ad7ea883adb6d28a41ebfbf060**, [51975413609](https://github.com/lly8666/wbd-next/actions/runs/51975413609). Six jobs/12 same-runner D0/D1 matched pairs/24 actual complete business arms.
- **Original Actions result is 0/6 jobs green (16/24 receipt qualification true).** Eight Game D1 legs have only server `d_state_exact=false`: fixture incorrectly required literal `OWNER_STOP reason=stop`. In actual Game server, client stop first releases current owner via `reason=handoff`, then logical retirement. Source [`v4_game_public_kernel.rs:862–872`](https://github.com/lly8666/wbd-next/blob/5c442db82eec378586dc5984f1a8d97c2531e489/crates/wbd-engine/src/v4_game_public_kernel.rs#L862-L872) explicitly turns isolation inactive in this handoff branch before returning NativeTcpRun to the logical owner; literal stop is the other worker exit at line1637. Every such raw trace shows matching START enabled1/witness1, OWNER_START enabled1 generation5 server carrier=gameN, OWNER_STOP same role/carrier/generation reason=handoff, aggregate D STOP consistent=true/invariant_errors=0/pending=0/ordinary_pending=0, original logical owner start/stop each1, shared TUN reader joined, native client+server exit0, L4 published==completed/pending0, namespace/TUN cleanup; no other witness flag failed. All actual workloads completed, no exception, no incomplete or discarded legitimate seed. **This report is an independent raw artifact audit, not an alteration of the original CI status and not an assertion of an all-green run. No rerun of valid samples.**
- D = only explicit WBD_H3288_SPARSE_ISOLATION=0/1 in both actual /proc environ, ordinary small-strict through original CLI; other experimental flags unset, no ACK/full-flow probes, no fixed bandwidth cap. Same runner per pair, source native owner pinned one logical CPU, other endpoint and generators on independent allocated logical CPUs; source core ≥95% per intervals recorded, not whole host assumption. 15s quiet prelude, 75s pressure, 10s recovery; real four unlimited TCP, 128B low rates UP50pps and DOWN100pps plus same-size high PPS bulk, large1152B 2kpps. Off24k/Fixed+Auto/Game2Off12k/Game2Fixed+Game4Off8k/Game4Fixed6k target small PPS. Direct 5pps echo bypasses WBD but traverses same WAN veth/25ms netem each direction; no rate/no injected loss. Shared monotonic time namespace verified, no cross-OS clock issue. Offer counting actual IDs, receiver socket drops, qdisc and CPU sampled. 24/24 arms direct 375/375 pressure, 0 deadline drops; actual bulk offers all within7% by pair; 24×4 TCP all hash+EOF exact, each flow 0 formal-window silent seconds, 24×8 short transactions within2s, all scope quality computed from actual accepted. All source queues unchanged in capacity: Normal1056, Game2 both160, Game4Off both128, Game4Fixed client160/server128. No extra slots.
- Already-qualified Normal server Off/Fixed6 not repeated. Auto and all four Game variants both directions newly tested. Selection uses actual quality, compare only within each pair; no cross-runner performance attribution.

## Raw artifacts and measured paired results

### Artifact 17923580283

#### auto DOWN — 1-auto-down, sequence 1→0

|D|TCP Mbps|TCP tail bytes|max TCP gap ms|source CPU s/GiB|source core≥95% intervals|small accepted/loss%|large accepted/loss%|short exact/2s/p99ms|Ping receive/sent|
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
|0|575.748|7185679|112.176|14.185|70/74|899520/56.7781|149988/36.7536|8/8/295.02|200/200|
|1|595.529|8907749|68.496|13.789|74/74|899712/61.9130|149980/41.3882|8/8/290.126|200/200|

|D/real voice direction|accepted/received/echoed|OWD P99/RTT P99 ms|OWD excess50/100/150ms missed|RTT excess50/100/150 missed|longest consecutive accepted missing/max receive gap ms|direct OWD P99|
|---|---:|---:|---:|---:|---:|---:|
|0/voice-up|3750/3750/3490|25.87/200.743|0/0/0|3388/1419/302|0/26.336|25.087|
|0/voice-down|7500/5342/5342|175.739/200.987|6804/3878/2220|6808/3891/2220|8/100.332|25.087|
|1/voice-up|3750/3750/3750|25.63/54.415|0/0/0|0/0/0|0/26.328|25.086|
|1/voice-down|7500/7500/7500|29.275/54.487|0/0/0|0/0/0|0/25.125|25.086|

D source: capacity1056, protected32, per-flow16, active epoch1/1, peak2, admitted12678, migrated1, reclaimed4752, refused0, served12679, invariant=0. Reverse endpoint protected32, admitted0, reclaimed0, refused0, served0, invariant=0. Original capacity exact both ends {"client":{"actual_credit_capacity_by_arm":[[1056],[1056]],"unchanged":true},"server":{"actual_credit_capacity_by_arm":[[1056],[1056]],"unchanged":true}}. Original D1 CI qualification=true; actual terminal server OWNER_STOP: `H3288_SPARSE_ISOLATION_OWNER_STOP generation=1 carrier=normal role=server reason=stop`.

Source loss attribution (refused Elastic + evicted vs actual all forward UDP missing + missing reverse voice echoes, counts include pre/post phases):
- D0: 568274 vs 568014+260=568274; exact.
  Source `WBD_M0_WORK_CREDIT_STOP capacity=1056 peak=1056 admitted=[542318, 210, 565420] served=[542318, 210, 496246] refused=[1438570, 0, 499100] udp_evicted=69174 pending=0 work=[1084636, 420, 1087357]`
  Actual source mode/driver/repair: `WBD_FEC_PRODUCT_PRESSURE mode=normal policy=FillFairGraded depth=2 profile=5`; `2026/12/26 16:32:31 V4_PUBLIC_MULTI_NATIVE_FEC_EFFECTIVE role=server mode=auto profile=0 requested=2 applied=2 pending=false`; `WBD_H3066_FIXED_REPAIR_STOP planned=4000125 generated=4000125 driver_copied=4000125 expired_pending_jobs=0 expired_flight_rows=0 pressure_jobs=0 stop_flight_rows=0 stop_queued_jobs=0`; `WBD_M0_ARCH_L4_STOP published=8621173 completed=8621173 full=0 kicks=298806 pending=0`.
- D1: 619113 vs 619113+0=619113; exact.
  Source `WBD_M0_WORK_CREDIT_STOP capacity=1056 peak=1056 admitted=[498480, 210, 518516] served=[498480, 210, 445591] refused=[1615028, 0, 546188] udp_evicted=72925 pending=0 work=[996960, 420, 979091]`
  Actual source mode/driver/repair: `WBD_FEC_PRODUCT_PRESSURE mode=normal policy=FillFairGraded depth=2 profile=5`; `2026/12/26 16:30:39 V4_PUBLIC_MULTI_NATIVE_FEC_EFFECTIVE role=server mode=auto profile=0 requested=2 applied=2 pending=false`; `WBD_H3066_FIXED_REPAIR_STOP planned=4099059 generated=4099059 driver_copied=4099059 expired_pending_jobs=0 expired_flight_rows=0 pressure_jobs=0 stop_flight_rows=0 stop_queued_jobs=0`; `WBD_M0_ARCH_L4_STOP published=8781080 completed=8781080 full=0 kicks=302867 pending=0`.

Receiver UDP socket drops and router qdisc drops0 each D arm. Original source and reverse owner closed, L4 copy completion and pending0; no RAW-recovery claim. Actual source lane/profile/auth evidence preserved (Game `auth_original_tls=1 original_M4=1`), Auto actual installed profile and FEC repair counts not forced to grade6.

#### game2-fec UP — 2-game2-fec-up, sequence 0→1

|D|TCP Mbps|TCP tail bytes|max TCP gap ms|source CPU s/GiB|source core≥95% intervals|small accepted/loss%|large accepted/loss%|short exact/2s/p99ms|Ping receive/sent|
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
|0|186.508|1887386|106.801|39.633|74/74|599984/0.2055|149992/0.1000|8/8/110.245|200/202|
|1|184.091|1869940|109.280|40.076|74/74|599952/0.2314|150000/0.0913|8/8/108.391|200/200|

|D/real voice direction|accepted/received/echoed|OWD P99/RTT P99 ms|OWD excess50/100/150ms missed|RTT excess50/100/150 missed|longest consecutive accepted missing/max receive gap ms|direct OWD P99|
|---|---:|---:|---:|---:|---:|---:|
|0/voice-up|3750/3748/3748|27.874/53.26|2/2/2|2/2/2|1/41.123|25.06|
|0/voice-down|7500/7500/7493|26.226/53.627|0/0/0|7/7/7|0/25.165|25.06|
|1/voice-up|3750/3750/3750|27.253/52.642|0/0/0|0/0/0|0/27.917|25.068|
|1/voice-down|7500/7500/7500|26.546/52.169|0/0/0|0/0/0|0/25.395|25.068|

D source: capacity160, protected32, per-flow16, active epoch1/1, peak2, admitted12725, migrated0, reclaimed20, refused0, served12725, invariant=0. Reverse endpoint protected32, admitted11732, reclaimed0, refused0, served11732, invariant=0. Original capacity exact both ends {"client":{"actual_credit_capacity_by_arm":[[160],[160]],"unchanged":true},"server":{"actual_credit_capacity_by_arm":[[160],[160]],"unchanged":true}}. Original D1 CI qualification=false; actual terminal server OWNER_STOP: `H3288_SPARSE_ISOLATION_OWNER_STOP generation=3 carrier=game2 role=server reason=handoff`.

Source loss attribution (refused Elastic + evicted vs actual all forward UDP missing + missing reverse voice echoes, counts include pre/post phases):
- D0: 1392 vs 1385+7=1392; exact.
  Source `WBD_M0_WORK_CREDIT_STOP capacity=160 peak=160 admitted=[408172, 1340620, 763777] served=[408172, 1340620, 763596] refused=[1048, 5700, 1211] udp_evicted=181 pending=0 work=[816370, 4021489, 1677037]`
  Actual source mode/driver/repair: `2026/12/26 16:32:34 V4_PUBLIC_GAME_FEC_APPLIED role=client lanes=2 mode=fixed profile=6 auth_original_tls=1 original_M4=1`; `WBD_M0_ARCH_L4_STOP published=9496236 completed=9496236 full=0 kicks=1961008 pending=0`.
- D1: 1525 vs 1525+0=1525; exact.
  Source `WBD_M0_WORK_CREDIT_STOP capacity=160 peak=160 admitted=[405602, 1323272, 763627] served=[405602, 1323272, 763439] refused=[1082, 5769, 1337] udp_evicted=188 pending=0 work=[811228, 3969443, 1676744]`
  Actual source mode/driver/repair: `2026/12/26 16:34:27 V4_PUBLIC_GAME_FEC_APPLIED role=client lanes=2 mode=fixed profile=6 auth_original_tls=1 original_M4=1`; `WBD_M0_ARCH_L4_STOP published=9416900 completed=9416900 full=0 kicks=1945394 pending=0`.

Receiver UDP socket drops and router qdisc drops0 each D arm. Original source and reverse owner closed, L4 copy completion and pending0; no RAW-recovery claim. Actual source lane/profile/auth evidence preserved (Game `auth_original_tls=1 original_M4=1`), Auto actual installed profile and FEC repair counts not forced to grade6.

### Artifact 17923515496

#### normal UP — 1-normal-up, sequence 0→1

|D|TCP Mbps|TCP tail bytes|max TCP gap ms|source CPU s/GiB|source core≥95% intervals|small accepted/loss%|large accepted/loss%|short exact/2s/p99ms|Ping receive/sent|
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
|0|496.441|7968529|52.020|15.622|74/74|1797776/0.0904|149908/0.0794|8/8/122.219|200/200|
|1|497.389|7405781|52.354|15.605|74/74|1798288/0.0609|149960/0.0500|8/8/123.64|200/200|

|D/real voice direction|accepted/received/echoed|OWD P99/RTT P99 ms|OWD excess50/100/150ms missed|RTT excess50/100/150 missed|longest consecutive accepted missing/max receive gap ms|direct OWD P99|
|---|---:|---:|---:|---:|---:|---:|
|0/voice-up|3750/3750/3750|26.631/52.299|0/0/0|0/0/0|0/25.645|25.137|
|0/voice-down|7500/7500/7500|25.637/51.819|0/0/0|0/0/0|0/25.225|25.137|
|1/voice-up|3750/3750/3750|26.055/51.439|0/0/0|0/0/0|0/26.565|25.12|
|1/voice-down|7500/7500/7500|25.622/51.46|0/0/0|0/0/0|0/25.275|25.12|

D source: capacity1056, protected32, per-flow16, active epoch1/1, peak1, admitted12726, migrated0, reclaimed5, refused0, served12726, invariant=0. Reverse endpoint protected32, admitted0, reclaimed0, refused0, served0, invariant=0. Original capacity exact both ends {"client":{"actual_credit_capacity_by_arm":[[1056],[1056]],"unchanged":true},"server":{"actual_credit_capacity_by_arm":[[1056],[1056]],"unchanged":true}}. Original D1 CI qualification=true; actual terminal server OWNER_STOP: `H3288_SPARSE_ISOLATION_OWNER_STOP generation=1 carrier=normal role=server reason=stop`.

Source loss attribution (refused Elastic + evicted vs actual all forward UDP missing + missing reverse voice echoes, counts include pre/post phases):
- D0: 1745 vs 1745+0=1745; exact.
  Source `WBD_M0_WORK_CREDIT_STOP capacity=1056 peak=1056 admitted=[362702, 3487332, 1961421] served=[362702, 3487332, 1960951] refused=[0, 350, 1275] udp_evicted=470 pending=0 work=[725428, 10461622, 4071694]`
  Actual source mode/driver/repair: `WBD_M0_ARCH_L4_STOP published=5457031 completed=5457031 full=0 kicks=195214 pending=0`.
- D1: 1171 vs 1171+0=1171; exact.
  Source `WBD_M0_WORK_CREDIT_STOP capacity=1056 peak=1056 admitted=[365404, 3493557, 1962674] served=[365404, 3493557, 1962088] refused=[3, 341, 585] udp_evicted=586 pending=0 work=[730832, 10480304, 4074064]`
  Actual source mode/driver/repair: `WBD_M0_ARCH_L4_STOP published=5464344 completed=5464344 full=0 kicks=195514 pending=0`.

Receiver UDP socket drops and router qdisc drops0 each D arm. Original source and reverse owner closed, L4 copy completion and pending0; no RAW-recovery claim. Actual source lane/profile/auth evidence preserved (Game `auth_original_tls=1 original_M4=1`), Auto actual installed profile and FEC repair counts not forced to grade6.

#### game2 DOWN — 2-game2-down, sequence 1→0

|D|TCP Mbps|TCP tail bytes|max TCP gap ms|source CPU s/GiB|source core≥95% intervals|small accepted/loss%|large accepted/loss%|short exact/2s/p99ms|Ping receive/sent|
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
|0|398.916|6786547|308.932|18.378|73/74|899552/0.0477|149952/0.0307|8/8/568.227|200/206|
|1|393.669|13968580|310.671|18.614|74/74|899344/0.0905|149960/0.0527|8/8/591.113|200/206|

|D/real voice direction|accepted/received/echoed|OWD P99/RTT P99 ms|OWD excess50/100/150ms missed|RTT excess50/100/150 missed|longest consecutive accepted missing/max receive gap ms|direct OWD P99|
|---|---:|---:|---:|---:|---:|---:|
|0/voice-up|3750/3750/3749|26.5/52.883|0/0/0|1/1/1|0/25.138|25.065|
|0/voice-down|7500/7499/7499|27.105/52.948|1/1/1|1/1/1|1/25.553|25.065|
|1/voice-up|3750/3750/3750|26.76/52.668|0/0/0|0/0/0|0/29.679|25.069|
|1/voice-down|7500/7500/7500|26.737/52.662|0/0/0|0/0/0|0/27.349|25.069|

D source: capacity160, protected32, per-flow16, active epoch1/1, peak2, admitted12660, migrated0, reclaimed5, refused0, served12660, invariant=0. Reverse endpoint protected32, admitted12708, reclaimed0, refused0, served12708, invariant=0. Original capacity exact both ends {"client":{"actual_credit_capacity_by_arm":[[160],[160]],"unchanged":true},"server":{"actual_credit_capacity_by_arm":[[160],[160]],"unchanged":true}}. Original D1 CI qualification=false; actual terminal server OWNER_STOP: `H3288_SPARSE_ISOLATION_OWNER_STOP generation=3 carrier=game2 role=server reason=handoff`.

Source loss attribution (refused Elastic + evicted vs actual all forward UDP missing + missing reverse voice echoes, counts include pre/post phases):
- D0: 477 vs 476+1=477; exact.
  Source `WBD_M0_WORK_CREDIT_STOP capacity=160 peak=160 admitted=[333681, 211, 1064086] served=[333681, 211, 1064039] refused=[12189, 0, 430] udp_evicted=47 pending=0 work=[667362, 422, 2277987]`
  Actual source mode/driver/repair: `2026/12/26 16:34:24 V4_PUBLIC_GAME_FEC_APPLIED role=server lanes=2 mode=off profile=0 auth_original_tls=1 original_M4=1`; `WBD_M0_ARCH_L4_STOP published=8108362 completed=8108362 full=0 kicks=801606 pending=0`.
- D1: 893 vs 893+0=893; exact.
  Source `WBD_M0_WORK_CREDIT_STOP capacity=160 peak=160 admitted=[348966, 211, 1063562] served=[348966, 211, 1063423] refused=[7784, 0, 754] udp_evicted=139 pending=0 work=[697932, 422, 2276730]`
  Actual source mode/driver/repair: `2026/12/26 16:32:30 V4_PUBLIC_GAME_FEC_APPLIED role=server lanes=2 mode=off profile=0 auth_original_tls=1 original_M4=1`; `WBD_M0_ARCH_L4_STOP published=8009327 completed=8009327 full=0 kicks=797773 pending=0`.

Receiver UDP socket drops and router qdisc drops0 each D arm. Original source and reverse owner closed, L4 copy completion and pending0; no RAW-recovery claim. Actual source lane/profile/auth evidence preserved (Game `auth_original_tls=1 original_M4=1`), Auto actual installed profile and FEC repair counts not forced to grade6.

### Artifact 17922867356

#### fixed UP — 1-fixed-up, sequence 1→0

|D|TCP Mbps|TCP tail bytes|max TCP gap ms|source CPU s/GiB|source core≥95% intervals|small accepted/loss%|large accepted/loss%|short exact/2s/p99ms|Ping receive/sent|
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
|0|151.390|5278745|74.015|46.420|74/74|899424/0.4332|149988/0.2820|8/8/188.019|200/200|
|1|150.595|5915494|67.417|46.645|74/74|899344/0.3945|149896/0.2962|8/8/207.052|200/200|

|D/real voice direction|accepted/received/echoed|OWD P99/RTT P99 ms|OWD excess50/100/150ms missed|RTT excess50/100/150 missed|longest consecutive accepted missing/max receive gap ms|direct OWD P99|
|---|---:|---:|---:|---:|---:|---:|
|0/voice-up|3750/3750/3750|34.78/60.428|0/0/0|0/0/0|0/43.804|25.175|
|0/voice-down|7500/7500/7500|26.71/60.535|0/0/0|0/0/0|0/25.315|25.175|
|1/voice-up|3750/3750/3750|27.075/52.894|0/0/0|0/0/0|0/26.063|25.176|
|1/voice-down|7500/7500/7500|26.328/52.755|0/0/0|0/0/0|0/25.370|25.176|

D source: capacity1056, protected32, per-flow16, active epoch1/1, peak2, admitted12729, migrated0, reclaimed25, refused0, served12729, invariant=0. Reverse endpoint protected32, admitted0, reclaimed0, refused0, served0, invariant=0. Original capacity exact both ends {"client":{"actual_credit_capacity_by_arm":[[1056],[1056]],"unchanged":true},"server":{"actual_credit_capacity_by_arm":[[1056],[1056]],"unchanged":true}}. Original D1 CI qualification=true; actual terminal server OWNER_STOP: `H3288_SPARSE_ISOLATION_OWNER_STOP generation=1 carrier=normal role=server reason=stop`.

Source loss attribution (refused Elastic + evicted vs actual all forward UDP missing + missing reverse voice echoes, counts include pre/post phases):
- D0: 4319 vs 4319+0=4319; exact.
  Source `WBD_M0_WORK_CREDIT_STOP capacity=1056 peak=1056 admitted=[279029, 1077093, 1061480] served=[279029, 1077093, 1060105] refused=[140, 288, 2944] udp_evicted=1375 pending=0 work=[558082, 3230939, 2269778]`
  Actual source mode/driver/repair: `WBD_FEC_PRODUCT_PRESSURE mode=normal policy=FillFairGraded depth=2 profile=6`; `WBD_H3066_FIXED_REPAIR_STOP planned=2673123 generated=2673123 driver_copied=2673123 expired_pending_jobs=0 expired_flight_rows=0 pressure_jobs=0 stop_flight_rows=0 stop_queued_jobs=0`; `WBD_M0_ARCH_L4_STOP published=4818995 completed=4818995 full=0 kicks=192397 pending=0`.
- D1: 3992 vs 3992+0=3992; exact.
  Source `WBD_M0_WORK_CREDIT_STOP capacity=1056 peak=1056 admitted=[279702, 1071954, 1061672] served=[279702, 1071954, 1060259] refused=[75, 170, 2579] udp_evicted=1413 pending=0 work=[559428, 3215503, 2269973]`
  Actual source mode/driver/repair: `WBD_FEC_PRODUCT_PRESSURE mode=normal policy=FillFairGraded depth=2 profile=6`; `WBD_H3066_FIXED_REPAIR_STOP planned=2666896 generated=2666896 driver_copied=2666896 expired_pending_jobs=0 expired_flight_rows=0 pressure_jobs=0 stop_flight_rows=0 stop_queued_jobs=0`; `WBD_M0_ARCH_L4_STOP published=4807877 completed=4807877 full=0 kicks=192441 pending=0`.

Receiver UDP socket drops and router qdisc drops0 each D arm. Original source and reverse owner closed, L4 copy completion and pending0; no RAW-recovery claim. Actual source lane/profile/auth evidence preserved (Game `auth_original_tls=1 original_M4=1`), Auto actual installed profile and FEC repair counts not forced to grade6.

#### game2 UP — 2-game2-up, sequence 0→1

|D|TCP Mbps|TCP tail bytes|max TCP gap ms|source CPU s/GiB|source core≥95% intervals|small accepted/loss%|large accepted/loss%|short exact/2s/p99ms|Ping receive/sent|
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
|0|183.695|1846436|107.362|39.308|74/74|899568/0.3057|149996/0.2013|8/8/109.11|200/200|
|1|181.645|1930651|97.393|39.780|74/74|899616/0.3232|149976/0.1940|8/8/110.089|200/202|

|D/real voice direction|accepted/received/echoed|OWD P99/RTT P99 ms|OWD excess50/100/150ms missed|RTT excess50/100/150 missed|longest consecutive accepted missing/max receive gap ms|direct OWD P99|
|---|---:|---:|---:|---:|---:|---:|
|0/voice-up|3750/3742/3742|28.021/53.58|8/8/8|8/8/8|1/41.101|25.121|
|0/voice-down|7500/7500/7479|26.355/53.78|0/0/0|21/21/21|0/25.357|25.121|
|1/voice-up|3750/3750/3750|26.352/52.303|0/0/0|0/0/0|0/29.338|25.119|
|1/voice-down|7500/7500/7500|26.152/51.835|0/0/0|0/0/0|0/26.277|25.119|

D source: capacity160, protected32, per-flow16, active epoch1/1, peak3, admitted12725, migrated0, reclaimed53, refused0, served12725, invariant=0. Reverse endpoint protected32, admitted12693, reclaimed0, refused0, served12693, invariant=0. Original capacity exact both ends {"client":{"actual_credit_capacity_by_arm":[[160],[160]],"unchanged":true},"server":{"actual_credit_capacity_by_arm":[[160],[160]],"unchanged":true}}. Original D1 CI qualification=false; actual terminal server OWNER_STOP: `H3288_SPARSE_ISOLATION_OWNER_STOP generation=3 carrier=game2 role=server reason=handoff`.

Source loss attribution (refused Elastic + evicted vs actual all forward UDP missing + missing reverse voice echoes, counts include pre/post phases):
- D0: 3081 vs 3060+21=3081; exact.
  Source `WBD_M0_WORK_CREDIT_STOP capacity=160 peak=160 admitted=[355839, 1305423, 1062024] served=[355839, 1305423, 1061495] refused=[1428, 5454, 2552] udp_evicted=529 pending=0 work=[711702, 3915902, 2272687]`
  Actual source mode/driver/repair: `2026/12/26 16:32:37 V4_PUBLIC_GAME_FEC_APPLIED role=client lanes=2 mode=off profile=0 auth_original_tls=1 original_M4=1`; `WBD_M0_ARCH_L4_STOP published=4753383 completed=4753383 full=0 kicks=696797 pending=0`.
- D1: 3199 vs 3199+0=3199; exact.
  Source `WBD_M0_WORK_CREDIT_STOP capacity=160 peak=160 admitted=[351673, 1290926, 1062091] served=[351673, 1290926, 1061405] refused=[1231, 5518, 2513] udp_evicted=686 pending=0 work=[703370, 3872408, 2272498]`
  Actual source mode/driver/repair: `2026/12/26 16:34:31 V4_PUBLIC_GAME_FEC_APPLIED role=client lanes=2 mode=off profile=0 auth_original_tls=1 original_M4=1`; `WBD_M0_ARCH_L4_STOP published=4723760 completed=4723760 full=0 kicks=692478 pending=0`.

Receiver UDP socket drops and router qdisc drops0 each D arm. Original source and reverse owner closed, L4 copy completion and pending0; no RAW-recovery claim. Actual source lane/profile/auth evidence preserved (Game `auth_original_tls=1 original_M4=1`), Auto actual installed profile and FEC repair counts not forced to grade6.

### Artifact 17922579828

#### game4 UP — 1-game4-up, sequence 1→0

|D|TCP Mbps|TCP tail bytes|max TCP gap ms|source CPU s/GiB|source core≥95% intervals|small accepted/loss%|large accepted/loss%|short exact/2s/p99ms|Ping receive/sent|
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
|0|110.930|1525467|119.448|61.026|74/74|599904/15.3641|149960/4.8246|8/8/118.927|200/205|
|1|110.502|1545996|161.393|60.970|74/74|599888/15.1420|149972/5.1183|8/8/116.186|200/203|

|D/real voice direction|accepted/received/echoed|OWD P99/RTT P99 ms|OWD excess50/100/150ms missed|RTT excess50/100/150 missed|longest consecutive accepted missing/max receive gap ms|direct OWD P99|
|---|---:|---:|---:|---:|---:|---:|
|0/voice-up|3750/3436/3434|30.562/56.399|323/315/314|325/317/316|2/62.861|25.09|
|0/voice-down|7500/7492/7177|25.864/56.663|8/8/8|361/332/323|1/27.683|25.09|
|1/voice-up|3750/3749/3749|30.568/57.087|11/1/1|11/1/1|1/59.688|25.111|
|1/voice-down|7500/7499/7492|25.863/58.517|1/1/1|48/15/8|1/25.286|25.111|

D source: capacity128, protected8, per-flow8, active epoch1/1, peak4, admitted12729, migrated0, reclaimed650, refused0, served12729, invariant=0. Reverse endpoint protected8, admitted12705, reclaimed0, refused1, served12705, invariant=0. Original capacity exact both ends {"client":{"actual_credit_capacity_by_arm":[[128],[128]],"unchanged":true},"server":{"actual_credit_capacity_by_arm":[[128],[128]],"unchanged":true}}. Original D1 CI qualification=false; actual terminal server OWNER_STOP: `H3288_SPARSE_ISOLATION_OWNER_STOP generation=5 carrier=game4 role=server reason=handoff`.

Source loss attribution (refused Elastic + evicted vs actual all forward UDP missing + missing reverse voice echoes, counts include pre/post phases):
- D0: 99683 vs 99719+315=100034; NOT exact: residual 351, no one-to-one cause claim.
  Source `WBD_M0_WORK_CREDIT_STOP capacity=128 peak=128 admitted=[236019, 788750, 703214] served=[236019, 788750, 665185] refused=[4472, 3158, 61654] udp_evicted=38029 pending=0 work=[472062, 2365902, 1473145]`
  Actual source mode/driver/repair: `2026/12/26 16:30:43 V4_PUBLIC_GAME_FEC_APPLIED role=client lanes=4 mode=off profile=0 auth_original_tls=1 original_M4=1`; `WBD_M0_ARCH_L4_STOP published=5790409 completed=5790409 full=0 kicks=791033 pending=0`.
- D1: 97954 vs 98512+7=98519; NOT exact: residual 565, no one-to-one cause claim.
  Source `WBD_M0_WORK_CREDIT_STOP capacity=128 peak=128 admitted=[239505, 785724, 704628] served=[239505, 785724, 666917] refused=[7161, 3442, 60243] udp_evicted=37711 pending=0 work=[479034, 2356829, 1476212]`
  Actual source mode/driver/repair: `2026/12/26 16:28:49 V4_PUBLIC_GAME_FEC_APPLIED role=client lanes=4 mode=off profile=0 auth_original_tls=1 original_M4=1`; `WBD_M0_ARCH_L4_STOP published=5763843 completed=5763843 full=0 kicks=787448 pending=0`.

Receiver UDP socket drops and router qdisc drops0 each D arm. Original source and reverse owner closed, L4 copy completion and pending0; no RAW-recovery claim. Actual source lane/profile/auth evidence preserved (Game `auth_original_tls=1 original_M4=1`), Auto actual installed profile and FEC repair counts not forced to grade6.

#### game4-fec DOWN — 2-game4-fec-down, sequence 0→1

|D|TCP Mbps|TCP tail bytes|max TCP gap ms|source CPU s/GiB|source core≥95% intervals|small accepted/loss%|large accepted/loss%|short exact/2s/p99ms|Ping receive/sent|
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
|0|68.359|4534364|371.007|94.630|74/74|449984/56.1358|149928/39.7051|8/8/162.797|200/200|
|1|68.205|4142062|306.523|95.843|74/74|449968/57.4412|149948/40.6147|8/8/169.53|200/200|

|D/real voice direction|accepted/received/echoed|OWD P99/RTT P99 ms|OWD excess50/100/150ms missed|RTT excess50/100/150 missed|longest consecutive accepted missing/max receive gap ms|direct OWD P99|
|---|---:|---:|---:|---:|---:|---:|
|0/voice-up|3750/3750/2689|29.149/86.71|0/0/0|1063/1061/1061|0/38.287|25.117|
|0/voice-down|7500/5184/5184|61.221/87.462|2316/2316/2316|2316/2316/2316|7/60.865|25.117|
|1/voice-up|3750/3750/3750|28.628/57.631|0/0/0|0/0/0|0/33.951|25.115|
|1/voice-down|7500/7500/7500|31.166/57.568|0/0/0|0/0/0|0/34.268|25.115|

D source: capacity128, protected8, per-flow8, active epoch1/1, peak5, admitted12726, migrated0, reclaimed3868, refused1, served12726, invariant=0. Reverse endpoint protected32, admitted12713, reclaimed0, refused0, served12713, invariant=0. Original capacity exact both ends {"client":{"actual_credit_capacity_by_arm":[[160],[160]],"unchanged":true},"server":{"actual_credit_capacity_by_arm":[[128],[128]],"unchanged":true}}. Original D1 CI qualification=false; actual terminal server OWNER_STOP: `H3288_SPARSE_ISOLATION_OWNER_STOP generation=5 carrier=game4 role=server reason=handoff`.

Source loss attribution (refused Elastic + evicted vs actual all forward UDP missing + missing reverse voice echoes, counts include pre/post phases):
- D0: 315508 vs 314447+1061=315508; exact.
  Source `WBD_M0_WORK_CREDIT_STOP capacity=128 peak=128 admitted=[247040, 210, 384507] served=[247040, 210, 299416] refused=[0, 0, 230417] udp_evicted=85091 pending=0 work=[494080, 420, 689234]`
  Actual source mode/driver/repair: `2026/12/26 16:32:37 V4_PUBLIC_GAME_FEC_APPLIED role=server lanes=4 mode=fixed profile=6 auth_original_tls=1 original_M4=1`; `WBD_M0_ARCH_L4_STOP published=6836894 completed=6836894 full=0 kicks=942904 pending=0`.
- D1: 319369 vs 319369+0=319369; exact.
  Source `WBD_M0_WORK_CREDIT_STOP capacity=128 peak=128 admitted=[246438, 210, 385183] served=[246438, 210, 295559] refused=[6, 0, 229745] udp_evicted=89624 pending=0 work=[492876, 420, 680168]`
  Actual source mode/driver/repair: `2026/12/26 16:34:30 V4_PUBLIC_GAME_FEC_APPLIED role=server lanes=4 mode=fixed profile=6 auth_original_tls=1 original_M4=1`; `WBD_M0_ARCH_L4_STOP published=6779719 completed=6779719 full=0 kicks=932971 pending=0`.

Receiver UDP socket drops and router qdisc drops0 each D arm. Original source and reverse owner closed, L4 copy completion and pending0; no RAW-recovery claim. Actual source lane/profile/auth evidence preserved (Game `auth_original_tls=1 original_M4=1`), Auto actual installed profile and FEC repair counts not forced to grade6.

### Artifact 17921949465

#### game4 DOWN — 1-game4-down, sequence 0→1

|D|TCP Mbps|TCP tail bytes|max TCP gap ms|source CPU s/GiB|source core≥95% intervals|small accepted/loss%|large accepted/loss%|short exact/2s/p99ms|Ping receive/sent|
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
|0|278.342|9100934|309.323|27.662|74/74|599936/0.7259|149984/0.7894|8/8/281.161|200/209|
|1|279.338|6248681|364.052|27.595|74/74|599888/0.4698|149972/0.4581|8/8/204.915|200/206|

|D/real voice direction|accepted/received/echoed|OWD P99/RTT P99 ms|OWD excess50/100/150ms missed|RTT excess50/100/150 missed|longest consecutive accepted missing/max receive gap ms|direct OWD P99|
|---|---:|---:|---:|---:|---:|---:|
|0/voice-up|3750/3728/3705|28.242/104.933|22/22/22|295/45/45|2/60.202|25.112|
|0/voice-down|7500/7439/7398|79.688/105.316|660/61/61|698/102/102|2/54.110|25.112|
|1/voice-up|3750/3730/3728|28.154/104.124|20/20/20|186/22/22|1/40.934|25.128|
|1/voice-down|7500/7489/7466|78.382/103.932|273/11/11|296/34/34|2/43.879|25.128|

D source: capacity128, protected8, per-flow8, active epoch1/1, peak4, admitted12709, migrated0, reclaimed16, refused0, served12709, invariant=0. Reverse endpoint protected8, admitted12663, reclaimed0, refused43, served12663, invariant=0. Original capacity exact both ends {"client":{"actual_credit_capacity_by_arm":[[128],[128]],"unchanged":true},"server":{"actual_credit_capacity_by_arm":[[128],[128]],"unchanged":true}}. Original D1 CI qualification=false; actual terminal server OWNER_STOP: `H3288_SPARSE_ISOLATION_OWNER_STOP generation=5 carrier=game4 role=server reason=handoff`.

Source loss attribution (refused Elastic + evicted vs actual all forward UDP missing + missing reverse voice echoes, counts include pre/post phases):
- D0: 2161 vs 5600+23=5623; NOT exact: residual 3462, no one-to-one cause claim.
  Source `WBD_M0_WORK_CREDIT_STOP capacity=128 peak=128 admitted=[353344, 210, 763370] served=[353344, 210, 762749] refused=[112, 0, 1540] udp_evicted=621 pending=0 work=[706688, 420, 1675090]`
  Actual source mode/driver/repair: `2026/12/26 16:28:50 V4_PUBLIC_GAME_FEC_APPLIED role=server lanes=4 mode=off profile=0 auth_original_tls=1 original_M4=1`; `WBD_M0_ARCH_L4_STOP published=6022698 completed=6022698 full=0 kicks=655474 pending=0`.
- D1: 1565 vs 3516+2=3518; NOT exact: residual 1953, no one-to-one cause claim.
  Source `WBD_M0_WORK_CREDIT_STOP capacity=128 peak=128 admitted=[346450, 211, 763882] served=[346450, 211, 763287] refused=[515, 0, 970] udp_evicted=595 pending=0 work=[692900, 422, 1676283]`
  Actual source mode/driver/repair: `2026/12/26 16:30:45 V4_PUBLIC_GAME_FEC_APPLIED role=server lanes=4 mode=off profile=0 auth_original_tls=1 original_M4=1`; `WBD_M0_ARCH_L4_STOP published=6170248 completed=6170248 full=0 kicks=672041 pending=0`.

Receiver UDP socket drops and router qdisc drops0 each D arm. Original source and reverse owner closed, L4 copy completion and pending0; no RAW-recovery claim. Actual source lane/profile/auth evidence preserved (Game `auth_original_tls=1 original_M4=1`), Auto actual installed profile and FEC repair counts not forced to grade6.

#### game4-fec UP — 2-game4-fec-up, sequence 1→0

|D|TCP Mbps|TCP tail bytes|max TCP gap ms|source CPU s/GiB|source core≥95% intervals|small accepted/loss%|large accepted/loss%|short exact/2s/p99ms|Ping receive/sent|
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
|0|41.824|1181848|56.909|139.986|74/74|449984/40.2354|149932/20.9508|8/8/116.101|200/200|
|1|40.207|1396480|57.096|144.993|74/74|450000/43.5518|149988/22.6838|8/8/117.745|200/200|

|D/real voice direction|accepted/received/echoed|OWD P99/RTT P99 ms|OWD excess50/100/150ms missed|RTT excess50/100/150 missed|longest consecutive accepted missing/max receive gap ms|direct OWD P99|
|---|---:|---:|---:|---:|---:|---:|
|0/voice-up|3750/3075/3075|60.789/86.488|675/675/675|675/675/675|4/102.733|25.123|
|0/voice-down|7500/7500/6493|25.83/85.933|0/0/0|1007/1007/1007|0/28.797|25.123|
|1/voice-up|3750/3749/3749|28.425/54.175|1/1/1|1/1/1|1/35.642|25.126|
|1/voice-down|7500/7500/7500|25.864/54.148|0/0/0|0/0/0|0/30.970|25.126|

D source: capacity160, protected32, per-flow16, active epoch1/1, peak4, admitted12727, migrated1, reclaimed2353, refused0, served12728, invariant=0. Reverse endpoint protected8, admitted11722, reclaimed0, refused0, served11722, invariant=0. Original capacity exact both ends {"client":{"actual_credit_capacity_by_arm":[[160],[160]],"unchanged":true},"server":{"actual_credit_capacity_by_arm":[[128],[128]],"unchanged":true}}. Original D1 CI qualification=false; actual terminal server OWNER_STOP: `H3288_SPARSE_ISOLATION_OWNER_STOP generation=5 carrier=game4 role=server reason=handoff`.

Source loss attribution (refused Elastic + evicted vs actual all forward UDP missing + missing reverse voice echoes, counts include pre/post phases):
- D0: 214147 vs 213140+1007=214147; exact.
  Source `WBD_M0_WORK_CREDIT_STOP capacity=160 peak=160 admitted=[129286, 301461, 450625] served=[129286, 301461, 400781] refused=[104, 6588, 164303] udp_evicted=49844 pending=0 work=[258596, 904063, 920085]`
  Actual source mode/driver/repair: `2026/12/26 16:34:32 V4_PUBLIC_GAME_FEC_APPLIED role=client lanes=4 mode=fixed profile=6 auth_original_tls=1 original_M4=1`; `WBD_M0_ARCH_L4_STOP published=6360135 completed=6360135 full=0 kicks=1018024 pending=0`.
- D1: 230007 vs 230007+0=230007; exact.
  Source `WBD_M0_WORK_CREDIT_STOP capacity=160 peak=160 admitted=[122651, 290026, 438065] served=[122651, 290026, 384993] refused=[112, 6336, 176935] udp_evicted=53072 pending=0 work=[245326, 869759, 885954]`
  Actual source mode/driver/repair: `2026/12/26 16:32:39 V4_PUBLIC_GAME_FEC_APPLIED role=client lanes=4 mode=fixed profile=6 auth_original_tls=1 original_M4=1`; `WBD_M0_ARCH_L4_STOP published=6110984 completed=6110984 full=0 kicks=979632 pending=0`.

Receiver UDP socket drops and router qdisc drops0 each D arm. Original source and reverse owner closed, L4 copy completion and pending0; no RAW-recovery claim. Actual source lane/profile/auth evidence preserved (Game `auth_original_tls=1 original_M4=1`), Auto actual installed profile and FEC repair counts not forced to grade6.

### Artifact 17921839960

#### auto UP — 1-auto-up, sequence 0→1

|D|TCP Mbps|TCP tail bytes|max TCP gap ms|source CPU s/GiB|source core≥95% intervals|small accepted/loss%|large accepted/loss%|short exact/2s/p99ms|Ping receive/sent|
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
|0|206.055|5607880|61.722|35.595|74/74|899488/0.1914|149948/0.1627|8/8/186.022|200/200|
|1|206.515|7721673|57.276|35.517|74/74|899344/0.1999|149952/0.1841|8/8/167.438|200/200|

|D/real voice direction|accepted/received/echoed|OWD P99/RTT P99 ms|OWD excess50/100/150ms missed|RTT excess50/100/150 missed|longest consecutive accepted missing/max receive gap ms|direct OWD P99|
|---|---:|---:|---:|---:|---:|---:|
|0/voice-up|3750/3750/3750|29.4/54.757|2/0/0|2/0/0|0/77.513|25.166|
|0/voice-down|7500/7500/7499|25.87/55.085|0/0/0|6/1/1|0/25.667|25.166|
|1/voice-up|3750/3750/3750|26.681/52.375|0/0/0|0/0/0|0/26.844|25.202|
|1/voice-down|7500/7500/7500|25.907/52.906|0/0/0|0/0/0|0/25.604|25.202|

D source: capacity1056, protected32, per-flow16, active epoch1/1, peak2, admitted12726, migrated0, reclaimed15, refused0, served12726, invariant=0. Reverse endpoint protected32, admitted0, reclaimed0, refused0, served0, invariant=0. Original capacity exact both ends {"client":{"actual_credit_capacity_by_arm":[[1056],[1056]],"unchanged":true},"server":{"actual_credit_capacity_by_arm":[[1056],[1056]],"unchanged":true}}. Original D1 CI qualification=true; actual terminal server OWNER_STOP: `H3288_SPARSE_ISOLATION_OWNER_STOP generation=1 carrier=normal role=server reason=stop`.

Source loss attribution (refused Elastic + evicted vs actual all forward UDP missing + missing reverse voice echoes, counts include pre/post phases):
- D0: 1967 vs 1966+1=1967; exact.
  Source `WBD_M0_WORK_CREDIT_STOP capacity=1056 peak=1056 admitted=[292884, 1464722, 1062967] served=[292884, 1464722, 1062481] refused=[10, 215, 1481] udp_evicted=486 pending=0 work=[585792, 4393818, 2274669]`
  Actual source mode/driver/repair: `WBD_FEC_PRODUCT_PRESSURE mode=normal policy=FillFairGraded depth=2 profile=5`; `WBD_H3066_FIXED_REPAIR_STOP planned=2162668 generated=2162593 driver_copied=2162593 expired_pending_jobs=8 expired_flight_rows=16 pressure_jobs=0 stop_flight_rows=0 stop_queued_jobs=0`; `WBD_M0_ARCH_L4_STOP published=4698600 completed=4698600 full=0 kicks=166470 pending=0`.
- D1: 2074 vs 2074+0=2074; exact.
  Source `WBD_M0_WORK_CREDIT_STOP capacity=1056 peak=1056 admitted=[303598, 1469579, 1062888] served=[303598, 1469579, 1062234] refused=[9, 198, 1420] udp_evicted=654 pending=0 work=[607220, 4408375, 2274147]`
  Actual source mode/driver/repair: `WBD_FEC_PRODUCT_PRESSURE mode=normal policy=FillFairGraded depth=2 profile=5`; `WBD_H3066_FIXED_REPAIR_STOP planned=2232965 generated=2232923 driver_copied=2232917 expired_pending_jobs=2 expired_flight_rows=22 pressure_jobs=0 stop_flight_rows=0 stop_queued_jobs=0`; `WBD_M0_ARCH_L4_STOP published=4773637 completed=4773637 full=0 kicks=169227 pending=0`.

Receiver UDP socket drops and router qdisc drops0 each D arm. Original source and reverse owner closed, L4 copy completion and pending0; no RAW-recovery claim. Actual source lane/profile/auth evidence preserved (Game `auth_original_tls=1 original_M4=1`), Auto actual installed profile and FEC repair counts not forced to grade6.

#### game2-fec DOWN — 2-game2-fec-down, sequence 1→0

|D|TCP Mbps|TCP tail bytes|max TCP gap ms|source CPU s/GiB|source core≥95% intervals|small accepted/loss%|large accepted/loss%|short exact/2s/p99ms|Ping receive/sent|
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
|0|126.731|3801662|279.092|55.727|74/74|599760/37.6125|149932/22.6709|8/8/169.648|200/200|
|1|125.936|4441766|304.988|56.104|74/74|599792/38.4618|149948/23.4255|8/8/156.2|200/200|

|D/real voice direction|accepted/received/echoed|OWD P99/RTT P99 ms|OWD excess50/100/150ms missed|RTT excess50/100/150 missed|longest consecutive accepted missing/max receive gap ms|direct OWD P99|
|---|---:|---:|---:|---:|---:|---:|
|0/voice-up|3750/3750/2983|28.745/76.298|0/0/0|767/767/767|0/34.021|25.117|
|0/voice-down|7500/6097/6097|49.649/76.116|1403/1403/1403|1403/1403/1403|4/52.152|25.117|
|1/voice-up|3750/3750/3748|29.053/57.437|0/0/0|2/2/2|0/28.778|25.1|
|1/voice-down|7500/7499/7499|30.284/57.147|1/1/1|1/1/1|1/26.335|25.1|

D source: capacity160, protected32, per-flow16, active epoch1/1, peak3, admitted12691, migrated1, reclaimed2244, refused0, served12692, invariant=0. Reverse endpoint protected32, admitted12722, reclaimed0, refused0, served12722, invariant=0. Original capacity exact both ends {"client":{"actual_credit_capacity_by_arm":[[160],[160]],"unchanged":true},"server":{"actual_credit_capacity_by_arm":[[160],[160]],"unchanged":true}}. Original D1 CI qualification=false; actual terminal server OWNER_STOP: `H3288_SPARSE_ISOLATION_OWNER_STOP generation=3 carrier=game2 role=server reason=handoff`.

Source loss attribution (refused Elastic + evicted vs actual all forward UDP missing + missing reverse voice echoes, counts include pre/post phases):
- D0: 261717 vs 260979+767=261746; NOT exact: residual 29, no one-to-one cause claim.
  Source `WBD_M0_WORK_CREDIT_STOP capacity=160 peak=160 admitted=[454649, 210, 597978] served=[454649, 210, 502986] refused=[123, 0, 166725] udp_evicted=94992 pending=0 work=[909298, 420, 1121935]`
  Actual source mode/driver/repair: `2026/12/26 16:34:28 V4_PUBLIC_GAME_FEC_APPLIED role=server lanes=2 mode=fixed profile=6 auth_original_tls=1 original_M4=1`; `WBD_M0_ARCH_L4_STOP published=6415271 completed=6415271 full=0 kicks=1174651 pending=0`.
- D1: 265784 vs 265818+2=265820; NOT exact: residual 36, no one-to-one cause claim.
  Source `WBD_M0_WORK_CREDIT_STOP capacity=160 peak=160 admitted=[453450, 210, 594786] served=[453450, 210, 498968] refused=[134, 0, 169966] udp_evicted=95818 pending=0 work=[906900, 420, 1112786]`
  Actual source mode/driver/repair: `2026/12/26 16:32:34 V4_PUBLIC_GAME_FEC_APPLIED role=server lanes=2 mode=fixed profile=6 auth_original_tls=1 original_M4=1`; `WBD_M0_ARCH_L4_STOP published=6367420 completed=6367420 full=0 kicks=1167018 pending=0`.

Receiver UDP socket drops and router qdisc drops0 each D arm. Original source and reverse owner closed, L4 copy completion and pending0; no RAW-recovery claim. Actual source lane/profile/auth evidence preserved (Game `auth_original_tls=1 original_M4=1`), Auto actual installed profile and FEC repair counts not forced to grade6.

## Interpretation / default-selection recommendation
- Normal client Off/Fixed/Auto UP original sparse voice was already nearly perfect, D preserves zero forward loss and improves fixed/auto tail, throughput +0.19/−0.53/+0.22%, CPU/GiB −0.11/+0.48/−0.22%; not a claim of large new loss benefit. Normal Auto server DOWN actual source P99 OWD 175.739→29.275ms, source forward loss2158/7500→0, 50ms excess misses6804→0, reverse echo missing260→0. TCP+3.44%, source CPU/GiB−2.79%; bulk small/large loss56.78/36.75→61.91/41.39%, meaningful residual oversubscription tradeoff.
- Game2 Off UP forward 8→0 per3750, DOWN1→0 per7500, TCP −1.12/−1.32%; Game2Fixed UP2→0, DOWN1403→1, TCP −1.30/−0.63%. Fixed DOWN strongly validates isolation; healthy pressure directions show small tail gains and no large slowdown, not proof of universal benefit.
- Game4 Off UP314→1, DOWN61→11, TCP −0.39/+0.36%; ARM Off DOWN still P99 OWD79.688→78.382ms and 50ms excess misses660→273 (not solved completely). Game4Fixed UP675→1, DOWN2316→0, TCP −3.87/−0.23%. ARM Game4Fixed UP source CPU/GiB +3.58%, bulk small/large40.24/20.95→43.55/22.68% loss: clear tradeoff for genuinely sparse protection. x64 Game4Fixed DOWN bulk loss56.14/39.71→57.44/40.61% despite voice perfection.
- All D1 capacity/queue invariants hold on both roles, actual D improves needed traffic in severe workloads using original capacity. Source UDP refusal+eviction exactly matches application missing total in 18/24 arms. Remaining six Game4Off UP/DOWN and Game2Fixed DOWN have residual unexplained losses (per-arm values above); lower-layer qdisc/socket zero and driver copies exact are not proof of source-only causality. Receiver pressure, lower-layer processing or timing remain possible. Never claim these six are exact.
- Recommend Linux D default when actual original user mode is small-strict across Normal/Auto/Game2/Game4 in tested native roles; original flow-fair path no effect on existing proof, release decision belongs to integration parent. Do not claim all delays solved, nor Windows/Android actual from this evidence. Android and Win separate platform evidence. No new Actions, no production change from fixture or report. Preserve original red statuses and exact raw receipts.

## Appendix: actual Game graded native FEC backend receipts

Artifact 17923580283:
- 2-game2-fec-up/00-0/client.log: `M0_GAME_M4_FEC_BACKEND_READBACK selected=prefer-native native_linked=1 tx_native_quanta=657518 tx_scalar_quanta=3737 rx_native_decodes=0 rx_scalar_decodes=0 late_complete_repair_skips=533469`
- 2-game2-fec-up/00-0/server.log: `M0_GAME_M4_FEC_BACKEND_READBACK selected=prefer-native native_linked=1 tx_native_quanta=54136 tx_scalar_quanta=81254 rx_native_decodes=0 rx_scalar_decodes=0 late_complete_repair_skips=2634026`
- 2-game2-fec-up/01-1/client.log: `M0_GAME_M4_FEC_BACKEND_READBACK selected=prefer-native native_linked=1 tx_native_quanta=651968 tx_scalar_quanta=3665 rx_native_decodes=0 rx_scalar_decodes=0 late_complete_repair_skips=530286`
- 2-game2-fec-up/01-1/server.log: `M0_GAME_M4_FEC_BACKEND_READBACK selected=prefer-native native_linked=1 tx_native_quanta=54224 tx_scalar_quanta=80314 rx_native_decodes=0 rx_scalar_decodes=0 late_complete_repair_skips=2612014`

Artifact 17921839960:
- 2-game2-fec-down/00-1/client.log: `M0_GAME_M4_FEC_BACKEND_READBACK selected=prefer-native native_linked=1 tx_native_quanta=54671 tx_scalar_quanta=95784 rx_native_decodes=0 rx_scalar_decodes=0 late_complete_repair_skips=1758941`
- 2-game2-fec-down/00-1/server.log: `M0_GAME_M4_FEC_BACKEND_READBACK selected=prefer-native native_linked=1 tx_native_quanta=443109 tx_scalar_quanta=7795 rx_native_decodes=0 rx_scalar_decodes=0 late_complete_repair_skips=589787`
- 2-game2-fec-down/01-0/client.log: `M0_GAME_M4_FEC_BACKEND_READBACK selected=prefer-native native_linked=1 tx_native_quanta=48087 tx_scalar_quanta=102294 rx_native_decodes=0 rx_scalar_decodes=0 late_complete_repair_skips=1773456`
- 2-game2-fec-down/01-0/server.log: `M0_GAME_M4_FEC_BACKEND_READBACK selected=prefer-native native_linked=1 tx_native_quanta=446509 tx_scalar_quanta=7913 rx_native_decodes=0 rx_scalar_decodes=0 late_complete_repair_skips=589514`

Artifact 17922579828:
- 2-game4-fec-down/00-0/client.log: `M0_GAME_M4_FEC_BACKEND_READBACK selected=prefer-native native_linked=1 tx_native_quanta=38236 tx_scalar_quanta=51163 rx_native_decodes=4 rx_scalar_decodes=0 late_complete_repair_skips=930075`
- 2-game4-fec-down/00-0/server.log: `M0_GAME_M4_FEC_BACKEND_READBACK selected=prefer-native native_linked=1 tx_native_quanta=238276 tx_scalar_quanta=3812 rx_native_decodes=0 rx_scalar_decodes=1 late_complete_repair_skips=331619`
- 2-game4-fec-down/01-1/client.log: `M0_GAME_M4_FEC_BACKEND_READBACK selected=prefer-native native_linked=1 tx_native_quanta=46952 tx_scalar_quanta=42961 rx_native_decodes=10 rx_scalar_decodes=0 late_complete_repair_skips=920887`
- 2-game4-fec-down/01-1/server.log: `M0_GAME_M4_FEC_BACKEND_READBACK selected=prefer-native native_linked=1 tx_native_quanta=235841 tx_scalar_quanta=3858 rx_native_decodes=0 rx_scalar_decodes=0 late_complete_repair_skips=333775`

Artifact 17921949465:
- 2-game4-fec-up/00-1/client.log: `M0_GAME_M4_FEC_BACKEND_READBACK selected=prefer-native native_linked=1 tx_native_quanta=214202 tx_scalar_quanta=3701 rx_native_decodes=0 rx_scalar_decodes=0 late_complete_repair_skips=181291`
- 2-game4-fec-up/00-1/server.log: `M0_GAME_M4_FEC_BACKEND_READBACK selected=prefer-native native_linked=1 tx_native_quanta=29709 tx_scalar_quanta=24237 rx_native_decodes=0 rx_scalar_decodes=0 late_complete_repair_skips=845943`
- 2-game4-fec-up/01-0/client.log: `M0_GAME_M4_FEC_BACKEND_READBACK selected=prefer-native native_linked=1 tx_native_quanta=222048 tx_scalar_quanta=3767 rx_native_decodes=0 rx_scalar_decodes=0 late_complete_repair_skips=188893`
- 2-game4-fec-up/01-0/server.log: `M0_GAME_M4_FEC_BACKEND_READBACK selected=prefer-native native_linked=1 tx_native_quanta=29770 tx_scalar_quanta=26257 rx_native_decodes=0 rx_scalar_decodes=0 late_complete_repair_skips=879997`
