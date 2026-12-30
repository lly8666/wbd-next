# H3345 revised thresholds, paced short repair tail reuse, Game4 256 seats

2026-12-30 UTC. User-authorized candidate changes and ARM actual validation. No global default selection.

```feature-impact
{"kind":"none","ids":[],"reason":"Archive H3345 experimental unified short-tail target implementation and real ten paired ARM64 results; current selected runtime and defaults unchanged."}
```

## Candidate and exact policy

Candidate `84f9326a0ab3e834b178499ca45e472cdd834822` anchored central `b27104bc24493b11d645bb5077313ec9522bbbf8`, builds on H3344 integrated H3341/H3342. Seven runtime paths (new shared `v4_short_fec_tail.rs`, lib module, original Normal and Game candidate paths). F6 Linux experimental switches unchanged, explicit only, no default. For k source rows and base r(k)=ceil(5k/4), target = max(r,min(mult*k,cap)) for k within cutoff, otherwise unchanged r. Cap equals first unenhanced group base r, avoiding backwards repair-count jump at threshold. No forced full group and no change to original group deadline, original source/repair scheduling, independent FEC math, wire format or M4 proof.

| k originals | Original r | Normal target | Game2 target | Game4 target |
|---:|---:|---:|---:|---:|
|1|2|5|4|3|
|2|3|10|8|6|
|3|4|15|12|7|
|4|5|17|12|7|
|5|7|17|12|7|
|6|8|17|12|8|
|7|9|17|12|9|
|8|10|17|12|10|
|9|12|17|12|12|
|10|13|17|13|13|
|11|14|17|14|14|
|12|15|17|15|15|
|13|17|17|17|17|
|14|18|18|18|18|
|15|19|19|19|19|
|16|20|20|20|20|

N cutoff12/mult5/cap17; G2 cutoff8/mult4/cap12; G4 cutoff4/mult3/cap7. These caps intentionally smooth after the user-authorized flexibility instead of producing higher physical repair counts immediately before cutoff. Shared generic ShortTail uses same small bounded queue/times and row assignment; lazy retained Arc clone only when actual assignment and room exist, same allocation reused by repetitions, scrubbed on drop. Neither unselected row nor cutoff/full group allocates/copies retained bytes. Normal and Game keep separate true M4 receipt accounting; no new thread, complex timer or memory pool. Game4 optional GameTx spare admission guard128→256, Game2 unchanged128; independent short-tail128 and live-extra-ID256 bounds unchanged. Exact 1–16 target/cutoff/monotonic/no-assignment/full-tail/Arc sharing test plus previous receipt regression.

## Actual setup

