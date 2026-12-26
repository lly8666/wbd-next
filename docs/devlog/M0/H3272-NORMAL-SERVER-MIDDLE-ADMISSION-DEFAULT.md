# H3272 — final Normal Linux server Middle admission default qualification

UTC 2026-12-26. Exact candidate on independent `experiment/h3272-middle-admission-default`, original base H3261 central `9aa2f457b16d26577a04096f7da895eab44a5c2e`. Net product change only `crates/wbd-engine/src/v4_ingress_fair.rs` blob81d25253eb06e5978715717bd8ebbd2f8d00cd76 and `crates/wbd-engine/src/v4_embedded_go.rs` blobac50363c3666d0f473aa72f5c885eb355b1988ef; product freeze0e2422f14d3ecc415242759f24b60fccc1597135, exact artifact build source `4e636ac16c7acd42bff69dcabeec174f30fc45cc`. No central promotion by this experiment.

Causal basis: [H3270 matched stage diagnosis](H3270-SHORT-BUSINESS-STAGE-ROOT-CAUSE.md) and [H3271 per-tuple admission causality](H3271-MIDDLE-ADMISSION-CAUSAL-RESULT.md). H3270 first-missing-stage raw nonce evidence 106/107 2s failures before origin response. H3271 both ISA, 320/320 exact nonce to actual authenticated Middle tuple matching; all 101 late2s and all 50 late8s OFF had SYN/FIN/data refusal; ON all 160 short transactions within2s, zero target tuple refusal. H3272 retains exact gate logic but removes all witness/port selection/packet-kind code from product path; both endpoint witness knobs truly unset, no witness receipt.

## Product scope and actual guard

Only original Linux Normal server verified shared authenticated Middle FIFO, existing native dual TCP, no legacy priority/alternate split/MiddleFair. Client, Game, Windows, Android client, original A4 and H3261 scopes unchanged. Cold default truly unset enables; explicit WBD_H3271_MIDDLE_ADMISSION=0 returns original metadata/queue admission. Existing global/elastic capacities unchanged; near original dynamic limit margin32 (base count excluding Elastic extra), Middle≥half original capacity, only known tuple occupancy≥8 early-refused. Existing FIFO, credits and no TCP eviction preserved. Exact map lazily built from live Middle queue at pressure, clears low pressure; errors disable additional gate. Unknown follows old limit. No special packet-size or test-port priority. The only packet parse is structural known IPv4 TCP tuple to existing WorkMeta; no new auth/checksum semantics.

Real production Go entry `r0/go_overlay/cmd/wbd-v4-server/main.go:8` calls v4productcli.Run("server",args). `r0/go_overlay/internal/v4productcli/linux.go:285,290` always-native flag true/default, false rejected; :1136-1142 Run→runManagedProduct; :1164-1173 verifies actual lease topology, unconditionally sets WBD_M0_DUAL_RUST_TCP=1 and logs SELECTED before interface/native bind. Fixture ordinary argv has no manual dual flag/env injection. Rust gate successful START only possible with actual in-process flag and scope guard; server native OWNER_START actual wait. /proc environ verifies exec-time counterfactual and witness env; Go runtime Setenv need not appear in initial environ. Both endpoints no witness logs, client no admission START, all explicit0 server no admission START/STOP, all default server START/STOP consistent and invariant_errors0.

## Exact actual qualification

