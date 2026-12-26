# H3261 — final exact-source qualification and selection

UTC 2026-12-26. Freeze product source `99e46259ad9d9f4589d9ae6e58e41f6b3b9a14f5` and integrate only tested scope on the integration experiment branch. Earlier results, exclusions and unselected experiments appear in [H3261-UPLINK-MIXED-QUALITY-SELECTION](H3261-UPLINK-MIXED-QUALITY-SELECTION.md) and [H3252-UNLIMITED-QUALITY-PROBE-CORRECTION](H3252-UNLIMITED-QUALITY-PROBE-CORRECTION.md). Do not mistake a bulk exact TCP test for all low-rate business quality. User prioritizes normal-business latency and loss, permitting modest throughput and unit CPU cost. All paired tests external rate unlimited, normal existing FEC/auth maintained, full-flow ACK debug probe unset.

## Native build and earlier independent qualification
Exact [H3261 Action 51891902491](https://github.com/lly8666/wbd-next/actions/runs/51891902491): Linux x64/ARM64 and Android x64/ARM64 native 4/4 builds PASS. Original workflow expression validation failure 51891772289 fixed only in workflow, not product. Feature governance [51891902536](https://github.com/lly8666/wbd-next/actions/runs/51891902536) PASS. Source comparison against old integration `3388ccde295465ca54188e619596d5bc5cbb85b9`: only three product files (`v4_embedded_go.rs`, `v4_ingress_fair.rs`, `linux_raw_carrier.rs`) change plus docs and branch-scoped qualification fixtures.

- Linux Normal Off/Fixed/Auto: existing ingress queue valid sparse IPv4 echo request promotion for client, no extra slots/class or wire behavior; original server unchanged. Earlier exact H3254 x64/ARM 3 paired jobs12/12 bulk exact legs and H3260 x64 Auto2/2. UP Ping p95 improved 119→101,149→119,124→115,144→115 ms. All 40/40 echo, 80/80 short txn each; UDP ≤0.175% in relevant paired samples, all source refuse/evict0. ARM Auto throughput−10.87% and CPU/GiB+12.62% with actual varying FEC traffic; matched x64 Auto TCP−0.023%, CPU/GiB+1.54%. Preserve that unfavorable uncertainty. Normal reserve32 already present; no reason to enlarge blanket.
- Linux Game2 Off and Fixed: both roles160 vs128 when default because prior x64/ARM H3254 actual Fixed6 losses1038→7 and567→8/52083, TCP−1.48/−1.52%, CPU/GiB+0.72/+1.99%. Linux Game4 narrows to **actual installed authenticated GameFEC only on client** reserve32 (160), server stays128, Game4 Off both128. Android Game unchanged. Explicit reserve0 or explicit numeric override preserved.
- Android raw IPv4 Normal Off: only positive partial permits next original-scope fresh route/MTU observation; no copied or uncertain suffix replay, no definite errno/security relaxation. H3257 same AVD test real preflight RouteStale 1027calls/25352frames→0, TCP150.94→161.41 Mbps, UDP drops84→61/1000, p99 echo15.95→15.21ms, ping19/20 both. Original buffer unchanged: reject H3258 (bulk +26.9% but UDP echo loss2.1%→20.7%, p99 19.16→162.72ms, ping20→16/20). Android phone/carrier is not qualified by emulator.

## H3261 final Game4 exact evidence
Exact both paired jobs/8 legs PASS. Actual `/proc` all four switches unset in new default, counterfactual reserve0 and remaining switches unset, actual authenticated Fixed6 pipeline configured before shared TUN bind readback (not a requested-profile assumption).

| Same-host test | UDP missed / 52083 (0→default) | UDP P99 ms | Gateway echo success; P99 ms | TCP Mbps | CPU/GiB |
|---|---|---|---|---|---|
| Game4 Off UP |28→19|51.00→50.71|40→39/40;104→106|371.70→357.68|+2.11%|
| Game4 Off DOWN |11→41|51.59→51.75|40→40/40;102→105|410.72→400.61|+2.02%|
| Game4 Fixed6 UP |2172→20 (4.1703%→0.0384%)|59.16→60.92|37→36/40;144→147|76.249→76.098|−0.56%|
| Game4 Fixed6 DOWN |112→144|61.205→60.373|40→40/40;111→111|92.319→92.354|−0.088%|

Game4 Off both128 in both arms, neither extra reserve nor FEC pipeline. Thus small same-path variances are not a new reserve effect. Fixed6 client default160, server128; client source refuses+evicts2172→18, −99.08% actual miss, TCP−0.20%. FEC UP sent/planned472932/476703=99.209%→475095/478636=99.260%; actual repair expiry635→599, parity copy gap1→7; DOWN sent/planned98.374→98.254%, expiry1604→1701. Exact original FEC grade unchanged. Game4 Fixed6 uplink sparse UDP fixed to comparable level, gateway ping loss/tail not fully aligned.

## Windows Normal Fixed6: conditional new-bulk pressure, not a static default
Four independently paired old-stock diagnostic sessions on real no-rate fixture, same host alternating unmodified baseline vs existing explicit software relay gate600 (not a physical/WAN rate cap), exact bulk TCP/FEC/UDP accounting. [Healthy run 51890822114](https://github.com/lly8666/wbd-next/actions/runs/51890822114): baseline TCP259.14→196.93, UDP0.142→0.184%, echo40/40 both, P50/99=109/125→110/125: do not throttle healthy upload by default.

Three further true high-demand baselines [51891633760](https://github.com/lly8666/wbd-next/actions/runs/51891633760):
| Runner | TCP Mbps | UDP missing percent | Ping success | Ping p50/p99 ms |
|---|---|---|---|---|
| 1 |389.74→196.23|2.808→0.117|38→40/40|203/266→109/109|
| 2 |351.68→189.77|2.391→0.079|39→40/40|203/265→109/187|
| 3 |253.49→194.22|6.709→0.081|39→40/40|234/375→110/125|

Combined misses6200→144, −97.68%; route delivered vs AF_PACKET receiver count gaps ~149721/115020/153628→−996/−933/−1052 (scope includes approximately 1k preflight frames), server Middle rejects47590/40940/2083→0; actual AF_PACKET drops1380/1387/0→0. Original full FEC and other control/UDP handled normally, source global pauses/waits zero. Proves selective new payload budget can recover quality under true high pressure, not a universal fixed rate. Gate600 **must remain opt-in**: healthy test loses 24% throughput no benefit. Exact simultaneous DOWN not included in these four pairs; comparison to prior downlink ranges not same-host proof. Windows adaptive H3262 tested separately, not merged by H3261.

## Android H3261 exact final qualification (Stock API36 actual)
Same actual immutable x64 Linux/Android native build on source `99e46259ad9d9f4589d9ae6e58e41f6b3b9a14f5` and ARM64 native build artifact (build only). 8/8 independent actual 20-second mixed traffic legs, per-flow SHA/EOF, ordinary application same UID, 1000 actual UDP offers each, 20 real ICMP each, actual STOP and all selector/environment hard guards pass. [Artifact 17889364930](https://github.com/lly8666/wbd-next/actions/runs/51891902491/artifacts/17889364930). No physical phone or cellular data.

| Mode / direction / arm | TCP Mbps | UDP application receive / 1000; echo P99 ms | Gateway success; P50/P99 ms |
|---|---:|---|---|
| Off UP echo0 |243.31|949; 10.21|19/20;6.68/28.1|
| Off UP actual default |210.31|973;11.73|19/20;3.86/9.9|
| Off UP raw0 |218.86|939;11.75|19/20;3.92/7.6|
| Off DOWN actual default |306.73|908;16.32|19/20;5.51/10.5|
| Fixed6 UP default |139.61|986;13.98|20/20;3.14/13.2|
| Fixed6 DOWN default |163.61|963;16.75|20/20;7.36/23.1|
| Auto UP default |159.32|991;12.66|20/20;4.41/6.96|
| Auto DOWN default |194.08|963;15.48|19/20;6.92/23.3|

Off default vs echo0 smaller TCP (−13.56%) but loss5.1→2.7%, gateway P99 28.1→9.9ms. Off raw0 similarly independently demonstrates 6.1% loss vs default2.7%; because one run/arm and non-identical throughput, combined observations are not pure causal effect estimates, but support the proven H3257 mechanism. All UP origin UDP reception equals echo application reception, loss occurred forward; DOWN origin received all1000, application residual drops in return. Default Android UP UDP losses lower than DOWN on tested modes, similar or lower ping tail, while UP TCP throughput remains lower. This qualifies scope, not claim production cellular quality or flawless ping.

## Final selection and limits
Select Linux/Android Normal client echo bypass default, Linux Game2 both role reserve32, Linux Game4 installed-authenticated-FEC client reserve32 only, and Android RAW IPv4 Normal Off positive-partial fresh scope recovery. Original Linux Normal and Android shared Normal reserve32 unchanged. Manual static rate, shared-GSO and alternative relay/split experiments not selected. All exact native build and business jobs PASS on H3261. Integration branch only; no main change, release, real-machine promise or claim all-mode UP and DOWN equal. Windows adaptive not in this source, and Game4 Fixed6 gateway losses still need further improvement; user asked no WAN caps and normal-business quality, not a fixed rate.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Record accepted exact-source H3261 Linux, Game and Android uplink quality scopes with real four-native-build and sixteen final business legs; retain experimental Windows relay and limits."}
```
