# H3336 pressure-aware first DATA work, scoped experiment
2026-12-29 UTC.
```feature-impact
{"kind":"none","ids":[],"reason":"Archive H3336 once-scoped pressure bypass comparison; joint goals not met, default/runtime/wire/driver remain selected unchanged."}
```

User specifically authorized one additional structural optimization after H3335's 64 real tests. Preserve Game quality. H3335 selected baseline docs `637be3c19205e7d84d06c5df77c0146d99daeb8e`, experimental source `946a6b9c77c3be3b3a14915516aa701979ae81ea`, selected H3331 product remains unchanged.

H3335 clean all16 pairs positive small-flow tail, voice extra50ms misses43191→179, entire configured physical98.50→99.44%, path-byte-weighted combined outer CPU/GiB+0.92%. GE20 all16 weak pairs actual physical 97.997→99.664%, but combined outer CPU/GiB+19.55%, low G2 Off/F0/F1 severe goodput and loss/efficiency regressions; e.g. G2 Off no FEC, actual physical both100%, A/D TCP120.23→47.78M, actual send calls97873→95901 vs records1019959→497673, average10.42→5.19, Middle TCP process batch15.38→4.94 and turns31205→43611. Peer Middle rejection18981→1467. 220580 D owner turns, zero-MTU grant only3, actual granted seat total3,528,424 but actual first DATA200649; thus not just FEC reservation full. Fixed overhead plus cadence changes plausible, not proved entirely by average batch. Source code: normal native_credit zero with pending uses native_waiting; actual M4 receipt native_admit_at schedules native resume; H3335 own deny >=1ms timer and redundant send_mss() reselects options/SACK despite opts already available. Positive real M4 receipt is not the same as native attempt, existing note_middle can update attempt time on failed sends, so debt/recovery evidence must separately use actual positive copied.

New design: C explicitly no-pressure bypass original native batch/credit/pump/wake, no fixed short seat, no full per-packet grant/options overhead; pressure only true real old due physical, closed/math/first-copy actual debt, low actual all-lane source cap, actual mixed FIFO/ingress pressure or real sustained terminal missing. Avoid normal single-turn exhaustion and future-not-ready stagger as 'pressure'. Need hysteresis quickly recover by true drain, not per-grade fixed parameters. Pressure uses H3335 early first new-DATA gate, already-generated FIFO always consumes actual available physical seats and is never blocked by second gate. Native actual M4 completion preferred for ordinary same-batch exhaustion; actual FEC/physical deadline only for genuine still-unavailable work; preserve ACK/UDP/recv/retransmission. No waiting to fill group/extra thread/dedicated queue/BBR/FEC/driver/wire changes. Off no FEC cohort. One cold independent selector; A original and B H3335 behavior retained.

Exactly four representative same-host A/B/C comparisons initially: G2 Off GE20/400ms, G2 F0 GE20, G4 F6 GE20, G4 F6 health; no cap/outer line bandwidth limit. Natural mixed two longTCP+UDP/voice/Ping/direct and actual configured physical FEC ledger. User criteria weak dual outer CPU/GiB preferably ≤A+10%, G2 Off business≥85%A, G4F6 all-configured physical≥98%, healthy voice P99<50ms, weak actual loss/tail not materially worse. Must retain complete business SHA/EOF/owned Stop and same actual source, same netem parameters but distinct random draw. Record actual records/system call, TCP batch, owner active vs bypass, real positive M4 vs genuine deadline recoveries, CPU/physical paths and scope flags. If joint fails do not run all matrix; one authorized structural experiment first.

Initial detached `712570b96eae23dbfac044bdd7c19a13ab3b5dc7`, 8 files. Independent review confirms first-DATA gate bypass once at flush entry, original early pump/native32, actual due/row/EDF still kept on C even in bypass (not identical to entire selected A outer coordinator). Pressure begins on actual source credit shortage with demand, or actual old physical/real math/mixed residual >=2 owner turns, sustained terminal misses two meaningful100ms intervals, 5ms continuous clear hysteresis; true busy-path timing not inferred from count of idle turns. Existing scope B legacy unchanged. Remaining potential mixed pressure false positive normal32→16 FIFO residual, so actual phase source metrics and cause counters are essential. C exact cold WBD_H3336_WIN_GAME_PRESSURE_FIRST=1; A both off; B H3335 only, both observers1. C pressure STOP active/bypass entries/exits/cause and actual accepted source batches; original H3334 grant counters C only active scope.

