# H3285 Android sustained RAW TX stall: same-AVD old/new and diagnostic-only first actual signal

Reference original Android directional failure: [51943312234 / artifact17910583547](https://github.com/lly8666/wbd-next/actions/runs/51943312234/artifacts/17910583547). Full evidence in H3285-ANDROID-SUSTAINED-UPLINK-FAILURE-ACTUAL.md.

## Same AVD matched long Fixed6 UP (two actual legs only)

Final actual run [51945508701](https://github.com/lly8666/wbd-next/actions/runs/51945508701) dispatch `fb8bc39304f0aa59f17e31c1bf8e87bcc15e6f04`. Two prior fixture-only failures (overlay unique anchor, original selector label) before any native/business are preserved, not actual product trials. Old no-probe Android native 5df8f4743b7e2fdcb7dcea145cb7db7d019d3632 with corresponding Linux old probe-compiled peer from 51933601711; new Android/Linux 4cf2d1d3e55f898922994fb534f79262e29547f9 production no-probe native from 51942194149. Both exact SHA manifests and SHA256SUMS locked. Actual client selector/probe environment empty, original same AVD ordinary-app UID, fresh native role each leg, client outer MTU1350 / Normal terminal Fixed6 applied1 pendingfalse, clean fixture no network shaping. Each 110s offered bulk 2 TCP up, UDP 5500 echoed sequence, Ping110, 8 short exact request-response, 1Hz CPU, 5s read-only actual /proc/net/raw, raw6, snmp, PID fd and outer route. Raw artifact [17911411871](https://github.com/lly8666/wbd-next/actions/runs/51945508701/artifacts/17911411871) SHA256 e8f2b8227e22606f17e0a8668c6460458e6e3c9a6034f7f1904b32296b75062d, CRC independently verified.

| Metric | old5df8 | new4cf2 |
|---|---:|---:|
| TCP hash/EOF qualified |0/2|0/2|
| Actual formal TCP Mbps |45.559|60.190|
| Seconds with actual receive bytes /110 |46|60|
| UDP exact origin/app echo /5500 |2217/2217|2854/2854|
| UDP echo P99 delivered ms |12.19|11.83|
| gateway Ping /110; delivered P99 |45; 39.6ms|57; 9.36ms|
| Short exact /8 |4|5|
| Server/client loaded cores |0.144 /0.257|0.173 /0.320|
| Client M4 copied / not-proven-copy |402342 /228086|528676 /308435|
| Client work-credit peak /1056 |219|152|
| Client refused work |0|0|
| Actual raw TX skmem plateau |230016 B|230976 B|
| Outer route |wlan0 table wlan0 src10.248.79.3|same|
| Client true Native/Shared Stop drained |yes|yes|
| Server stop cause |authenticated-rust-normal-health90|server-close|

Old receiver per10s Mbps 147.12/146.52/140.58/62.83/4.10/0/0/0/0/0/0. New 158.45/155.83/155.19/140.47/44.09/8.06/0/0/0/0/0. Actual UP socket inode old18617 (TX queue ~101376 B at14.3s, 161280 at30.2s, then 230016 at45.9s continuously through122.5s); new inode273123 (78336 at14.4s, 217536 at30.3s, 230976 at61.6s continuously through123.2s). Other raw fd txqueue0. Both read-only route samples remain `10.248.79.2 dev wlan0 table wlan0 src 10.248.79.3 uid 0 cache`; 27 snapshots/leg, none error. Queue occupancy plateau aligns with historical effective SO_SNDBUF ~229376; user-space has near-idle cores and no entrance refusal. The severe preexisting long-upload failure predates new Health scheduler and no-probe Linux peer. New side not cured; observed later collapse does not isolate causal gain.

## Diagnostic-only exact aa22 client, one actual leg

Actual diagnostic-only Android source `aa22adb9fb59ad6a32e95c6abdc18ef02a50c279`, independently locked native official features artifact [51945205358 /17911311338](https://github.com/lly8666/wbd-next/actions/runs/51945205358/artifacts/17911311338); exact Linux 4cf2 prior proven native. Source adds exceptional low-frequency RAW reporting, no altered send, receipt, retry or route logic. Separate product provenance explicitly recorded. Actual diagnostic [51945828066](https://github.com/lly8666/wbd-next/actions/runs/51945828066), raw artifact [17911238651](https://github.com/lly8666/wbd-next/actions/runs/51945828066/artifacts/17911238651) SHA256 8b5dee83b217c4e92439856379aa6834d185f79175e454772a3702766c34e4b7 CRC verified. Initial diagnostic fixture workflow-name mismatch before AVD/actual native production use; corrected once. This actual run reproduces collapse: 110s UP87.201 Mbps, 92/110 seconds receiver progress, TCP0/2 exact/EOF, UDP4414/5500, Ping87/110, short7/8, client M4 copy774485/noncopy393663, Health TX accepted10/failed59/blocked0, Stop drained. 

156 actual exceptional reports all original kernel scope generation1 port44100 ifindex16 IPv4, stage=batch-syscall. 82 `PartialErrnoUnavailable` positive prefix, action=reobserve, permanent_invalid=false. 74 `Backpressure` zero copied, uncertain=None, action=none, permanent_invalid=false. First at t0.349s submitted31 copied14 true kernel positive partial. Last positive prefix t90.391s. From t≥92s 64 consecutive bounded actual kernel Backpressure reports zero copied, through last t156.262s. No preflight failure, no definitive RouteStale, no OtherErrno(12/105), no permanent poison. RAW TX socket queue 230528 B at93.4s, each subsequent 5s snapshot identical through155.2s, route readback remains same valid wlan0. OtherErrno resource-specific classification candidate is not evidenced by this actual run. The actual failure mechanism observed is indefinite kernel raw send pressure/queued resource not returning on that socket; a safe actual same-scope FD refresh or lower-layer fix must be qualified, not merely relabeled, and no replay of sealed/uncertain records or weakening of route/auth boundaries.

Positive prefix was genuine kernel copy, not peer receipt. These tests identify one stock AVD failure; physical Android modem/Wi-Fi driver behavior and exact lower-level skb lifecycle need separate evidence. No additional seeds or package-default change from this diagnostic agent.
