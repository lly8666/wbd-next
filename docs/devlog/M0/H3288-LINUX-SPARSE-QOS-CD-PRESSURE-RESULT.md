# H3288 C/D Linux actual sparse QoS result

## Immutable source and scope

- Product 9e160010b6f4e5e02b2b38b6a0cce9a3070e0bae, clean production no-probe native build [51968673602](https://github.com/lly8666/wbd-next/actions/runs/51968673602), both x64/ARM64 passed 34 mailbox+8 engine tests, exact manifest.
- Actual fixture 8afb299720945d79088793f3075aa84d72186cd8, [51969496037](https://github.com/lly8666/wbd-next/actions/runs/51969496037), 3/3 jobs, 10/10 actual arms, no retry. All arms A/B explicit0, C=WBD_H3288_BULK_PRESSURE, D=WBD_H3288_SPARSE_ISOLATION, exact both-end /proc/environ. Server-only Normal small-strict scope actual START/STOP; C+D shares C1 witness but C2 control independent. All flow-fair low-load markers absent. No full-flow debug probe.
- Same runner, single logical CPU source owner, independent app CPUs, genuine four unlimited TCP, 128B small bulk (x64 Fixed6 12kpps, ARM Off 24kpps), 1152B bulk 2kpps, 128B voice UP50pps/DOWN100pps, 5pps direct-underlay echo, same namespace monotonic clock. 15s voice-only prelude/75s pressure/10s recovery. No underlay rate or injected loss; 25ms netem each direction, queue262144. All offers exact voice, bulk accepted matched within 7% (actual near100%), direct receive+echo all375/375; zero qdisc and socket drops all arms. All 32 TCP streams exact SHA+EOF, all four per leg progress every second, all 64 short transactions within2s, 1600/1600 Ping, clean Stop/TUN/namespace cleanup. This is local CPU overload, not external rate, not RAW recovery.
- Selection: **D is sufficient** for genuine sparse traffic, no C default. H3287 original product not changed by fixture; experiments not merged by this report.

## All eight pressure arms (in 00/01/10/11 C/D order)

### x64 Fixed6 DOWN — artifact 17921135218; actual order 00→01→11→10

|C/D|TCP Mbps|TCP tail B|max TCP RX gap ms|CPU s/GiB source|CPU ≥95% intervals of74|small bulk accepted/loss%|large bulk accepted/loss%|short p99 ms|Ping p99 ms|
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
|00|463.165|7121740|339.834|17.383|67|899184/60.9613|149948/40.5827|289.789|54.8|
|01|466.863|6860811|76.861|17.381|71|899440/59.5814|149952/36.1436|284.422|54|
|10|364.796|5149434|64.428|19.662|21|899648/7.2657|149960/4.6239|178.252|54.6|
|11|462.478|5770873|79.222|17.397|67|899344/64.1425|149960/41.2823|254.482|55.1|

|C/D|Voice DOWN received/7500|loss%|OWD/RTT p99 ms|OWD missed50/100/150ms excess|RTT missed50/100/150|longest consecutive missing|max gap ms|UP echoed/3750|UP OWD/RTT p99 ms|UP RTT missed50/100/150|direct OWD p99|
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
|00|5683|24.2267|187.826/212.993|7094/3923/1951|7095/3929/1952|6|80.162|3454|25.842/212.116|3547/1618/377|25.085|
|01|7500|0.0000|28.85/54.116|0/0/0|0/0/0|0|26.920|3750|25.726/54.094|0/0/0|25.089|
|10|7276|2.9867|112.513/137.97|900/234/224|901/234/224|4|45.443|3701|27.254/138.089|422/56/49|25.1|
|11|7500|0.0000|29.404/54.71|0/0/0|0/0/0|0|26.158|3750|25.772/54.363|0/0/0|25.094|

UP all arms 3750/3750 one-way, zero UP one-way deadline misses. All voice offered exactly, no generator missing. DOWN improvement also fixes the UP reverse echo.

|C/D|source refused Middle/Local/Elastic|UDP evicted|actual forward UDP missing + reverse echo missing|C witness sparse offered/served/refused/evicted|C2 activation/exit/retreat/probe|min/max target bytes per100ms|D migrations/reclaimed/refused/served/peak|
|---|---:|---:|---:|---:|---:|---:|---:|
|00|1178630/0/528505|82616|610825+296=611121|-/-/-/-|-/-/-/-|-/-|-/-/-/-/-|
|01|1154323/0/502587|87510|590097+0=590097|12692/12693/0/0|-/-/-/-|-/-|2/3527/0/12684/6|
|10|178340/0/62228|10345|72524+49=72573|12690/12420/115/158|13/13/33/143|2570657/5484086|-/-/-/-/-|
|11|1209293/0/556519|82250|638769+0=638769|12698/12700/0/0|0/0/0/0|0/0|2/4190/0/12687/4|

C-only first actual pressure control, timeline relative to voice prelude gate (pressure begins at15s):
```
15.587 H3288_BULK_CONTROL_ENTER ref_sample_bytes=3427543 target_sample_bytes=2570657 sparse_offer=15 sparse_served=10 sparse_loss=4 mailbox_peak=1024 cap=1024 pressure_active=1
15.988 H3288_BULK_CONTROL_ADJUST direction=up target_sample_bytes=2856285 actual_bulk_sample=2570655 plateau=0 sparse_loss=0
16.288 H3288_BULK_CONTROL_ADJUST direction=up target_sample_bytes=3141913 actual_bulk_sample=2856285 plateau=0 sparse_loss=0
16.588 H3288_BULK_CONTROL_ADJUST direction=up target_sample_bytes=3427541 actual_bulk_sample=3141910 plateau=0 sparse_loss=0
16.888 H3288_BULK_CONTROL_EXIT reason=recovered_reference samples=208 read=57786435 bulk=57524291 blocked=140
17.99 H3288_BULK_CONTROL_ENTER ref_sample_bytes=5040384 target_sample_bytes=3780288 sparse_offer=15 sparse_served=10 sparse_loss=3 mailbox_peak=1016 cap=1024 pressure_active=1
90.279 H3288_BULK_CONTROL_EXIT reason=no_bulk_progress_or_waiter samples=941 read=3425140736 bulk=3424845824 blocked=6871
105.151 H3288_BULK_CONTROL_STOP samples=1086 activation=13 exit=13 retreats=33 probes=143 reference=0 min_target=2570657 max_target=5484086 final_active=0 read=3425140736 bulk=3424845824 blocked=6871 granted_bulk=3131861592 granted_short=56197120
```
C+D controller STOP: `H3288_BULK_CONTROL_STOP samples=1086 activation=0 exit=0 retreats=0 probes=0 reference=0 min_target=0 max_target=0 final_active=0 read=4341530624 bulk=4341235712 blocked=0 granted_bulk=0 granted_short=0`. No activation, no blocked reads, no grants. C-only recovery occurs repeatedly, not a stuck throttle; 75 one-second TCP progress bins are preserved in receipt. D active protected cap32/per-flow16, invariant errors0, pending0, consistent=true, no blocked migration/demotion/barriers in both enabled arms. Original queue capacity1056 unchanged.

Source receipt proof:
```
00 WBD_M0_WORK_CREDIT_STOP capacity=1056 peak=1056 admitted=[465232, 210, 535639] served=[465232, 210, 453023] refused=[1178630, 0, 528505] udp_evicted=82616 pending=0 work=[930464, 420, 995144]
01 WBD_M0_WORK_CREDIT_STOP capacity=1056 peak=1056 admitted=[502536, 211, 561817] served=[502536, 211, 474307] refused=[1154323, 0, 502587] udp_evicted=87510 pending=0 work=[1005072, 422, 1044371]
10 WBD_M0_WORK_CREDIT_STOP capacity=1056 peak=1056 admitted=[1125655, 211, 1002392] served=[1125655, 211, 992047] refused=[178340, 0, 62228] udp_evicted=10345 pending=0 work=[2251310, 422, 2127123]
11 WBD_M0_WORK_CREDIT_STOP capacity=1056 peak=1056 admitted=[431617, 211, 507797] served=[431617, 211, 425547] refused=[1209293, 0, 556519] udp_evicted=82250 pending=0 work=[863234, 422, 939150]
```

Fixed6 source repair: 00 WBD_H3066_FIXED_REPAIR_STOP planned=4678425 generated=4678425 driver_copied=4678425 expired_pending_jobs=0 expired_flight_rows=0 pressure_jobs=0 stop_flight_rows=0 stop_queued_jobs=0; 01 WBD_H3066_FIXED_REPAIR_STOP planned=4737301 generated=4737301 driver_copied=4737301 expired_pending_jobs=0 expired_flight_rows=0 pressure_jobs=0 stop_flight_rows=0 stop_queued_jobs=0; 10 WBD_H3066_FIXED_REPAIR_STOP planned=4493111 generated=4493111 driver_copied=4493111 expired_pending_jobs=0 expired_flight_rows=0 pressure_jobs=0 stop_flight_rows=0 stop_queued_jobs=0; 11 WBD_H3066_FIXED_REPAIR_STOP planned=4636784 generated=4636784 driver_copied=4636784 expired_pending_jobs=0 expired_flight_rows=0 pressure_jobs=0 stop_flight_rows=0 stop_queued_jobs=0.

### ARM64 Off DOWN — artifact 17921135214; actual order 11→10→00→01

|C/D|TCP Mbps|TCP tail B|max TCP RX gap ms|CPU s/GiB source|CPU ≥95% intervals of74|small bulk accepted/loss%|large bulk accepted/loss%|short p99 ms|Ping p99 ms|
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
|00|620.916|9521677|62.672|13.107|68|1797824/71.2719|149964/55.6960|247.979|54|
|01|607.056|5831270|76.912|13.492|72|1797040/70.5685|149964/54.6418|239.481|54.1|
|10|473.512|6001598|81.063|15.286|48|1797440/6.0832|149944/4.5144|130.085|54.3|
|11|629.431|6172028|77.532|13.044|73|1797984/70.9684|149928/54.3854|251.323|53.7|

|C/D|Voice DOWN received/7500|loss%|OWD/RTT p99 ms|OWD missed50/100/150ms excess|RTT missed50/100/150|longest consecutive missing|max gap ms|UP echoed/3750|UP OWD/RTT p99 ms|UP RTT missed50/100/150|direct OWD p99|
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
|00|4823|35.6933|122.072/147.801|7007/2692/2677|7034/2694/2677|7|86.162|3134|26.3/148.866|3492/638/616|25.168|
|01|7495|0.0667|28.828/54.445|5/5/5|5/5/5|4|33.061|3750|26.287/54.561|0/0/0|25.221|
|10|7227|3.6400|72.171/97.583|320/273/273|320/273/273|6|66.624|3670|27.751/98.899|106/80/80|25.168|
|11|7496|0.0533|28.934/54.581|7/4/4|7/4/4|1|30.072|3749|26.282/54.422|1/1/1|25.198|

UP all arms 3750/3750 one-way, zero UP one-way deadline misses. All voice offered exactly, no generator missing. DOWN improvement also fixes the UP reverse echo.

|C/D|source refused Middle/Local/Elastic|UDP evicted|actual forward UDP missing + reverse echo missing|C witness sparse offered/served/refused/evicted|C2 activation/exit/retreat/probe|min/max target bytes per100ms|D migrations/reclaimed/refused/served/peak|
|---|---:|---:|---:|---:|---:|---:|---:|
|00|1613531/0/1147876|220285|1367545+616=1368161|-/-/-/-|-/-/-/-|-/-|-/-/-/-/-|
|01|1535751/0/1116596|233497|1350093+0=1350093|12692/12689/0/5|-/-/-/-|-/-|2/6239/0/12680/3|
|10|85955/0/81292|35172|116384+80=116464|12688/12340/90/263|14/14/37/157|3514491/7142616|-/-/-/-/-|
|11|1612951/0/1131856|225689|1357544+1=1357545|12687/12687/1/3|0/0/0/0|0/0|2/6135/0/12678/6|

C-only first actual pressure control, timeline relative to voice prelude gate (pressure begins at15s):
```
15.612 H3288_BULK_CONTROL_ENTER ref_sample_bytes=4685988 target_sample_bytes=3514491 sparse_offer=15 sparse_served=9 sparse_loss=5 mailbox_peak=1024 cap=1024 pressure_active=1
16.012 H3288_BULK_CONTROL_ADJUST direction=up target_sample_bytes=3904990 actual_bulk_sample=3514490 plateau=0 sparse_loss=0
16.312 H3288_BULK_CONTROL_ADJUST direction=up target_sample_bytes=4295489 actual_bulk_sample=3904990 plateau=0 sparse_loss=0
16.612 H3288_BULK_CONTROL_EXIT reason=recovered_reference samples=209 read=64736590 bulk=64474446 blocked=122
17.014 H3288_BULK_CONTROL_ENTER ref_sample_bytes=5420659 target_sample_bytes=4065494 sparse_offer=15 sparse_served=12 sparse_loss=4 mailbox_peak=1016 cap=1024 pressure_active=1
17.414 H3288_BULK_CONTROL_ADJUST direction=up target_sample_bytes=4517215 actual_bulk_sample=4065490 plateau=0 sparse_loss=0
90.462 H3288_BULK_CONTROL_EXIT reason=no_bulk_progress_or_waiter samples=946 read=4445208576 bulk=4444913664 blocked=8132
105.13 H3288_BULK_CONTROL_STOP samples=1090 activation=14 exit=14 retreats=37 probes=157 reference=0 min_target=3514491 max_target=7142616 final_active=0 read=4445208576 bulk=4444913664 blocked=8132 granted_bulk=4209617464 granted_short=58114048
```
C+D controller STOP: `H3288_BULK_CONTROL_STOP samples=1089 activation=0 exit=0 retreats=0 probes=0 reference=0 min_target=0 max_target=0 final_active=0 read=5907120128 bulk=5906825216 blocked=0 granted_bulk=0 granted_short=0`. No activation, no blocked reads, no grants. C-only recovery occurs repeatedly, not a stuck throttle; 75 one-second TCP progress bins are preserved in receipt. D active protected cap32/per-flow16, invariant errors0, pending0, consistent=true, no blocked migration/demotion/barriers in both enabled arms. Original queue capacity1056 unchanged.

Source receipt proof:
```
00 WBD_M0_WORK_CREDIT_STOP capacity=1056 peak=1056 admitted=[567090, 211, 814924] served=[567090, 211, 594639] refused=[1613531, 0, 1147876] udp_evicted=220285 pending=0 work=[1134180, 422, 1255721]
01 WBD_M0_WORK_CREDIT_STOP capacity=1056 peak=1056 admitted=[594888, 210, 845420] served=[594888, 210, 611923] refused=[1535751, 0, 1116596] udp_evicted=233497 pending=0 work=[1189776, 420, 1291870]
10 WBD_M0_WORK_CREDIT_STOP capacity=1056 peak=1056 admitted=[1596909, 210, 1881104] served=[1596909, 210, 1845932] refused=[85955, 0, 81292] udp_evicted=35172 pending=0 work=[3193818, 420, 3835042]
11 WBD_M0_WORK_CREDIT_STOP capacity=1056 peak=1056 admitted=[596276, 210, 831067] served=[596276, 210, 605378] refused=[1612951, 0, 1131856] udp_evicted=225689 pending=0 work=[1192552, 420, 1279148]
```

## Low-load control, x64 Off flow-fair, artifact 17920546021

11→00 same-runner, 35s window, both intentionally request C/D on/off but real small=false and no C/D START/STOP/OWNER marker; both A/B0. Both 1750 UP,3500 DOWN,175 direct accepted/received/echoed, zero losses/deadline/socket/qdisc drops. 11 vs00 UP OWD p99 27.299/26.246ms and RTT52.421/52.726; DOWN OWD25.340/25.331 and RTT50.647/50.618; short8/8 each within2s p99 101.759/101.381ms; ping120/120 p99 50.6/50.7ms. This verifies no-op scope, not a performance claim.

## Result

D-only x64 DOWN voice 24.2267%→0, 50ms excess misses7094→0, P99 OWD187.826→28.850ms, TCP +0.80%, CPU/GiB essentially unchanged. ARM DOWN voice35.6933%→0.0667% (2677→5), 50ms misses7007→5, OWD P99 122.072→28.828, TCP −2.23%, CPU/GiB +2.93%. Remaining 5 ARM sparse losses are attributed to ordinary-path sparse eviction (D.refused=0), not protected queue admission. Both cases D reclaimed real borrowed space, served genuine sparse traffic. Heavy UDP still loses packets under unavoidable one-core oversubscription; D does not promise arbitrary bulk demand. C-only substantially cuts bulk UDP loss but costs x64 −21.2%/ARM −23.7% TCP and leaves residual voice losses 2.99/3.64%. C+D voice improvement comes from D since C2 activation=0 in both. No evidence to default C. No additional runs or final default/workflow/platform conclusions in this experiment.
