# H3346/H3346b ARM F6 short-repair mixed-load regression, production outer replay ON

2026-12-30 UTC. User requested checking whether H3345 revised short-group repair augmentation creates side effects in other workloads; targeted confirmation only for two anomalous cells. No code modification or default change.

```feature-impact
{"kind":"none","ids":[],"reason":"Archive H3346/H3346b actual mixed-bulk stress and focused repeat receipts for exact existing experimental H3345 source; selected runtime/default/wire/drivers unchanged."}
```

## Scope

H3346 [52723469017](https://github.com/lly8666/wbd-next/actions/runs/52723469017) fixture-only `a4dfd07204b7e1f31fac9dd54db3fad5b836ec45`, exact previously built no-probe ARM64 source `84f9326a0ab3e834b178499ca45e472cdd834822`, [52718645757 artifact18227088892](https://github.com/lly8666/wbd-next/actions/runs/52718645757/artifacts/18227088892); no rebuild. Fifteen same-runner A/B pairs (each N/G2/G4 F6 clean single UP, clean8 DOWN, GE20/400ms four TCP UP/DOWN, clean four sender .35 core CFS cap). Clean60s, GE90s formal; actual mature mixed TCP, independent 50/100pps voice each direction, 2Mbps bulk UDP for mixed arms, gateway Ping,8 short TCP transactions. Default flow-fair, actual AF_XDP both ARM ends, no artificial physical BW cap. A explicit H3345 off/B corresponding mode on, alternate order. **Both arms actual configured outer-repair ON**, original independent Game lanes and replay paths preserved. Actual outer repeat bytes/records logged separately. Real k_hist, configured base math, positive actual M4 base physical all lanes and extra, true shape and copy witnesses. Scope is native ARM Linux; not other platform or modes/grades.

30/30 actual full business receipts (TCP hashes/EOF valid, actual small probes),23/30 strict. Non-strict: G4 cap A, G2 clean single A, G2 GE UP A, N GE DOWN B, G4 GE DOWN B, N GE UP A instantaneous cgroup membership observer mismatch; N GE UP B additionally real owned AF_PACKET server drop2172, do not attribute net changes causally. (7 distinct arms). Nine complete strict same-runner pairs; remaining factual results diagnostic only. All unrestricted high load cells sender/host at least one core saturated, even when scope strict: do not mistake this for clean headroom or pure algorithm CPU cause. Capped N/G2 pairs strict, measured ~.35 sender core and other host cores with headroom; G4 A cap membership observer nonstrict. CPU/GiB = summed endpoint process CPU per summed actual outer TX bytes; use measured payload independently. Same-runner A/B independent GE draws.

H3346b [52724734354](https://github.com/lly8666/wbd-next/actions/runs/52724734354) fixture-only `3708f068734b8fd39ba409da37a3a4a1330f7e9a`, same exact existing binary, two new reversed order G2 clean8 DOWN saturated pairs, one equal fixed aggregate160Mbps G2 8 DOWN (each20 true delivered), two reversed order G4 GE20 UP four flow pairs. 5/5 pairs,10/10 strict actual. No runtime changes or tuning. No further retries. Combined40 actual arms,33/40 strict.

## Original stress matrix

| Mode/cell | Formal TCP A→B Mbps | Long TCP retx % A→B | Base all-physical repair A→B | B extra share of actual repair | CPU s/outer TX GiB A→B | Voice fwd missing A→B | Short success /8 A→B |
|---|---:|---:|---:|---:|---:|---:|---:|
| N single UP clean |373.95→363.99|0→0|100→100%|2.94%|16.65→16.92|0→0|8→8|
| N8 DOWN clean |343.07→344.31|0→0|100→100%|2.30%|20.08→20.05|0→0|8→8|
| N4 UP GE† |524.64→520.82|.048→.116|100→100%|2.61%|10.46→10.54|183→18|8→8|
| N4 DOWN GE† |303.47→300.79|.760→.574|99.997→99.996%|3.56%|16.79→17.05|166→18|8→8|
| N4 DOWN cap |95.39→94.43|0→0|100→99.997%|7.85%|23.41→23.33|0→0|8→8|
| G2 single UP clean† |234.60→230.25|.020→.018|99.996→99.996%|2.79%|14.18→14.27|0→0|8→8|
| G2 8 DOWN clean |303.93→296.04|.017→.009|100→100%|4.15%|10.40→10.56|0→0|0→0|
| G2 4 UP GE† |155.40→153.12|.037→.036|99.997→99.997%|3.49%|18.68→18.77|30→0|8→8|
| G2 4 DOWN GE |150.59→146.50|.008→.007|99.967→99.960%|4.30%|17.95→18.35|21→0|8→8|
| G2 4 UP cap |46.17→47.01|.020→.027|99.230→98.985%|14.79%|21.08→20.92|0→0|8→8|
| G4 single UP clean |154.31→157.36|.014→.007|79.161→79.119%|.73%|14.38→14.26|5→1|8→8|
| G4 8 DOWN clean |93.72→95.77|.077→.101|99.912→99.943%|.65%|15.50→15.49|0→0|0→3|
| G4 4 UP GE |90.67→89.42|.075→.178|99.628→99.635%|.59%|16.06→16.30|7→25|8→8|
| G4 4 DOWN GE† |71.02→71.02|.013→.011|98.969→98.872%|.67%|18.79→18.60|6→4|8→8|
| G4 4 DOWN cap† |27.295→27.304|.001→0|95.507→95.087%|2.02%|20.03→20.27|0→0|8→8|

† one/both nonstrict, see caveats. Real formal voice acceptance18k per clean arm/27k per GE arm; each of four independent up/down50/100pps. Voice fwd and echo different; complete deadline/OWD/RTT exact counts in raw/compact. Bulk, Ping and short QoS: clean bulk lost0 all; weak N voice echo355→40 UP and324→42 DOWN (diagnostic); N bulk36→8 UP and16→5 DOWN. G2 weak fwd30→0 echo64→1 UP (diagnostic) and21→0 echo54→1 DOWN strict, bulk3→0 both. G4 weak DOWN voice fwd6→4, echo18→12 (diagnostic), UP negative fwd7→25/echo17→49. Capped both voice0 and short8/8; N/G2 cap short P99 56.8→48.5ms,95.3→96.3ms; G4 cap short completion slower than desirable in both (~seconds), A nondeterministic observer. N clean 8 fairness Jain.998→.979, minimum/maximum .888→.710; short8/8, p99≈27→28ms. G2/G4 saturation short origin work done but client response timeout, not arbitrary invalid business.

## Focused G2 fairness recheck

Original G2 clean 8 saturated anomalous A→B fairness Jain .936→.620, minmax .478→.000392, two B streams .036/.043Mbps for 60s while other streams 32–92Mbps. Baseline A streams also had 37–46 zero-delivery seconds and 14–39s max gaps; B two worst zero57/58s. B total TCP−2.60%; actual extra repair physical share4.15% with near100% original repair; retx .0174→.0086%. Both sender core100% and short0/8; do not infer this is newly introduced isolated fault from average throughput.

| G2 clean8 DOWN | A→B TCP Mbps | A→B Jain | A→B slowest flow Mbps | A→B shortest-flow no-delivery seconds max | A→B short successes | A→B CPU/outer TX GiB |
|---|---:|---:|---:|---:|---:|---:|
| Original saturated H3346 |303.93→296.04|.936→.620|25.8→.036|46→58|0→0|10.40→10.56|
| Repeat AB saturated |174.73→168.51|.816→.733|.0779→.0552|55→57|8→0|17.15→17.37|
| Repeat BA saturated |185.59→177.04|.653→.604|.0671→.1868|56→54|0→5|16.30→16.74|
| Fixed offer160 AB |160.000→160.000|1→1|20→20|0→0|8→8|10.40→10.55|

Two repeats both original and new severe starvation, full saturation (sender core59/59 sampled≥95%). New Jain consistently lower, so minor adverse saturated fairness/throughput effect cannot be ruled out; baseline architecture itself plainly causes starvation. Fixed160 true offered and delivered 160.000Mbps each, every flow20Mbps/zero seconds0, max gap9.13→9.36ms; short p99 1.429→1.622ms; voice0, same actual no host core≥95 samples (host peaks57.5/57.6%). Fixed retx .002612→.002466%, positive base all-physical near100%; extra physical actual share4.145%, CPU/outer TX +1.46%. Thus no evidence of new independent fairness deadlock with headroom. Original saturation problem is distinct; no attempt to fix it here.

## Focused G4 weak uplink recheck

All 3 G4 GE20 UP pairs strict real, same model, four TCP/voice both directions, sender saturation. 27,000 voice packets per arm. Actual GE upstream/downstream ≈19.96–20.09/20.01–20.06%, no endpoint/socket drops. P99 stable≈413–414ms, final small count differences measured exactly.

| Pair | A→B TCP Mbps | A→B voice fwd missing | A→B echo missing | Absolute450ms missing/late A→B | Short P99 ms A→B | Internal TCP retx % A→B |
|---|---:|---:|---:|---:|---:|---:|
| Original H3346 |90.67→89.42|7→25|17→49|31→64|827.1→875.5|.075→.178|
| Repeat AB |86.54→86.23|8→9|16→20|39→35|827.5→825.0|.073→.132|
| Repeat BA |89.88→91.36|15→19|35→37|49→57|868.8→834.6|.122→.160|
| Sum |independent pairs|30→53 /81000|68→106 /81000|119→156 /81000|no consistent late shift|all B higher|

Absolute fwd loss .0370→.0654% (+.0284 percentage point), echo .0840→.1309% (+.0469 point), timely absolute450 fail .1469→.1926%. All fwd missing concentrated in DOWN voice despite long TCP UP, B extra share only≈.59–.61%, base all-physical original99.628–99.629→99.635/99.645/99.480%; RTO0. Short P99 first negative not reproduced; two repeats B P99 equal/improved. Candidate reduction in user-perceived quality is modest but forward/echo/internal retx adverse direction across three samples deserves honest risk note under saturation. No causal proof of exact mechanism; no default recommendation for blanket G4 until deployment context tolerates cost/risk. Not a significant throughput collapse.

## Important pre-existing Game4 lane capacity issue

In original clean single UP saturation, base logical math and first M4 ~99.988% (A) and ~99.995% (B), but base physical all four lanes combined only79.161%→79.119%. Exact client lane4 base repair actual/planned A18,890/1,144,086 (1.651%), B18,029/1,165,881 (1.546%). First three lanes near100%; fourth-copy 140ms retained future queue hit existing4096 capacity; native stop `capacity_evicted=[0,0,0,2019134]` A / `[0,0,0,2059942]` B (source and repair physical refs); raw AF_XDP L4 ring full0 both, no actual sender capacity error. Original base future-copy retention already insufficient in high PPS case; H3345 extra candidate does not cause it and barely changes it. Original cap35 G4 base≈95.5%, new95.1% (A observer nonstrict), also not universal 98% quality. User's prior quality-first all-lane criterion means this pre-existing architecture issue is more consequential than the small changes of short-group enhancement. No scope-expanding fixes or extra experiments here.

## Decision

- Normal: no material observed clean/cap throughput/CPU/quality regression, GE small-packet benefits large but both Normal GE comparisons have explicit nonstrict contamination. Good candidate, not unconditional proof.
- Game2: no new fairness problem at nonsaturated160M or cap35; GE quality better (strict DOWN and diagnostic UP); three saturated 8-flow B fairness modest-to-severe worse relative A, both code paths intrinsically unstable; may marginally perturb existing saturation. Cannot claim zero adverse effect.
- Game4: strong existing limitation in lane4 at full single-stream high PPS; candidate not responsible. Under GE UP saturated 3 strict pairs showed small consistent forward/echo/retrans worsening despite stable P99 and throughput. At low-speed H3345 preserved good quality; current full load tests justify caution with default.
- All modes exact source/base/extra receipts and tested values retained. No further trials, code, refactoring, global default or platform expansion. Main and selected H3331 unchanged. Candidate H3345 remains opt-in.

Original and focused followup raw/compact evidence adjacent. Exact artifact IDs are listed in compact receipts for both runs.
