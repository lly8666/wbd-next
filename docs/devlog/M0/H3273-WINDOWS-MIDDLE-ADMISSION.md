# H3273 Windows authenticated Middle admission (experimental)
Windows native Normal and Game share `v4_windows_rust_tcp.rs` `TcpRx::transfer`: authenticated inner IPv4 TCP becomes the existing batch, original `Inbox.middle` FIFO capacity1024; original owner drains only into its separate ready32. Ring, FEC authentication/repair, return256 and direct owner unchanged. Thus there is a homologous potential same-capacity tail-refusal problem, but whether it occurs in actual load is empirical.

Candidate opt-in `WBD_H3273_WIN_MIDDLE_ADMISSION=1`: cold optional map; existing low-pressure batch extend; on actual total992/1024 activates strict unfragmented IPv4 TCP tuple map, already represented >=8 may refuse before hard cap, low-occupancy eligible up to original1024. Map follows actual drain into ready32, hysteresis clears below512, consistency errors disable gate. No flow overtakes, no port-specific decision, no packet admission-validation relaxation, no extra seats. Default disabled. Product df100e75 with cold generic ingress_peak 613ab0ce; combined frozen Windows source `96470877fce92033daf1f8d24ee398f6f575dd1d`, build [51902431880](https://github.com/lly8666/wbd-next/actions/runs/51902431880) artifact17893254860; explicit H3273 map unit PASS, H3274 units 2 PASS, GUI468 PASS. Linux exact H3272 peer `4e636ac16c7acd42bff69dcabeec174f30fc45cc`, build [51898605559](https://github.com/lly8666/wbd-next/actions/runs/51898605559) artifact17891944178, actual server default H3271 admission active in all business arms. H3274 adaptive sentinel disabled in both H3273 arms.

## Real Windows Normal Fixed6 no manual rate qualification

Symmetric GE20 RTT100ms, Windows Wintun/WinXDP and isolated WSL Linux server. Four unlimited exact TCP bulk streams + independent2Mbps 192B UDP + actual raw gateway ICMP + 80 additional ordinary short TCP transactions every 0.5s. Bound Windows client sends exact128B nonce/session token hashed payload, real halfclose; separate Linux origin reads exact request and EOF then sends exact4096B nonce-bound response and halfclose; client must receive exact payload and EOF under actual monotonic8s.2/5s merely observation deadlines. Per-flow exact hash/EOF, strict owned Stop, true no probe/no rate. No cross-OS absolute latency inferred. Throughput actual receiver40s; tail excluded.

[51902577331](https://github.com/lly8666/wbd-next/actions/runs/51902577331) UP job160469236825 art17893934934 actual both arms complete same runner. Workflow conclusion failure because postbusiness PowerShell asserted `carrier=windows-normal` rather than actual `windows-fixed`; no failed native business or invariant. The raw ZIP has both reports PASS_ACTUAL_WINDOWS_LINUX_NATIVE_fixed, PASS_BOTH_OWNED, qdisc restored, real XDP ready/stops, PACKET_STATS, no ACK probe/h3274 selector. arm0 no H3273, arm1 actual start/stop consistent true invariant0. This is a qualified raw business pair but not green workflow, stated separately.

| UP | OFF | ON |
|---|---:|---:|
| short <=2/5/8s out of80 |77/80/80|77/77/80|
| short P50/P99 ms |406/2875|375/7406|
| TCP window Mbps |442.929|446.661|
| UDP loss |10.7965%|9.2715%|
| Ping success/P99 ms |40/40,266|38/40,250|
| Win ingress peak/full |297/0|276/0|
| H3273 activations/early |disabled|0/0|
| Windows process avg logical cores (whole session), max1hz% |0.3270,96.887|0.3267,89.286|

Server actual H3272 gate activated22/21 times, early13444/9402, invariant0 consistenttrue. Windows FEC pipeline source/repair copied2,069,934/2,588,677 and2,001,581/2,503,178; XDP all published completed, no RX drops. Server raw socket drops0/1342. Win H3273 never reached activation; differences cannot be attributed to the gate, high UP UDP losses remain, so do not default or claim short improvement.

First DOWN arm1 same workflow job160469236630/art17894337978 actual hard business PASS, short80/80/80 P99 1328ms, TCP119.445Mbps, UDP0.238%, ICMP40/40 P99 141ms. H3273 actual carrier windows-fixed, activations0, scanned0, early0, invariant0, consistenttrue, Win peak138, ingress_full0 and pending0. Server H3272 early1339/invariant0. That job stopped in same erroneous carrier guard before arm0; not a paired result. Corrected fixture only commit68ec8705, re-run single same-host DOWN pair, pending. No extra builds. No Game test or default claim.
