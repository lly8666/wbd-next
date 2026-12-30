# H3344 ARM Normal/Game2/Game4 Fixed6 exact group-size threshold audit

2026-12-30 UTC. User asked theoretical and actual point where short-group extra repair repetition is no longer necessary. No functional change/default selection.

```feature-impact
{"kind":"none","ids":[],"reason":"Archive H3344 theoretical GE model and exact measured group-size distributions/quality-cost evidence from a cold-observation integrated candidate; selected runtime, defaults, driver and wire unchanged."}
```

## Theory: expected residual, not a guarantee

GE20 fixture: good→bad p=.0710714, bad→good r=.25, drop in good=.001, drop in bad=.9. Stationary bad=.221357 and marginal loss≈.2. Transition matrix [[1-p,p],[r,1-r]]; use transition matrix power for physical packet-order gaps. FEC6 r(k)=ceil(5k/4), max20. Exact Markov dynamic programming tracks erased unique logical symbols and number of erased original symbols. If total erased unique logical rows>r(k), the unrecovered missing source mass divided by k is residual expected business packet loss; systematic originals already received remain delivered. A logical Game symbol is erased only if every relevant physical lane copy is erased. Hypothetical symmetric independent directions imply round-trip residual 1-(1-singleLoss)^2. No deterministic guarantee under GE bursts, and no exact time-order model from hist alone.

| Mode | k | Original FEC expected round-trip loss under modeled ordering |
|---|---:|---|
| Normal | 7 | P2 source gap2 / repair contiguous 4.058%; both source and repair gap2 1.982% |
| Normal | 10 | 1.949% / .730% |
| Normal | 13 | .979% / .278% |
| Normal | 16 | .651% / .162% |
| Game2 | 2 | both lane copies adjacent, logical groups adjacent 4.241%; P2 logical symbols separated by other pair 1.284% |
| Game2 | 4 | 2.188% / .434% |
| Game2 | 5 | .868% / .095% |
| Game2 | 8 | .339% / .020% |
| Game4 | 1 | all four adjacent physical copies per symbol, eventual .528% |
| Game4 | 2 | eventual .218% |
| Game4 | 3 | eventual .087% |
| Game4 | 5 | eventual .0036% |

Thus for an illustrative <1% *eventual* round-trip target: Normal P2 source-and-repair-interleaved ideal k≥9, more conservative source-interleaved/repair-contiguous k≥13 (all completely adjacent full group k16 still1.628%); Game2 even adjacent pairs/adjacent logical rows k≥5, interleaved pairs could meet earlier; Game4 even singleton can meet eventual, but late 50/140ms copies do not necessarily meet a +50ms gameplay deadline. At that deadline, first two fastest Game4 lanes form a more useful conservative timing model, so measure timing directly. These models vary physical sequence assumptions, not guaranteed bounds on arbitrary actual scheduling.

## Actual setup and qualification

