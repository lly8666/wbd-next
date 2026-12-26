# H3289 — Game receive socket pressure: actual boundary evidence and unselected batch candidate

2026-12-26 UTC. **DIAGNOSED / RX BATCH NOT QUALIFIED.** The completed real Game4 Fixed6 upload baseline proves large Linux AF_PACKET receive-queue loss under the deliberately single-CPU product pressure. It is not a WinXDP submission/completion deficit. The experimental same-lane eight-slot natural-ready batch compiled in all four native targets and passed its narrow cursor unit on both Linux architectures. **No actual business leg with the batch selector enabled completed or even started.** Retain the original single-packet receive default; do not infer a throughput, loss, latency, CPU or all-mode improvement from the available evidence.

## Exact frozen products and experiment scope

- Previous Windows release: `3f55da5a1a6f9b73e65ae6e6cf38f9aefeec72f1`, official portable package run [51958589726](https://github.com/lly8666/wbd-next/actions/runs/51958589726), artifact [17916112323](https://github.com/lly8666/wbd-next/actions/runs/51958589726/artifacts/17916112323). Exact actual DLL SHA256 `361e250650a1db82fe1325387cc71e3af7916cbfc493f53725710cfe723708be`, Go executable SHA256 `c579e7ed1b52a1cc41da353cdb1440dfb1c7b2c5d5734ef548f0f5d46751f001`. Actual portable package manifest, driver installation/reinstallation, ABI closure, native production flags and binary hashes verified on the runner. No Win source candidate was mixed into this test.
- Common Native QoS candidate source: `5c442db82eec378586dc5984f1a8d97c2531e489`.
- Diagnostic-only source: `bb3a683971dc31a12bdd79d82e4a770c1b044258`. Reuses existing actual `getsockopt(SOL_PACKET, PACKET_STATISTICS)`, opt-in `WBD_M0_RX_PACKET_STATS=1`. Exactly once per actual retired FD and final RX Stop, with lane, generation, incarnation and reason. No per-packet diagnostic clock or default counter.
- Experimental Linux/Android Game RX candidate: `65176c94c210ff2d84b5d3f2abd466d057c00465`, `v4_game_public_kernel.rs` blob `0ef278ff223c5b239f02916261c78beca573dde7`. `WBD_H3289_GAME_RX_BATCH=1` is explicit experimental opt-in; unset/0 retain original `recv_one_control`. Existing `receive_kernel_multimsg_with_sack` / IPv6 variant receive <=8 already-ready records from the same FD, with bounded synchronous scratch only (16 KiB per eligible lane, no additional business queue, packet slots, threads, bandwidth cap or FEC budget). Empty ready read falls back to the original blocking/poll read. An observed batch is drained in original slot order before the real lane-rekey boundary; Stop can discard unprocessed scratch, never report it as a delivery. Existing exact tuple/persona/MTU checks, Android AUX, lane AEAD/PN/replay, shared FEC receive, Health evidence, first-delivery reservations and TUN/driver receipt handling are retained.
- Intended comparison: exact same old Windows package + same new Linux x64 peer bundle on one hosted Windows/WSL runner, RX selector 0 then 1, packet stats enabled in both. No FEC reduction, queue increase or code change to Win. Real Game4 Fixed6 IPv6 outer MTU configured 1460, high rank/small-strict. 75s formal uplink pressure + 15s idle + 10s recovery, four TCP streams, 128B tiny bulk UDP offered at 12kpps, 1152B bulk UDP at 2kpps, independent 50/100pps voice-like UDP echo and direct IPv6 control. Clean underlay, no application or external rate cap. Product affinity Win mask1/WSL CPU0; apps on remaining cores1–3. Hosted Windows/WSL are not physically isolated from each other.

## Native build qualification (not performance qualification)

[51976486174](https://github.com/lly8666/wbd-next/actions/runs/51976486174), immutable workflow commit `9e771b53cf1ae89360ead4e1070338fc3ce337e3`, exact source `65176c94...`. All four build jobs succeeded. Actual Linux and Android manifests, SHA256SUMS, production_release=true, test_probe_exports=false and feature set `m0_v4_embedded_go,fec2_product_record,native_fec_acceleration` verified; Rust 1.85.1.

| Target | Production artifact | Narrow unit |
|---|---:|---|
| Linux x86_64 | [17923298017](https://github.com/lly8666/wbd-next/actions/runs/51976486174/artifacts/17923298017) | [17923461416](https://github.com/lly8666/wbd-next/actions/runs/51976486174/artifacts/17923461416), 1 passed |
| Linux ARM64 | [17923655383](https://github.com/lly8666/wbd-next/actions/runs/51976486174/artifacts/17923655383) | [17922658442](https://github.com/lly8666/wbd-next/actions/runs/51976486174/artifacts/17922658442), 1 passed |
| Android x64 | [17922504107](https://github.com/lly8666/wbd-next/actions/runs/51976486174/artifacts/17922504107) | Native build only |
| Android ARM64 | [17922363698](https://github.com/lly8666/wbd-next/actions/runs/51976486174/artifacts/17922363698) | Native build only |

Exact targeted `v4_game_public_kernel::h3289_game_ready_cursor_exact_order_ack_guard_and_rekey_boundary` passed on each Linux architecture (0 failed, 877 filtered). It exercises already-observed cursor order, ACK gating, rejected/truncated slots, and the drained-batch rekey boundary. No actual Android Game RX batch business was run. These results do not establish real network correctness or improvement for enabled batch.

## Independent complete real baseline (RX batch=0)

Actual [51977791165](https://github.com/lly8666/wbd-next/actions/runs/51977791165), job 160707042500, fixture `51f01ef6886267fe4396b1361651173772ea8d6c`, artifact [17923787676](https://github.com/lly8666/wbd-next/actions/runs/51977791165/artifacts/17923787676) (367,690 B; SHA256 `0ba59a70c420cb3ca7acc90512d0e251bb7a91cac3513eefe9385ded17bd1b62`). Original E2E business process exited rc=0 in 122s and emitted `WL_PUBLIC_REAL_MODE_RESULT game4-fec PASS`, `WBD_WINDOWS_STARVATION_WORKLOAD status=MEASURED`. The **outer fixture post-verifier** then failed due to obsolete exact-same-product-source assertion (see run history). The original action remains red; the independently retained real baseline is valid boundary evidence. There is no paired enabled comparison.

### Actual per-lane kernel receive reconciliation

All four Linux sockets used actual 8,388,608 B effective SO_RCVBUF (4,194,304 B requested, not kernel-capped). All reports are from the original socket owner at final Stop, generation=5, incarnation=1 (no hot FD retirement during this valid leg). Batch marker enabled=0, slots/calls/observed/data/acks/rejected/truncated/skipped/empty/peak/terminal_unprocessed all zero, i.e. genuine original single receive. The counters below are actual kernel packet counts, **not application packet loss**.

| Lane | AF_PACKET packets | AF_PACKET drops | Non-dropped packets | RX thread CPU s | RX thread wall s |
|---|---:|---:|---:|---:|---:|
| 1 | 2,679,606 | 935,900 | 1,743,706 | 18.1392 | 120.084 |
| 2 | 2,473,653 | 761,193 | 1,712,460 | 17.7244 | 120.086 |
| 3 | 2,347,497 | 460,430 | 1,887,067 | 17.7784 | 120.135 |
| 4 | 295,876 | 138 | 295,738 | 4.0476 | 119.470 |
| **Total** | **7,796,632** | **2,157,661 (27.6743%)** | **5,638,971** | **57.6896** | — |

- Real Windows XDP TX published=7,797,098 and completed_before_close=7,797,098, credit_limited=completion_waits=invalid=0; only **466** difference vs all four Linux matching socket arrivals. This is not proof of individual delivery from a TX descriptor, but independent actual kernel arrival totals nearly reconcile.
- Linux `M0_GAME_M4_RX_STAGE_BOUNDARY`: raw=5,619,844, timeout=39, other=0, rx_owner_lock=5,539,754, authenticated_some=2,338,550, duplicate_none=3,002,295, invalid=198,922, replay_dup=36, stale=80,041, aead_denied=capacity=scope=stopped=game=tun_fail=tun_commit_fail=0, tun_delivered=888,471. Non-dropped AF_PACKET minus raw DATA = 19,127; pure ACKs/other parser distinctions remain outside raw DATA, so this difference is not labeled loss. The much larger 2.158M physical gap is independently measured at the kernel queue **before** the authenticated receiver.
- The server WAN interface also saw about 7.797M incoming packets; all sampled router/server qdisc drop counters were zero. WAN/softnet drop observations total hundreds, not millions. Ordinary application UDP socket drops were zero. No fictitious physical→logical or FEC parity→business delivery conversion.
- Actual Win FEC pipeline depth2 lanes4 source_offered=1,190,347 repair_copied=1,433,042. Server reverse pipeline source_offered=123,855 repair_copied=147,188. These are logical row/repair receipts, not interchangeable with physical multi-lane socket counts.
- Linux native TCP ingress offered (lanes1/2/3/4) 107,339/82,601/63,802/15,677; full 8,056/5,884/4,518/1,937; disconnected=0 each. Actual bounded TCP backpressure also occurred; all four final TCP business flows passed exact hash/EOF. No attribution of all remaining voice loss to a particular FEC symbol or source packet without a cross-boundary sequence map.
- Actual Game4 server authenticated small-strict D selector enabled=1, witness=1, OWNER_START and OWNER_STOP, capacity=128 protected_cap=8 per_flow=8, admitted=10,884 migrated=3 migrations=8 blocked_migration=0 demoted=4 reclaimed=9 refused=365 served=10,883 pending=ordinary_pending=invariant_errors=0 consistent=true. This is server **source** isolation, not a remedy for the incoming AF_PACKET wire queue.

### Actual ordinary business and CPU

| Formal pressure metric | Completed RX batch=0 |
|---|---|
| Four TCP flows | **4/4 exact hash+EOF**, 244,335,890 formal bytes, 26.0625 Mbps total; max measured silence 0.967s |
| Voice 50pps | 3,303/3,750 forward received, 447 missing (11.92%); echo 3,186/3,750; RTT P50/P95/P99 290.791/385.829/446.824ms, max 527.677ms; 0 origin UDP socket drops |
| Voice 100pps | 6,563/7,489 forward received, 926 missing (12.36%); 11 generator skips excluded; echo 6,358/7,489; RTT P50/P95/P99 290.437/383.493/448.413ms, max 554.111ms; 0 origin UDP socket drops |
| Combined voice forward | 1,373/11,239 missing = 12.2164%; not an inferred physical packet ratio |
| Independent direct 5pps | 375/375 forward and echo, zero loss, P99 RTT 18.071ms; proves ordinary direct path continued during tunnel pressure |
| Tiny bulk UDP | 747,736/862,688 received, 114,952 missing, formal 10.1727 Mbps; origin socket drops 0 |
| Large bulk UDP | 127,018/146,864 received, 19,846 missing, formal 15.5517 Mbps; origin socket drops 0 |
| Linux process CPU | 81.39 CPU s / 100.266s independent sampled window, 0.812 core-equivalent, 180.0 CPU s/GiB |
| Win process CPU | 43.1875 CPU s / 100.266s, 0.431 core-equivalent, 95.51 CPU s/GiB |
| Pinned guest CPU0 | 14 consecutive pressure intervals >=95%; actual 99.44–100% (12 intervals 100%), while other app cores not the product pin |

Idle voice forward loss was 0; baseline idle RTT median 1.631/1.629ms. Recovery forward loss also zero on both voice flows, but some delayed echo remained. Windows sender-clock RTT only, no unearned cross-OS one-way latency. Actual Win single Game native owner Stop joined tx/rx with rc0, WAL restored, WinXDP all receipts complete, Linux logical owner Stop and all four FD Stop statistics recorded, WSL owned route removed. The actual inner-UDP sink and direct-flow results support a receiver-side computational/queue boundary, not an external impaired line in this controlled scene.

## Run disposition: preserve all three original red records

| Run / fixture | Artifact | Actual disposition |
|---|---|---|
| [51977334278](https://github.com/lly8666/wbd-next/actions/runs/51977334278), `658a9bcc439a8e18c16f361caedbd75fa2db769c` | [17923856139](https://github.com/lly8666/wbd-next/actions/runs/51977334278/artifacts/17923856139), SHA256 `b341319108751851ca5d2d55384024cc7f09ae881227a7a53bfe8f1128acd40e` | **0 actual legs.** Source-locked QoS fixture rejected its obsolete branch guard (`h3287_qos_fixture`) before product activity. Both binary/artifact/driver setup stages passed. |
| [51977791165](https://github.com/lly8666/wbd-next/actions/runs/51977791165), `51f01ef6886267fe4396b1361651173772ea8d6c` | [17923787676](https://github.com/lly8666/wbd-next/actions/runs/51977791165/artifacts/17923787676), SHA256 `0ba59a70c420cb3ca7acc90512d0e251bb7a91cac3513eefe9385ded17bd1b62` | **1 complete actual batch=0 leg** as documented above. E2E product business PASS rc0; outer fixture verifier then used original same-source equality in `tools/m0_outer_windows.py:verify` despite the allowed distinct exact products; it exited1 before batch=1. This red post-verifier is not a data-plane failure. |
| [51978996831](https://github.com/lly8666/wbd-next/actions/runs/51978996831), `84495cb0830a6c063c8c3690fb9f9d3d67a072d9) | [17924073346](https://github.com/lly8666/wbd-next/actions/runs/51978996831/artifacts/17924073346), SHA256 `efd7053d35a0e469083b32e1cc92eb558a1a38451d374345d6f90833415972c2` | **Actual batch=0 startup and pressure activity, not complete business qualification.** E2E Python process exited Windows status 3221225477 (0xC0000005) at 105s, without complete workload report or Linux final socket/Stop metrics. Original Win product logs independently show native Stop join tx_rc=rx_rc=0, WAL restored, XDP published=completed 5,815,993, XDP RX drops0; router removed. Do NOT characterize the Python process access violation as proven product crash. Batch=1 was never started. |

Last fixture rebind was exact old Win3f55/new Linux65176 only, preserving other fixture checks. The new pure source-check helper was exercised offline against actual run51977791165 immutable source binding and Win native/Linux manifests: both selector values accepted, five explicit wrong report source/env source/branch values rejected. Full previous outer verifier could not be replayed because the original curated ZIP did not retain its mode report and outer-qos generation aborted; no invented report was supplied. The final fixture preserves a mode-report allowlist and defers analysis-only predicates until both successful hard business/Stop legs have completed. The crash of the actual first final leg still correctly prevented reuse of incomplete ownership/cleanup. No further Actions or workarounds were initiated.

## Selection and next evidence required

Keep `65176c94...` as an **unselected experiment**. The root-cause diagnosis is strong: real matching outer packets reached Linux and were dropped in the AF_PACKET receive queues with the assigned product core continuously saturated. Batch receive is a technically plausible way to reduce repeated polling/syscall work without adding queue capacity; it has not been evaluated in real performance here. It may not be sufficient because FEC decoder, per-packet crypto, native TCP and shared owner contention also consume CPU. Neither a fixed larger buffer nor a change to AEAD/replay/FEC grade/repair deadlines is justified by these observations.

If a separately authorized future reproducible comparison is available, require two actual qualified legs on the same host and exact product pair, observed batch calls/data/peak with per-lane CPU and actual PACKET_STATISTICS on both, exact TCP/Stop/receipt qualifiers, no increase in packet queues, and real voice/direct/UDP outcomes. Do not promote this candidate or broaden mode/platform scope from compile/units or a single off-baseline.
