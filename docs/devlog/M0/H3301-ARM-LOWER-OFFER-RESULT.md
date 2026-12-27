# H3301 ARM64 lower 100/160 Mbps target: final offer diagnosis

[Actions 52081700316](https://github.com/lly8666/wbd-next/actions/runs/52081700316), exact original source 6f8ce85594d3a2f21722153f7b51f62e95e94ef5, same native 52079567206. Only fixture target changed to 50/80 Mbps per flow, 4ms absolute pace, no accumulated debt, unchanged strict offer criteria, 120s GE20/400ms Fixed6 mixed two UP+two DOWN. A artifact17964533164 (sha256 cbc0118ec8e2c14780b2578c4e0b28aee5afbace541d3f4b7668bdb49c18a4e5), B17965008089 (ed92b32b146fec18f5a55fe9b7508672b5743b93b996d865d06eeaf36d6fd25d). Client masks [0] versus [0,2] physically distinct; server [1], app [3]. Reverse order A0→1/B1→0.

**Neither pair formed. All sixteen formal offered flows missed ±2% nominal. No further fixed target retry recommended.** 16/16 long TCP hashes/EOF, 32/32 short exact; no new independent product change. Strict pair match therefore false regardless of between-arm overlap. A single-core has 1810 Middle &33 Local refusals which disappear at 2-core; B no Middle/Local refusals in either arm. Absolute CPU utilization varies substantially across ARM runners (A 63% single client core, B40%), not inter-runner comparable. Down retry already ≈0.03–0.16% in low load; no evidence of severe saturation.

|Arm|TX UP/DOWN formal Mbps|RX UP/DOWN Mbps|logical retx UP/DOWN %|RTO UP/DOWN|client Middle/Local/Elastic refused|peak|client/server CPU s/GiB|
|---|---|---|---|---|---|---|---|
|A/1core|94.850/144.936|94.350/144.666|0.036/0.156|0/0|1810, 33, 0|1028|22.381/21.880|
|A/2core|94.115/149.635|93.920/148.827|0.047/0.034|0/1|0, 0, 0|529|21.513/21.583|
|B/2core|94.422/148.235|93.777/147.235|0.058/0.046|1/3|0, 0, 0|186|13.043/12.546|
|B/1core|94.728/150.429|94.562/149.680|0.049/0.046|0/2|0, 0, 0|491|12.386/12.573|

|Arm|CPU0–3 avg% (>=95 sample count)|Ping received/sent P99/max ms|short ≤2s P99/max ms|UDP missed small up/down large up/down (each6000)|
|---|---|---|---|---|
|A/1core|63.1(0)/61.79(0)/1.42(0)/22.98(0)|290/294 425/441|8/8 811.349/812.407|6/11/8/2|
|A/2core|37.38(0)/62.87(0)/36.85(0)/28.3(0)|290/290 421/440|8/8 828.485/840.105|7/8/7/3|
|B/2core|21.99(0)/35.98(0)/21.57(0)/5.71(0)|290/292 425/837|8/8 816.671/1807.162|12/4/5/7|
|B/1core|40.31(0)/41.17(0)/0.86(0)/5.48(0)|290/294 425/904|8/8 812.613/815.993|9/13/0/5|

## Per-flow gate and missed-tick evidence

Counts are skipped absolute 4ms instants overlapping previous sendall wall interval versus outside it; the latter includes setup and OS scheduling, not exclusively OS. Sendall wall also includes any descheduling during call, so cannot attribute all in-call time to networking. Sleep-overshoot only when actual wait was requested. No pacing compensation; max sendall and aggregate duration fully retained. The prior 120/190 trial did not have direct attribution.

|Arm/flow (0,1 UP;2,3 DOWN)|TX/RX Mbps|steady good seconds/110|missed sendall/other|sleep overshoot P99/max ms|sendall P99/max/sum ms|RX max gap ms/zero|
|---|---|---|---|---|---|---|
|A/1core/0|47.732/47.481|103|1361/0|0.616/3.291|0.055/594.75/6552.621|815.451/0|
|A/1core/1|47.118/46.868|99|1729/0|0.616/3.295|0.056/589.122/8072.739|820.431/0|
|A/1core/2|68.267/68.132|87|4400/0|0.635/3.248|16.733/893.884/24637.084|952.559/0|
|A/1core/3|76.669/76.533|104|1249/0|0.611/3.207|0.113/375.243/7601.181|820.238/0|
|A/2core/0|47.090/46.985|99|1745/1|0.613/4.478|0.055/642.554/8132.501|829.912/0|
|A/2core/1|47.025/46.934|98|1783/1|0.62/4.42|0.056/594.743/8776.201|814.968/0|
|A/2core/2|75.317/74.893|101|1755/1|0.627/4.294|0.119/1294.857/9518.917|1234.322/0|
|A/2core/3|74.317/73.933|98|2130/1|0.624/4.585|0.119/972.243/11081.214|832.714/0|
|B/2core/0|47.328/47.005|100|1603/0|0.327/2.244|0.022/648.258/6926.232|813.202/0|
|B/2core/1|47.093/46.772|101|1744/0|0.326/2.201|0.022/815.382/7515.694|829.867/0|
|B/2core/2|74.328/73.827|96|2127/0|0.337/2.237|0.198/685.178/10641.997|1004.373/0|
|B/2core/3|73.907/73.408|98|2285/0|0.333/2.276|0.064/1218.706/10488.403|947.081/0|
|B/1core/0|47.470/47.387|98|1518/0|0.323/2.418|0.023/589.677/6623.968|808.887/0|
|B/1core/1|47.258/47.175|101|1645/0|0.32/1.634|0.022/798.336/7051.908|823.979/0|
|B/1core/2|74.965/74.351|100|1888/0|0.327/2.563|0.063/1191.064/8700.255|1091.150/0|
|B/1core/3|75.464/75.330|102|1701/0|0.327/2.474|0.063/897.887/7934.659|825.988/0|

Almost all missed schedule instants are inside a prior sendall call (all except four single-tick events, one per A 2-core flow). This directly rules out plain 4ms wake jitter as explanation. Sleep overshoot P99 under0.64ms, max4.585ms; true sendall max375–1295ms. No catch-up token strategy can restore such long stalls without fundamentally changing workload. Flow sendall time, including any OS descheduling, is observable sender-side wall cost, not proven TCP-stack-only CPU. App-side CPU has headroom. Both rate trials done; do not manufacture exact equal offered rates.

## Active native worker CPU

- A/1core: server:wbd-original-m4:2953 15.790% [1]; server:wbd-original-m4:2954 44.966% [1]; client:wbd-v4-shared-t:2938 3.538% [0]; client:wbd-original-m4:2964 19.933% [0]; client:wbd-original-m4:2965 39.084% [0]. App TCP worker mean/max tcp-client 5.244/9.000%; tcp-origin 7.588/10.000%.
- A/2core: server:wbd-original-m4:3682 15.950% [1]; server:wbd-original-m4:3683 44.908% [1]; client:wbd-v4-shared-t:3668 2.655% [0,2]; client:wbd-original-m4:3692 16.840% [0,2]; client:wbd-original-m4:3693 41.395% [0,2]. App TCP worker mean/max tcp-client 5.286/8.000%; tcp-origin 7.588/9.001%.
- B/2core: server:wbd-original-m4:2251 9.109% [1]; server:wbd-original-m4:2252 26.244% [1]; client:wbd-v4-shared-t:2237 1.580% [0,2]; client:wbd-original-m4:2262 12.176% [0,2]; client:wbd-original-m4:2263 23.160% [0,2]. App TCP worker mean/max tcp-client 2.941/5.000%; tcp-origin 3.899/5.000%.
- B/1core: server:wbd-original-m4:2932 9.109% [1]; server:wbd-original-m4:2933 26.798% [1]; client:wbd-v4-shared-t:2917 1.630% [0]; client:wbd-original-m4:2941 12.387% [0]; client:wbd-original-m4:2942 21.462% [0]. App TCP worker mean/max tcp-client 2.933/5.000%; tcp-origin 4.118/6.000%.

No newer tests launched. Original logs retain FEC source/candidate, raw RSS, qdisc and thread counters for independent replay.