[52689191294](https://github.com/lly8666/wbd-next/actions/runs/52689191294), 11 independent ARM64 same-runner A/B 60s formal pairs,22/22 actual business arms, all22 H3288_RESULT business_qualification=true. Integrated candidate `5d73c6dc2488a15302160d73fd2f27ce37e8d583` anchored central `61f97831b50197672c55c98b927b1098c50df092`, exact previous H3341/H3342 source blobs except cold Normal per-class k_hist stop print (already maintained owner counters); no hot-path or functional change, original switches default OFF. Exact production/no-probe ARM release build passed; 46 targeted tests including prior H3341/H3342. Scratch fixture `0f96681d0681f947016b6fc867936c867b64f61d`. All real AF_XDP both sides, explicit A=augmentation OFF, B=ON for mode, outer retransmission OFF both, distinct original lanes kept. 128-byte UDP requests, immediate echo, actual GE20/400ms no bulk or bandwidth/CPU cap. A/B order alternated. Fixed PPS per cell, actual k hist from real source groups, not artificial group sizes. All 22 original business/outer/candidate/logical/physical ledger exact; endpoint observed scoped/owned socket/host softnet drops0; core sampled peak≤40.78%.

Raw workflow10/11 jobs red because strict zero generator missed predicate; only G2 400pps pair both fully strict. Higher-rate actual generator skipped2–309 planned send slots, accepted≥99.74% of target, pair accepted-count difference≤0.17% of target, no generator socket blockage or endpoint loss. All network loss metrics below divide only by actual accepted, never by unoffered slots. G4 600B and 1000A also have transient cgroup membership mismatches; diagnostic CPU for those two pairs. Record as approximate actual rate / actual-business evidence, not report raw CI green or strict exact-rate certification; no rerun. Actual losses/OTD/RTT/encoder hist remain available.

## Group size evidence and quality

Small-class client dominant k and weighted mean k both ends from A actual whole session, including pre/post and setup (dominant source mass counts source packets, not fraction of groups). G4 1000 client mixed k5 72.07% and k4 27.50%; return groups may be mixed due to echo timing/recovery. At N2000 client full source mass98.33%, server87.37%; full group no optional augmentation, short remainder still eligible. No claim per-sequence matched k-specific loss attribution in mixed distributions.

| Mode / PPS | A client modal k / source mass | A mean k client/server | A→B actually sent | A→B final echo missing | A→B missed (lost or>450ms) | A→B P99 ms |
|---|---:|---:|---:|---:|---:|---:|
| Normal800 |7/98.83%|6.91/6.81|47969→47980|1111→0|1111→4 (2.316→.0083%)|425.342→429.011|
| Normal1200 |10/98.85%|9.88/10.08|71929→71909|924→43|924→54 (1.285→.0751%)|425.435→428.871|
| Normal1600 |13/98.41%|12.85/13.00|95850→95835|617→335|617→345 (.644→.360%)|424.772→425.936|
| Normal2000 |16/98.33%|15.79/15.55|119691→119793|693→464|693→466 (.579→.389%)|415.994→418.411|
| Game2 400 strict |2/99.17%|1.98/2.14|24000→24000|329→0|329→0 (1.371→0%)|411.415→416.427|
| Game2 800 |4/99.19%|3.95/3.84|47974→47953|360→0|360→0 (.7504→0%)|409.588→410.832|
| Game2 1200 |5/99.07%|4.96/5.24|71908→71879|115→0|115→0 (.1599→0%)|409.944→409.889|
| Game2 1800 |8/98.50%|7.89/7.81|107838→107787|56→0|56→0 (.0519→0%)|408.701→408.916|
| Game4 300 |2/98.94%|1.98/1.85|17998→17998|0→0|33→4 (.1834→.0222%)|412.396→412.355|
| Game4 600† |3/99.44%|2.97/2.91|35983→35976|0→0|31→27 (.0862→.0751%)|409.977→409.719|
| Game4 1000† |5/72.07%,4/27.50%|4.64/4.59|59966→59934|0→0|9→9 (.0150→.0150%)|408.525→408.815|

† one cgroup membership observation mismatch in pair, no causal CPU claim. B actual offered counts differ slightly because true generator missed; strict exact-rate only G2 400. All mode quality based actual denominator, not nominal.

## Resource/actual augmentation and interpretation

| Mode/PPS | B extra physical planned/actual | B extra fulfillment | Combined outer TX change | Combined CPU/outer TX GiB change |
|---|---:|---:|---:|---:|
| N800 |177738/177735|99.998%|+69.43%|-10.08%|
| N1200 |116475/116474|99.999%|+30.05%|-3.68%|
| N1600 |55439/55186|99.544%|+10.34%|-1.08%|
| N2000 |7589/7283|95.968%|+0.90%|-7.19%|
| G2 400 |394176/394161|99.996%|+139.48%|-19.47%|
| G2 800 |824246/824213|99.996%|+161.15%|-22.90%|
| G2 1200 |842796/842729|99.992%|+105.13%|-11.63%|
| G2 1800 |639214/638232|99.846%|+55.48%|-7.36%|
| G4 300 |584568/95134|16.274%|+21.75%|+3.37%|
| G4 600† |1227332/897|0.0731%|+0.03%|+10.13% diagnostic|
| G4 1000† |1633264/837|0.0512%|+0.002%|+4.96% diagnostic|

All base physical positive M4 near100% (minimum B99.979% in G4 1000); originals unaffected by optional drops. Game4 high rate optional 128 retained-logic-job guard makes most candidate augmentation unavailable, not evidence that full delivery augmentation has zero benefit. For G4 600/1000 baseline timely loss already small independently. No forced guard expansion. Same-runner actual outer byte denominators, not normalized business volume. N2000 B improvement despite roughly no extra TX could partly be independent GE draws/short remainder; no proof of benefit to full groups themselves.

## Conditional practical recommendation

For <1% timely round-trip loss, evidence supports stopping per-group augmentation around k≥13 Normal, k≥5 Game2 conservatively (actual k4 .75%, model contiguous copies k4>1%), k≥2 Game4 under tested GE/RTT (earlier k1 50/100pps showed >1% deadline failures). Not universal, and single k is only an approximation to mixed class traffic and physical packet ordering.

For quality-first decision rather than merely meeting <1%: Normal k13 still reduces timely failures .644→.360% for only +10.34% wire, and full16 naturally has zero optional plan, so retaining original gradually tapering target until full16 remains sensible; if cost cap desired, stop at13. Game2 k5 still eliminates .16% but roughly doubles wire, k8 baseline .052% with +55.5% wire if augmented; choose k≥5 cutoff for ~1% target or k≥8 for ~0.1% target. Game4 baseline k2 .183% timely failure and zero final, partial enhancement reduces to .022% at +22% wire, k3 baseline .086%, k4/5 .015%; k1-only augmentation is sensible cost-focused option, k≤2 if aiming stricter .1% and accepts cost, validate after any guard change. No selection/default/cutoff changes performed. No new tests beyond requested, no repeated rounds. Main and selected H3331 unchanged.

Raw and compact evidence files adjacent. Exact artifacts Normal 800 [18215084611](https://github.com/lly8666/wbd-next/actions/runs/52689191294/artifacts/18215084611),1200 [18216575487](https://github.com/lly8666/wbd-next/actions/runs/52689191294/artifacts/18216575487),1600 [18216176527](https://github.com/lly8666/wbd-next/actions/runs/52689191294/artifacts/18216176527),2000 [18216640016](https://github.com/lly8666/wbd-next/actions/runs/52689191294/artifacts/18216640016); Game2 400 [18214284964](https://github.com/lly8666/wbd-next/actions/runs/52689191294/artifacts/18214284964),800 [18214688961](https://github.com/lly8666/wbd-next/actions/runs/52689191294/artifacts/18214688961),1200 [18214369605](https://github.com/lly8666/wbd-next/actions/runs/52689191294/artifacts/18214369605),1800 [18215781564](https://github.com/lly8666/wbd-next/actions/runs/52689191294/artifacts/18215781564); Game4 300 [18215896834](https://github.com/lly8666/wbd-next/actions/runs/52689191294/artifacts/18215896834),600 [18214214949](https://github.com/lly8666/wbd-next/actions/runs/52689191294/artifacts/18214214949),1000 [18215756640](https://github.com/lly8666/wbd-next/actions/runs/52689191294/artifacts/18215756640); exact build [18216385012](https://github.com/lly8666/wbd-next/actions/runs/52689191294/artifacts/18216385012), targeted [18215466642](https://github.com/lly8666/wbd-next/actions/runs/52689191294/artifacts/18215466642).
