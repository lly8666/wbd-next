# H3303 Windows Normal Fixed6 exact adaptive uplink paired qualification

UTC 2026-12-27. [Action52100111848](https://github.com/lly8666/wbd-next/actions/runs/52100111848), 4/4 jobs SUCCESS; fixture 3fa6709c3b1c6bbbd45a17184b35baeeda18da6e. Product 45a70cca7475dbcf1397faeff133d9adfcf42a66 tree08f53d209d574a6007e7d2790cd7f3e7bd55645e exact same Win and Linux, no-probe production native Windows run52098009111 attempt2 artifact17972141336, Linux52098009138 x64 and ARM build passes. Prior red run52099510397 retained separately, four real first arms independently qualified (7 bulk exact), pair interrupted by fixture raw regex KeyError only; corrected 1630cb79c841e864c4453ef5f46d0bc0a791225e parsed all 4 old native stop receipts for both Normal/Game. No changed product; this sole matched repeat authorized. Real held same Windows VM/WSL peer in each pair, 60s all bulk UP only, flow count and outer family per row, no application cap, no external rate cap, GE20/400ms no injected jitter, exact profile6 both roles, H3299=0, default W2Q in both arms, H3303_DIAG=1 and gate0 monitor-only vs1 active. All 8 actual arms, 14/14 bulk exact hash+EOF, all original short smoke/UDP/voice/direct, owned Stop, route cleanup. Not independent physical dual-core claim. All 4 comparable UDP offer gates true. Diagnostic cost shared by A/B, not proof of cost relative to entirely unset selector. No field failure or opposite direction bulk, no loaded short-transaction benchmark.

## Artifact provenance

|pair/order|artifact|SHA256|
|---|---|---|
|v6a 0,1|[17972851459](https://github.com/lly8666/wbd-next/actions/runs/52100111848/artifacts/17972851459)|sha256:e8a27863d54a6fbfa2404290c24efec4d76bb808991aa3c48b29e21edb5627d8|
|v6b 1,0|[17972845630](https://github.com/lly8666/wbd-next/actions/runs/52100111848/artifacts/17972845630)|sha256:6c0bd4ab22c7d3f583669b98e3c08db6815f2f4428219439f76e49dedc620430|
|v4 0,1|[17972841346](https://github.com/lly8666/wbd-next/actions/runs/52100111848/artifacts/17972841346)|sha256:c62e2de0d2c4a3c0134989dc8ef33657f654c9096dbf8d5a22e494d864ae6dda|
|single 1,0|[17971948582](https://github.com/lly8666/wbd-next/actions/runs/52100111848/artifacts/17971948582)|sha256:8befba9dd8c64c09c9177fddbdbd1bab1106ca4b0fa438654a771fd1a6600560|

## Application quality, actual logical retry, and cost

All entries A0→A1; sender terminal client-middle bulk tuple dst45923/45924, first=bytes_sent−bytes_retrans. Do not count FEC/outer duplicate as TCP retransmission.

|pair|TCP formal Mbps|per flow Mbps|first B|logical retry B|retry %|RTO/DSACK|max gap s|Win CPU/GiB|Linux CPU/GiB|
|---|---|---|---|---|---|---|---|---|---|
|v6a|243.19→243.61 (0.17%)|168.80/74.40→96.26/147.35|1913061376→1866006528|294664130→79878412|15.403→4.281|3/500→2/403|1.042→0.970|26.01→25.18|42.13→41.27|
|v6b|209.45→253.11 (20.84%)|201.08/8.37→91.13/161.98|1595932672→1971126272|91121954→93942954|5.710→4.766|2/484→2/481|1.198→1.207|20.10→21.67|31.23→35.75|
|v4|301.50→296.06 (-1.80%)|188.90/112.59→157.39/138.66|2325872640→2343763968|260587179→189097509|11.204→8.068|3/581→3/431|1.178→1.128|19.73→20.70|32.05→33.85|
|single|185.68→126.53 (-31.86%)|185.68→126.53|1429602304→981925888|164654027→50572335|11.517→5.150|1/302→1/180|1.936→1.095|30.48→34.77|43.15→47.60|

|pair|small UDP missing/accepted|bulk UDP missing/accepted|voice50 missing, echo missed|voice100 missing, echo missed|voice100 RTT p99 ms|direct p99 ms|Win process cores|Linux process cores|
|---|---|---|---|---|---|---|---|---|
|v6a|323/5994→95/6000|435/5990→92/6000|170/176→48/57|310/322→78/93|618.7→534.6|23.1→19.2|0.630→0.611|1.020→1.002|
|v6b|173/5998→143/5996|202/5997→166/5997|98/112→60/71|164/195→151/169|551.8→505.8|16.8→14.3|0.420→0.547|0.653→0.902|
|v4|294/5998→230/5996|373/5998→261/5998|143/152→113/125|302/320→235/253|566.9→569.1|27.4→20.5|0.593→0.611|0.963→0.999|
|single|277/5995→130/5956|385/5996→117/5953|144/165→70/86|299/330→143/192|660.5→620.1|23.7→17.0|0.564→0.440|0.799→0.602|

All UDP origin socket drops0, all exact offered sequence accounting. v6a strongest result: steady throughput flat while retry 15.403→4.281% and voice/UDP quality improved substantially, CPU/GiB slightly reduced. v6b bulk +20.85%, both flows useful (baseline second only8.37M→candidate161.98M with reversed first dominant), modest quality gain at +7.8% Win/+14.5% Linux CPU/GiB. v4 throughput−1.80%, retry11.20→8.07%, UDP/voice loss improved with stable-ish p99, CPU/GiB +5.0%/+5.6%. Single maximum throughput **−31.86%**, no accept default, despite lower retry and shorter long gaps. Unit cost +14.1%/+10.3% Win/Linux. User accepts small throughput reduction, not this magnitude.

## Full actual controller receipt A1 (copied DATA, not generated)

|pair|last initial B/s|max first B/s|min cap B/s|high windows|accepted payload B|grants/gated|triggers/reductions|improved/unresponsive|recoveries/releases|unused release/rebase|end cap|
|---|---:|---:|---:|---:|---:|---|---|---|---|---|---|
|v6a|43785838|50903148|27252628|18|1405893614|286181/7617|3/3|4/1|8/3|1/1|0|
|v6b|45077273|45077273|32568329|19|1745682729|495871/13977|2/2|3/0|7/2|1/1|0|
|v4|56377353|61989997|38649606|26|1380051461|279113/5739|3/1|3/1|7/3|0/2|0|
|single|6352760|45820583|4764570|9|329593032|145204/27102|3/0|2/0|8/3|1/1|0|

All gate0 caps/triggers/grants zero; both roles H3299 no extra; all8 copied retry bytes equal sender terminal logical retry, copied first exceeds bulk first exactly65,638B preflight, generated==actual for this observed DATA, noncopy0, grade strength20. No Windows source pressure_events, high FEC selection reacts to actual logical retrans. End cap0 all candidate cases. Important printed initial_rate is **last_initial_rate**, not necessarily first trigger; current controller uses max(current/prior epoch). Single last trigger reference6.353MB/s while observed maximum45.821MB/s, min cap4.765MB/s. Candidate already reached 432.79Mbps receiver in second10 and repeatedly >300M at t25,30,36; t38–54 lower sustained variable delivery, so later idle/low-epoch re-entry is plausible; no per-trigger timestamp in current logs, don't assert exact second. Windows native 1Hz telemetry contains outer aggregate records, not adaptive cap chronology. Prefer recent proven uncapped mature rate history resistant to one/two-window valley, age/epoch reset to permit genuine route change, rather than single-flow special-case or static throughput floor. Relevant single A1 1Hz receiver Mbps [0.35,3.2,11.32,32.94,59.95,32.19,194.06,0.04,160.95,0.02,432.79,213.6,110.79,54.33,226.09,29.63,269.71,56.3,202.15,88.66,216.66,236.12,0.06,124.26,46.65,328.39,116.8,230.22,214.8,120.08,317.6,141.58,249.28,59.04,0.7,261.14,314.13,96.53,56.16,64.19,68.2,76.46,76.11,107.68,47.02,150.54,88.15,17.11,54.99,121.68,74.78,158.63,98.43,59.92,271.77,30.82,215.36,174.74,325.02,0.77].

## Stage conservation and WSL extra loss

Compare lifetime WinXDP→eth0 and separately within same impairment scope netem→wan0 (includes fixture warm/recovery not only formal TCP). Flower exact tuple on both boundaries, no extra shaping, both source/repair real, kernel netem GE actual ~20%. All eight old Windows publish=completed; raw `outer-ingress-lifetime.json` FINAL, exact tuple, no ingress matcher drops; actual independent WSL veth and softnet counters match post-GE gaps within≤3.

|pair|Win→eth0 gap A0/A1 count (%)|netem emitted→wan0 gap A0/A1 count (%)|source→candidate gap A0/A1 count (%)|Middle offered→early refused A0/A1 count (%)|AF_PACKET drops A0→A1|
|---|---|---|---|---|---|
|v6a|43516 (1.12%)→3562 (0.10%)|270634 (8.80%)→48383 (1.73%)|161916 (9.42%)→28025 (1.82%)|65159/1535757 (4.24%)→34032/1491868 (2.28%)|5349→1828|
|v6b|16377 (0.55%)→13936 (0.37%)|100769 (4.23%)→89785 (3.03%)|58502 (4.44%)→53257 (3.24%)|11410/1237158 (0.92%)→20304/1567438 (1.30%)|0→0|
|v4|45782 (1.02%)→31170 (0.70%)|261794 (7.40%)→163868 (4.66%)|160708 (8.12%)→103244 (5.27%)|36777/1795922 (2.05%)→40892/1832701 (2.23%)|9442→6932|
|single|82753 (2.92%)→21644 (1.14%)|151156 (6.87%)→38414 (2.57%)|111197 (8.92%)→29183 (3.52%)|15984/1114150 (1.43%)→9968/777615 (1.28%)|741→0|

Independent veth TX drop=wan0 RX drop and softnet: v6a270637→48384 CPU3; v6b100771→89785 CPU3 (softnet89786); v4261794→163869 CPU1 (softnet163872); single151156→38413 CPU3. Counts correspond to qdisc→wan0 difference within3, no counter duplication. veth mirrored and global softnet are one loss, not additive. Therefore extra guest softnet pressure reduced in every pair, strongest v6a at unchanged business throughput. IPv4 and IPv6 both susceptible: first independent v4 prior low WSL loss was runner/path behavior, not proof family-specific mechanism. FEC source gap shrinks all paired cases; repair copied/planned remains >=99.9779%, not downgrade or TX starvation (lowest single gate1 1,040,458/1,040,688). FEC systematic+recovered exact equals Middle offered+direct TUN in all8, no direct TUN failure. Middle offered=dequeued+full, and H3271 early equals entire full all8; WorkCredit true total peak v6a1018→1003, v6b1007→1014, v4 999→1006, single1026→1023 of1056, no hard-refusal count left; invariant0/consistent. Native TX pinned CPU0, RX other M4 thread CPU matches cold stage. All L4 actual published=completed, full0, pending0. No proof physical TX ring blocked. Server early refusals don't improve in all throughput matched/increased rows (v4/v6b absolute rises), while the observed end-to-end benefit mainly comes from lower extra upstream path loss. Need separately examine admission/consumer scheduling if optimizing real native Linux beyond this Windows feedback.

Qualified selection: evidence supports testing same existing opt-in across other modes because 2flow cases retained/improved throughput and quality, but overall default **not yet selected**, especially single-flow failure. A true-unset healthy control may be useful before default to quantify common monitor cost; no extra experiment initiated here. User's later desire all modes remains subject to genuine performance proof.
