# H3257 Android Normal Off positive partial fresh path reobservation

Exact candidate `7aa68bf4cc9ec528319286ea7a2f21ad4f541921`, product diff on top of H3256 Android-only opt-in batch diagnostic. Android raw IPv4 Normal Off only (not L4, not Game, not FEC, not Linux or Windows), unset selector enables, `WBD_H3257_OFF_PARTIAL_REOBSERVE=0` restores original rule, explicit1 enables. Only positive actual partial `KernelSendSignal::PartialErrnoUnavailable` permits existing `require_same_scope_reobservation()` on next **fresh** submission; no retry, PN replay, uncertain/copy reinterpretation, or route/MTU/device/definitive errno preflight weakening. Prior FEC/Game behavior untouched. New helper test cases check OtherErrno105/route/device/MTU/ambiguity/EAGAIN/etc cannot authorize this branch.

Android x64 exact build [51890235108](https://github.com/lly8666/wbd-next/actions/runs/51890235108) PASS, one actual same-emulator crossed-by-separate-session control0 vs truly unset comparison [51890311127](https://github.com/lly8666/wbd-next/actions/runs/51890311127) job160429948620 both real business arms PASS, artifact17889069135. 2 TCP exact hash and EOF, receiver formal window20s, ordinary app 1000 UDP probes offered, actual gateway ping source authenticated lease. Fixed source original Linux x64 peer `1769f1f2` (only product diff allowed one diagnostic/experimental Android raw source). Physical phone not measured.

| signal | old0 calls/submitted/copied/untouched | unset calls/submitted/copied/untouched |
|---|---|---|
| early RouteStale (no syscall) | 1027/25352/0/25352 | 0/0/0/0 |
| actual success |14311/308807/308807/0|15673/310232/310232/0|
| actual partial (errno unavailable) |1027/26941/13662/13279|2501/60665/33779/26886|
| actual EAGAIN11 |114/1228/0/1228|1164/16381/0/16381|

Zero uncertain indices, no other definitive errno. First old actual partial submitted32 accepted31 same_scope_reobserve=false; unset submitted32 accepted20 same_scope_reobserve=true. Eliminates 25,352 preflight-rejected frames in this paired run, but actual kernel congestion/partial rate remains. Product TCP M4 copied321439/not_proven39777 vs342953/not_proven43212 (about11.0→11.2% of TCP M4 attempts, no transfer-level lower noncopy claim). Android shared queue peak451→538 /1056, server147→124, all classes refusal/evict0, owned Stop clean.

| metric | old0 | unset |
|---|---:|---:|
| TCP actual receiver Mbps |150.936|161.407|
| 1000 UDP probes origin received / app echoes |916/916|939/939|
| UDP echo P99 ms |15.95|15.21|
| ICMP reply/20 |19|19|
| Ping P50/P95/P99 ms |8.12/25.6/25.6|7.73/31.8/31.8|
| server+client raw CPU ticks |2396|2642|
| elapsed with drain sec |27.00|26.63|

Throughput +6.94%, small UDP loss8.4→6.1%; P50 slightly lower, P99 higher, CPU ticks total +10.3% and per delivered volume ~3% higher. **Select narrow route correctness default**, not a universal latency improvement or kernel saturation solution. H3256 observer remains test-only; final integration can take isolated production field/helper/recover-OR without observer, and must verify combined actual product. Linux, Win, Android FEC/Game no semantic change. Actual phone and long-lived upload→download recovery not qualified. Separate H3258 cold buffer test only for Fixed6.
