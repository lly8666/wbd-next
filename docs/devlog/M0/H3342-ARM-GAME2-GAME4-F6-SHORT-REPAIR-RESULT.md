# H3342 Game2/Game4 Fixed6 short-group duplicated repair rows, ARM actual GE20

2026-12-30 UTC. Extend H3341 principle to Game2/4, experimental only.

```feature-impact
{"kind":"none","ids":[],"reason":"Archive H3342 candidate source and six paired actual ARM64 Game2/Game4 Fixed6 GE20 sparse UDP measurements; selected runtime, default, protocol and driver are unchanged."}
```

## Candidate and scope

Candidate `d2c50be3a61dcc1a2755a7f56d19a167d4c0a13d` anchored central `2fc43e315b9d05e892b0d9bb908d7d4194116ab6`. Three changed files `v4_game_fec.rs`, `v4_game_lane.rs`, `v4_game_public_kernel.rs`; no Normal H3341 source in this commit. Linux Game2/4 Fixed6 P2 only, explicit `WBD_H3342_GAME_SHORT_REPAIR=1`, default OFF. Same min(5*k,20) physical logical symbol repair target, max original r if greater, base independent math r unchanged; full16+20 unchanged. Repeated already encoded rows with balanced block-rotated selection; temporary optional tails due+14…32ms after group close and expire+34ms, bounded128; original source/base repair unchanged. Each extra logical FEC row gets fresh Game logical ID and ordinary independent per-lane AEAD/PN/copy timing, genuine M4 credit uniquely tracked per lane for up to250ms. Old Game4 future copies retain base scheduling; optional enqueue skips overdue-old-copy eviction; optional work allowed only when actual Game queue has spare seats (<128) and bounded live extra IDs <256; pressure abandons due optional tail rather than stalling primary work. No new independent FEC math or worker. A/B both have explicit `WBD_H3342_GAME_AUDIT=1` solely to record actual positive physical M4 source/repair per lane; separate extra positive M4 by id/lane independently subtracts from total for base. No default toggle.

## Actual qualification

