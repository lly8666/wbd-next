# H3307 Linux actual default H3302 delayed paired retransmission qualification

Exact immutable no-probe source `6937f0cdcaa8727b5673cfe0061c1b6019c81061`; native Linux [52214061083](https://github.com/lly8666/wbd-next/actions/runs/52214061083) x64/ARM64 both SUCCESS. Actual sentinel [52215042604](https://github.com/lly8666/wbd-next/actions/runs/52215042604) two jobs, remaining [52216146198](https://github.com/lly8666/wbd-next/actions/runs/52216146198) twelve jobs all SUCCESS. Original candidate source `61aaa0a366c11e05e2af7ed2451c44502dec53f9` was rejected after default owner selection succeeded but ConnConfig marker/log remained explicit-env-only: [52212385455](https://github.com/lly8666/wbd-next/actions/runs/52212385455) 4 failed +10 cancelled, 16 completed arms/64 exact TCP flows, all eight explicit0 qualified but eight default arms actual delayed extras=0 and missing logical rows; not performance evidence for this feature. Corrected owner activation updates existing and future Middle Conn settings and verified actual positive copies. No rerun of successful corrected-sentinel business. Native first candidate workflow fixture typo log-file assertion was corrected; no product business run in that failed build.

## Actual workload and scope

Same-host paired fresh sessions, balanced reversed arm/direction order, 60s formal 400ms RTT, unlimited aggregate four simultaneous bulk TCP streams all one direction; GE5 Normal Off/Game Off; GE20 Fixed6 and Auto. Four independent 50pps small/large UDP streams (3000 offered each during formal 60s), gateway ping, eight short TCP requests, direct underlay controls. Native real Linux default AF_XDP, exact artifact manifest and SHA256, no probe exports, real process `/proc/environ` exact. Candidate **unset** (not explicit1) on both endpoints, rollback explicit0 on both. Server default verified actual PENDING→ACCEPT before formal bulk→FINAL accepted=1 enabled=1, same generation; both peers actual sender receipts, explicit0 zero extra. All 14 jobs (7 mode×2 arch), 28 direction pairs, 56/56 actual arms, 224/224 bulk exact hash/EOF, 448/448 short exact, all clean stop/namespace cleanup. 28/28 default direction cases actually exercised marked logical retry and positive backup, total actual additional copied on bulk-direction senders 786778, all-role receiver suppressed 717501 (not necessarily one-for-one in Game), no fabricated zero/missing counters.

## Formal throughput, logical retry and native CPU

All values baseline explicit0 → default unset. Internal retry = bulk connection retry bytes/(bytes_sent−bytes_retrans), exactly ports18480–18483; CPU seconds per formal delivered GiB including sparse UDP, relative changes as observed, not independent microbenchmarks. First/last30s include startup effects.

|Arch Mode direction|Mbps (change %)|First30 Mbps|Last30 Mbps|Logical retry %|RTO|DSACK|Client CPU s/GiB|Server CPU s/GiB|Actual extra|
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
|arm64 auto down|289.71→307.54 (6.16%)|260.82→289.94|318.59→325.14|0.0852→0.1412|4→1|468→444|19.27→18.51|26.49→25.57|2585|
|arm64 auto up|289.69→280.97 (-3.01%)|277.04→268.26|302.35→293.68|0.0223→0.0172|0→0|138→109|31.57→32.38|21.71→22.79|286|
|arm64 fixed down|534.12→555.31 (3.97%)|497.45→511.38|570.80→599.24|0.2481→0.2409|0→1|216→275|11.90→11.38|14.07→13.96|6933|
|arm64 fixed up|536.07→547.64 (2.16%)|495.33→510.87|576.80→584.40|0.0140→0.0148|5→0|123→160|16.87→16.93|10.98→11.26|471|
|arm64 game2 down|481.80→537.25 (11.51%)|393.31→454.07|570.28→620.42|2.4069→1.1657|2→0|1830→1553|10.74→10.43|12.99→13.03|35886|
|arm64 game2 up|369.80→498.86 (34.90%)|235.94→441.21|503.66→556.51|2.6681→2.1584|0→0|1950→1512|15.89→16.08|9.76→9.57|61398|
|arm64 game2-fec down|164.15→167.86 (2.26%)|157.89→160.32|170.42→175.40|0.0050→0.0132|0→0|51→76|44.65→43.84|48.17→47.76|178|
|arm64 game2-fec up|169.05→167.78 (-0.76%)|161.67→160.20|176.44→175.35|0.0632→0.0516|0→0|52→41|54.40→55.40|39.40→39.39|500|
|arm64 game4 down|397.56→389.34 (-2.07%)|364.81→358.91|430.31→419.77|0.0417→0.0763|1→0|499→831|14.58→15.02|19.54→20.20|1710|
|arm64 game4 up|393.88→400.40 (1.66%)|374.31→369.24|413.44→431.55|0.0946→0.0675|0→0|703→687|22.59→22.30|13.15→13.09|1554|
|arm64 game4-fec down|81.78→81.53 (-0.31%)|79.62→77.74|83.94→85.33|0.0044→0.0217|0→0|13→42|82.19→82.44|95.54→97.70|103|
|arm64 game4-fec up|98.04→96.78 (-1.29%)|94.04→93.24|102.05→100.31|0.1260→0.1419|0→0|37→52|95.79→96.79|71.74→72.62|793|
|arm64 normal down|268.85→332.94 (23.84%)|130.26→163.31|407.44→502.58|5.5659→5.3459|1→2|12264→11376|11.39→11.19|18.24→17.58|102999|
|arm64 normal up|168.06→277.08 (64.87%)|93.98→114.21|242.15→439.95|5.4071→5.2029|1→0|11281→10888|26.60→22.63|13.49→11.56|84494|
|x64 auto down|330.91→339.62 (2.63%)|314.08→319.96|347.73→359.28|1.2119→1.4553|0→0|695→623|14.32→14.42|22.75→22.85|27169|
|x64 auto up|271.63→270.06 (-0.58%)|250.30→255.41|292.95→284.72|0.0849→0.0841|2→0|435→441|29.32→29.35|16.31→16.07|1312|
|x64 fixed down|344.52→343.63 (-0.26%)|318.74→327.30|370.30→359.95|2.2922→2.3964|1→1|568→874|13.91→14.21|21.84→22.37|44104|
|x64 fixed up|276.96→278.64 (0.61%)|264.99→263.21|288.94→294.08|0.0399→0.0439|0→0|218→253|28.66→28.33|16.58→16.56|703|
|x64 game2 down|340.62→422.78 (24.12%)|262.53→384.68|418.71→460.87|6.4914→4.9038|2→0|1975→1609|9.49→9.23|14.91→15.63|106702|
|x64 game2 up|321.91→395.77 (22.95%)|174.40→345.10|469.41→446.43|1.0020→0.8360|0→0|1902→1610|17.59→17.84|8.76→8.52|19186|
|x64 game2-fec down|175.79→177.13 (0.76%)|153.83→168.83|197.75→185.42|2.1601→2.1381|0→0|637→650|24.73→24.98|41.63→42.01|22016|
|x64 game2-fec up|147.70→145.99 (-1.16%)|141.44→139.71|153.97→152.27|0.0193→0.0556|0→0|39→31|53.72→54.79|34.48→35.79|471|
|x64 game4 down|216.15→203.02 (-6.07%)|210.35→197.47|221.95→208.57|0.2859→0.1438|0→0|1059→741|19.04→20.61|35.10→37.16|1501|
|x64 game4 up|177.76→170.58 (-4.04%)|161.38→159.08|194.13→182.08|0.0970→0.0899|0→0|564→354|44.67→46.87|22.57→24.01|619|
|x64 game4-fec down|88.47→83.53 (-5.59%)|85.75→83.27|91.20→83.80|0.6252→0.4767|0→0|312→318|60.43→63.14|88.09→91.16|2297|
|x64 game4-fec up|80.58→78.08 (-3.11%)|78.18→74.99|82.98→81.16|0.0200→0.0146|0→0|29→49|99.76→102.68|67.90→68.78|66|
|x64 normal down|145.40→400.94 (175.74%)|103.41→250.71|187.40→551.17|5.3848→6.6624|0→1|11815→11634|10.56→8.01|15.17→13.92|149245|
|x64 normal up|246.46→366.49 (48.71%)|150.75→251.86|342.16→481.13|5.3501→5.2780|1→0|12096→10966|17.40→16.97|8.15→7.36|111497|

## Actual QoS, owner queue and CPU saturation witnesses

UDP missing four pressure streams in fixed order voice-up/voice-down/voice-up-large/voice-down-large (each planned 3000, accepted counts retained in immutable artifacts). Ping across same formal run prelude/load/recovery, short actual eight connections, p99/max in ms. Per-core >=95% intervals are sampled counts by core; not inferred native owner residency; x64 hosted topology may lack independent physical groups. Queue raw exact credit stop admitted/served/refused/eviction/pending preserved. Capacity, peak and refused sum below for actual client/server, not directly per-flow loss.

|Arch Mode direction|UDP miss 4 streams|Ping received/sent P99|Short <=2s P99/max|CPU≥95/core 0,1,2,3|Client queue cap/peak/refused|Server queue cap/peak/refused|
|---|---|---|---|---|---|---|
|arm64 auto down|9/32/55/4→4/35/59/9|170/176 843→170/176 836|8/8 826.6/946.7→8/8 892.9/897.8|0/48/0/0→0/55/0/0|1056/984/25→1056/994/1236|1056/996/37280→1056/996/21149|
|arm64 auto up|40/10/5/52→54/4/2/60|170/173 442→170/178 433|8/8 865.9/866.6→8/8 850.1/1892.9|13/0/38/0→5/0/46/0|1056/1028/3593→1056/1029/2611|1056/263/0→1056/253/0|
|arm64 fixed down|11/34/60/2→7/29/58/2|170/173 420→170/172 835|8/8 923.0/926.8→7/8 957.5/2297.9|0/46/0/0→0/46/0/0|1056/999/7220→1056/997/7004|1056/996/193723→1056/993/94565|
|arm64 fixed up|40/4/4/46→40/7/4/59|170/172 424→170/179 430|8/8 851.0/859.2→8/8 842.7/842.9|36/0/12/0→0/0/55/0|1056/1028/6680→1056/1028/5654|1056/542/0→1056/617/0|
|arm64 game2 down|31/32/38/40→28/29/38/24|170/175 830→170/171 402|7/8 802.7/4035.2→8/8 828.6/986.3|0/21/0/0→0/37/0/0|160/132/97702→160/132/33418|160/96/0→160/112/68|
|arm64 game2 up|41/31/38/33→27/33/25/34|170/174 848→170/174 825|8/8 1231.2/1300.8→8/8 827.2/878.6|1/0/6/0→10/0/17/0|160/132/5619→160/132/14440|160/136/77406→160/124/92690|
|arm64 game2-fec down|2/10/21/0→1/6/14/1|170/172 408→170/170 406|8/8 843.7/844.2→8/8 836.0/838.9|0/53/0/0→0/55/0/0|160/125/12→160/127/107|160/124/148→160/124/305|
|arm64 game2-fec up|11/0/0/17→7/1/0/16|170/173 414→170/170 411|8/8 819.5/1836.5→7/8 811.6/2227.3|11/0/17/0→11/0/27/0|160/132/7704→160/132/6902|160/124/551→160/124/456|
|arm64 game4 down|2/0/2/1→3/0/1/0|170/171 450→170/171 450|8/8 914.2/973.8→8/8 849.3/940.5|0/49/0/0→0/50/0/0|128/128/10685→128/128/17678|128/97/0→128/66/0|
|arm64 game4 up|0/0/0/1→0/1/0/1|170/172 450→170/170 408|8/8 825.3/847.0→8/8 812.1/814.0|18/0/27/0→24/0/23/0|128/128/11674→128/128/11258|128/120/34644→128/128/30692|
|arm64 game4-fec down|0/1/0/1→0/0/0/0|170/170 409→170/170 409|8/8 875.7/877.9→8/8 890.9/899.4|0/51/0/0→0/53/0/0|160/120/4→160/108/53|128/128/314→128/120/200|
|arm64 game4-fec up|0/1/0/1→0/2/0/2|170/170 420→170/170 419|8/8 828.7/829.9→8/8 829.5/834.2|32/0/20/0→41/0/14/0|160/132/4823→160/132/4636|128/120/676→128/120/752|
|arm64 normal down|75/118/86/103→86/106/78/114|168/180 831→170/177 831|8/8 801.2/802.4→8/8 803.5/1801.1|0/4/0/0→0/18/0/0|1056/997/625→1056/995/921|1056/93/0→1056/142/0|
|arm64 normal up|93/89/119/96→113/76/120/82|170/179 827→169/180 833|6/8 2201.9/2732.8→7/8 802.1/2736.8|0/0/0/0→5/0/8/0|1056/737/0→1056/1020/333|1056/476/0→1056/976/159|
|x64 auto down|12/44/53/1→10/43/43/6|170/177 844→170/177 443|8/8 847.1/858.1→6/8 2225.3/2284.6|0/0/44/0→0/0/48/0|1056/998/20820→1056/1001/26724|1056/989/3505→1056/989/7093|
|x64 auto up|49/6/6/61→55/7/2/50|170/170 426→170/175 837|8/8 864.1/876.3→8/8 872.5/879.8|54/0/0/0→52/0/0/0|1056/1029/3081→1056/1028/3633|1056/261/0→1056/243/0|
|x64 fixed down|6/41/54/1→6/35/73/2|170/176 440→170/171 436|8/8 851.4/866.5→8/8 862.6/868.0|0/0/45/0→0/0/47/0|1056/998/43562→1056/1016/45998|1056/989/2682→1056/989/5182|
|x64 fixed up|39/8/0/67→39/5/3/58|170/176 845→170/178 425|8/8 839.6/854.3→8/8 866.7/868.4|54/0/0/0→52/0/0/0|1056/1028/4068→1056/1028/3337|1056/196/0→1056/601/0|
|x64 game2 down|29/50/30/41→34/25/32/28|170/175 414→170/176 831|8/8 802.4/1233.8→7/8 1251.0/2632.3|0/6/0/0→0/28/0/0|160/132/227604→160/136/236336|160/83/0→160/112/404|
|x64 game2 up|36/27/28/35→31/28/28/32|170/172 833→170/173 409|8/8 801.9/1229.6→8/8 816.5/829.2|24/0/0/0→37/0/0/0|160/132/7961→160/132/9523|160/124/8008→160/124/5849|
|x64 game2-fec down|2/7/11/1→1/7/10/0|170/170 408→170/170 409|8/8 822.8/830.0→7/8 865.8/2271.0|0/0/45/0→0/0/44/0|160/132/25020→160/132/24866|160/106/0→160/84/0|
|x64 game2-fec up|13/0/1/23→13/1/1/18|170/172 843→170/172 418|8/8 831.5/900.1→7/8 817.8/2211.6|55/0/0/0→56/0/0/0|160/132/9716→160/132/10703|160/124/112→160/124/424|
|x64 game4 down|3/1/2/0→0/2/0/0|170/170 408→170/170 416|8/8 846.8/878.8→8/8 830.3/830.7|0/0/55/0→0/0/53/0|128/128/16283→128/128/9025|128/119/0→128/120/3|
|x64 game4 up|5/1/5/0→2/1/2/0|170/172 412→170/170 454|8/8 885.9/1001.7→8/8 816.2/863.6|55/0/0/0→56/0/0/0|128/128/7412→128/128/6425|128/120/3741→128/120/2033|
|x64 game4-fec down|0/0/0/0→0/0/0/0|170/170 409→170/170 450|8/8 824.5/842.5→8/8 888.7/908.0|0/0/50/0→0/0/48/0|160/127/3226→160/125/2231|128/120/24→128/120/22|
|x64 game4-fec up|0/0/0/0→0/0/0/0|170/170 424→170/171 420|8/8 839.7/840.4→8/8 835.4/881.1|56/0/0/0→56/0/0/0|160/134/5660→160/136/5161|128/128/64→128/120/8|
|x64 normal down|92/118/86/111→79/130/82/138|165/180 403→169/180 838|7/8 1221.4/3003.4→8/8 801.5/1803.2|0/0/0/0→0/0/14/0|1056/304/0→1056/997/38288|1056/42/0→1056/116/0|
|x64 normal up|136/91/142/85→128/82/139/97|170/177 839→170/174 870|7/8 1305.4/2201.6→7/8 1801.6/3435.5|1/0/0/0→25/0/0/0|1056/768/0→1056/1027/408|1056/767/0→1056/732/0|

## Actual extra and receiver dedup receipt

Sender main direction only, default unset actual positive values. No receiver recommit, invalid or capacity fail-open observed.

|Arch Mode direction|Logical retries|Copied retries|Marked|Additional actual copies|Receiver decoded/admitted/suppressed/rejected|Extra inner-byte ratio %|
|---|---:|---:|---:|---:|---|---:|
|arm64 auto down|2587|2585|2585|2585|5166/2585/2581/0|0.1411|
|arm64 auto up|288|286|286|286|572/286/286/0|0.0173|
|arm64 fixed down|7776|7774|7774|6933|14705/7773/6928/4|0.2143|
|arm64 fixed up|475|471|471|471|942/471/471/0|0.0148|
|arm64 game2 down|36450|36446|36446|35886|72800/36295/34625/1880|1.1345|
|arm64 game2 up|63216|63212|63212|61398|131452/60323/55063/16066|2.0522|
|arm64 game2-fec down|178|178|178|178|356/178/178/0|0.0134|
|arm64 game2-fec up|500|500|500|500|1000/500/500/0|0.0516|
|arm64 game4 down|1708|1710|1710|1710|3432/1710/1710/12|0.0765|
|arm64 game4 up|1554|1554|1554|1554|3124/1554/1552/18|0.0675|
|arm64 game4-fec down|103|103|103|103|206/103/103/0|0.0217|
|arm64 game4-fec up|794|793|794|793|1587/794/793/0|0.1416|
|arm64 normal down|103308|103303|103303|102999|196684/103057/93601/26|5.0597|
|arm64 normal up|84606|84602|84602|84494|161824/84429/77392/3|4.9393|
|x64 auto down|28611|28611|28611|27169|55744/28607/27113/24|1.3619|
|x64 auto up|1313|1312|1312|1312|2624/1312/1312/0|0.0841|
|x64 fixed down|47658|47656|47656|44104|91747/47652/44036/59|2.1658|
|x64 fixed up|705|703|703|703|1405/703/702/0|0.0439|
|x64 game2 down|120655|120651|120651|106702|250285/110285/89646/50354|4.1344|
|x64 game2 up|19190|19186|19186|19186|38176/19185/18873/118|0.8291|
|x64 game2-fec down|22014|22016|22016|22016|44030/21957/21572/501|2.0936|
|x64 game2-fec up|471|471|471|471|942/471/471/0|0.0556|
|x64 game4 down|1685|1603|1683|1501|3313/1683/1602/28|0.1469|
|x64 game4 up|876|728|876|619|1603/876/727/0|0.0659|
|x64 game4-fec down|2316|2310|2314|2297|4624/2314/2292/18|0.4727|
|x64 game4-fec up|66|66|66|66|132/66/66/0|0.0146|
|x64 normal down|156380|156376|156376|149245|291262/153365/131821/6076|5.9620|
|x64 normal up|111500|111497|111497|111497|212755/111287/101468/0|5.0134|

## Observed interpretation

- Normal Off both arch/directions materially improved throughput, including earlier repeated historical H3302 results. x64 normal down actual receiver admission refusal and UDP long-tail/Ping may increase under sharply higher throughput; not a blanket QoS claim. ARM Normal and Game2 Off paired performance especially promising, logical retry and sparse UDP mostly improve; Game2 x64 DOWN unit server cost +4.8%.
- Fixed6 Normal and Auto observed mostly small performance changes (ARM Auto UP −3.0%, DOWN +6.2%; CPU direction-specific). Game2 Fixed both architectures within ±2.3%. High FEC extra load usually very small, but x64 Normal/Auto down actual backlog-driven retry is larger than physical FEC residual; do not assume universal <1%.
- Game4 x64 Off and Fixed6 adverse throughput about −3.1% to −6.1% and CPU cost up to +8.2% with mostly stable/improved sparse UDP; ARM Game4 Fixed near-flat throughput and small unit cost, ARM Game4 Off both directions mixed. Saturated per-core intervals especially x64 Game4 and ARM Game4 Fixed, so small changes should not be interpreted as independently causal overhead. User explicitly requested default on all Linux modes; actual functional scope now verified. These tradeoffs must be disclosed, not quietly call every mode faster.
- No Android physical phone, Win down/up qualification or nonrepresentative FEC grade conclusion in this Linux-only report. No extra tests initiated after 14/14 complete.
