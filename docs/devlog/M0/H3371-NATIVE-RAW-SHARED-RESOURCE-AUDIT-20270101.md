# H3371 native Linux RAW shared-resource audit — 2027-01-01

Scope: current exact product `0af1e173324824fc828619a72651c3af095c7737`; read-only review of shared resource/queue/lifecycle paths and one isolated local resource regression. No product changes or deployment configuration. Do not infer ROS line-rate results from this native Linux test.

## Shared features and qualified scope

| Work | Current RAW server scope | Evidence |
|---|---|---|
| H3319 local FEC work coordination | Shared Linux implementation for Normal Fixed/Auto and Game2/4 Fixed, all grades, both endpoints | Same-source native RAW actual and x64/arm builds, [H3319](https://github.com/lly8666/wbd-next/blob/0af1e173/docs/devlog/M0/H3319-LINUX-UNIFIED-FEC-PRESSURE-RESULT.md) |
| H3288/H3295/H3296/H3298 QoS, Game receive batching and ordinary fair admission | Shared appropriate mode/role scope; selected small-strict vs ordinary scheduling semantics are independent of backend | Current feature cards and source; do not infer every role/mode was independently measured |
| H3352 fair ready service | Linux Owner Normal/Game server shared, including RAW/L4; ClientOwner common | [H3352](https://github.com/lly8666/wbd-next/blob/0af1e173/docs/devlog/M0/H3352-GLOBAL-FAIR-TURNS-RESULT.md), actual RAW representative uplink/downlink; negative samples retained |
| H3353 short-group FEC enhancement | Shared Linux RAW/L4 Normal and Game Fixed4–6 (P2), not intended for Off/Auto/F0–3 | [H3353](https://github.com/lly8666/wbd-next/blob/0af1e173/docs/devlog/M0/H3353-NATIVE-SHORT-REPAIR-DEFAULT-RESULT.md), nine RAW sparse A/B pairs, actual receipts |
| H3366 glibc memory policy, H3368 Game lane lifetime | Common Linux cold policy and shared Go owner cleanup per role | [H3368](https://github.com/lly8666/wbd-next/blob/0af1e173/docs/devlog/M0/H3368-GAME-OLD-LANE-RETIREMENT.md), real Linux RAW Game2/4 Fixed6 all-lane rotation and exact owned Stop |
| H3371 true TCP table retirement | Current Linux Owner uses shared low-water capacity helper on actual retirement, not backend-specific | New isolated RAW actual below |

Scope differences are intentional and need evidence before changing: the ring-only XDP helper cannot be assigned to a kernel socket; H3305 selected exceptional Android client socket-buffer adaptation, explicitly not Linux server; the H3254 shared reserve selection distinguishes roles/modes (including Game4 server no default extra reserve), not RAW vs XDP. H3285/H3286 existing Normal/Game resource lifecycle and bounded RAW fault handling include the server role. Do not turn every historical experimental option on simply for consistency.

## New exact current RAW resource qualification

[53092765868](https://github.com/lly8666/wbd-next/actions/runs/53092765868), job 164407884313, artifact 18382732605, artifact ZIP SHA256 `10d32336b651d3e86979caaecd6774b397fac6eb9b53cca59db71d37e13a43c1`. Exact production x86_64 server/client/engine from verified frozen artifact 18344002430, test-probe exports=false. Existing isolated H3370 workload, native RAW test selection and both logs checked to rule out an XDP ring. No physical device or external target contacted.

All 4608 TCP connections actually open and close; 4608/4608 native Closed on each endpoint before whole tunnel Stop. Real post-cooling TCP echo passed, client/server owned Stop 0, no TUN and namespaces cleaned.

| Phase | Client RSS MiB | Server RSS MiB | Server FD |
|---|---:|---:|---:|
| Cold connected | 21.14 | 20.92 | 15 |
| 4608 live | 69.64 | 48.93 | 4623 |
| Same authenticated processes, after all retired +125s | 35.59 | 29.61 | 15 |

Threads 15 on both samples throughout. Actual value table retirement shrunk client 6448B entries to capacity448 and server 3264B entries to capacity448 at 64 live. Both indices reclaimed. This upgrades RAW H3371 from common-code inference to actual representative validation. Independent runner, not a paired CPU/GiB comparison with previous XDP results.

## Receive buffer assessment

Current `crates/wbd-platform/src/linux_raw_carrier.rs` uses one bounded request and actual readback for both native receive implementations. `v4_protected_handoff.rs`, Normal owner and Game owner use the same common RX opening path; Game lanes have individually owned RX sockets. The previously observed CHR readback 425984 B = 416KiB despite the 4MiB request is ordinary kernel clamping, not a RAW-vs-XDP configured difference. No proof of receive-buffer loss or high-load limitation on actual ROS; no global tuning/force or kernel changes. Do not present requested bytes as actual capacity or count separate lane queues as one contiguous queue.

## Observed remaining quality risks, not new correctness regressions

- H3352 RAW Normal Off DOWN Jain .9799→.8543, weak/strong ratio .684→.385, despite all flows delivering and gap14.3→13.8ms; P2 historical mixed-quality observation, not a current proven repeated defect. GE20 Game2 F6 RAW DOWN unit outer CPU+8.25%; Game4 F6 RAW UP maximum gap455→808ms. Do not generalize across every mode or select a change from this alone.
- H3319 x64 Game4 F6 RAW server at artificial 0.35-core quota: actual repair coverage73.17→96.05%, TCP −18%, full-group share declines. Important residual capacity issue, not omission of the shared scheduler.
- Prior cross-end receiver pressure research was **not selected/default**. H3326 ARM64 Game2 FEC6 actual retx3.076→0.145%, receiver rejection5300→51, but useful throughput56.40→44.29Mbps and unit business CPU+31.0%; x64 retx14.355→.858%, rejection50843→2933, throughput106.92→109.71Mbps, unit business CPU+0.4%. Subsequent H3327 failed overall acceptance. Do not resurrect as default based on one platform.
- ROS compatibility remains a separate platform capability issue; the stock AF_XDP-dependent path is unsupported on the tested CHR version, while standard socket/TUN capabilities were available. No high-load ROS or physical-device acceptance is implied here.

Conclusion: no new confirmed medium-or-higher correctness defect in the reviewed shared features; several measured residual quality risks and unqualified hardware conditions remain. Retain one common logical TCP/FEC/resource system, preserve distinct kernel/device submission semantics, and prefer measured regressions over blanket mode-specific changes. No production runtime changes were made in this audit.
