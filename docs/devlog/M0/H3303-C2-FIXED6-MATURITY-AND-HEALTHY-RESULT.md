# H3303 C2 Fixed6 maturity and actual healthy observational cost

UTC 2026-12-27. Exact C2 source9b4192080fea36dda3d5b733523b1e57a431af5a; native Win52101317008/Linux52101316964 both success, actual fixture328a7cb4ef0bafbed156a1168cbc9abe4f6dcd23. [Fixed6 actual52102034115](https://github.com/lly8666/wbd-next/actions/runs/52102034115) four held-runner pairs and [healthy true-unset52102034231](https://github.com/lly8666/wbd-next/actions/runs/52102034231) one pair. All actual arms strict, **10/10 business arms, 14/14 bulk exact bytes/hash/EOF** (12 weak,2 healthy), original short preflight and clean owned Stop, comparable UDP offers, default dual workers, pair retrans0, same exact Win/Linux native release. 60s unlimited UP single-direction only. Weak GE20/400, clean healthy one flow no artificial delay/loss. Both arms H3303_DIAG=1 common, healthy A0 actual selector absent and controller START/STOP absent, A1 selector1 actual; candidate dormant under verified healthy path. No fixed line rate, no physical NIC, loaded short transaction or independent physical dual-core claim.

|pair / order|artifact|digest|
|---|---|---|
|healthy 0,1|[17972489642](https://github.com/lly8666/wbd-next/actions/runs/52102034231/artifacts/17972489642)|sha256:8d0b1e757582b6b86f78fd60ba8d19bc76c10e3898fcf8b0e7e4ad75fae4bd6f|
|v4 1,0|[17973660871](https://github.com/lly8666/wbd-next/actions/runs/52102034115/artifacts/17973660871)|sha256:5b50134d7523d3ffb36b367bdcde52ce0c72a9acdbb998e917daf9004652e530|
|single-b 1,0|[17973268435](https://github.com/lly8666/wbd-next/actions/runs/52102034115/artifacts/17973268435)|sha256:dfe4196ec86853d6138896268a1f875482df953cedf840ad10a8375d9305d54c|
|single-a 0,1|[17972629246](https://github.com/lly8666/wbd-next/actions/runs/52102034115/artifacts/17972629246)|sha256:fcf985706f01328e633fc5d9729859ee5195511c09033ddcd81d01e8ceb5e1ef|
|v6 0,1|[17972409387](https://github.com/lly8666/wbd-next/actions/runs/52102034115/artifacts/17972409387)|sha256:1f14428730b3b4cb995350fd6d1b4bb7a14799d019931e0060010b6c85bb351b|

## Matched outcomes

A0→A1. Sender terminal bulk client-middle dst45923/45924; denominator bytes_sent−bytes_retrans, not FEC or wire loss. All RTO/DSACK actual.

|pair|formal TCP Mbps (%)|first bytes|retry bytes|retry %|RTO/DSACK|max silence s|Win CPU/GiB|Linux CPU/GiB|
|---|---|---|---|---|---|---|---|---|
|healthy|378.81→384.39 (1.47%)|2851274752→2892759040|0→0|0.000→0.000|0/0→0/0|0.048→0.047|16.09→16.00|29.84→30.15|
|v4|170.75→156.87 (-8.13%)|1363410944→1217921024|412215886→72739808|30.234→5.972|3/360→3/398|2.266→1.350|36.90→36.71|48.53→52.98|
|single-b|189.10→150.18 (-20.58%)|1430061056→1159528448|140347915→50590172|9.814→4.363|1/304→1/252|1.354→0.937|27.59→32.79|41.36→49.54|
|single-a|185.31→165.38 (-10.76%)|1443889152→1286012928|140107655→69071132|9.703→5.371|3/404→1/306|1.330→1.759|28.62→29.76|43.31→44.97|
|v6|202.15→191.38 (-5.33%)|1542782976→1466105856|165903010→62151621|10.753→4.239|2/481→2/512|1.235→1.317|28.56→31.78|43.64→46.52|

|pair|small UDP missing/accepted|bulk UDP missing/accepted|voice100 forward/echo misses|voice100 p99 ms|direct p99 ms|Windows process cores|Linux process cores|
|---|---|---|---|---|---|---|---|
|healthy|0/5975→0/6000|0/5974→0/6000|0/0→0/0|35.76→27.32|25.47→17.98|0.607→0.613|1.126→1.155|
|v4|634/5991→121/5996|809/5992→96/5996|599/633→111/126|809.24→558.75|140.78→17.58|0.628→0.575|0.826→0.829|
|single-b|276/5997→158/5999|342/5994→158/6000|273/296→149/179|676.18→565.93|37.48→20.24|0.520→0.492|0.780→0.743|
|single-a|294/5998→173/5996|390/5998→210/5996|311/347→160/191|636.21→636.49|181.14→19.79|0.529→0.491|0.800→0.742|
|v6|348/5994→185/5995|415/5992→189/5994|329/344→177/197|664.48→618.50|24.17→28.22|0.575→0.607|0.879→0.888|

Healthy actual selector overhead: true-unset vs1 378.81→384.39 Mbps (+1.47%), retx/RTO/DSACK all zero both, UDP and voice loss0, no trigger/gated/grant, Win CPU/GiB−0.55%, Linux+1.05%; unit impact small in this one paired verified clean case. This measures actual selector observation with identical cold receiver diagnostic setting, not entire diagnostic infrastructure cost. No artificial loss. Clean lifetime stage data WinXDP4,990,581→exact eth0=wan0=4,990,581, candidate5,064,226→5,064,225→same; AF_PACKET actual no drops, TX source copied2,210,939/2,242,776 equals received FEC candidate both, all Middle admitted, H3271 activations0, WorkCredit peak832→645/1056, zero softnet/veth drops.

Weak four all substantially reduce logical retry and low-rate loss, but TCP throughput reductions −8.13%, −20.58%, −10.76%, −5.33%; no single 30% loss as C1, still mixed single tradeoff. Direct underlay baseline v4 p99 140.8ms and single-a181.1ms→17.6/19.8ms strongly cautions against sole controller causal attribution; same-host stochastic WSL path. User's preference throughput can give a little, not arbitrary severe sacrifice.

## Maturity feedback actual A1

|pair|last initial/max uncapped first/min cap B/s|last trigger mature ref|low valley protected|high_windows|triggers/reductions/improved/unresponsive/recovery/release|accepted payload/grants/gated|end cap|
|---|---|---:|---:|---:|---|---|---|
|healthy|0/56224394/0|0|0|0|0/0/0/0/0/0|0/0/0|0|
|v4|28426660/29326091/18121995|28426660|0|19|2/2/3/0/9/2|1039424313/401693/20910|0|
|single-b|26976520/35461880/11664864|33720651|1|13|2/0/2/0/6/2|306921192/138031/16089|0|
|single-a|33081627/38359734/24204194|33081627|0|18|2/1/2/1/4/2|473751625/122021/1061|0|
|v6|28171423/36433158/19435558|33910334|0|16|4/0/4/0/9/4|585636554/212180/7604|0|

C2 single-b actual valley protection1; last maturity reference33.721MB/s with last initial26.977MB/s instead of C1 low6.353MB/s, but earlier minimum cap11.665MB/s still penalizes throughput. Other single minimum24.204MB/s, last initial33.082MB/s. All gate0 disabled restrictions0; A1 all weak real grants and settled, end_cap0, copied DATA retry exactly equals terminal bulk retry and first differs only preflight65,638B; healthy A1 same. Controller current mature_rate0 at terminal idle expected, not absence of earlier witness. Need avoid inferring specific cap timestamps from terminal extrema; last trigger reference is not initial startup chronology.

## Independent upstream stages

8 weak arms full lifetime exact TCP tuple Win→eth0 then impairment-cycle netem→wan0, separate scopes. WSL softnet/veth real loss independent of configured GE; same-window qdisc input equals ingress within few. No synthetic shaped rate.

|pair|Win→eth0 gap A0→A1 count (%)|netem→wan0 extra gap count (%)|veth TX drop / global softnet actual|FEC source gap count (%)|Middle early refused/offer|AF_PACKET drops|
|---|---|---|---|---|---|---|
|v4|362111 (11.69%)→6450 (0.28%)|213124 (9.73%)→29704 (1.60%)|213129/213142→29702/29707|253822 (18.57%)→18855 (1.84%)|60110/1092515→36739/982712|1402→0|
|single-b|48638 (1.74%)→6470 (0.29%)|143945 (6.56%)→63676 (3.63%)|143944/143945→63673/63673|94125 (7.66%)→35853 (3.72%)|14174/1112488→3150/906798|32→145|
|single-a|54112 (1.92%)→8598 (0.35%)|143731 (6.51%)→79445 (4.07%)|143729/143729→79442/79442|95517 (7.71%)→44608 (4.14%)|12445/1121709→8907/1010093|1308→0|
|v6|95922 (3.17%)→18177 (0.66%)|143013 (6.10%)→67530 (3.09%)|143010/143010→67531/67550|110955 (8.32%)→43127 (3.55%)|16955/1202008→4786/1148110|1615→0|

All true post-netem gap agrees veth/softnet within small background differences; dynamic feedback reduces both WSL delivery loss and Linux Middle refusal in all four, not FEC downgrade. Every FEC candidate reconciles to Middle offered+direct TUN, true H3271 early equals full each, WorkCredit pending0; no hard-full remainder. This confirms a genuine quality mechanism under pressure, with throughput/CPU tradeoff rather than hidden loss/copy.

Current verdict before C3 all-mode results: healthy observation costs small; weak C2 retains substantial quality benefit, improved maturity but still meaningful single-flow throughput tradeoff. No fixed cap, no default blanket solely from this report. C3 shared maturity+guarded GameOff feedback six other modes pending separately, no repeated C2 extra mode jobs.


### Absolute CPU vs CPU/GiB and empty-wake evidence
Matched resource windows ≈70.4s (formal delivery 60s). Win process CPU seconds: IPv4 44.234→40.484 (−8.48%), single-b 36.625→34.625 (−5.46%), single-a 37.234→34.578 (−7.13%), IPv6 40.516→42.703 (+5.40%); healthy 42.688→43.078 (+0.91%). Linux process seconds respectively 58.18→58.42,54.91→52.31,56.35→52.26,61.91→62.51,79.17→81.18. Unit CPU increases in weak single arms mainly correlate with reduced delivered denominator, not new absolute process CPU burn. Win TX-owner CPU sec: v4 39.109→33.391, single-b31.016→27.953, single-a32.328→29.141, v6 34.859→35.422, healthy36.406→36.906. RX-worker work turns respectively 123826→215099, 118623→159737,125605→130403,161219→195437,222703→247964; these are RX work turns, not TX empty-wake observations. A1 grant/gated counters 401693/20910;138031/16089;122021/1061;212180/7604;0/0. Counters represent admission-owner calls, not WaitFor* timeout return or actual idle wake. WinXDP credit_limited/completion_waits are 0 throughout. Existing receipts do not directly identify a credit-timer-induced empty-wake loop; no new measurement was run.
