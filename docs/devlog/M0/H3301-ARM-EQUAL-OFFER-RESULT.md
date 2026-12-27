# H3301 ARM64 paired CPU allocation, fixed-offer diagnostic (not qualified equal load)

Original product 6f8ce85594d3a2f21722153f7b51f62e95e94ef5; exact release build 52079567206. Actual run [52080586442](https://github.com/lly8666/wbd-next/actions/runs/52080586442), two same-runner reverse-order pairs. Artifacts A=17964551662 SHA256 2efa0eb0d3c6acb7219aaff8e75675ce2b95632f1225b0e3d73eaa9adf98151f; B=17964114860 SHA256 4e12fcac7cbf4e0f3844e3ee1c56d950e150fee07bdb71d8c8e15dfbc16233a0. Fixed6 GE20/400ms, 120s, two uploads each target 60Mbps, two downloads each target95Mbps, four physical cores confirmed singleton groups. Client mask [0] vs [0,2], server [1], apps [3], no app SMT overlap. H3271 default, H3299 explicitly zero, same 1056 credited capacity.

**Neither pair formed the strict requested equal workload.** No flow in any arm met ±2% of nominal; A flow1 and flow2, B flow3 also miss the between-arm ±2% comparison. Four-ms absolute paced sendall skipped elapsed ticks, recorded actual formal accepted bytes, no catch-up debt. CPU app generator not saturated; sendall calls can block up to 1.65s. Do not claim equal-load efficiency or exactly 120/190Mbps. All 16/16 long-flow exact hash/EOF and 32/32 short completed. All four arm receipts qualified business and mechanism despite fixed-offer false. Report retains near-target actual throughput as diagnostic evidence.

|Pair/arm|actual TX up/down Mbps|formal RX up/down Mbps|logical retrans up/down %|RTO up/down|client credit refuse Middle/Local/Elastic|peak|client/server CPU cores|client/server CPU seconds per GiB|
|---|---:|---:|---:|---:|---:|---:|---:|---:|
|B 1 core|112.506/172.960|111.823/172.251|0.036/0.587|0/0|12303/73/0|1025|0.784/0.770|23.418/22.999|
|B 2 cores|112.724/177.694|111.735/176.548|0.045/0.027|0/0|0/0/0|892|0.767/0.767|22.595/22.583|
|A 1 core|107.486/178.727|106.866/178.373|0.056/0.628|0/5|12980/174/0|1027|0.766/0.739|22.790/22.005|
|A 2 cores|112.020/176.507|111.818/175.647|0.042/0.027|0/3|0/0/0|379|0.701/0.679|20.694/20.039|
Logical retrans denominator first data = bytes_sent - bytes_retrans. Core busy means and number of 1s samples >=95% (out of119) below; CPU/GiB is sum process CPU seconds per formal delivered GiB; neither owner alone nor exact equal load.

|Pair/arm|CPU0–3 mean%/>=95 sample count|short P99/max ms; ≤2s|Ping received/sent; P99/max ms|UDP pressure loss counts small UP/DOWN, large UP/DOWN (each6000)|FEC server source→ client systematic+recovered|
|---|---|---|---|---|---|
|B 1 core|80.17/2, 79.21/0, 1.48/0, 12.07/0|831.328/836.499; 8/8|290/291; 841/901|10/4/5/8|2446727→1956492/489328|
|B 2 cores|38.71/0, 77.75/0, 38.42/0, 26.16/0|819.151/2247.122; 7/8|290/294; 434/835|9/5/2/4|2450209→1961592/487959|
|A 1 core|79.17/0, 76.66/0, 1.94/0, 14.35/0|821.441/850.54; 8/8|290/292; 426/441|12/6/4/3|2485612→1988719/496176|
|A 2 cores|37.36/0, 67.85/0, 37.63/0, 29.2/0|818.201/819.324; 8/8|290/291; 432/901|8/4/8/6|2455511→1964391/490416|

**Interpretation:** two independent physical cores remove H3271 early refusal in both reverse-order observations (12980→0 and 12303→0), Local refusal174→0 and73→0; hard Middle refusal zero in all arms. Down retry falls 0.628→0.027% and 0.587→0.027%, with similar but not matched real delivery. One-core mean busy ~79–80% and ≥95% only 0/2s; the issue can be burst scheduling/service latency despite mean headroom. FEC source-candidate gaps only 658–907/~2.45M, and TUN failure zero; variant doesn't change FEC. UP internal retry stays low. Two-core total client process CPU/GiB decreased 9.2% and 3.5% on these unequal loads, cannot generalize as controlled efficiency claim. A short tail remains ~0.82s; B two-core has one 2247ms tail even though P99 non-interpolated improves. UDP differences a few packets, not conclusive. No ≥1s zero delivery for any long flow. No selected product change from this test.

## Per-flow actual offers and receipt, all exact

|Pair/arm|flow (0–1 up; 2–3 down)|actual TX Mbps|formal RX Mbps|max RX gap ms|zero RX seconds|steady seconds ±7% (of110)|missed 4ms ticks|max sendall ms|
|---|---|---:|---:|---:|---:|---:|---:|---:|
|B 1 core|0|56.356|56.014|860.980|0|98|1822|1127.434|
|B 1 core|1|56.150|55.809|872.252|0|101|1925|799.223|
|B 1 core|2|88.014|87.463|895.966|0|99|2206|1575.471|
|B 1 core|3|84.946|84.787|884.241|0|90|3175|1653.344|
|B 2 cores|0|56.172|55.677|813.385|0|101|1914|1338.798|
|B 2 cores|1|56.552|56.058|829.555|0|102|1724|650.448|
|B 2 cores|2|87.549|86.969|843.393|0|97|2353|966.645|
|B 2 cores|3|90.145|89.579|854.922|0|101|1533|1094.485|
|A 1 core|0|55.964|55.788|830.946|0|99|2018|896.736|
|A 1 core|1|51.522|51.077|830.778|0|83|4239|613.951|
|A 1 core|2|90.212|90.051|863.392|0|101|1512|1163.559|
|A 1 core|3|88.515|88.322|1019.945|0|100|2048|1413.014|
|A 2 cores|0|55.802|55.702|816.024|0|99|2099|922.246|
|A 2 cores|1|56.218|56.116|830.900|0|102|1891|1391.371|
|A 2 cores|2|88.236|87.995|1230.162|0|100|2136|1162.488|
|A 2 cores|3|88.271|87.651|848.319|0|100|2125|1212.835|

## Actual worker CPU and Local wire witnesses

Worker /proc sampling uses truncated comm name, TID differentiates two original-m4 worker threads; no assumption that a comm name identifies exact internal role. All listed workers >1% mean; other sampled threads collectively small, complete samples in artifacts. Native Local wire ACK count is logical packet egress; *not* actual TUN write syscall count (D explicit observation will supply that).

- **B 1 core:** server:wbd-original-m4:3158 19.815%/cores 1 /95% 0; server:wbd-original-m4:3159 56.126%/cores 1 /95% 0; client:wbd-v4-shared-t:3143 4.395%/cores 0 /95% 0; client:wbd-original-m4:3169 24.294%/cores 0 /95% 0; client:wbd-original-m4:3170 49.109%/cores 0 /95% 0. TCP app client/origin mean/max%: 6.353/10.000; 8.630/11.000. Local logical ACK-only/data: 674404/1967060.
- **B 2 cores:** server:wbd-original-m4:2447 20.403%/cores 1 /95% 0; server:wbd-original-m4:2448 55.277%/cores 1 /95% 0; client:wbd-v4-shared-t:2432 3.269%/cores 0,2 /95% 0; client:wbd-original-m4:2458 20.403%/cores 0,2 /95% 0; client:wbd-original-m4:2459 52.277%/cores 0,2 /95% 0. TCP app client/origin mean/max%: 6.681/10.000; 8.630/11.000. Local logical ACK-only/data: 676977/2025377.
- **A 1 core:** server:wbd-original-m4:3740 18.639%/cores 1 /95% 0; server:wbd-original-m4:3741 54.319%/cores 1 /95% 0; client:wbd-v4-shared-t:3725 4.319%/cores 0 /95% 0; client:wbd-original-m4:3751 23.992%/cores 0 /95% 0; client:wbd-original-m4:3752 47.697%/cores 0 /95% 0. TCP app client/origin mean/max%: 6.235/10.001; 8.622/11.001. Local logical ACK-only/data: 670682/2034303.
- **A 2 cores:** server:wbd-original-m4:4434 17.983%/cores 1 /95% 0; server:wbd-original-m4:4435 49.151%/cores 1 /95% 0; client:wbd-v4-shared-t:4420 3.042%/cores 0,2 /95% 0; client:wbd-original-m4:4445 18.924%/cores 0,2 /95% 0; client:wbd-original-m4:4446 47.563%/cores 0,2 /95% 0. TCP app client/origin mean/max%: 6.605/10.003; 8.059/10.004. Local logical ACK-only/data: 672625/2014081.

No additional test started. D fixed rows remain disabled until an independently qualified controlled workload; unlimited D pairs separately investigate actual event and syscall reduction.

## Pacing shortfall diagnosis

Every actual app process average ~6.2–8.7% of one core, max 10–11%, no >=95% sample; app core itself mean 12–29%, none saturated. But per-flow sendall max 0.614–1.653s; each misses 1512–4239 ticks (6.0–17.0s equivalent of 120s, allowing different startup and interruptions), and steady good seconds only 83–102/110. Repeated multi-second deficits in raw TX bins align with socket/application backpressure, not merely a few milliseconds of tick jitter. The fixture cannot uniquely partition all missed ticks between OS scheduling and blocking because it did not separately timestamp each wake lateness and each sendall interval. Nonetheless the max blocking durations prove long real sender-side stalls exist; an extra one-tick token cannot compensate seconds of loss, and unbounded catch-up would hide the delivered workload. No retry of the same targets recommended merely to pass the gate. A single lower offered load trial 110/175 is potentially useful only if it first separates wake-lateness from blocked sendall, and reports strict formed independently, no catch-up beyond one tick. It may still fail due to TCP startup/RTT. Better use existing near-target causal demonstration, with D unlimited only, unless precise equal-load efficiency is needed. No new Actions started.
