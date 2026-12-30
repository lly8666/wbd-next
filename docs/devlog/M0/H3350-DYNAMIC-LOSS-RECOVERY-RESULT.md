# H3350 — Dynamic zero-loss → GE20 recovery audit (ARM64 Linux)

Date: 2026-12-30 UTC. User request: reproduce a previously reported Normal Fixed6 400ms RTT same-flow failure after sudden GE20, and determine whether it explains Game2 saturation starvation. No BBR algorithm was changed.

- Native exact source `84f9326a0ab3e834b178499ca45e472cdd834822` (both H3341/H3342 short-repair experiments explicitly OFF); no-probe ARM release artifact 18227088892 from run 52718645757. Exact fixture `32afb5e86ef1ea528dec7a956689ebfdbbef2416`.
- [Actual run 52734122138](https://github.com/lly8666/wbd-next/actions/runs/52734122138), six ARM64 jobs: Normal UP/DOWN and Game2 DOWN each dynamic and cold-GE controls. Same established, unpaced long TCP, formal 330s; dynamic 60s clean, 180s GE20, 90s back to clean, cold GE for all 330s. Both directions 200ms one-way delay throughout, outer replay ON, selected local default and packet receipts. `tc qdisc change` changes loss model without replacing the qdisc/connection; both dynamic edges physically verified using cumulative packet counters. Actual GE20 interval 19.943–20.120%; dynamic pre-clean zero drops and post-clean no new netem drops. Zero global softnet drops.

| Configuration | Dynamic goodput (clean / GE20 / return clean; Mbps) | Cold GE goodput (same windows; Mbps) | Dynamic / cold first-DATA retx | Strict qualification |
|---|---:|---:|---:|---|
| Normal F6 UP | 276.17 / 289.68 / 293.03 | 252.66 / 276.99 / 268.78 | .0199% / .0327% | both PASS |
| Normal F6 DOWN | 263.70 / 295.98 / 278.66 | 285.58 / 291.76 / 298.17 | .0546% / .0369% | dynamic actual valid but owned AF_PACKET drops client6331/server465; cold PASS |
| Game2 F6 DOWN | 127.90 / 150.64 / 140.49 | 145.69 / 156.50 / 156.32 | .00395% / .00649% | dynamic PASS; cold actual valid but instantaneous cgroup membership witness failed |

All 6 actual same-flow SHA/EOF/Stop receipts valid. No zero-delivery one-second interval in the 330s formal window. RTO zero except the nonstrict Normal DOWN dynamic arm (one event). Host core saturation occurred in every test, so these results do **not** rule out a throughput-model fault on physical Windows/Android, unsaturated links, or other specific history/loads. No production BBR phase/lt_bw trace exists here (release probes absent). They do establish no reproduction of the claimed persistent speed collapse in this experiment; no evidence to equate this with the eight-flow Game saturation starvation. Do not tweak BBR solely from the historical hypothesis.

Historical audit: H2664 repaired concurrent ProbeRTT/Recovery window ownership; H2672 observed early model plateau; H2911/H2913 recovery-probe and sparse RTO repairs already in current source. H2727–H2734 dynamic loss experiments were rate-limited (e.g. 25Mbps per direction) Auto/Fixed5, not this unlimited Fixed6 test. A diagnostic-only study fixture was prepared as unpublished blobs but deliberately not run, because reproduction failed. It would compile WBD_PRODUCT_RELEASE=0, install WBD_M0_ACK_PROBE=1 (not 4/8), record per-flow 1Hz BBR/TCP_INFO/RATE_SAMPLE; no product source or default changes.

Evidence: [compact machine-readable receipt](../../evidence/M0/H3350-DYNAMIC-LOSS-RECOVERY-RESULT.json), and actual workflow artifact IDs/raw original log blob SHA per pair in that receipt. All results archived, no additional execution or parameter change.
