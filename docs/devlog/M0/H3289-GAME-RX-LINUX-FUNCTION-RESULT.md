# H3289 — Game4 native Linux RX batch paired functional and CPU evidence

2026-12-26 UTC. **PASS_FUNCTIONAL_NATIVE_LINUX_PAIR / NARROW CPU-EFFICIENCY SELECTION / NOT RX-SATURATION QUALIFIED.** Two real same-host Game4 Fixed6 UP business legs passed all original hard integrity and teardown gates, with only Linux server receive batch selector changed. Real batch operation saved RX CPU in this particular sender-limited native x64 test. Both arms had **zero actual AF_PACKET kernel drops** and the receiver was not saturated; this does not reproduce or establish a cure for the independently measured 27.674% Win→WSL Game4 Fixed6 AF_PACKET overflow. One actual small FEC protocol-rejection delta was observed while all logical sources were still accounted for. A separate narrow Linux server CPU-efficiency selection has been made explicitly below; no claim of curing the demonstrated Win→WSL bottleneck.

## Exact inputs, qualification and pressure scope

- [51980365786](https://github.com/lly8666/wbd-next/actions/runs/51980365786), job 160715193615 **SUCCESS**, fixture commit `172e20026efba5e950ed20441ff71ba3ff4a85c8`. [Artifact 17924163951](https://github.com/lly8666/wbd-next/actions/runs/51980365786/artifacts/17924163951), 1,565,562 B, SHA256 `c0a4405beb1bb423df15dd1db0876e731e8d2d02f000e00d2a454aa7de7fed07`. Raw complete per-arm receipts, logs and CPU samples retained.
- Both native Linux x64 endpoints are the same production no-probe binary source `65176c94c210ff2d84b5d3f2abd466d057c00465`, from [51976486174](https://github.com/lly8666/wbd-next/actions/runs/51976486174) release artifact [17923298017](https://github.com/lly8666/wbd-next/actions/runs/51976486174/artifacts/17923298017), actual SHA256SUMS/manifest checked. No additional rebuild, no Win/WSL leg, no extra mode run. Original Linux receipt fixture adapted minimally from `e67c3af58c3897ad7ea883adb6d28a41ebfbf060`.
- Both endpoints authenticated Game4 Fixed6, small-strict normal rank, actual L4 TX backend and actual AF_PACKET RX. `WBD_H3288_SPARSE_ISOLATION=1` and `WBD_M0_RX_PACKET_STATS=1` in both processes and both arms. Client `WBD_H3289_GAME_RX_BATCH=0` both; server 0→1 sole variable; actual process env verified. Shared mailbox capacity **client160/server128 unchanged**.
- One real x64 runner, different physical core groups: actual client product pinned CPU0, server CPU1, apps CPUs2,3; groups [0,2] and [1,3] (SMT siblings shared with apps, not two fully isolated computers). Both product thread affinities were actually validated; sender/receiver pins are not the same CPU. Four complete TCP streams, formal 75s continuous UP, 15s prelude and 10s recovery; offered tiny UDP 12kpps ×128B, large UDP 2kpps ×1152B, voice-up50pps and voice-down100pps plus same-WAN direct5pps and real gateway Ping, short TCP. Router netem25ms each way, no rate shaper, no loss injection, no extra buffers, qdisc drops=0 in both directions/arms.
- Both business/qualifier receipts true, 75 resource samples each, four exact hash/EOF TCP flows, 75/75 positive formal TCP bins, real authenticated QoS/FEC/backend receipts both ends, complete logical owner Stop (1 start=1 stop each role), XSK copied/completed pending0 and shared TUN reader joined, native client/server stop=0, all four namespaces/TUNs removed. No probes or retries.

## Actual per-FD receiver result

All final socket readings generation5, incarnation1, reason=stop; no hot FD rekey observed in either arm. All eight server FD readings and both sets of client FD readings have drops=0.

| Server lane | AF_PACKET packets off → on | Drops off → on | RX thread CPU s off → on | ON calls / observed | ON peak |
|---|---:|---:|---:|---:|---:|
| 1 | 3,315,510 → 3,329,604 | 0 → 0 | 15.5265 → 14.5438 | 970,906 / 2,959,324 | 8 |
| 2 | 3,314,945 → 3,328,672 | 0 → 0 | 8.6535 → 7.5002 | 1,018,266 / 2,975,169 | 8 |
| 3 | 3,313,755 → 3,327,250 | 0 → 0 | 8.4293 → 7.3895 | 1,064,757 / 2,954,353 | 8 |
| 4 | 25,142 → 25,118 | 0 → 0 | 0.1243 → 0.1423 | 21,959 / 8,180 | 8 |
| **Total** | **9,969,352 → 10,010,644** | **0 → 0** | **32.7337 → 29.5757** | **3,075,888 / 8,897,026** | **8** |

Real client L4 published=completed 9,969,328→10,010,620, full=0 pending=0; only 24 difference to independent server matching FD arrivals in each arm. Server `M0_GAME_M4_RX_STAGE_BOUNDARY raw`=9,930,778→9,972,090; AF_PACKET arrivals minus raw=38,574→38,554 (non-DATA ACK/parse distinctions, not labeled loss). Client reverse socket arrivals 2,503,264→2,448,902, drops0 both, client batch absent as required. Server forward TUN delivered=858,122→861,221; actual native TCP ingress offered607,997→611,080, full53→78 (subsequent TCP exact). No actual AEAD denial, stale, capacity, scope, TUN write or TUN commit failure in either server arm.

Enabled batch witnessed:
- 8,886,349 actual already-ready DATA slots and 10,677 ACK slots = 8,897,026 observed; no rejected/truncated/skipped ACK or terminal-unprocessed slots.
- 3,075,888 actual recvmmsg calls including 1,113,650 empty calls; 1,962,238 nonempty batches. Mean **4.5341 observed/nonempty** or 2.8925/all calls. 89.11% of the server raw DATA passed through the batch path; remainder via the original idle fallback. No wait-to-fill or business-queue growth.
- Sum of actual RX-thread CPU from worker start to Stop fell **9.65%** at +0.414% physical packet arrivals, approximately **10.02% less CPU per observed socket arrival**. These worker counters use the full ~110s worker lifetime, not the formal process window.
- Formal server process CPU 46.10→42.88s (−6.98%); 47.792→44.222 CPU s/GiB (−7.47%). Client process CPU 73.16→73.14s; 75.846→75.429 CPU s/GiB. Actual transmitter CPU0 reached 100% mean and all 74 sample intervals ≥95%; receiver CPU1 mean 68.11→64.79%, peak70.71→66.33%, **zero ≥95% intervals**. Thus the receiver had real headroom already. This is one same-host CPU-efficiency signal, not a full saturation throughput comparison.

## Ordinary business and source-side pressure

| Formal pressure measure | RX batch=0 | RX batch=1 |
|---|---:|---:|
| TCP four flows exact/hash/EOF; positive bins | 4/4; 75/75 | 4/4; 75/75 |
| TCP formal Mbps | 84.5264 | 84.9379 (+0.487%) |
| Voice-up 50pps forward / echo | 3,750/3,750; 3,750/3,750 | 3,750/3,750; 3,750/3,750 |
| Voice-up P99 RTT | 53.077ms | 52.832ms |
| Voice-up P99 one-way (same monotonic host) | 27.658ms | 27.543ms |
| Voice-up 50/100/150ms deadline misses | 0/0/0 | 0/0/0 |
| Voice-down 100pps forward / echo | 7,500/7,500; 7,500/7,500 | 7,499/7,500; 7,499/7,500 |
| Voice-down P99 RTT | 52.774ms | 52.728ms |
| Voice-down 50/100/150ms deadline misses | 0/0/0 | 1/1/1 |
| Direct 5pps forward/echo, P99 RTT | 375/375, 375/375, 50.150ms | 375/375, 375/375, 50.139ms |
| Gateway Ping | 200/200 P99 57.9ms | 200/200 P99 57.2ms |
| Loaded short TCP exact ≤2s | 8/8, P99 110.505ms | 8/8, P99 110.177ms |
| Tiny bulk 12kpps accepted → delivered | 899,776→711,975 (20.872% missing) | 899,808→713,923 (20.658%) |
| Large bulk 2kpps accepted → delivered | 149,964→130,925 (12.696% missing) | 149,976→132,076 (11.935%) |

Actual same-host offers matched within 7% for all five UDP flows; tiny bulk minimum midwindow offer99.733% target both; large99.6→99.8%. All app UDP origin socket drops 0. Actual remaining bulk losses reconcile **exactly** with client source mailbox Elastic refusal+eviction, not AF_PACKET:
- Off: small missing187,801 + large19,039 = **206,840**, client source Elastic refused156,244 + UDP evicted50,596 = **206,840**.
- On: small missing185,885 + large17,900 = **203,785**, client source Elastic refused155,786 + UDP evicted47,999 = **203,785**.

Both client D source protections actual cap160, protected_cap32, admitted12,727→12,726, reclaimed1,313→1,109, refused0 both, served all, no invariant error. Server D cap128/protected8 admitted9,967→9,561, refused0→1, served all admitted, consistent=true, inactive after demotion, pending/ordinary_pending/invariant_errors=0. The one candidate voice-down miss has a matching actual server source D refused count, but there is no per-flow/sequence identity proof linking them. No new QoS capacity or broader D selection was made.

## FEC/protocol exactness and residual signal

Both original protected Fixed6 profiles actually applied on client and server, depth2, lane count4; client logical source_offered1,466,119→1,472,301 and parity_offered=parity_copied1,839,739→1,847,651. Reverse server source_offered271,653→265,493, parity_offered=parity_copied346,486→339,107.

Forward server systematic_candidate1,466,119→1,472,298, recovered_candidate0→3. Therefore **all** offered original client logical sources are counted at the receiver in each arm; candidate 1,472,298+3=1,472,301. Reverse originals also exactly accounted for. Candidate server FEC reported **9 conflicts/failed** (raw Invalid=9) vs baseline0. No FEC invalid/capacity/codec/state/frame rejection; no AEAD/stale/TUN/commit failure. This real small protocol delta is retained, not mislabeled zero rejects or proven packet loss. All business/Stop qualifiers and exact TCP receipts passed despite it. Do not infer conflict cause or change replay/FEC behavior from this experiment.

## Disposition

No receiver socket pressure was formed on this pure Linux native pair; observed source-side sender CPU was saturated. The enabled implementation is now **functionally qualified on x64 native Game4 Fixed6 server RX in this setup**, with a useful measured CPU signal and no material ordinary-business latency/throughput regression in the single pair. It does not demonstrate elimination of the separate actual Win→WSL AF_PACKET overflow documented in [H3289-GAME-RX-SOCKET-PRESSURE-RESULT.md](H3289-GAME-RX-SOCKET-PRESSURE-RESULT.md). The prior original Win/WSL runs remain red/limited exactly as archived; no repeat was performed here.

## Narrow CPU-efficiency selection, not a congestion cure

Selected candidate source `a18c96615f862600e67c2b3779c89770592ff3a4`, exact `v4_game_public_kernel.rs` blob `b32a9833b682c93bd52c300d6efe28f2c5cf1354`, based directly on the tested opt-in `65176c94c210ff2d84b5d3f2abd466d057c00465`. Only cold selection, cold scope receipt and CPU-diagnostic predicate changed; the tested eight-slot receive/AEAD/FEC/Health/rekey/Stop packet path is unchanged. The choice weighs the measured server RX CPU/packet −10.02% and total CPU/GiB −7.47%, actual ~10M physical arrivals, stable formal TCP and voice RTT, all logical sources accounted for, and no substantial ordinary-business quality deterioration. The one source-queue refusal/one reverse voice miss and nine FEC conflicts are retained explicitly; they are not erased by the decision. In particular, the FEC delta did not cause a source accounting deficit and no codec/AEAD/TUN/commit failure was observed.

The selector uses the actual `game.has_game_fec()` result after authenticated adapter setup, not a requested mode string. Native Linux, server role, four actual lanes, actual installed Fixed FEC are all mandatory for the new unset default. `WBD_H3289_GAME_RX_BATCH=0` explicitly restores single receive in all scopes; explicit1 remains an experiment opt-in for otherwise unsupported-by-default scopes. Android, client, Game2 and Game4 Off stay unset default off. It is a code selector for Fixed FEC generally; the actual business evidence here is Fixed6 only. No additional CPU-clock reads on the new default: per-thread diagnostic CPU/wall time is read only with existing packet-stats opt-in or explicit1 experiment. Existing batch counters remain. One cold `H3289_GAME_RX_BATCH_SELECTED` identifies the actual group/role/lane count/FEC/selector status.

Selected-source x64 no-probe unit+production build [51981563152](https://github.com/lly8666/wbd-next/actions/runs/51981563152) **SUCCESS** (job160719008012): two exact units passed, zero failed, 877 filtered (cursor/order/rekey and unset/explicit0/explicit1/invalid selector matrix). [Production peer artifact 17925801900](https://github.com/lly8666/wbd-next/actions/runs/51981563152/artifacts/17925801900), 16,137,410 B, SHA256 `219bd535a4be698234b679795f1a669ae8514b3d7586ae2be2b4f0401cd17afd`; [unit artifact 17924873376](https://github.com/lly8666/wbd-next/actions/runs/51981563152/artifacts/17924873376). Actual manifest exact selected source, production=true, probe exports=false, original native feature flags and SHA256SUMS passed. No new business test was initiated; the explicit1 packet path is the qualified pure-Linux pair above. This is an independent efficiency choice on the narrowly evidenced Linux server scope, not a claim that the Win→WSL 27.674% AF_PACKET overflow was resolved, or that Windows, Android RAW, Game2, Game Off or other endpoint roles have proven benefits. No further real network tests were initiated.
