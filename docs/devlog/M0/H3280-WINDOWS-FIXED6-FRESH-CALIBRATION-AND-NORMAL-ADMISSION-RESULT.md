# H3280 final tested Normal Windows Middle coverage and Fixed6 opt-in adaptive sentinel (not default)

2026-12-26 UTC. Exact tested product 63bbec499686a983557c5c490d6a1991f20fb69d, independent experiment/h3280-sentinel-fresh-base. Compared with H3278 9c1e3937406e7a774e3c70a1880cb6959834cc28 only two product files differ:
- crates/wbd-engine/src/v4_windows_sentinel.rs blob2f884d619b622b283dc7cdbf867256533f2256b3 (+109/-29).
- crates/wbd-engine/src/v4_windows_rust_tcp.rs blob08397422f9603389517ca0ef070756b15a734e63 (+15/-1).
- Exact earlier combined files retained: v4_windows_native_runtime.rs 6aa5deb0737560de3a431363ed837553d44b89a7; v4_rust_tcp/client_owner.rs c46b68ad2648d6af2ba2673ea1a41076dfb81da2; v4_rust_tcp/flow.rs f880aeba25da23cb2dc681da8b05fec7dfbb9b2d. 
Native Windows build [51905748468](https://github.com/lly8666/wbd-next/actions/runs/51905748468) SUCCESS, package artifact17895910730. Three new native units PASS (Normal-only true-unset selector; fresh RTT path-step and mixed-window invalidation; confirmed delivery decrease plus stable RTT plateau vs real improving congestion); prior H3273 capacity/FIFO, H3274 controller, original native family and GUI468 checks all PASS. Exact fixture-only source7913490cff33ee960d22c59df683377a5a028c2b. [Action51905872556](https://github.com/lly8666/wbd-next/actions/runs/51905872556) **5/5 independent samehost paired jobs, 10/10 formal real business and both-owned Stop SUCCESS**. Linux H3272 selected peer exact4e636ac16c7acd42bff69dcabeec174f30fc45cc run51898605559 artifact17891944178. Baseline H3278 actual mixed-base failure/reconstruction preserved separately [H3278 result](https://github.com/lly8666/wbd-next/blob/4db5db2b3d404bdaaadcb5385008dc22b8356385/docs/devlog/M0/H3278-WINDOWS-ORDINARY-SENTINEL-ROUTE-AND-BASELINE-RESULT.md).

## Scope

Existing Windows authenticated Middle ingress same capacity/FIFO/fairness H3273 now cold true-unset default ONLY actual windows-normal/windows-fixed/windows-auto. Explicit0 is original path, explicit1 remains experimental on other carriers, Game default remains OFF. No capacity expansion or protocol/security changes. All10 H3280 Windows legs genuinely env unset at actual child and actual H3273 START/STOP, consistent=true, invariant_errors0, activations=0. Maximum Windows Middle ingress_peak OFF→ON rep1 410→195; rep2 346→389; rep3 385→373; rep4 440→468; rep5 32→42. All far below global1024; **functional dormant default coverage, not evidence of active benefit in this pressure**. H3273 original four samehost paired business tests also had no actual admission activation; unit proves pressure map same capacity/known tuple/FIFO, but not real active Windows benefit. Earlier actual Off baseline reached1024 with222 refusals. Selected Linux H3272 server default true unset both arms, actual invariant_errors0 consistent=true, no default issue.

Sentinel remains explicit WBD_H3274_SENTINEL_GATE=1 and WBD_H3274_SENTINEL_TARGET=<explicit owned gateway>, actual authenticated Normal Fixed6 only, no Auto/Game/server, no hardcoded default target. Original verified leased source and interface route check, no probe before owned route verified, fail-open rotation/mismatch. Ordinary source-bound IcmpSendEcho2Ex via original Wintun, actual M4 source copy and authenticated Fixed first-delivery/Wintun-write nonce matching and OS outcome; no added wire fields/diagnostic priority/raw packet spoof. Source credit affects only all new Local→Middle TCP payload, shared among flows including short, not per-bulk only. Never stops entire TUN, does not gate ACK/UDP/control/repair or change FEC/crypto. No fixed outer rate. H3280 refreshes calibration after real path step from clean to new GE base (4 actual stable low-demand success sampling; 1Hz reacquisition, at most2Hz active). Active plateau guard unit detects ≥30% confirmed trend reduction +3 stable successes no RTT decrease; bounded slow probe vs further multiplicative retreat, no reclassification on timeout. No active plateau observed in actual five pairs (all plateaus=0): **unit only**. Real behavior here is fresh base and original measured retreat/recovery.

## Measured business: GE20/100ms, unlimited exterior both directions

4 bulk streams unlimited offered each pressure pair; actual fifth app-offered4×12Mbps (~48.025M both), no WAN cap. Original full Fixed6. All qualified real 4 flow exact payload hashes/EOF; 2M UDP192B actual offer~1.9992M, receiver socket drops0, independent 40 raw gateway ping with true monotonic900ms deadline, 80 ordinary short TCP request128B/response4096B exact nonce/EOF/deadline all measured. All 10 no whole TCP flow diagnostic. No cross-OS one-way latency claim (clock bound 50–403ms). Metrics below baseline versus sentinel enabled.

|rep/raw artifact|TCP receiver40s Mbps|UDP missing / offered, loss %|Ping received; p50/p95/p99 ms|short ≤2/5/8s; p50/p95/p99 ms|
|---|---|---|---|---|
|1/17895289771|279.245→190.910 (-31.6%)|2092/52063→848/52063;4.0182→1.6288|40→39;172/234/234→109/281/313|80/80/80 both;406/1343/1781→234/1297/1516|
|2/17895882893|372.093→232.229 (-37.6%)|781/52063→384/52064;1.5001→0.7376|39→40;141/204/204→109/156/172|80 both;297/547/1204→218/390/1281|
|3/17895728046|389.396→256.073 (-34.2%)|4537/52064→765/52064;8.7143→1.4693|34→39;172/266/266→110/219/219|79/80/80→80/80/80;391/1453/3094→235/406/594|
|4/17896075868|358.391→277.390 (-22.6%)|1415/52064→314/52063;2.7178→0.6031|38→40;125/250/281→109/172/187|80 both;266/485/1266→234/422/1359|
|5/17895319592 genuine low offered|47.972→47.958|49/52063→83/52063;0.0941→0.1594|39→40;109/125/141→109/125/140|80 both;219/250/953→218/250/984|

Four pressure baselines tagged (>1% UDP or gateway p50>150; all UDP>1%). No truly healthy unpaced full-load baseline, so no claim that healthy high-load traffic is never limited. Low-offered health case no gate and practically unchanged delivery; independent baseline quality one ping timeout, active passes 40/40. No short failure8s on any leg, no 2s failure on enabled. User-facing pressure improvement all4 p50≈109–110 but all four residual UDP>0.5%, rep1 p95/p99 worsen and ping40→39; delivery sacrifice22.6–37.6% and per-unit process CPU worse all. Therefore **do not select adaptive sentinel as default**.

## Real probe qualification and events
All ON cold exact scope/profile6/lease true; calibration ready four actual same-route low-demand samples after actual GE20 applied (wall after clean-end, before bulk, raw independent idle matched); OS extra echo capture ID1 requests=replies rep1..5 65,70,66,64,13, never counted as benchmark ping. Original raw client matches exact benchmark nonce/ID/seq/source/dest/deadline, server captures IDs/seq not payload; ordinary capture sets strict, no unknown IDs. Actual sentinel uses random nonce to confirm source read/copied and auth/delivered receipt; ID_changes0 all. 

|rep|fresh calibrate epoch/base µs; independent idle p50/received; four span ms|attempt/read/copy/auth/delivered/OS|valid/slow/timeout/invalid; calibrated; last base µs|gate entry/retreat/probe/good/bad/invalid; accepted bytes; min/max B/s|
|---|---|---|---|---|
|1|7/111480;109/10;2994|97/97/97/84/84/84|74/4/12/11;29;117389|1/4/9/40/16/0;525170594;11421028/28255039|
|2|6/101828;110/11;3006|103/103/103/81/81/81|70/2/10/23;25;0|1/3/9/42/12/0;578837796;16069395/31912876|
|3|7/101425;109/10;4017|119/119/119/84/84/84|66/4/10/43;22;118698|1/4/8/39/14/0;701064337;16921373/37471152|
|4|6/101291;109/8;2996|100/100/100/79/79/79|70/3/8/22;22;102199|1/3/6/44/11/0;479700259;18737604/36596882|
|5|6/101376;109/12;3016|46/46/46/43/43/43|34/0/0/12;34;101616|0/0/0/0/0/0;0;0/0|

Entry fields (m2-relative event ms, new payload B/s cap, strict ACK trend B/s, RTT µs, current baseline µs): 1 (49854,21084347,26355433,310613,101484);2 (47524,30393216,37991519,170799,101541);3 (60841,32368991,40461238,436207,101425);4 (78794,31613764,39517204,169491,101291). All four actually valid fresh bases at entry, not the H3278 obsolete clean case. Retreat3–4, cautious rise6–9, versus H3278 erroneous 16 retreats; actual credit accepted as above, settlement outstanding0, release1 in four, final inactive. Gate plateaus=0 all, therefore guard's real field effectiveness not established. STOP baseline can be zero after new idle/stale reset, not gate-entry. Some actual retreat events rep2 rtt_us94377/62353/31119 and rep4 77945/48525/15988 are below baseline and therefore reflect OS timeout-status outcomes, not slow successes. Original worker treats API IP_REQ_TIMED_OUT returned early as bad if source was really copied; not proven a full 900ms monotonic timeout like independent raw benchmark. Do not conflate those status samples with benchmark deadlines.

## Time localization and measured recovery behavior

Exact UDP contiguous sequence cohorts reconstructed from original rate floor(2,000,000*i/(8*192)) and actual sender total clipped at final sequence, counted independently of cross-host time offsets. All segment losses exactly sum to final missing. Ten-second cohorts baseline→adaptive:
- 1 [534,510,468,580]→[297,3,6,542]; candidate delivered TCP10s Mbps [188.9,189.5,103.9,281.4].
- 2 [209,150,234,188]→[180,5,2,197]; TCP [244.6,139.4,179.9,365.1].
- 3 [1288,992,1103,1154]→[280,9,23,453]; TCP [288.6,257.1,145.5,333.1].
- 4 [427,171,367,450]→[128,39,0,147]; TCP [282.8,301.9,176.9,348.0].
- 5 [13,13,17,6]→[7,15,23,38]; TCP ~48 throughout.

Across pressure candidate 2311 missing, 885 first10s +1339 final10s =2224 (96.23%), middle20s only87/104168 expected packets=0.0835%. This is not exclusively startup; late rebound to 281–365M is consistently associated with reappearing loss after low-loss middle. Event timestamps are m2-relative ms without a simultaneous wall anchor; raw app starts a separate Windows epoch. Cannot claim exact event-to-business-second alignment or causality of individual losses. Use cohort + measured delivered TCP windows as strongest pattern.

## CPU, outer/qdisc, FEC, Middle and cleanup

Windows whole same process CPU over full fixture, normalized by total actually delivered payload GiB, not hot-only or separate Go/Rust: 1 32.297→30.297s /23.15→31.12s/GiB;2 33.813→27.672 /18.63→23.74;3 33.781→26.641 /17.73→20.91;4 26.250→24.484 /15.01→17.67;5 5.125→5.766 /22.92→25.78. Sender offer and receiver exact tail retained. Server actual AF_PACKET packets/drops: 1 2138629/0→1575387/0;2 3046077/3115→1935758/0;3 2848250/215→2018585/0;4 2980815/772→2359590/0;5 442900/0→444818/0. UP qdisc 40s bytes/drop/peak:
1 3055319041/539303/5123→2052999610/374374/3657;
2 4406087520/769817/6408→2591250095/464171/4595;
3 4230426685/736532/5086→2735929838/492212/5597;
4 4250123510/740630/7778→3171869974/565698/5095;
5 528857403/110904/871→531090006/109264/803.
DOWN qdisc bytes/drop/peak:
1 55112302/80348/842→59530575/90795/1044;
2 64703342/94384/1612→67510137/102186/1056;
3 65458691/94588/1075→76390789/114869/1508;
4 70695658/105132/1647→75808104/113315/1528;
5 21578341/31196/289→21090591/31312/287.
GE losses on routed simulated link distinct from AF socket/capture or final business. Actual up/down no rate. Fixed6 actual unchanged, repair planned/driver copied both sides:
1 Win1574706/1574706→1121756/1121756, Linux220113/218668→241787/241337;
2 Win2199667/2199627→1359967/1359936, Linux256471/253692→273901/272116;
3 Win2256690/2256690→1441314/1441074, Linux254527/253942→304309/303368;
4 Win2144126/2144126→1648965/1648965, Linux283613/279520→305015/302838;
5 Win297212/297212→297341/297341, Linux79483/79468→78102/78095.
All native FEC pressure_jobs=0, stop_flight_rows=0 stop_queued_jobs=0 each side. Lower repair count with lower offered/copy volume not grade downgrade. Linux H3272 server known-tuple early refused actual 1 2584→1672;2 161646→43421;3 16256→3475;4 181582→103061;5 0→0; map invariant0 and consistent all. Windows actual Middle same-capacity default dormant; no active-benefit assertion. XDP/Windows WAL/Rust and Linux session/TUN/owned rule cleanup all formal PASS_BOTH_OWNED.

**Decision:** preserve exact tested implementation as independent experimental opt-in only, adaptive flag absent/off in deployment, explicit owned target and actual profile/route scope required. No further sentinel experimental rounds requested in this task. Normal Windows Middle cold selector may be selected separately as validated same-path functional coverage, not proven pressure-active improvement; Game retains old default. No central source edit by this experiment.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"H3280 actual Windows Normal-only true-unset same-capacity Middle selector and independent opt-in Fixed6 sentinel fresh calibration; all five pairs pass business and Stop; adaptive does not satisfy UDP/throughput/tail targets and remains off. No protocol or FEC grade change; Game old default preserved."}
```
