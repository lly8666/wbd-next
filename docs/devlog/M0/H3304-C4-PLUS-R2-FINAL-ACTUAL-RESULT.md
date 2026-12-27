# H3304 final C4-only vs C4+R2 Windows Normal actual

UTC 2026-12-27, [Action52117652688](https://github.com/lly8666/wbd-next/actions/runs/52117652688) **2/2 SUCCESS**, fixturece8b545b081a7d9225d9f2fb247da0e47299bf95. Last authorized two matched pairs only; no new product compilation. Exact Windows b3db5d33b3b17fe809064f7a39750a9c12d14a14 / native52110992995 and Linux selected9d442cbf5d58ac3107e46535bc1bf8507d8dec75 / native52108111383, platform product diff only Windows v4_windows_native_runtime.rs. This Windows R2 source already contains C4 quality-first and the cold selector; both A0 and A1 explicit WBD_H3303_WIN_UPLINK_ADAPTIVE=1, WBD_H3303_WIN_UPLINK_QUALITY=1, H3299=0, H3304_PEER_SERVICE=0 (N1 not included in this source). Only WBD_H3304_WIN_NATIVE_TURN32=0→1 differs. Actual physical TX generic ring2048 both (not R1 ring32). Normal Fixed6 two unlimited same-direction UP TCP flows, outer IPv6 or IPv4, GE20 RTT400ms constant, 60s formal workload. 4/4 actual original W2Q sessions, 8/8 true business TCP hash/EOF, two short setup smoke and comparable UDP per pair, both owner Stop PASS, no application/outer rate cap except same C4 policy both. No physical independent-dual-core or direct internet broad claim.

|Pair|ZIP / order|SHA digest|
|---|---|---|
|IPv4 Normal Fixed6|[17979118533](https://github.com/lly8666/wbd-next/actions/runs/52117652688/artifacts/17979118533) / 1,0|sha256:9095248e8038ec3081d6bcd601a7c392693838dd57abb3bb31dca03d3b250bba|
|IPv6 Normal Fixed6|[17978943978](https://github.com/lly8666/wbd-next/actions/runs/52117652688/artifacts/17978943978) / 0,1|sha256:b625c2ccd582939489aeca185619d870028ab7d406c637f16fed83a86fcccfbd|

## Actual C4 state and R2 budget proof

Both quality STOP flags genuinely true, actual strength20. Whole generated first/retry positive DATA counters match positive copied receipt, data_noncopy0. Actual C4 triggers occur on all four arms (not forced by fixture). Current terminal quality_retry_bp=0 due idle, retained last_active quality bp is correct. Good weighted active window threshold≤0.8%; contiguous good count not timestamped exact duration. R2 A0 explicitzero no START/STOP, A1 max business/control/total32/5/37 actual with no violation (not physical ring). Actual coverage extensive; not an unexercised gate.

|Pair A0→A1|C4 active/high/good|max good streak|last active bp/%|C4 triggers/reductions/improved/unresponsive/recover/releases/unused|C4 min cap B/s|C4 accepted payload / grants / gated|
|---|---|---|---|---|---|---|
|IPv4 Normal Fixed6|54/40/5→58/33/18|2→13|1394/13.94%→114/1.14%|4/1/1/1/0/4/3→2/1/2/1/1/2/1|32018961→32823469|510703644/169493/4294→1089147676/404813/24010|
|IPv6 Normal Fixed6|58/20/31→56/35/9|12→2|20/0.20%→17/0.17%|1/3/3/0/3/1/1→3/1/1/1/0/3/2|21010806→23541192|1139605286/399400/16139→357598782/105792/941|

|Pair A1 R2|turns/business turns|mixed + due business copies|control copies|max business/control/total|exhausted full32|refreshes/deadline caps|violations/rc|
|---|---|---|---|---|---|---|---|
|IPv4 Normal Fixed6|583161/229133|2888160+754517|19533|32/5/37|61856|121307/4057|0/0|
|IPv6 Normal Fixed6|281922/123333|2121944+443041|21297|32/5/37|49022|94934/4326|0/0|

## Actual business, terminal logical retry and CPU

A0→A1, client Middle terminal original bulk dest45923/45924, first=bytes_sent−bytes_retrans. Resource CPU period ~70s; formal delivery60s. User quality/absolute CPU target must not be conflated with measured per-unit CPU or host busy percent.

|Pair|TCP Mbps/change|Per-flow formal Mbps|First bytes|Retry bytes|Terminal retry %|RTO/DSACK|Max silence sec|
|---|---|---|---|---|---|---|---|
|IPv4 Normal Fixed6|261.14→255.28 (-2.24%)|114.99/146.15→129.67/125.61|2024603648→1963589632|162785155→102297072|8.0403→5.2097|3/470→2/460|1.025→1.020|
|IPv6 Normal Fixed6|168.45→173.35 (2.91%)|68.65/99.80→167.27/6.08|1291714560→1341259776|76066679→96945085|5.8888→7.2279|2/463→4/488|1.472→1.157|

|Pair|Win abs CPU s/change|Win CPU/GiB/change|Linux abs CPU s/change|Linux CPU/GiB/change|Win host busy %|Linux guest busy %|
|---|---|---|---|---|---|---|
|IPv4 Normal Fixed6|37.703→39.047 (3.56%)|20.59→21.81 (5.93%)|59.23→60.49 (2.13%)|32.35→33.79 (4.46%)|70.67→71.48|45.87→46.69|
|IPv6 Normal Fixed6|44.688→38.063 (-14.83%)|37.76→31.26 (-17.21%)|64.69→62.41 (-3.52%)|54.66→51.26 (-6.22%)|78.99→75.59|50.03→49.37|

|Pair|Small UDP miss/accepted|Bulk UDP miss/accepted|voice100 miss/echo/accepted|voice100 P99 RTT ms|WSL direct P99 ms|
|---|---|---|---|---|---|
|IPv4 Normal Fixed6|247/6000→191/6000|296/6000→214/6000|224/242/6000→167/179/6000|567.76→554.23|22.01→21.13|
|IPv6 Normal Fixed6|186/5999→241/5927|197/5996→256/5923|174/194/5995→220/239/5934|662.70→639.23|24.14→26.83|

## Actual stage conservation

Lifetime Win publish→eth0, formal eth0→GE qdisc input/output and wan0 after GE separated; do not subtract lifetime data from formal. WSL veth and per-CPU softnet corroborate same interface loss, not summed. All Win publications complete, no invalid descriptor/credit waits; FEC source actual copied vs candidate sys+rec; candidate=Middle offered+direct TUN. H3271 real early equals full (hard remainder0), all WorkCredit terminal pending0.

|Pair|Win lifetime pub/eth0/pre gap|Formal eth0/netem input|Formal netem output /drop|Formal wan0/post gap %|WSL veth / softnet|AF_PACKET|
|---|---|---|---|---|---|---|
|IPv4 Normal Fixed6|3821312/3776945/44367(1.161%)→3662221/3636810/25411(0.694%)|3776500/3776498→3636379/3636379|3022067/754431→2911228/725151|2853540/168527 (5.577%)→2794921/116307 (3.995%)|168530/0+0+0+168530→116310/0+0+0+116310|271→58|
|IPv6 Normal Fixed6|2500161/2440477/59684(2.387%)→2586293/2571446/14847(0.574%)|2440032/2440035→2570961/2570967|1953127/486908→2057689/513278|1894909/58218 (2.981%)→1954190/103499 (5.030%)|58215/0+0+0+58215→103499/0+0+0+103499|0→0|

|Pair|FEC source actual/candidate/gap %|Repair planned/copied|Middle offered/full + TUN|WorkCredit peak/capacity|Win TX owner CPU sec|Win RX owner CPU sec / turns|
|---|---|---|---|---|---|---|
|IPv4 Normal Fixed6|1688519/1583152/6.240%→1616987/1546594/4.353%|2114697/2114697→2025690/2025690|1561486/18792+21666→1524707/7792+21887|1007/1056→1006/1056|32.297→32.547|4.844/241847→5.844/286589|
|IPv6 Normal Fixed6|1099356/1045594/4.890%→1138070/1077672/5.307%|1379165/1379075→1427371/1426915|1023670/6020+21924→1056145/14731+21527|1008/1056→1016/1056|37.750→32.625|5.906/207509→5.250/144146|

## Final decision and stop

IPv4 C4+R2 has modest better retry (8.040→5.210%), voice and good windows; speed−2.24%, Win absolute +3.56% and unit +5.93%, contrary to no CPU rise priority. IPv6 C4+R2 speed+2.91% and absolute Win CPU −14.82%, but retry worsens5.889→7.228%, RTO2→4, voice loss rises, active good31/58→9/56, max streak12→2. Per-flow distribution highly unbalanced in IPv6 A1; actual peer delivery/not zero overall. Raw underlay and Middle pressure differ in directions (IPv4 post-GE5.58→4.00%, Middle18792→7792; IPv6 post-GE2.98→5.03%, Middle6020→14731). Both R2 selectors truly active with capped actual business and many refreshes; no robust additive quality benefit across pairs. No evidence justifies enabling R2 atop C4 as default. Keep physical ring2048, no N1 architecture/other matrix, retain only previously selected validated C-series scope. Historical Normal down 0.175–0.280% remains substantially lower. This final experiment is complete, all requested and authorized tests stopped, no repeats, longer experiments, new source or architecture work.