[Action 51898605559](https://github.com/lly8666/wbd-next/actions/runs/51898605559) native x64/ARM64 builds both success, standalone mailbox tests on both builds; six paired jobs 6/6 successful, 12/12 actual eight-bulk-flow arms exact bytes/SHA/EOF, qualified UDP real 2Mbps offer/socket and sequence accounting, real gateway ping, Stop and same physical affinity; no external rate qdisc (100ms RTT GE20 or GE0), no app caps, no manual gate or full-flow diagnostics. Same ordinary 80 short transactions per arm request128/response4096, same initiator and half-close; 2/5s observation, actual8s deadline. Same runner crossed order, compare OFF explicit0→default true unset, not cross-machine absolute numbers.

| mode / direction | short ≤2/5/8s OFF→default (80 each) | TCP Mbps | CPU s/GiB | UDP loss % | UDP p99 ms | gateway success; p95/p99 ms |
|---|---|---|---|---|---|---|
| x64 Fixed6 DOWN GE20 |27/42/55→79/80/80|241.03→247.76 (+2.79%)|78.18→76.49 (−2.16%)|1.204→0.1094|85.31→113.52|40→40;119/129→119/122|
| ARM Fixed6 DOWN GE20 |13/21/31→80/80/80|658.15→655.07 (−0.47%)|28.63→28.43 (−0.68%)|0.0384→0.0634|70.32→71.54|40→40;116/123→112/125|
| x64 Off DOWN GE0 |34/43/57→80/80/80|1079.18→1068.81 (−0.96%)|17.63→18.71 (+6.11%)|0→0|54.87→55.68|40→40;104/104→103/104|
| ARM Auto DOWN GE20 |18/31/40→79/80/80|639.41→633.99 (−0.85%)|28.229→28.276 (+0.17%)|0.0806→0.0499|70.94→71.04|40→40;117/118→116/119|
| x64 Fixed6 UP GE20 |80/80/80→80/80/80|206.26→206.78 (+0.26%)|84.99→84.97 (−0.03%)|0.1766→0.0691|69.51→70.36|40→40;111/118→119/123|
| ARM Fixed6 UP GE20 |80/80/80→80/80/80|296.99→306.33 (+3.14%)|59.70→58.17 (−2.57%)|0.1075→0.0710|68.81→69.00|39→40;114/118→111/116|

DOWN total within2s92/320→318/320, within5s137/320→320/320 and within8s183/320→320/320. On x64 Fixed6 and ARM Auto one each took 2.121 and 2.366s respectively, completed correctly before5s. No hidden short misses on ON. UP 160/160 each deadline both arms. Original DOWN bulk+UDP can compete while server Middle incoming request and FIN missed; after gate those short stages consistently recovered. Product is not a web page loading benchmark and does not claim all applications or real networks.

| DOWN arm | request transfer p50/p95 ms OFF→default | origin wait request FIN p95 ms | default early refused other represented / low-occupancy admitted | default map activations/scanned |
|---|---|---|---|---|
| x64 Fixed6 |2359/15184→580/759|1187→3.45|290127/445|19/18630|
| ARM Fixed6 |3334/31191→526/651|1984→1.13|859842/604|11/10792|
| x64 Off |1326/7301→320/392|3578→0.67|1475864/479|5/4904|
| ARM Auto |3152/15485→540/809|1106→0.89|708771/610|6/5888|

H3272 does not classify individual new attempt outcomes by port; earlier H3271 supplies actual proof. All six default map STOP consistent, peak known at most996, 0 invariant_errors, exact map empty at Stop. UP both actual activations/scanned/early=0, server Middle refuse0, server peak 124/186 peak. DOWN exact server UDP source refuse/eviction x64 Fixed583/0→0/0, all other arms 0 both. Aggregate DOWN UDP misses689→116/208332; different runner conditions not cross-host throughput comparison. x64 Fixed UDP p99 **worsens 28.2ms** despite loss substantially declining; ARM Fixed adds13 misses and p99+1.22ms. Off unit CPU +6.11%; these are real tradeoffs, not zero cost. Actual Fixed6/Auto repair grade unchanged: all original FEC pressure_jobs0. Fixed DOWN server planned/copied x64 1253536/1252033→1291257/1288851 (99.880→99.814%, expiry717→944), ARM3232629/3232547→3215440/3214855 (99.997→99.982%, expiry42→285). ARM Auto server3037759/3036849→3044242/3042956 (99.970→99.958%, expiry327→512); Auto client reverse adaptive traffic varies (1192412→965114 planned). No FEC weakening; observed generation/copy variation recorded. Physical devices and other excluded modes not qualified.

Evidence artifacts: x64 FixedDOWN17892917552, FixedUP17893186906, OffDOWN17892464688; ARM FixedDOWN17893261547, FixedUP17892757085, AutoDOWN17891749906. Exact logs and raw per-nonce records archived by Actions.

## Decision

Accept existing scoped Normal Linux server default Off/Fixed/Auto. User prioritizes ordinary application latency/loss over modest unit CPU/throughput changes. H3272 4 DOWN pairs eliminate 137/320 8s failures, 226/320 additional 2s successes; same capacity, original ordering/auth and current FEC. UP healthy cases show gate truly dormant. Scope intentionally independent of client/Game/Android/Windows and not a WAN rate limiter. This is final independent candidate evidence; central promotion subject to integrating owner; no separate release/package/main changes.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"H3272 qualified original Normal Linux server bounded known-Middle admission as default with explicit0 rollback, removing test witness from production path; six exact unrestricted-line paired tests plus H3270/H3271 causal evidence."}
```