[52718645757](https://github.com/lly8666/wbd-next/actions/runs/52718645757); exact production/no-probe ARM64 build and 47 targeted tests PASS incl H3345 exhaustive. Combined fixture `089572a6a3c199880f9e2f464c7545e8d3fc83fc`. 10/10 independent same-runner A/B jobs,20/20 strict actual with scheduled 50pps 120s/6000 each and high PPS60s. High rate accepts≥99.5% nominal and pair offer matched within0.5%; actual accepted counts/skip recorded, no skipped time slots counted as network loss. Both endpoint AF_XDP ARM64,128B UDP request/echo, GE20 bidirectional 200ms per direction, nominal400ms RTT, no other formal traffic, no bandwidth/CPU limits. Outer replay OFF on both ends, actual zero external replay and independent Game lane copies retained. A augmentation off, B new candidate, alternating order per mode. All actual candidate switch, group histogram, base math/physical, planned shape and actual extra M4 witnesses exact, no scoped endpoint/socket/host softnet loss or saturated host. All B predicted eligible extra per actual closed k_hist == actual planned extra (logical; ×lane count for Game); original independent FEC not reduced. No repeated runs.

## Actual quality

| Mode/PPS | A→B actual accepted | A modal k | A→B forward missing | A→B final echo missing | A→B absolute450ms missing or late | A→B RTT P99 ms |
|---|---:|---:|---:|---:|---:|---:|
| N50 |6000→6000|1|545→21|957→52|957→57|420.330→436.521|
| N1200 |71947→71920|10|536→81|951→190|951→206|426.222→427.888|
| N1600 |95894→95900|13|213→310|496→474|496→474|424.040→424.659|
| G2 50 |6000→6000|1|162→6|314→14|314→15|404.466→418.561|
| G2 800 |47978→47949|4|183→0|326→0|326→0|409.558→412.053|
| G2 1800 |107827→107854|8|40→11|79→20|79→20|408.554→408.593|
| G2 2200 |131709→131726|9|2→8|18→16|18→16|408.282→408.290|
| G4 50 |6000→6000|1|0→0|0→0|124→9|450.544→416.524|
| G4 300 |18000→18000|2|0→0|0→0|28→0|411.786→411.535|
| G4 1000 |59969→59963|4/5 mixed|0→0|0→0|4→9|408.866→408.560|

Low50 actual final echo loss N15.95%→.867%, G2 5.233%→.233%, G4 both0. Deadline absolute450 misses N15.95→.95%, G2 5.233→.25%, G4 2.067→.15%. G4 500ms misses11→0. Compared historical old H3341/42 at50pps (independent GE/runners, not strict paired), new normal k1 identical algorithm, G2/G4 low-rate target reductions trade some of old near-zero late/loss result for substantial outer bandwidth reduction but remain very strong vs current matching original. G4 300 extra 256 guard + reduced target fully delivers (99.962%) vs old H3344 128 guard only16.27%; two changed mechanisms and independent samples, not isolated capacity A/B. The high threshold N1600 and G2 2200 aggregate near unchanged (forward missing moves in opposite direction; independent draws, no proof extra improved dominant cutoff group) with small residual short-group overhead. G4 high k4/5 mixed original excellent; candidate almost no extra admitted; no conclusion if all optional copies were forced. No successful candidate RTT ≥500ms. Zero observed counts not guarantees.

## FEC actual physical and cost

Normal base actual M4; Game base configured all-lane denominator and actual positive all-lane; extra only true physical copies. Whole-session native counters include warmup/tail. Per mode actual combined TX byte normalization.

| Mode/PPS | A base planned/copied | B base planned/copied | B extra planned/copied | Extra fulfillment | Combined TX change | Unit CPU/actual outer TX GiB |
|---|---|---|---|---:|---:|---:|
| N50 |24926/24924|26037/26035|39088/39084|99.990%|+106.29%|-25.80%|
| N1200 |216512/216512|217155/217155|67098/67095|99.996%|+17.16%|-3.59%|
| N1600 |288951/288949|288838/288838|11095/11093|99.982%|+1.61%|+.13%|
| G2 50 |51500/51498|52160/52156|52160/52158|99.996%|+64.08%|-19.17%|
| G2 800 |284112/284106|284116/284114|400268/400248|99.995%|+78.19%|-12.63%|
| G2 1800 |636932/636930|637218/637214|130186/130166|99.985%|+11.09%|-3.75%|
| G2 2200 |810214/810210|810382/810380|21560/21173|98.205%|+1.11%|+.22%|
| G4 50 |104368/104368|104368/104364|52184/52180|99.992%|+32.30%|-5.41%|
| G4 300 |256380/256372|256196/256175|247556/247461|99.962%|+56.70%|-1.80%|
| G4 1000 |752560/752402|752696/752600|107004/751|.702%|+.028%|+.38%|

Base fulfillment B all≥99.987%; candidate optional copies almost complete except actual G4 high 1000 intentional capacity guard (existing future work plus remaining k4 and smaller eligible short groups) and small G2 cutoff tail shortfall. Actual native host peak≤31.36%; no endpoint or CPU bottleneck. In workloads with active enhancement absolute CPU rises but actual extra line work usually rises more; near cutoff outer costs flat. G4 300 source actual client TX6.75→10.68Mbps; G4 50 1.46→1.93Mbps, G2 50 .709→1.151Mbps (historical old extra targets ~2.844/1.398Mbps). N1200 actual client TX5.65→6.63Mbps (old H3344 full enhancement ~7.37); G2 8007.91→14.02 (old~20.96),1800 17.62→19.60 (old~27.43). Independent historical comparisons illustrate intended policy reduction, not exact matched performance.

## Conclusion

H3345 compact shared implementation, lazy selected-row allocation, requested k limits and smoothed physical rows, Game4 256 seat guard all validated. Strong low-rate protection retained; reduced G2/G4 line overhead, high cutoff cases near original with base repair protected; G4 300 optional previous pressure removed for current lower target. Retain this as the preferred candidate for subsequent mode/platform rollout and default decision. This test only Linux ARM AF_XDP F6 and outer replay OFF; other grade/platforms, saturated TCP/mixed, and both outer-replay ON not newly validated. No global default changes or new tests beyond authorized scope. Main unchanged, selected H3331 runtime unchanged.

Measured actual GE range19.56–20.80%. Artifacts: N50 [18228436043](https://github.com/lly8666/wbd-next/actions/runs/52718645757/artifacts/18228436043), N1200 [18228142873](https://github.com/lly8666/wbd-next/actions/runs/52718645757/artifacts/18228142873), N1600 [18227772088](https://github.com/lly8666/wbd-next/actions/runs/52718645757/artifacts/18227772088); G2 50 [18226929220](https://github.com/lly8666/wbd-next/actions/runs/52718645757/artifacts/18226929220),800 [18227592754](https://github.com/lly8666/wbd-next/actions/runs/52718645757/artifacts/18227592754),1800 [18228515581](https://github.com/lly8666/wbd-next/actions/runs/52718645757/artifacts/18228515581),2200 [18226749652](https://github.com/lly8666/wbd-next/actions/runs/52718645757/artifacts/18226749652); G4 50 [18228625547](https://github.com/lly8666/wbd-next/actions/runs/52718645757/artifacts/18228625547),300 [18228445591](https://github.com/lly8666/wbd-next/actions/runs/52718645757/artifacts/18228445591),1000 [18228391699](https://github.com/lly8666/wbd-next/actions/runs/52718645757/artifacts/18228391699); release [18227088892](https://github.com/lly8666/wbd-next/actions/runs/52718645757/artifacts/18227088892), targeted unit [18227956542](https://github.com/lly8666/wbd-next/actions/runs/52718645757/artifacts/18227956542). Full raw and compact receipts retained adjacent.
