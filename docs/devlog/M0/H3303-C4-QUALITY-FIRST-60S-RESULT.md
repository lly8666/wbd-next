# H3303 C4 strong-FEC quality-first 60s matched uplink actual

UTC 2026-12-27, [Action52106323764](https://github.com/lly8666/wbd-next/actions/runs/52106323764) 4/4 SUCCESS; fixture0d3167b9722b45614b13b4cb0ac8c2f1f89cc289; independent immutable product25e0f565144b437e8302c27ae314c872442d8899, Win native52105530428 and Linux x64 native52105530411 SUCCESS. 4 matched independent runners, 8/8 actual original WinXDP/Wintun Go/Rust W2Q+Linux WSL peer sessions, 14/14 bulk TCP exact SHA/bytes/EOF, 8/8 actual short smoke and both owned Stop, comparable UDP offers. Normal Fixed6 IPv6 two-flow, IPv4 two-flow, IPv6 one flow and Game4Fixed6 IPv6 two-flow only UP. 60s formal business, GE20 RTT400ms, no fixed offered application or physical cap, H3299=0 both; physical ring2048 generic both each, no R1 small ring. A0 adaptive=0 quality=0 observe, A1 adaptive=1 quality=1; actual selector proof from STOP fields quality_first=false/true; actual FEC strength20, two physical independent CPU cores not asserted. Both arms diagnostic observation scope; C2 healthy genuine-unset overhead separate.

|Pair|ZIP / order|SHA digest|
|---|---|---|
|fixed-v6-single|[17974279821](https://github.com/lly8666/wbd-next/actions/runs/52106323764/artifacts/17974279821) / 1,0|sha256:09da095b1aae3b556f7bbd8f6b3ac5756f236417401f9648782abc3f21b01049|
|game4-fec-g4fixed|[17975595605](https://github.com/lly8666/wbd-next/actions/runs/52106323764/artifacts/17975595605) / 0,1|sha256:fec0830a8144fc34542128ab37d2a69f54f14f2791ee8764569e51a225b4319a|
|fixed-v6-2flow|[17974672762](https://github.com/lly8666/wbd-next/actions/runs/52106323764/artifacts/17974672762) / 0,1|sha256:30785420a6c5b2c42d9033451a24f9f0cb37723d130a9ced5b19e9ea3c10781f|
|fixed-v4-2flow|[17975565947](https://github.com/lly8666/wbd-next/actions/runs/52106323764/artifacts/17975565947) / 1,0|sha256:1cdd60017ae23a2046b29922b51ba36de52bec95eea8bb831d8f90d21d6225e5|

## Terminal bulk logical retry (generated), actual delivered traffic and CPU

A0→A1. Rust client Middle terminal original dst45923/45924; first=bytes_sent−bytes_retrans, primary ratio retry/first. Game generated includes DATA attempts irrespective of real M4 positive copy; actual subset separately. No claim ratio is wire loss.

|Pair|TCP Mbps/change|Per-flow Mbps|First bytes|Retx bytes|Terminal logical retry %|RTO/DSACK|Max silence sec|
|---|---|---|---|---|---|---|---|
|fixed-v6-single|250.96→248.89 (-0.82%)|250.96→248.89|1895497728→1913651200|92025967→46163957|4.855→2.412|2/235→1/206|0.925→0.874|
|game4-fec-g4fixed|58.90→28.45 (-51.71%)|39.21/19.69→13.87/14.57|480313344→236912640|45992990→5147425|9.576→2.173|2/341→2/82|0.841→0.846|
|fixed-v6-2flow|179.49→186.99 (4.18%)|103.97/75.51→84.86/102.13|1435500544→1444675584|190174776→38329755|13.248→2.653|3/415→2/401|1.377→1.019|
|fixed-v4-2flow|259.90→248.51 (-4.38%)|146.68/113.22→106.41/142.10|2035941376→1917255680|492020927→69249798|24.167→3.612|4/532→2/481|1.810→1.023|

|Pair|Win abs CPU s/change|Win CPU/GiB/change|Linux abs CPU s/change|Linux CPU/GiB/change|Win whole-runner ≥95% samples|Linux whole-runner ≥95% samples|
|---|---|---|---|---|---|---|
|fixed-v6-single|27.578→30.359 (10.08%)|15.67→17.39 (10.99%)|46.01→48.25 (4.87%)|26.14→27.64 (5.73%)|0→0|0→0|
|game4-fec-g4fixed|37.625→32.734 (-13.00%)|89.89→159.05 (76.94%)|82.87→70.75 (-14.63%)|197.98→343.75 (73.63%)|0→0|0→0|
|fixed-v6-2flow|40.391→43.422 (7.50%)|32.05→33.07 (3.19%)|61.18→64.31 (5.12%)|48.54→48.98 (0.90%)|0→2|0→0|
|fixed-v4-2flow|43.469→40.109 (-7.73%)|23.86→23.01 (-3.56%)|58.64→59.63 (1.69%)|32.19→34.22 (6.29%)|0→0|0→0|

|Pair|Small UDP miss/accepted|Bulk UDP miss/accepted|voice100 missing/echo/accepted|voice100 p99 ms|direct WSL p99 ms|
|---|---|---|---|---|---|
|fixed-v6-single|150/5986→96/6000|207/5984→112/6000|154/189/5987→102/131/6000|544.54→505.04|14.67→10.45|
|game4-fec-g4fixed|0/6000→0/6000|0/5999→0/6000|0/187/5999→0/68/6000|441.05→434.28|9.56→7.95|
|fixed-v6-2flow|326/5998→146/5998|422/5997→137/5997|369/381/5998→129/157/5998|678.80→617.26|186.47→17.04|
|fixed-v4-2flow|574/5999→120/5998|758/6000→120/5998|568/582/5999→123/145/5997|694.66→555.56|132.22→52.91|

## Actual quality window exposure and retained last-active (not idle final zero)

C4 generated ratio weighted across three valid epochs. Active requires both actual positive first payload and generated first payload rate ≥1 MiB/s. Quality good ≤0.8%; activation ≥2%, while active cap may try toward 1%; high requires corroboration. A0 all quality counters zero, adaptive observational high counters exist; A1 all real activated. Epoch wall time approximately one second, raw trace has only START/STOP/RECEIPTS, no chronological per-epoch state; longest streak is a count of contiguous good observed windows, not a timestamped exact duration. Final current quality_retry_bp=0 in all candidates after idle; use retained last_active_quality_bp. One candidate value zero can be real last active aggregate; cannot infer sustained zero throughout run.

|Pair A1|Active/high/good weighted windows|Good share|Longest consecutive good windows|last active weighted bp / %|trigger/reduce/improve/unresponsive/recover/release/unused release|Initial / mature reference / min cap B/s|gate accepted bytes / grants / gated|end cap|
|---|---|---|---|---|---|---|---|---|
|fixed-v6-single|48/11/23|47.92%|8|543 / 5.43%|1/1/2/0/1/1/1|44853736/44853736/34027164|934797580/319111/47023|0|
|game4-fec-g4fixed|61/13/34|55.74%|12|0 / 0.00%|1/1/1/1/4/1/1|4639764/4639764/3479823|220338548/277481/280319|0|
|fixed-v6-2flow|58/13/29|50.00%|9|15 / 0.15%|1/1/2/0/3/1/1|34427417/30310649/25406947|1326883426/422319/8489|0|
|fixed-v4-2flow|58/8/39|67.24%|26|139 / 1.39%|1/1/2/0/4/1/1|48545266/48545266/32494986|1711219964/604054/33666|0|

All A1 releases=1, unused_releases=1. Exact shared code increments unused release only after two consecutive samples where actual first rate<cap/2 and accepted relay use<cap/2; calls release(now,false). Thus reason is underused cap, not proof of unresponsive release; raw lacks times, might be formal endpoint or drain idle. Game4 has one unresponsive trial but its sole release remains unused (do not conflate). No attempt to force active good windows; evidence is actual.

|Pair|A0 generated first/retry → actual copied first/retry|A1 generated first/retry → actual copied first/retry|Data noncopy A0→A1|
|---|---|---|---|
|fixed-v6-single|1895563366/92025967→1895563366/92025967|1913716838/46163957→1913716838/46163957|0→0|
|game4-fec-g4fixed|480378982/45992990→425160714/39560418|236978278/5147425→236115075/5124987|47940→708|
|fixed-v6-2flow|1435566182/190174776→1435566182/190174776|1444741222/38329755→1444741222/38329755|0→0|
|fixed-v4-2flow|2036007014/492020927→2036007014/492020927|1917321318/69249798→1917321318/69249798|0→0|

## Receive and underlay conservation

|Pair|WSL veth tx_drop|softnet drops per CPU|Middle offered/full|AF_PACKET drops|WorkCredit peak/cap|FEC systematic+recovered candidates|
|---|---|---|---|---|---|---|
|fixed-v6-single|108403→47336|0/0/0/108403→0/0/0/47336|1465570/10315→1518357/10414|0→0|1007/1056→1008/1056|1487512→1540561|
|game4-fec-g4fixed|801→0|0/0/0/801→0/0/0/0|409530/35422→208008/4127|0→0|120/128→120/128|432103→230591|
|fixed-v6-2flow|160715→34764|0/0/0/160715→0/0/0/34764|1124676/21786→1136000/1678|0→0|1013/1056→1015/1056|1145949→1158102|
|fixed-v4-2flow|311446→57689|0/311448/0/0→0/57689/0/0|1575577/35007→1492468/2312|0→0|1031/1056→1006/1056|1595923→1514576|

Normal H3271 early equals all Middle full (single10315→10414, IPv6 pair21786→1678, IPv4 pair35007→2312), hard remainder zero. Every terminal WorkCredit pending0. Game Middle admission counts can include repeated lane copies; not unique TCP loss. All Win XDP positive published completed before close. Win driver credit_limited/completion_waits remain zero as physical ring unchanged. WSL veth and softnet counts corroborate same guest boundary, not summed. Independent direct probe improves dramatically in both Normal double-flow pairs, a confound of this test environment; absolute client CPU does not uniformly decline. Game4 veth drop801→0, negligible versus internal admission and actual noncopy, so strong speed/quality sacrifice is real within these pairs, not solely WSL.

## What is and is not fixed; only authorized longer verification

Historical latest matching H3302 default W2Q down-only, IPv6 outer, Fixed6 GE20 RTT400ms, 60s two unlimited flows, both delayed copies off, source6e1903b5 and original exact EOF/Stop: Normal art17968980163 source port45923/45924 server Middle retx2,905,690/first1,036,189,696 =0.2804207%, formal134.09M, RTO3/DSACK405; Game4Fixed art17968184147 retx106,738/first233,111,552 =0.0457884%, formal29.24M, RTO2/DSACK47. W1Q alternate down same fixtures 0.24437% and0.046998%, respectively. Not the same runner/speed as C4, so use as downlink order-of-magnitude target, not causal pairing. C4 all three Normal sustained throughput (+4.18%, −4.38%, −0.82%) and much reduced retry/voice, but terminal retry2.412–3.612% is about 8.6–12.9× Normal down, not aligned. IPv6 pair last-active0.15% and 9 consecutive good windows, IPv4 26 good streak and last1.39%, single8 and last5.43%; neither whole run nor persistent state established. Two of three Normal absolute Win CPU increased7.5/10.1%; one decreased7.73%, so user quality+no CPU rise objective not fully met. Game4Fixed terminal retry2.173% even at throughput28.45M matched historical down-speed ~29M is >47 times historical down, speed fell51.7% and unit CPU +76.9%, reject default. This C4 strategy remains experimental pending exactly two separately authorized 180s Normal paired business tests, unchanged immutable source and selector, IPv4/IPv6 two flows only. Longer validation is to measure actual steady state, not new algorithm changes; no more Game tests or ring trials. Never call all modes fixed from reduction percentage alone.