Build-only [52522009806](https://github.com/lly8666/wbd-next/actions/runs/52522009806) 3/4 H3336 unit PASS, last test incorrectly expected write2920 although 4096 send ring still retained earlier unACKed1460. Correct test-only child df021d7c exact actual remaining2636 and full true generation/receipt assertions. Build-only [52523012578](https://github.com/lly8666/wbd-next/actions/runs/52523012578) reached subsequent actual M4 resume assertion then failed solely because test sampled now twice (8µs difference). Second pure test child `d97093b0765ac0bafde5676d35b77daa51e87aec` captures one receipt_at, asserts real positive admit and no EDT tail, expected=max(old now,receipt_at), all waiting/actual bytes assertions preserved. No production source alterations between these children, none of earlier builds triggered actual business. Final exact native build [52523879693](https://github.com/lly8666/wbd-next/actions/runs/52523879693), then only one 4x3 actual run.

## Exact actual four-cell outcome

Final native build all PASS (4 H3336 unit including positive receipt,2 H3335,3 H3334,3 H3333,6 H3332,2 shared, ABI99/99). Actual sole [52524757796](https://github.com/lly8666/wbd-next/actions/runs/52524757796), all 4/4 jobs green, 12/12 actual SHA/EOF/owned Stop and observation. Artifact IDs in raw/compact. Each A/B/C same runner, no CPU cap/no line bandwidth cap, mixed two long TCP, 35s formal. C new selector on exact d97093b0, B H3335 legacy on, A selected old; all receive real configured ledger and M4. Actual GE20 netem samples same parameters, separate draws; keep G2F0 A actual WSL softnet/unexplained extra 15 drops; all other arms guest global squeeze only, no claim of equal achieved loads. G2 Off A weak business unusually low (18.31M, Win/peer cores .367/.274; prior same config H3335 A120.23M): preserve valid business receipt but cannot infer general A-level gain or claim stable 85%-of-normal restoration. GE20 down actual A G2Off ~19.42% vs B/C20.22/19.87, other actual loss rates close20%; current test not identical deterministic network loss.

| Scenario & metric | A old | B H3335 | C H3336 |
|---|---:|---:|---:|
| G2 Off GE20 TCP Mbps |18.313|54.893|71.148|
| combined outer CPU/GiB |93.655|63.461|58.130|
| Win / peer cores |.367/.274|.650/.585|.721/.693|
| actual physical % |100|100|100|
| actual SendEx records/call |3.47|5.76|6.91|
| actual TCP packets/batch |2.71|6.30|9.14|
| voice100 P99 ms |891.158|866.442|906.467|
| voice forward misses |203|223|204|
| voice echo misses |400|449|391|
| small/bulk UDP missing |212/202|200/233|216/199|
| G2 F0 GE20 TCP Mbps |180.309|69.474|87.749|
| combined outer CPU/GiB |28.649|38.645|35.557|
| Win / peer cores |.833/.971|.546/.468|.580/.556|
| configured math/first/phys% |99.996/99.996/99.996|100/100/100|100/100/100|
| MTU full % |95.717|85.408|89.586|
| actual SendEx records/call |8.67|5.14|5.81|
| actual TCP packets/batch |15.43|6.04|7.24|
| voice100 P99 ms |913.825|875.941|857.490|
| voice forward misses |37|32|32|
| voice echo misses |184|179|168|
| small/bulk UDP missing |49/55|41/94|47/104|
| G4 F6 GE20 TCP Mbps |30.220|25.555|25.242|
| combined outer CPU/GiB |52.959|53.067|53.131|
| Win / peer cores |.976/1.357|.929/1.099|.917/1.098|
| configured math % |97.916|99.674|99.492|
| first M4 % |97.916|99.663|99.469|
| actual configured physical % |97.735|99.596|99.423|
| MTU full % |55.450|47.610|44.229|
| SendEx records/call |6.31|4.58|4.62|
| TCP packets/batch |4.63|5.34|5.24|
| voice100 P99 ms |505.035|430.742|458.208|
| voice forward/UDP missing |0|0|0|
| voice echo missing |41|31|23|
| G4 F6 healthy TCP Mbps |38.924|35.999|43.847|
| combined outer CPU/GiB |46.499|39.229|36.876|
| Win / peer cores |.976/1.398|.860/.964|.918/1.129|
| configured math % |96.458|99.336|97.265|
| first M4 % |96.458|99.312|97.100|
| all configured physical % |95.913|99.305|96.928|
| MTU full % |74.073|88.098|81.726|
| SendEx records/call |8.88|7.96|9.00|
| TCP packets/batch |5.07|9.91|13.10|
| voice100 P99 ms |105.615|18.018|82.826|
| voice forward/UDP misses |0|0|0|
| voice echo missing |0|12|25|
| voice >50ms misses |73|15|147|
| Gateway successful Ping P99 ms |19|33|93|

GE20 Pings all actual_sent unknown cutoff; successful replies G2Off26/26/23, G2F0 26/22/26, G4F6 31/31/31; not a full attempt-rate claim. All accepted source and actual receipt counts in paired raw. Exact pressure metrics from C: G2 Off bypass117934/active434 turns, actual source bypass300860/active5480 (1.79% active), entries/exits60, source/due/math/terminal zero, mixed65, receipt waits2420/resumes304, owner waits406, deadline waits0. G2 F0 bypass236389/active501 turns (99.79% bypass), source bypass356650/active1548 (0.43% active), entries/exits21, only mixed22, receipt waits162/resumes70, owner48/deadline162. **Despite near-complete bypass, G2 F0 C still only 48.7% A business and +24.1% A unit outer cost; B→C improves +26.3% business and −8.0% unit cost, not fully restores A.** In G2 Off C B→C business +29.6% and unit cost −8.4%; batch increases vs B but historical A120M→C71M not a same-machine paired proof. The current A anomalously low, no rerun to selectively repair comparison.

G4 F6 GE20 bypass72297/active51725 turns (41.7% active turns), source bypass64112/active51895 (44.73% active actual sources), entries/exits1495, due3937, terminal2443, receipt waits881/resumes218/failed3; quality≥98% physics and combined +0.32% vs A, voice P99 improves vs A (+27ms vs B, echo improves). G4 F6 healthy bypass27815/active38149 turns (57.8% active), actual sources bypass117017/active61834 (34.57% active work), entries/exits1010, source14, due1137, math390, mixed277, terminal21198, meaningful terminal444 and bad200, pause2, real receipt waits9934/resumes2772/failed90. B→C larger true batches and reduced unit CPU but 96.928% actual complete protection <98 and voice82.826ms>50, so fails quality. Repeated transitions and real loss-repair deficit show on/off decision did not maintain stable whole-cohort workload; virtual reset does not clear actual FEC/physical obligations. Genuine first-DATA receipts separate from attempt as designed.

## Decision
**Do not proceed full matrix and do not select H3336 as default.** User's representative joint threshold not met (G2F0 weak unit cost +24.1% vs required preferably ≤10; G4 F6 healthy physics96.93%/voice82.8ms vs desired≥98/<50; G2Off A weak throughput atypical, cannot assert robust restoration). G4F6 actual GE20 largely succeeds. H3335 remains stronger healthy quality architecture; both new source policies are research only. Importantly the experiment is strong negative evidence against attributing all weak cost to excessive active first-DATA gating: G2 F0 barely ever gate-active and real repair perfect, yet remains far from A. C no-pressure reverts new DATA generation path but retains new outer scheduler/row budget/EDF/all-lane. Independent exact-source audit: runtime work_budget/quality remain cold true across bypass; A's H3314 proportional pre/post based real live/provisional rows and H3315 feedback are replaced by new pre_budget total−1 and post total−pre; actual due can consume a whole physical-first turn and postpone math, quality_edf/fresh_source_credit min all lane/no eviction remain true, optional extra RX moved after post instead of A before. In immediate two-lane Game2, this can split otherwise natural source+math+already ready service into more small synchronous M4 batches; no individual switch A/B tested, so not claimed quantitative cause. Actual source scarcity trigger zero G2F0; pervasive low batch despite bypass confirms gate alone insufficient. Healthy G4F6 state samples after source/post, due/math/mixed need two rounds and terminal two 100ms windows (vs repair TTL 5ms); exit current clear5ms ignores outstanding future 50/140ms physical ranks. Reset clears only virtual future reservation (never actual jobs), but can permit new source overlapping those obligations. 1010 transitions/actual bad200 in healthy support a reactive timing issue. Future should isolate complete selected A production/scheduling bypass in low pressure alongside genuine FEC/physical conservation, preserve true still-future Game4 work liability and avoid oscillation; not blindly refine the on/off threshold. No additional build/product edits/test run after sole scoped 12-arm outcome.
