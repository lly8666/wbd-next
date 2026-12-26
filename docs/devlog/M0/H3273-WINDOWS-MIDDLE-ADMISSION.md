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

First DOWN arm1 same workflow job160469236630/art17894337978 actual hard business PASS, short80/80/80 P99 1328ms, TCP119.445Mbps, UDP0.238%, ICMP40/40 P99 141ms. H3273 actual carrier windows-fixed, activations0, scanned0, early0, invariant0, consistenttrue, Win peak138, ingress_full0 and pending0. Server H3272 early1339/invariant0. That job stopped in same erroneous carrier guard before arm0; not a paired result. Corrected fixture only commit68ec8705, re-run single same-host DOWN pair [51903473617](https://github.com/lly8666/wbd-next/actions/runs/51903473617) job160472109834 artifact17895021054, fully green original hard gates and corrected selector. Order ON→OFF.

| DOWN | OFF | ON |
|---|---:|---:|
| short <=2/5/8s out of80 |80/80/80|80/80/80|
| short P50/P99 ms |266/1438|266/641|
| TCP window Mbps |149.727|149.470|
| UDP loss |0.1421%|0.1133%|
| Ping success/P99 ms |40/40,125|40/40,125|
| Win ingress peak/full |114/0|174/0|
| H3273 activations/early |disabled|0/0|
| Windows process avg logical cores (whole session), max1hz% |0.22614,64.171|0.22226,64.736|

Both Win pending0, XDP published/completed, RX drop0, raw server AF_PACKET drops0. Win FEC source/repair copied223175/280388 and222135/279130. Linux server H3272 early702/2923 and invariant0 consistenttrue. Again H3273 did not activate; short P99 variance cannot be attributed to it.

## One representative Windows Game4 Fixed6 UP

Same package and peer, fixture c9d44caf, [51903748215](https://github.com/lly8666/wbd-next/actions/runs/51903748215) job160472985603 artifact17895281251, full hard gates SUCCESS. Actual Win native startup lanes4 workers1, server real Game group, both FEC pipeline lanes4, owned Game Stop join. Server H3272 is Normal-only and correctly not active; no Normal-specific raw socket witness required. H3273 actual Windows Game carrier windows-game. Order OFF→ON.

| Game4 Fixed6 UP | OFF | ON |
|---|---:|---:|
| short <=2/5/8s out of80 |78/79/80|78/79/80|
| short P50/P99 ms |250/7703|235/7219|
| TCP window Mbps |80.846|87.843|
| UDP loss |0.1325%|0.2055%|
| Ping success/P99 ms |40/40,156|40/40,141|
| Win ingress peak/full |41/0|38/0|
| H3273 activations/early |disabled|0/0|
| Windows process avg logical cores (whole session), max1hz% |0.33657,81.508|0.34309,81.838|

Both Win pending0, actual XDP published/completed 4485139/4564729, RX drops0; Game FEC pipeline fields source_offered491000/519408, repair_copied604560/636109, pressure_turns21343/25073. Existing Game appearances/lanes complicate byte overhead accounting; no changes to FEC policy. Explicitly no H3274 adaptive start.

**Decision:** candidate unit and real native scope qualified as opt-in, but all three paired direction/mode tests exhibited zero Windows Inbox activation and zero full refusals; no evidence for default Windows Normal or Game H3273. Normal Fixed6 UP has persistent UDP loss; Game4 UP has isolated multi-second short transaction tails despite healthy gateway/UDP. Neither symptom attributable to this particular authenticated Middle FIFO. Other modes/directions, physical NIC/public network not tested. Preserve branch experiment; no default production merge, no new build.


## Final stronger receive-pressure witness: Normal Off DOWN eight flows

User-directed final representative [51904532191](https://github.com/lly8666/wbd-next/actions/runs/51904532191), job160475476853, artifact17894824587, fixture66d6b99c. Same exact package/peer, no new build. True GE0 both qdisc drops0, RTT100ms, no rate cap, eight bulk TCP streams explicit per-role argv and exact independently echoed IDs/hash/EOF. 80 short128/4096 transactions, independent2Mbps UDP, raw gateway ping, adaptive0. Same-runner fresh OFF→ON, full workflow/hard gates SUCCESS.

| Off DOWN8 | OFF | ON |
|---|---:|---:|
| short <=2/5/8s out of80 |80/80/80|80/80/80|
| short P50/P99 ms |234/672|234/531|
| TCP window Mbps |379.394|386.486|
| UDP loss |0% (52083/52083)|0% (52083/52083)|
| Ping success/P99 ms |40/40,125|40/40,125|
| Win ingress peak/full |1024/222|289/0|
| H3273 activations/early |disabled|0/0|
| Windows process avg logical cores (whole session), max1hz% |0.19645,57.590|0.20179,58.202|

Real old Windows FIFO **did hit full capacity** and refused222 in OFF; ON did not reach activation (peak289, scanned0, early0, invariant0 consistenttrue). Thus actual possibility of transient Windows admission pressure established, not an experimental demonstration that H3273 improved it. Variation across independent fresh traffic conditions; do not attribute higher throughput or better P99 to inactive feature. Both original stop pending0, parse errors0, XDP published/completed610965/648260, RX drop0; Linux AF_PACKET socket drops0, H3272 early31309/26260, invariant0 consistenttrue. All four actual candidate ON arms (Normal Fixed6 UP/DOWN, Game4 Fixed6 UP, Normal Off DOWN8) had zero activation. Candidate same-capacity pressure policy is code/unit proven and structurally applicable, but no real active performance evidence yet. No repeated experiments or further matrix requested; keep experimental unless explicit integration decision distinguishes mechanism qualification from measured benefit.
