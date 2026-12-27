# H3303 C1 remaining Windows native uplink modes

UTC 2026-12-27; [Action52100804601](https://github.com/lly8666/wbd-next/actions/runs/52100804601) **6/6 jobs SUCCESS**, commit1d4a41123beb499b5a44e7e7b13a98969dfb3096, exact same C1 product45a70cca7475dbcf1397faeff133d9adfcf42a66, Windows successful native build52098009111 attempt2 and Linux52098009138. Corrected fixture same as qualified Fixed6. Six held-runner A0 monitor-only vs A1 enabled pairs, 12/12 actual original WinXDP/Wintun Go/Rust+Linux WSL routed peer, 24/24 same-direction UP bulk TCP exact bytes/hash/EOF, actual default two workers both, true comparable UDP offers, 60s, no application/line cap, RTT400ms no added jitter, Off GE5 and FEC/Auto GE20 by matrix. H3299 explicit0 both. Actual short smoke and owned Stop/route cleanup all passed. No loaded short transactions and no physical NIC/independent CPU claim. Both arms pay common diagnostic observation cost, versus unset not measured here.

|mode|artifact / order|ZIP digest|
|---|---|---|
|Normal Off GE5|[17972923384](https://github.com/lly8666/wbd-next/actions/runs/52100804601/artifacts/17972923384) / 0,1|sha256:14ebeed7243f4ab3487ab26ac6b679f16e61bde9af4a8a1300578181f59ca80f|
|Normal Auto GE20|[17972519143](https://github.com/lly8666/wbd-next/actions/runs/52100804601/artifacts/17972519143) / 1,0|sha256:b4e710d5beb14e1c4de8ffd241c8e4a2f6723a46bc92c19fcdf11e0d15e62daf|
|Game2 Fixed6 GE20|[17973042052](https://github.com/lly8666/wbd-next/actions/runs/52100804601/artifacts/17973042052) / 1,0|sha256:8fa25286988f2b93e63c5921ac2bcc0f04a8437e6800787ef095d8c6ff252017|
|Game2 Off GE5|[17972523032](https://github.com/lly8666/wbd-next/actions/runs/52100804601/artifacts/17972523032) / 0,1|sha256:d60bd78f487f26d4131f5808cb42de0ad01ff08bba210deb4006dff10ce42a55|
|Game4 Off GE5|[17972853803](https://github.com/lly8666/wbd-next/actions/runs/52100804601/artifacts/17972853803) / 1,0|sha256:39cb2bceb769eb91e9de7d5174341bae4f792ff52664cfda7ccc907f65ea5a72|
|Game4 Fixed6 GE20|[17972478405](https://github.com/lly8666/wbd-next/actions/runs/52100804601/artifacts/17972478405) / 0,1|sha256:2dd9f3088779f0477afde97a4c6dd3c4ceecc127d11ed65118c7246c94f4a563|

## Matched performance, per-flow logical retry and cost

A0→A1. Terminal bulk sender client-middle counters by original dst45923/45924; first=bytes_sent−bytes_retrans. Game actual positive copies are separate from logically generated, not assigned to wire bytes; multiple lanes can duplicate.

|mode|TCP formal Mbps (change)|two flow formal Mbps|first bytes→|retry bytes→|logical retry %|RTO/DSACK|Win CPU/GiB|Linux CPU/GiB|
|---|---|---|---|---|---|---|---|---|
|Normal Off GE5|119.46→148.80 (24.56%)|29.06/90.40→110.45/38.35|944766976→1195573248|52944717→68893587|5.604→5.762|2/4493→2/5285|23.75→21.18|24.74→22.29|
|Normal Auto GE20|265.34→303.36 (14.33%)|161.67/103.67→120.49/182.86|2062745600→2388656128|139025005→126455316|6.740→5.294|2/526→2/451|16.66→16.88|27.21→27.45|
|Game2 Fixed6 GE20|110.32→122.19 (10.76%)|85.56/24.76→47.07/75.12|902823936→962854912|302584504→95563903|33.515→9.925|3/529→3/555|51.66→49.07|94.76→97.06|
|Game2 Off GE5|276.23→181.82 (-34.18%)|146.34/129.89→98.60/83.22|2174746624→1456603136|322826133→143852274|14.844→9.876|5/1473→4/1383|18.27→22.32|33.76→37.96|
|Game4 Off GE5|149.03→133.42 (-10.47%)|90.75/58.28→88.79/44.63|1149108224→1037893632|145241315→100013074|12.639→9.636|4/543→2/1014|39.72→38.11|84.63→86.35|
|Game4 Fixed6 GE20|48.19→33.77 (-29.92%)|24.90/23.29→15.91/17.86|395640832→278790144|60781264→11396847|15.363→4.088|2/541→2/309|121.27→156.54|268.48→338.58|

|mode|small UDP missed/accepted|bulk UDP missed/accepted|voice50 missing/echo missing|voice100 missing/echo missing|voice100 RTT p99 ms|direct p99 ms|Win/Linux process cores A0→A1|
|---|---|---|---|---|---|---|---|
|Normal Off GE5|211/6000→222/5973|225/6000→227/5975|108/191→98/177|211/393→213/364|834.1→833.8|3.1→4.8|0.285/0.296→0.315/0.332|
|Normal Auto GE20|209/5998→181/6000|214/5998→224/6000|90/111→90/104|194/230→170/209|542.2→534.0|14.5→111.7|0.441/0.720→0.511/0.830|
|Game2 Fixed6 GE20|31/5995→6/5997|40/5995→4/5998|11/15→1/3|33/38→9/13|732.1→466.6|50.2→18.3|0.571/1.047→0.600/1.187|
|Game2 Off GE5|85/5998→70/5998|89/5999→74/5998|40/68→25/51|81/130→66/129|834.9→832.2|24.6→19.0|0.503/0.930→0.405/0.689|
|Game4 Off GE5|0/5998→1/5923|0/5997→0/5927|0/355→0/319|0/690→0/687|461.8→496.9|22.2→19.5|0.592/1.261→0.513/1.161|
|Game4 Fixed6 GE20|0/5999→0/6000|0/5999→0/6000|0/144→0/56|0/330→0/118|459.0→435.6|14.5→8.7|0.592/1.311→0.541/1.169|

All UDP origin sockets report zero drops, strict sequence accounting. Off all three gate1 arms **dormant**: high_windows0, pressure_windows0, triggers0, grants0, accepted gate payload0, no cap, actual no causally exercised rate control. Large stochastic throughput differences (especially Game2 Off −34.2%) cannot be attributed to dormant credit gate. Normal Off pair throughput +24.6% likewise not an adaptive win. Auto and Game2Fixed promising actual invoked feedback (higher throughput, lower retry), Game4Fixed over-throttled throughput despite improved retry/voice, like Fixed6 single.

## Adaptive actual observation/gating and positive-copy receipts

|mode A1|FEC strength|windows/high/pressure windows|last initial/max first/min cap B/s|triggers/reductions/improved/unresponsive/recoveries/releases|gate accepted B/grants/gated|generated first/retx B → actual copied first/retx B|noncopy A0→A1|
|---|---:|---|---|---|---|---|---|
|Normal Off GE5|0|81/0/0|0/43484151/0|0/0/0/0/0/0|0/0/0|1195638886/68893587→1195638886/68893587|0→0|
|Normal Auto GE20|20|84/18/0|52081847/66253066/37786645|2/2/3/0/6/2|1750322709/459901/26876|2388721766/126455316→2388721766/126455316|0→0|
|Game2 Fixed6 GE20|20|82/37/1|22237170/23477130/14580215|2/2/3/1/2/2|432867541/267784/52829|962920550/95563903→962920550/95563903|0→0|
|Game2 Off GE5|0|82/0/0|0/59854097/0|0/0/0/0/0/0|0/0/0|1456668774/143852274→1456668774/143852274|11→0|
|Game4 Off GE5|0|84/0/0|0/29218570/0|0/0/0/0/0/0|0/0/0|1037959270/100013074→1037951464/100013074|0→6|
|Game4 Fixed6 GE20|20|83/16/0|7795074/7795074/2132806|3/0/3/0/9/3|195657044/237676/143719|278855782/11396847→275667002/11233998|22123→2660|

All enabled cases end cap0. Auto both directions actual initial profile5→requested revision2 profile6 applied and final server profile6 applied2 pending=false, Windows final strength20; real actual repair/source mix 2,140,044/1,712,669 baseline vs2,454,127/1,988,772 candidate, profile timing can be a small confound; no reduction in final grade. Game4Fixed actual generated matches terminal bulk logical retry, but positive-copy difference from real noncopy (22,123→2,660 attempts), NOT count as wire delivery. Game4Fixed's last init7.795MB/s max7.795, minimum cap2.133MB/s (~17.1Mbit/s) despite repeated active peak, three triggers; a prior trigger likely started during lower actual epoch, no per-trigger timestamp in these receipts. C2 maturity repair merits exact Game4Fixed retest.

## Receiver and WSL evidence

|mode|WSL veth tx_drop A0→A1|receiver Middle offered/full A0→A1|actual AF_PACKET drops A0→A1|Game WorkCredit raw total peak/cap A0→A1|FEC source candidate A0→A1 (if FEC)|
|---|---|---|---|---|---|
|Normal Off GE5|0→0|729029/0→922104/2597|0→0|n/a→n/a|0→0|
|Normal Auto GE20|137840→115334|1592588/8584→1881659/13327|0→0|n/a→n/a|1614426→1903542|
|Game2 Fixed6 GE20|62173→2244|928684/225619→836845/74024|24212→1429|150/160→132/160|951135→859387|
|Game2 Off GE5|33594→2798|2231488/558034→1364630/242837|0→325|140/160→140/160|0→0|
|Game4 Off GE5|1894→1112|1813298/929280→1559545/760420|0→0|120/128→120/128|0→0|
|Game4 Fixed6 GE20|425→0|355175/46722→238033/8877|0→0|120/128→120/128|377775→260656|

Game veth TX drops cohere with independent global softnet: Game2Fixed62,173 (CPU1/3 33580+28593)→2,244 (988+1256), Game2Off33,594→2,798, Game4Off1,894→1,112, Game4Fixed425→0. Auto CPU3 137,840→115,334 even while measured bulk increased; Normal Off no veth or AF_PACKET drops either arm. Source-specific ingress monitors were only enabled for Fixed6 forensic scope: do not claim exact physical-packet reconciliation across all Game lanes from aggregate device counters. For all Game cases, actual raw lane Middle offered and refusal sum matches WorkCredit class count; same admission attempts can include repeated copies from different lanes after earlier refusal, not unique useful TCP-byte loss. Game2Fixed candidate source sys+rec 951135→859387 versus source_offered960524→859652 (not exact positive source M4 receipt; do not infer wire gap mechanically). Game4Fixed actual source_offered==candidate exactly377775→260656; equals Middle offered+direct TUN (355175+22600,238033+22623), both no direct TUN fail. Game4Fixed pressure mostly internal receive admission / source-copy deficit, not guest softnet underlay loss. Game FEC rx_conflict large across lanes (Game2Fixed155774→134019, Game4Fixed159319→82913); counters include decoder conflict class, not proof of equivalent unique dropped DATA. No true Game decoder capacity/codec rejections. All WorkCredit terminal pending0; Game4 Elastic admitted−served equals eviction, not res leak. Normal actual H3271 early0→2597 Off and8584→13327 Auto, genuine early only. Game server lacks H3271/H3276 early marker; do not label Game refusal same as Normal H3271.

## Selection / next measurement

C1 should not default blanket across modes. C1 Fixed normal 2flow pairs + Auto/Game2Fixed deserve maturity candidate validation; C1 Fixed6 single and Game4Fixed show over-throttling. User wants all modes fixed: Game Off all three dormant because local pressure requisite not seen despite actual receiver refusal. Game Off requires further carefully scoped useful feedback (remote signal or guard against actual redundant path retry), not ordinary Off unconditionally punishing natural GE loss. This report preserves C1 facts independent of later C2/C3 implementation. Parent authorized C2 maturity Fixed and one clean true-unset cost comparison; C3 shared maturity and guarded multi-lane Off feedback all other six after exact builds. No separate C2 six-mode repeat, no extra tests initiated by fixture reviewer.