[52679097841](https://github.com/lly8666/wbd-next/actions/runs/52679097841). Exact no-probe ARM64 production release and checksums, all44 targeted tests including H3342 target+M4 lane dedup/lifetime unit PASS. Combined scratch `ba6249c230286139d0ba38fca7d76257337caea5`. Six independent ubuntu-24.04-arm pairs (3 Game2 and 3 Game4), same-runner sequential AB/BA/AB per mode; 12/12 actual real business arms, 11/12 strict. Sole red Game2 replica2 A cgroup membership instantaneous sample included extra temporary PID3354; actual native program correct, hard cap none, core usage .020/.017, host peak7.1%, valid genuine data/outer/repair physical and scoped link loss-free; preserve as non-strict diagnostic, exclude entire pair from primary strict comparison, no rerun. All other 5 paired strict.

Actual AF_XDP both ends, same previous sparse workload: one client 128B UDP request each20ms (50pps), immediate echo,120s formal6000 accepted each, 5s pre/post not formal, no bulk, no bandwidth/CPU cap. Bidirectional actual outer TCP GE20 netem 200ms each way, actual GE19.26–20.41% independent loss draws. A candidate0/B candidate1. Both outer-repair OFF genuine `V4_PUBLIC_GAME_OUTER repair_enabled=0 outer_data_retransmitted=0 parity_separate=1`; prevents same-lane reused logical ID/frozen replay, retains independent normal two/four lane first copies and real FEC. No exact paired packet loss seed across arms.

## Actual business results

| Mode/job | A→B forward missing /6000 | A→B echo missing /6000 | A→B absolute450ms late-or-missing | A→B successful RTT P95 ms | A→B RTT P99 ms | A→B RTT max ms |
|---|---:|---:|---:|---:|---:|---:|
| G2 rep1 163031009565 |193→1|338→2|338→3|402.507→416.419|404.498→419.133|405.237→450.648|
| G2 rep2 163031009555 nonstrict A |155→2|292→5|292→5|402.553→416.459|404.517→420.270|404.948→434.723|
| G2 rep3 163031009500 |157→2|302→5|302→5|402.475→416.410|404.467→418.610|404.635→441.572|
| G4 163031009514 |0→0|0→0|94→0|406.417→406.386|450.381→410.567|542.509→425.514|
| G4 163031009518 |1→0|1→0|78→0|404.482→404.431|450.290→408.670|544.377→429.449|
| G4 163031009642 |0→0|0→0|92→0|406.451→406.422|450.454→416.475|542.483→427.560|

Primary two strict G2 pairs12000 actual each:
- Forward missing350→3 =2.9167%→0.0250%; echo missing640→7=5.3333%→0.0583%. Absolute450ms deadline misses640→8=5.3333%→0.0667%; >500ms equals final missing. All G2 B successful OWD max<235ms, median RTT≈400.3ms; tail increases~14–16ms conditional on delivery but near-eliminates loss. All three real pairs (including one non-strict A) forward505→5 =2.806%→0.0278%; echo932→12=5.178%→0.0667%; absolute450 miss932→13=.0722%. No substitution or rerun; nonstrict exclusion preserves effect.

G4 three strict pairs18000 each: fwd and echo missing1→0, 0.00556%→0. Absolute450ms deadline missed/late264→0 (1.4667%→0); absolute500ms18→0. Relative same-arm idle RTT+50ms misses151→0 (different threshold because nominal baseline400.3…400.45ms; original 50ms lane creates mass near cutoff). All B successful RTT≤429.449ms vs A max544.377. Median/ P95 essentially flat; P99 falls ~34–42ms. B OWD P99≈206.3ms (same), max225–229ms vs340–342ms. G4 quality improvement primarily timely recovery tail rather than ultimate loss. No game generator or socket/endpoint scoped losses other than intended simulator. All B received packets are not proof of deterministic zero loss.

## True physical repair and CPU/outer traffic

Denominator base configured all-lane copies from actual FEC k_hist/configured r. Positive base physical actual total repair M4 per lane minus tracked extra; extra copy denominator planned row repeats × number of physical lanes.

| Mode | A base configured/actual all lane | B base configured/actual all lane | B extra logical planned/first M4 | B extra physical plan/positive M4 |
|---|---:|---:|---:|---:|
| G2 strict two pairs |102860/102858|104356/104348|78267/78267|156534/156531 (99.9981%)|
| G2 all 3 diagnostic pairs |154356/154350|156532/156524|117399/117394|234798/234785 (99.9945%)|
| G4 all3 strict |313096/313086|313104/313094|117414/117408|469656/469608 (99.9898%)|

All base and extra receiver semantics unchanged. Existing base all-lane near100%; key gain in short-group extra independent physical opportunities, not fixing missing base FEC. Most k1 groups. G2 all B plans base and extra in real M4 both directions; G4 same. Outer replay-off exact; ordinary Game lane copies retained.

| Mode | A→B combined actual TX bytes | A→B summed process CPU seconds | CPU/outer TX GiB A→B | Client TX Mbps A→B | Echo server TX Mbps A→B |
|---|---:|---:|---:|---:|---:|
| G2 strict two pairs |41825822→83145412|7.60→11.63|195.11→150.19 (-23.0%)|.708→1.398|.698→1.397|
| G2 all3 diagnostic |62775805→124718529|11.98→18.25|204.91→157.12 (-23.3%)|.708→1.398|.698→1.397|
| G4 strict |130495038→253766739|19.01→30.76|156.42→130.15 (-16.8%)|1.461→2.844|1.463→2.843|

Combined outer TX increases≈98.8% G2 strict and94.5% G4. Absolute CPU increases~53.0% G2 strict and61.8% G4; per actual outer byte cost decreases. Endpoint TX+RX alternative denominator yields G2 strict108.35→83.41 (-23.0%) and G4 86.93→72.32 (-16.8%). B each endpoint well below one core (G2≈.022… .030 core; G4≈.036… .051). No CPU-bound outcome or endpoint loss; low-rate workload/CPU mix, no extrapolation to sustained saturation.

## Decision

Game2: strong practical improvement in weak-network sparse interactive traffic for approximately +0.69Mbps outer TX per direction. Game4: final loss already essentially zero at original; extra repair primarily prevents 50/140ms delayed recovery, for approximately +1.38Mbps outer TX per direction. Under user quality-first Game objective, both directions have meaningful evidence; Game2 is highest priority. Increased line and absolute CPU costs disclosed; no default or broader-grade/platform expansion selected from this sparse one-rate experiment. High-load short groups, actual mixed traffic, other FEC grades, RAW/Windows/Android and outer replay ON not verified in H3342. Candidate retains full-group path and primary scheduling; future high-load cost of optional short row cache/queue requires verification before universal default. Main unchanged. No added test or repeat after stated result.

Raw G2/G4 and compact strict/all evidence retained in same archive. Exact artifacts: G2 rep1 [18210993197](https://github.com/lly8666/wbd-next/actions/runs/52679097841/artifacts/18210993197), rep2 [18211967265](https://github.com/lly8666/wbd-next/actions/runs/52679097841/artifacts/18211967265), rep3 [18210938056](https://github.com/lly8666/wbd-next/actions/runs/52679097841/artifacts/18210938056). G4 rep1 [18211737870](https://github.com/lly8666/wbd-next/actions/runs/52679097841/artifacts/18211737870), rep2 [18210624008](https://github.com/lly8666/wbd-next/actions/runs/52679097841/artifacts/18210624008), rep3 [18211042449](https://github.com/lly8666/wbd-next/actions/runs/52679097841/artifacts/18211042449). Build [18210839102](https://github.com/lly8666/wbd-next/actions/runs/52679097841/artifacts/18210839102), targeted [18210922531](https://github.com/lly8666/wbd-next/actions/runs/52679097841/artifacts/18210922531).
