# H3273 — original Normal Linux/Android client shared Middle admission

Core candidate exact `234f54edc3d6e074df072af11d9545946fad3b0e` on experiment/h3273-normal-both-roles, base H3272 `2ef4996c847b3ca730e13b75a88a9512e20f8820`; product only two files (fair blob697be0929f38109bbed40d40b4c2694ff4be546d, embedded e1b642125956321ffa4b7499d6785674354b2e10). Build fixed checkout exact core, first workflow 51901411265 failed before native compile due inherited GITHUB_SHA != checked-out source (28/28 unit PASS); corrected only workflow to pass product SHA to build subprocess, real [51901638885](https://github.com/lly8666/wbd-next/actions/runs/51901638885) workflow 21a83dbae1edf0ce44fad48e31a914375e92c9c6: Linux x64 and ARM64 native builds 2/2 PASS, standalone mailbox 28/28 on both. Six actual same-host pairs 6/6 PASS, 12/12 eight-bulk-flow arms exact byte/SHA/EOF, actual UDP offered/sequence/socket and Stop, original FEC, no external rate qdisc, no full-flow probe. Both client and server source/manifest exact core; fixture only commits separate. Android native/AVD qualification separate; no physical Android throughput claimed. Build artifacts x64 17894281703 / ARM64 17893933094. Evidence artifacts: x64 OffDOWN 17894685593, FixedUP 17894271315, FixedDOWN 17893924316; ARM64 AutoDOWN 17894456752, FixedUP 17894237796, FixedDOWN 17893899315.

## Scope

Linux Normal server H3272 retained unchanged, true default unset in both arms. Linux/Android Normal client original shared authenticated Middle FIFO can use same strict tuple occupancy admission (margin32, own≥8 early refuse, same original FIFO/capacity/credit). Client default-unset vs explicit0 rollback in its own process. New channel composes original client H3247 Local echo Ready and H3226 Elastic sparse metadata + reserve32; common lock and finish_pop accounting; no witness port or packet-kind classification. Unit test exercises Middle+Local echo+Elastic32, FIFO, capacity, conditional/prefix and map/accounting. Explicit alternate split FIFO, L1/L3/direct, legacy priority/shards/MiddleFair, client local relay/GSO/manual relay rate excluded. No Android server product claim; old Linux server unchanged. Game-created owner, Windows untouched. Existing authenticated same epoch native logical owner reuses original sender/receiver; logical Normal-created mailbox policy stays with same actual FIFO through route generation attach, not newly applied Game-created mailbox or tested Game semantics.

Go ordinary native entry WBD_M0_DUAL_RUST_TCP always selected in runManagedProduct. Actual both endpoint readback: server true default START/STOP in both arms; client explicit0 no admission logs, true unset actual START/STOP consistent=true and invariant_errors=0; existing client echo/sparse START/STOP map consistency and reserve32 hard guards, source UDP admission retained, no H3271 witness env or receipt on either endpoint. No added slot/per-packet debug.

## Same-host actual client 0→default comparison

All short identical 128B request / 4096B response, same client initiator and half-close, 80 scheduled over40s; 2/5s observe, real8s deadline. UP and DOWN bulk same BBR/FEC. Server already H3272, hence OFF client control mostly healthy. Do not confuse server previous improvements with client new policy.

| arch/mode/direction | TCP Mbps | CPU s/GiB | short ≤2/5/8 s (80 each) | UDP miss/52083 and P99 ms | ping received; p95/p99 ms |
|---|---|---|---|---|---|
| x64 Fixed6 UP GE20 |375.53→379.16 (+0.97%)|44.769→44.148 (−1.39%)|80/80/80→80/80/80|58→22;68.25→68.04|40→40;117/119→116/245|
| ARM Fixed6 UP GE20 |303.55→307.65 (+1.35%)|58.346→57.329 (−1.74%)|80/80/80→80/80/80|48→39;68.95→68.80|40→40;114/120→118/118|
| x64 Fixed6 DOWN GE20 |250.06→251.30 (+0.50%)|72.106→75.213 (+4.31%)|80/80/80→80/80/80|44→47;101.90→101.74|38→40;125/126→119/137|
| ARM Fixed6 DOWN GE20 |378.79→383.12 (+1.14%)|49.550→48.058 (−3.01%)|80/80/80→80/80/80|22→22;75.07→76.83|40→40;118/120→116/118|
| x64 Off DOWN GE0 |505.09→498.51 (−1.30%)|32.292→31.996 (−0.92%)|79/80/80→80/80/80|0→0;60.18→59.66|40→40;108/108→109/112|
| ARM Auto DOWN GE20 |658.60→659.17 (+0.09%)|28.215→28.144 (−0.25%)|80/80/80→80/80/80|35→17;70.15→70.59|40→40;117/119→116/119|

Aggregate short 2s 479/480→480/480; both all480 by5/8s. Server H3272 already removed widespread deadline problem. Added client does not show a new broad gain in normal healthy upload, which is expected: actual pressure after previous changes is low for client's received ACK direction. One x64 FixedUP rare short tail and ping tail both unfavorable (short p95/p99 274.75/453.52→360.69/1276.18ms, gateway single P99 119→245ms); both 80/80 short and 40/40 ping, client only 12 early refusals and server gate dormant, cannot isolate single outlier cause. ARM UP short p95 268.60→351.44ms, p99 1348.80→1408.83; gate truly dormant, workload/random run variation possible. UDP loss all low except healthy nonzero GE residual, all actual source admission UDP refused/evicted0 across all twelve arms, no socket drops. No FEC grade changes nor pressure_jobs. Low-pressure tuple parse still exists, but map truly dormant where stated.

## Actual client admission activation

| mode | client default activations/scanned/early/low-occ admits | server default early refuses OFF→ON | short P95/P99 ms OFF→ON |
|---|---|---|---|
| x64 FixedUP |1/512/12/0|0→0|275/454→361/1276|
| ARM FixedUP |0/0/0/0|0→0|269/1349→351/1409|
| x64 FixedDOWN |0/0/0/0|232694→299515|718/1912→736/760|
| ARM FixedDOWN |3/2906/1110/0|428886→382203|764/780→768/808|
| x64 Off DOWN |80/77994/155504/113|136234→64155|1693/2651→633/745|
| ARM AutoDOWN |1/978/526/0|850538→854448|728/1350→731/771|

x64 Off clear active-pressure example: client early offers155504, sparse occupied admits113, client Middle refusal96431→155504 (the policy redistributes existing headroom; not fewer total TCP refusals), Local refusal4168→32, short tail materially improves (P95 −62.6%, P99 −71.9%), 2s success79→80, no UDP loss, bulk −1.30% and CPU/GiB −0.92%. No per-short tuple diagnostic in product, so do not ascribe exact packet refusals; H3271 validated same mechanism on server. All maps empty/consistent and invariant_errors0 at Stop. UP server gate inactive both arms. ARM FixedDOWN and Auto DOWN show client pressure reachable but already no deadline failure under OFF, not proof of extra QoS benefit there. x64 FixedDOWN map dormant, CPU/GiB+4.31%, no causal map cost; path parsing and run variation not isolated. Actual pair data supports equivalent eligible Linux client policy under user desire for symmetry, with Off pressure benefit and small performance tradeoffs; no blanket claim zero downside. Android selection waits independent exact candidate AVD evidence.

Decision by integrating owner: accept **eligible Linux Normal both-role default** (server H3272 unchanged and H3273 client). Android exact same-source native x64/ARM64 builds and Stock API36 x64 actual four-arm functional qualification subsequently passed; see [H3273 Android actual report](H3273-ANDROID-NORMAL-ACTUAL-SHORT-TRANSACTIONS.md). Select eligible Android Normal client too because the exact shared owner path and original protections are verified. In the AVD UP total queue reached 1025/1056 with existing Local and Middle refusals, while new gate activations/early remained 0, so the quality difference is not a demonstrated pressure-gate benefit. Physical phone/carrier not qualified. No Windows/Game change or distributed package.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"H3273 qualified same-capacity original Normal Linux client Middle admission with existing echo and sparse UDP protections, preserving the H3272 server default. Six exact same-host pairs; preserve Off pressure short-tail benefit and actual FixedUP tail/FixedDOWN CPU caveats. Separate exact-source Android x64/ARM64 build and x64 actual four-arm functional qualification also passed, including no-gate-activation boundary; no physical phone claims."}
```
