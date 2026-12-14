# H2874 — M0 takeover: all-mode owner convergence and system objective

User 2026-12-14: W1Q/L4 all modes, one maintained product architecture, retire superseded code; total delivery and cost rather than isolated micro-metrics; no speculative defensive mechanisms. Keep protocol/lifetime contracts. Experimental branch only; no main merge or physical deployment.

Audited source 858f98452a905b2948b3adfdc98223a1312bd617, PR #80. H2872 run 49204865619 completed: four exact diagnostic 300s periods, 172.921–177.546 Mbps; largest steady gap 3.911s; no >=5s gap reproduced. See docs/evidence/M0/20261214-H2874-HEAD-WITNESS-LOG-READBACK.json. Logs read, raw archives/head correlation not done. Do not declare historical RTO solved or compare diagnostic CPU as an A/B.

## Actual remaining divergence
- Windows `v4_windows_native_runtime.rs` use_w1q_owner defaults !auto (1175), separate RX spawn (2282ff). Game `v4_windows_game_native_runtime.rs` uses WBD_M0_ARCH_WIN_GAME exact-mode flags, optional cooperative RX and extra ready RX after full batch (1772ff, 803ff). Existing mechanics are the basis; converge Normal/Fixed/Auto/Game2/Game4 OFF/FEC owner lifecycle and ready work, not a new scheduler. Preserve per-lane state and Auto control semantics. WinXDP/native product scope; clarify genuinely distinct driver support rather than silently promise physical coverage.
- Linux `v4_embedded_go.rs` 8480ff excludes Auto from default routed L4; explicit EDT selects RAW. `linux_raw_carrier.rs` open_l4 still opens RAW; GameCopyTx fixed-peer and send_game_copy_multimsg separate from routed L4, which rejects game flag. `v4_game_public_kernel.rs` 196ff/675ff uses optional GameCopy only for business batch; lane replacement at 1364 rejects GameCopy. Game ACK/single/repair remain RAW. Cannot solve by global environment switch. Use authenticated lane source/peer routed endpoint with shared physical ring for all send classes; carry TX route identity through live lane handoff and existing retirement. Keep per-lane correctness, FEC, PN/MTU and Stop contracts; no new fallback or scheduler.
- Resolve Auto low-rate and RAW/train8/EDT pacing semantics under COPY carrier before removing branches. Existing downstream router impairment remains equivalent; AF_XDP COPY is not zero-copy and may bypass egress qdisc. Physical support remains unverified.

## System decisions
H2802/H2807/H2812 support W1Q/L4 as convergence target; H2813/14 credit gate reduced short submissions but harmed total throughput/CPU/tail, keep OFF. H2835–37 split FIFO restores TCP but often loses aggregate capacity; no blanket default. H2851 forward jitter amplifies SACK work even at zero loss; H2853 actual SACK wire slot accounting lowers work, retain. H2869 historical long gaps had one-MSS RTO backoff, SACKed tail and open receive window; separate actual head generation/copy/ingress/PAWS/ACK from CPU saturation. Recovery OFF until evidence changes decision. Do not repeat wide old architecture sweep.

H2843 400M offered mixed Fixed/Game overloaded path; H2847 corrected offered workload/calibrated runner. Compare same runner ABBA/BAAB, actual useful goodput + total endpoint/host CPU/GiB + tail gaps, real offered pps/bytes/expansion, per-thread capacity. Keep different CPU runner strata, no SKU filtering or cross-host causal deltas. Calibration context not universal normalization.

## Execution order
1. Complete Windows common ready-owner lifecycle and Auto/Game integration including rotation; qualify exact all-mode build and actual traffic/Stop, compare frozen prior source.
2. Complete Linux routed L4 common send path including Game live lane replacement, Auto pacing and ACK/single/repair. Qualify both ISA, multipeer, mixed and weak directions on matched downstream impairment, actual Stop; physical status separate.
3. Remove obsolete architecture selectors, separate legacy loops/branches and fixed-peer experiment path from active product after exact-source qualification. Keep frozen historical evidence, not maintained alternative implementations. Do not remove shared cold/test driver APIs by name alone.
4. Continue targeted head correlation only where evidence can discriminate; no new recovery mechanism from no-reproduction run.

Status: research checkpoint only, no Rust product changes or new run. Local clone unavailable (DNS); connector source and logs inspected. No independent compilation, no raw archive audit. User goal remains open.
