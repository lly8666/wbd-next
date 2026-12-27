# H3303 C4 final unchanged-quality 180s steady qualification

UTC 2026-12-27. [Action52107373649](https://github.com/lly8666/wbd-next/actions/runs/52107373649) two authorized paired jobs, both SUCCESS; fixture4221f684eec3d7dc2ac815a05b8ad794538f86cc, immutable C4 product25e0f565144b437e8302c27ae314c872442d8899. Same prior Win exact native52105530428 and Linux52105530411; no product change/new native build. Both two same-direction unlimited application UP TCP streams, no reverse bulk, GE20 RTT400ms constant no physical rate cap, true 180 formal per-second bins, default W2Q, physical same generic TX ring2048, delayed copies=0, A0 adaptive=0 quality=0, A1 adaptive=1 quality=1. Original actual Go/Rust/native WinXDP+WSL routed Linux, 4/4 real original business arms, 8/8 exact TCP SHA/EOF and both owned Stop, 4/4 short startup smoke and comparable UDP offers (not loaded-short p99). Actual sender source_target=0 for both flows each. Same application/CPU observation method, separate resource window ~190s; source split not present. Endpoint TCP65s drain preserved; no new hot logging. Product 1Hz Windows process/thread CPU memory telemetry exactly 205 samples per arm; 34/34 and35/34 guest/host resource samples retained.

|Pair|ZIP and order|SHA digest|
|---|---|---|
|IPv6 Normal Fixed6|[17975399498](https://github.com/lly8666/wbd-next/actions/runs/52107373649/artifacts/17975399498) / 0,1|sha256:80431411c506088a407e87acdcf980f4f6fa9768869172c8742ad07bb96bbd7f|
|IPv4 Normal Fixed6|[17974994448](https://github.com/lly8666/wbd-next/actions/runs/52107373649/artifacts/17974994448) / 1,0|sha256:a346d6ac37594e888134285873dc3fb4241ad9d82d027685e202e52eb70c19b0|

## Whole formal-duration delivery, logical retry and absolute/normalized CPU

A0→A1. Terminal client bulk Middle dst45923/45924 solely, first=bytes_sent−bytes_retrans; generated positive DATA owner totals equal actual copied, no noncopy for both Normal pairs. CPU measured ~190s, not formal 180s, no cross-run CPU pin claims.

|Pair|TCP Mbps/change|First/second/third 60s formal Mbps|Per-flow formal Mbps|First bytes|Retry bytes|Logical retry %|RTO/DSACK|Max silence sec|
|---|---|---|---|---|---|---|---|---|
|IPv6 Normal Fixed6|275.11→246.34 (-10.46%)|244.22/268.92/312.18→258.19/249.69/231.14|114.09/161.02→107.45/138.89|6258163712→5590482944|804722695→60152120|12.8588→1.0760|5/1359→2/1249|1.283→0.895|
|IPv4 Normal Fixed6|190.84→156.71 (-17.88%)|180.28/194.45/197.80→141.92/168.90/159.33|63.91/126.94→69.65/87.06|4384489472→3556900864|1125866611→97421485|25.6784→2.7389|5/1419→3/1160|2.543→2.238|

|Pair|Resource duration s|Win absolute CPU s/change|Win CPU/GiB/change|Linux absolute CPU s/change|Linux CPU/GiB/change|Win whole host busy %|Linux guest busy %|Win/Lnx whole ≥95% sample counts|
|---|---|---|---|---|---|---|---|---|
|IPv6 Normal Fixed6|190.016→190.391|139.141→123.063 (-11.56%)|24.05→23.74 (-1.29%)|229.26→217.61 (-5.08%)|39.63→41.99 (5.93%)|87.92→89.21|59.68→56.03|9/0→13/0|
|IPv4 Normal Fixed6|190.406→190.406|137.797→116.172 (-15.69%)|34.30→35.15 (2.49%)|185.99→180.72 (-2.83%)|46.29→54.68 (18.12%)|83.38→85.69|53.80→50.28|1/0→8/0|

|Pair|Small UDP miss/accepted|Bulk UDP miss/accepted|voice100 loss/echo missing/accepted|voice100 p99 ms|direct WSL p99 ms|
|---|---|---|---|---|---|
|IPv6 Normal Fixed6|910/17868→228/17841|1265/17864→128/17832|865/892/17889→220/249/17858|589.58→510.58|24.99→21.79|
|IPv4 Normal Fixed6|1902/17909→404/17936|2496/17913→304/17927|1839/1908/17918→395/434/17942|802.20→558.11|68.47→23.26|

## Quality exposure, actual steady window signal and limits

Rolling weighted active 3-window generated retry, good≤0.8%, qualified active both generation/actual first rate≥1MiB/s; counts only actual qualified observations. Current final quality_retry_bp=0 for idle terminal, explicitly not interpreted as excellent traffic. last-active saved bp genuine final active weighted aggregate. Each quality sample approx 1s; max streak count not exact timestamp interval. Raw START/STOP/RECEIPTS only, no per-epoch ratio or transition time; cannot identify what precise period good streak occupied. A0 quality counters all0; A1 quality selector actual true. All 4 physical TX ring 2048.

|Pair A1|Active/high/good|Good share|Max consecutive good windows|Last active bp / %|Trigger/reduce/improve/unresponsive/recover/release/unused release|Initial / mature reference / min cap B/s|Gate accepted bytes / grants / gated|end cap|
|---|---|---|---|---|---|---|---|---|
|IPv6 Normal Fixed6|178/31/116|65.17%|40|14 / 0.14%|1/4/5/0/14/1/1|42231078/37751439/27684783|5440999735/988373/26103|0|
|IPv4 Normal Fixed6|178/45/117|65.73%|51|18 / 0.18%|4/4/7/1/13/4/3|26771011/23171716/17058507|2872538987/1134329/91154|0|

IPv6 only release unused; IPv4 four releases, three unused and one other, with one counted unresponsive trial. Exact unused source branch requires actual first rate and accepted relay use both under half cap for two sample epochs, then release(false); no time of release available, impossible to separate formal/drain. No fabricated per-60s retry data (only true receive throughput bins), no whole-run quality claimed merely from end active rate. Both candidate longest streaks forty/fifty-one qualifying windows and final 0.14/0.18% indicate sustained intervals and terminal active ratio can approach target, but 61–62 out of 178 active windows were not good; total historical numerator still substantial.

## Physical/native stage checks

Strict exact 41031→443 tuple, before impairment eth0 and after GE wan0, lifetime starts before authenticated connection; formal gate separately. Input and output counters same formal period and preserve explicit tc qdisc netem drop. Do not subtract formal qdisc from lifetime total without boundary alignment. WinXDP publication vs lifetime eth0 includes all generation data, no assertion pre-router cause; post-GE formal independent veth/softnet corroborate (not sum). Native source positive symbol copied vs FEC systematic+recovered candidate lifetime separate. All driver publications completed, no invalid, no credit waits. All systematic+recovered candidate=sum Middle offered+direct TUN; Middle full=H3271 early; work-credit pending0 all.

|Pair|WinXDP lifetime pub / eth0 lifetime / pre-gap|Formal eth0 / netem input|Formal netem output/drops / real GE%|Formal wan0 / post-GE gap %|WSL veth / softnet drops|AF_PACKET drops|
|---|---|---|---|---|---|---|
|IPv6 Normal Fixed6|12404590/12306268/98322→10103039/10103039/0|12305840/12305843→10102577/10102580|9841608/2464235/20.025%→8082476/2020104/19.996%|9050487/8.039%→8022515/0.742%|791128/0+0+0+791128→59959/0+0+0+59959|21360→2620|
|IPv4 Normal Fixed6|9592661/8479137/1113524→6584378/6548710/35668|8478674/8478674→6548295/6548298|6778159/1700515/20.056%→5235687/1312611/20.045%|6069991/10.448%→5141814/1.793%|708177/0+708177+0+0→93873/0+93873+0+0|2524→0|

|Pair|Actual FEC source copied / candidate / gap %|Actual repair planned/copied|Middle offered/full + direct TUN|WorkCredit peak/capacity|Win TX owner CPU s|Win RX owner CPU s / work turns|
|---|---|---|---|---|---|---|
|IPv6 Normal Fixed6|5487935/5022096/8.488%→4461301/4426935/0.770%|6869780/6868456→5589585/5588704|4961353/154006+60743→4363521/12144+63414|1022/1056→998/1056|121.813→104.719|14.938/391800→16.375/495158|
|IPv4 Normal Fixed6|4234670/3434590/18.894%→2891812/2826760/2.250%|5304745/5303418→3627298/3626921|3377403/57189+57187→2763607/9466+63153|1041/1056→1006/1056|122.609→97.563|13.188/403718→16.750/611489|

FEC planned vs real repair copy loss only about 0.01–0.03%; both C4 candidate major WSL path loss and receiver early admission reduced, not evidence SDK repair itself broken. Both true Win process CPU seconds decline; whole-runner host busy percentages slightly increase (other host/Wsl/app work), distinguish. Linux absolute CPU lowers in both, unit cost rises (delivered denominator smaller). IPv6 WSL direct pressure ping P99 around25→22ms relatively stable, while post-GE drop8.04→0.74%; IPv4 direct68→23ms improves along with pre-router and post-GE drop, cross-host test environmental factor remains. Source/actual generated counters agree exactly; Game noncopy semantics not involved in this final Normal scope.

## Actual known H3302 down-only baseline and final assessment

Two independent earlier business groups source6e1903b5, default W2Q, IPv6 GE20 RTT400ms two unlimited same-direction DOWN flows, source ports45923/45924 server Middle terminal, both actual SHA/EOF/Stop. No copy baseline: Normal worker-down art17968980163 A1 134.09M and2,905,690/1,036,189,696=0.2804207%; Game4Fixed worker-down art17968184147 A1 29.24M and106,738/233,111,552=0.0457884%. More comparable high-throughput H3302 pair-down run52090637067:

|Mode/artifact|H3299|Formal Mbps|First DATA bytes|Logical retry bytes|Retry %|RTO/DSACK|
|---|---|---|---|---|---|---|
|fixed/17968891200|false|242.72|1862729728|3264015|0.175228|2/405|
|fixed/17968891200|true|248.49|1899560960|2491336|0.131153|2/276|
|game4-fec/17968307727|false|29.72|235732992|150462|0.063827|2/63|
|game4-fec/17968307727|true|29.95|240189440|180040|0.074958|2/77|

Thus no-copy Normal down observed 0.175–0.280%, including ~243M comparable to C4 IPv6 final246M. No-copy Game4 down0.046–0.064%. C4 180s UP final active0.14/0.18% genuinely reaches the downlink order-of-magnitude, with 40–51 epoch good streaks, and whole-window logical retry greatly reduced. But aggregate1.076/2.739% is ~3.8–15.6× historical Normal down (depends baseline), not a complete sustained fix. 65–66% of valid active observations good, ~one-third not demonstrated. Both true absolute Win process CPU reduced11.6–15.7%, unit Win CPU essentially flat (−1.3%,+2.5%); speed cost10.5–17.9%; IPv4 Linux unit cost+18.1%. Actual quality (voice loss, RTT tail, prolonged receive interruption, RTO) improved and real below-interface loss greatly reduced. If user prioritizes quality over peak speed and absolute software CPU, evidence favors scoped Normal strong-FEC C4 policy as selectable/default only per user decision; do not call existing all-mode architecture fixed, Game4 60s failed throughput gate, Game Off rejected, normal weak/off no quality extension. Default ring remains2048. The authorized final two tests are complete. No further experiments or source changes requested.
