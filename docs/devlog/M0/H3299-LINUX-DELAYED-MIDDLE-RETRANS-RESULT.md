# H3299 pure FIFO 20ms second Middle retransmission — Linux actual qualification (all five matched cases complete)

Only **final pure FIFO** was business-tested: no 10% budget, no expiry or extra capacity preflight, normal existing driver/FEC path. Retained bounds512 packets/1MiB actual allocation only. Old budget product had no actual business. Normal Off GE5 single proper pair promising (especially UP+219%, low asymmetric baseline, normalized CPU/wire cost and slight UDP loss tradeoff); Normal Fixed6 GE20 both directions regress with no timeout improvement, Auto actual grade5→6 total degrades despite RTO decrease. No FEC default recommended. Game matched completed: Game2 Off total+2.48% but UP−18.87%, DOWN+39.28%, significantly worse Ping and short latency; Game4 Fixed6 total–6.47% with down–27.17%, small UDP quality improvement insufficient to outweigh cost. Do not blanket-enable Game.

## Immutable reference
Product `bb6570e425822e0e54f62c5a5fca4ae0ca67bfc9`; final native run [52049093621](https://github.com/lly8666/wbd-next/actions/runs/52049093621), fixture f5ff958f0e9eb495c62d93995db5733f4d63c023, x64/ARM64 production no-probe manifests/hash peer17952225872/17951033826, logs17952286171/17950909192. New9/9, conn224/224 except exact historical `a_black_hole_costs_no_window` verified pre-H3299 cdf42e1aa58e758cbf3ac7007d157d0a46c06e95 same panic13153:9 vs candidate13275:9, old revised run52048219960 both arch actual isolated baseline comparison, new9 and remaining224 and mailbox30 pass. Initial old run52047304524 all new9 pass, full conn224/225. Final reused immutable baseline receipts; old-budget product had no business. 
Original actual run [52049865403](https://github.com/lly8666/wbd-next/actions/runs/52049865403) fixture3e6337945f157cc080f74d5329bbd6c0206ae5ca, concurrent print readiness marker interleaved e.g. TCP_CONNECTED 0TCP_CONNECTED 1, all4 real client connections and origin accepts actually established; eight affected arms formal payload0/Stop0, preserved as fixture failure, not product. Two valid original ON arms retained (Fixed artifact17951518212 and Game4 artifact17952331939). Exact atomic os.write/ID parser correction passed AST, actual malformed log positives, missing ID negative, concurrent write. No product/load/GE/seed change. Off+Auto corrected run [52050263194](https://github.com/lly8666/wbd-next/actions/runs/52050263194), fixture d356b230fe32e3d8acc00b4af5a0e4bbdf0e5a05, 2/2 success, Off17952705352 SHA25685ea8b5f3479b7cb0febcdcdad2bb3166d117fb68ac4d1f300f56c5a0b06134b, Auto17951964569 SHA25692512dd6f330f11c533fe857f29c59581b35cc6d92ebe7327f39b6db4c22d16e. Fixed necessary complete same-host match [52050427879](https://github.com/lly8666/wbd-next/actions/runs/52050427879), fixture1d06d6f91079e37f246e2996f94aa624327ddeff, success17952965013 SHA256facde52a9d93e570b84356a1fe968f4b7f045547ad2b576977ac9de08828afff, original ON not discarded. Game necessary matched run [52050657648](https://github.com/lly8666/wbd-next/actions/runs/52050657648) fixture d410fe4bb82e27c2b23ea8ca376340bdcd247b63 SUCCESS artifact17952069750 SHA2562f174d321169d4c95325de31998b5bb251bef12ceaa9fcad3197ce16c3d1eb9e; both Game2 Off arms and Game4 baseline previously zero formal payload due proven marker failure, new Game4 ON only necessary matched comparison; original qualified ON retained.
Same exact package and ordinary flow-fair authenticated, both roles identical explicit H3299 gate0/1 (0 observes, no extra), 120s 2+2 TCP, 15s prelude+10s tail and 180s bounded drain, 50pps small/large each direction and 5pps direct, real short8/ping. Router qdisc200ms each GE5(p1.441176%) or GE20(p7.10714%), r25%,1-h90%,1-k0.1%, actual json/drop, no outer rate. Independent physical native pins and application cores, no all-flow probes. Per-role formal actual process CPU and WAN interface TX; delivered GiB aggregate received TCP/UDP. Logical Conn::Drop stats independent from actual copied inner bytes; FEC copies/repairs not TCP retx.
## Normal matched outcomes
|mode|arm|UP Mbps|DOWN Mbps|total Mbps|client CPU s / s per GiB|server CPU s / s per GiB|delivered GiB|actual wire TX GB both|wire GiB/delivered GiB|
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
|normal|0|77.457|184.918|262.375|45.120 / 12.264|48.130 / 13.082|3.679|4.989|1.263|
|normal|1|247.370|188.690|436.060|93.070 / 15.244|73.550 / 12.047|6.105|9.003|1.373|
|fixed|0|246.989|302.836|549.825|107.950 / 14.028|103.550 / 13.456|7.695|22.430|2.715|
|fixed|1|229.969|265.409|495.378|104.480 / 15.066|101.710 / 14.667|6.935|21.429|2.878|
|auto|0|141.438|209.001|350.439|110.630 / 22.532|105.300 / 21.447|4.910|14.434|2.738|
|auto|1|138.658|194.099|332.757|107.790 / 23.117|104.770 / 22.469|4.663|14.603|2.917|

Off UP+219.4%, DOWN+2.04%, total+66.2%; CPU client0.379→0.782, server0.404→0.618 core; wire/GiB +8.75%, CPU/GiB both+7.67%. Fixed UP−6.89%, DOWN−12.36%, total−9.90%, wire/GiB +6.02%, CPU/GiB both+8.18%. Auto UP−1.97%, DOWN−7.13%, total−5.05%, wire/GiB+6.53%, CPU/GiB both+3.65%. All 24/24 TCP exact in six Normal arms, actual Stop/cleanup, no AF_PACKET or app socket drops.
|mode|arm|flow direction|window bytes|tail bytes|max gap ms|zero formal bins|exact|
|---|---:|---|---:|---:|---:|---:|---|
|normal|0|0 up|718200632|5906632|960.800|0|true|
|normal|0|1 up|443658526|7950050|1104.541|0|true|
|normal|0|2 down|1535437642|55645366|1185.338|1|true|
|normal|0|3 down|1238334929|42697263|867.002|0|true|
|normal|1|0 up|2068454418|31908846|842.787|0|true|
|normal|1|1 up|1642100935|25462585|819.309|0|true|
|normal|1|2 down|1279858036|28830348|756.126|0|true|
|normal|1|3 down|1550488517|39480379|805.473|0|true|
|fixed|0|0 up|1871223411|19228045|917.503|0|true|
|fixed|0|1 up|1833612244|20728876|914.722|0|true|
|fixed|0|2 down|1949633114|19527078|831.366|0|true|
|fixed|0|3 down|2592907051|23552213|842.136|0|true|
|fixed|1|0 up|1677072958|11724226|924.966|0|true|
|fixed|1|1 up|1772459215|10578737|900.357|0|true|
|fixed|1|2 down|2063207972|36303324|839.027|0|true|
|fixed|1|3 down|1917933986|34907742|840.191|0|true|
|auto|0|0 up|1071920857|4114727|930.351|0|true|
|auto|0|1 up|1049651789|4429235|1007.761|0|true|
|auto|0|2 down|1672231834|14074982|1297.946|0|true|
|auto|0|3 down|1462787259|14000965|917.888|0|true|
|auto|1|0 up|1051752544|3573664|928.617|0|true|
|auto|1|1 up|1028118010|3746310|931.454|0|true|
|auto|1|2 down|1397129921|39484735|917.784|0|true|
|auto|1|3 down|1514355472|33735920|884.934|0|true|

|mode|arm|Ping received/sent P99 ms|short exact/≤2s/P99 ms|flow|formal offered|miss|echoed|OW/RTT P99 ms|OW deadline misses +50/100/150ms|
|---|---:|---|---|---|---:|---:|---:|---:|---:|
|normal|0|277/300 837|8/7/802.168|voice-up|6000|174|5623|627.797/836.228|276/276/276|
|normal|0|277/300 837|8/7/802.168|voice-down|6000|222|5574|628.805/843.681|316/316/316|
|normal|0|277/300 837|8/7/802.168|voice-up-large|6000|183|5615|627.307/836.236|290/290/290|
|normal|0|277/300 837|8/7/802.168|voice-down-large|6000|243|5572|627.505/841.241|329/329/329|
|normal|0|277/300 837|8/7/802.168|direct-underlay|600|23|540|200.205/400.323|23/23/23|
|normal|1|277/300 828|8/8/1222.854|voice-up|6000|225|5555|217.888/843.971|282/282/282|
|normal|1|277/300 828|8/8/1222.854|voice-down|6000|233|5554|207/840.885|287/287/287|
|normal|1|277/300 828|8/8/1222.854|voice-up-large|6000|238|5560|206.369/841.501|286/286/286|
|normal|1|277/300 828|8/8/1222.854|voice-down-large|6000|246|5534|206.786/840.632|299/299/299|
|normal|1|277/300 828|8/8/1222.854|direct-underlay|600|30|538|200.243/400.327|30/30/30|
|fixed|0|290/291 425|8/8/820.571|voice-up|6000|18|5972|220.13/422.088|21/18/18|
|fixed|0|290/291 425|8/8/820.571|voice-down|6000|5|5985|216.472/421.622|7/7/7|
|fixed|0|290/291 425|8/8/820.571|voice-up-large|6000|3|5996|213.32/420.185|6/3/3|
|fixed|0|290/291 425|8/8/820.571|voice-down-large|6000|9|5977|209.738/420.298|12/12/12|
|fixed|0|290/291 425|8/8/820.571|direct-underlay|600|113|399|200.171/400.273|113/113/113|
|fixed|1|290/290 423|8/8/867.34|voice-up|6000|21|5970|220.113/421.539|29/24/23|
|fixed|1|290/290 423|8/8/867.34|voice-down|6000|7|5976|216.873/422.163|11/11/11|
|fixed|1|290/290 423|8/8/867.34|voice-up-large|6000|7|5987|213.855/420.411|17/13/11|
|fixed|1|290/290 423|8/8/867.34|voice-down-large|6000|3|5988|211.107/420.45|9/9/9|
|fixed|1|290/290 423|8/8/867.34|direct-underlay|600|123|378|200.24/400.347|123/123/123|
|auto|0|290/292 425|8/8/899.133|voice-up|6000|15|5984|220.155/421.904|22/18/18|
|auto|0|290/292 425|8/8/899.133|voice-down|6000|4|5984|215.802/422.297|6/6/6|
|auto|0|290/292 425|8/8/899.133|voice-up-large|6000|7|5984|211.633/419.071|12/9/9|
|auto|0|290/292 425|8/8/899.133|voice-down-large|6000|5|5992|208.887/420.319|9/9/9|
|auto|0|290/292 425|8/8/899.133|direct-underlay|600|116|373|200.224/400.373|116/116/116|
|auto|1|290/293 430|8/8/863.308|voice-up|6000|18|5977|219.634/423.635|20/19/19|
|auto|1|290/293 430|8/8/863.308|voice-down|6000|3|5986|219.149/423.267|6/6/6|
|auto|1|290/293 430|8/8/863.308|voice-up-large|6000|8|5985|217.983/420.454|11/10/10|
|auto|1|290/293 430|8/8/863.308|voice-down-large|6000|11|5985|210.901/420.488|15/15/15|
|auto|1|290/293 430|8/8/863.308|direct-underlay|600|126|386|200.17/400.291|126/126/126|

## Logical TCP Conn metrics and actual delayed-copy source receipts
|mode|arm|role|bytes_sent|bytes_retrans|retx count|RTO timeouts|recoveries|DSACK duplicates|undos|region waves|
|---|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|
|normal|0|server|3036051849|163903881|122599|3|117|18666|0|2010|
|normal|0|client|1233256624|57539760|43040|0|152|12540|1|1647|
|normal|1|server|3197904253|299214205|223802|0|148|168763|1|1498|
|normal|1|client|3979297002|211369194|158097|0|182|152609|2|1398|
|fixed|0|server|4886339556|300687332|227285|0|177|591|15|671|
|fixed|0|client|3747554701|2761101|2087|0|136|368|6|293|
|fixed|1|server|4376294979|323909187|244951|0|124|137086|2|786|
|fixed|1|client|3510393672|38557512|29146|0|142|20951|10|367|
|auto|0|server|3334654443|171526635|129667|5|158|639|7|744|
|auto|0|client|2130949799|832167|629|1|91|151|7|140|
|auto|1|server|3201307355|216568539|163840|0|133|103764|8|708|
|auto|1|client|2101362205|14170653|10711|0|115|6792|5|252|

|mode|arm|role|original copied bytes|retx copied count/bytes|scheduled/dispatched|receipt/copied/noncopy|extra copied bytes / %|cap blocked|delay min/avg/max ms|peak packets/capacity B|cleared/pending|
|---|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
|normal|0|server|3154134749|122593/170278717|0/0|0/0/0|0/0.000|0|0.000/0.000/0.000|0/0|0/0|
|normal|0|client|1281222360|43037/59777684|0/0|0/0/0|0/0.000|0|0.000/0.000/0.000|0/0|0/0|
|normal|1|server|3322281701|223799/310851753|223416/223416|223416/223416/0|310319766/9.341|383|20.000/20.204/33.925|512/711168|0/0|
|normal|1|client|4134067150|158095/219590134|157715/157715|157715/157715/0|219062314/5.299|380|20.000/20.319/42.458|512/711168|0/0|
|fixed|0|server|5078404052|227284/312506100|0/0|0/0/0|0/0.000|0|0.000/0.000/0.000|0/0|0/0|
|fixed|0|client|3894851461|2087/2869625|0/0|0/0/0|0/0.000|0|0.000/0.000/0.000|0/0|0/0|
|fixed|1|server|4548331311|244949/336646535|229779/229779|229779/229779/0|315796900/6.943|15170|20.000/20.272/34.212|512/704000|0/0|
|fixed|1|client|3648368860|29144/40073000|28346/28346|28346/28346/0|38975750/1.068|798|20.000/20.310/62.922|512/704000|0/0|
|auto|0|server|3465747223|129667/178269319|0/0|0/0/0|0/0.000|0|0.000/0.000/0.000|0/0|0/0|
|auto|0|client|2214706511|629/864875|0/0|0/0/0|0/0.000|0|0.000/0.000/0.000|0/0|0/0|
|auto|1|server|3327176683|163838/225088115|163546/163546|163546/163546/0|224686615/6.753|292|20.000/20.311/28.950|512/704000|0/0|
|auto|1|client|2183956041|10711/14727625|10711/10711|10711/10711/0|14727625/0.674|0|20.000/20.343/30.630|454/624250|0/0|

Actual retained/scheduled/receipt consistency all true, no delay<20ms, new no-expiry allows Fixed client max62.922ms. Cap512/1MiB lazy only. RTO Off server3→0, client0→0; Fixed both0 throughout; Auto server5→0 client1→0; all real DSACK growth is TCP feedback not duplicate local original admission. Off low UDP p99 OWD ~628→207ms, forward miss slightly increases, Ping277/300 both and short P99 802→1223ms despite one more ≤2s. Fixed/Auto no meaningful quality gain in these matched samples. Auto genuine profile5 rev1→6 rev2; A0 client/server first grade6−5.905/−4.906s relative gate; A1 client+1.122s/server−1.881s. Final readback requested/applied2 profile6 pendingfalse both directions. Actual repair copied client2,549,062→2,657,398 server3,834,002→3,831,192. Fixed both actual Fixed6 peer grade and client repair4,195,327→4,173,154, server5,433,327→5,187,258. Actual outer AF_PACKET zero kernel drop in Normal, GE loss from actual qdisc independent.
## Valid original ON function witnesses, not causal matched

- fixed ON: UP/DOWN 137.788/162.389 Mbps, 4/4 exact; real extra per role:
  - server: original 2753266922B, retx copied 132490, scheduled/dispatched/receipts 132490/132490/132490; extra actual 132490 182059414B (6.612%), noncopy0, due 20.000–27.979ms peak469/644875B, capblocked0, pending0. Logical retx132490, RTO0.
  - client: original 2168839920B, retx copied 5216, scheduled/dispatched/receipts 5216/5216/5216; extra actual 5216 7172000B (0.331%), noncopy0, due 20.001–27.996ms peak307/422125B, capblocked0, pending0. Logical retx5216, RTO1.

- game4-fec ON: UP/DOWN 57.636/30.368 Mbps, 4/4 exact; real extra per role:
  - server: original 531929660B, retx copied 38275, scheduled/dispatched/receipts 38275/38275/38275; extra actual 38175 51840486B (9.746%), noncopy100, due 20.000–47.396ms peak124/168392B, capblocked0, pending0. Logical retx38348, RTO0.
  - client: original 908845060B, retx copied 4785, scheduled/dispatched/receipts 4785/4785/4785; extra actual 4768 6474944B (0.712%), noncopy17, due 20.000–32.594ms peak160/217280B, capblocked0, pending0. Logical retx4800, RTO0.

All five matched pairs 40/40 TCP exact. No old-budget actual business. Do not blanket-default: only Normal Off currently strong positive candidate; cross-platform verification separate.

## Complete matched Game results
Same x64 runner each proper pair, Game2 Off order1→0 and Game4 Fixed6 order0→1 fixed in fixture, real original lane count and grade. Actual Game2/4 source exact normal delayed queue; Game4 noncopy rows real M4 outcome rather than false copy. 
|mode|arm|UP Mbps|DOWN Mbps|total Mbps|client CPU s / s per GiB|server CPU s / s per GiB|delivered GiB|actual wire TX GB both|wire GiB/delivered GiB|
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
|game2|0|275.573|159.858|435.431|87.530 / 14.356|66.140 / 10.848|6.097|16.311|2.491|
|game2|1|223.569|222.655|446.224|92.410 / 14.791|86.410 / 13.830|6.248|18.450|2.750|
|game4-fec|0|103.132|56.205|159.337|113.370 / 50.607|96.050 / 42.875|2.240|25.801|10.726|
|game4-fec|1|108.090|40.935|149.025|111.860 / 53.364|92.300 / 44.033|2.096|24.071|10.695|

Game2 Off total +2.48%, UP−18.87%, DOWN+39.28%; CPU/GiB total25.204→28.621 +13.56%, wire/GiB2.491→2.750 +10.38%. Ping P99 405→839ms and short P99 803→2212ms (≤2s 8→6), RTO server1→3, no reliable quality win. Game4 Fixed6 UP+4.81%, DOWN−27.17%, total−6.47%; CPU/GiB total93.482→97.397 +4.19%; wire/GiB10.726→10.695 essentially flat. Tiny small UDP and reverse echo improvement, but no RTO change and substantial DOWN penalty. Do not default these from this evidence.
|mode|arm|flow direction|window bytes|tail bytes|max gap ms|zero formal bins|exact|
|---|---:|---|---:|---:|---:|---:|---|
|game2|0|0 up|1795945469|34147331|1001.712|0|true|
|game2|0|1 up|2337646742|2840426|837.247|0|true|
|game2|0|2 down|1685996500|62241836|826.671|0|true|
|game2|0|3 down|711871216|1946896|961.635|0|true|
|game2|1|0 up|1325473361|19915183|839.945|0|true|
|game2|1|1 up|2028062338|17709438|828.740|0|true|
|game2|1|2 down|1265126617|38843175|1006.769|0|true|
|game2|1|3 down|2074702140|43028164|888.620|0|true|
|game4-fec|0|0 up|739313914|7141126|843.858|0|true|
|game4-fec|0|1 up|807670212|6090300|872.339|0|true|
|game4-fec|0|2 down|596741108|8287244|841.977|0|true|
|game4-fec|0|3 down|246329742|2969202|860.346|0|true|
|game4-fec|1|0 up|783974856|7896632|839.729|0|true|
|game4-fec|1|1 up|837380040|5937208|840.558|0|true|
|game4-fec|1|2 down|254823134|4830498|907.700|0|true|
|game4-fec|1|3 down|359202550|8126730|845.870|0|true|

|mode|arm|Ping received/sent P99 ms|short exact/≤2s/P99 ms|flow|formal offered|miss|echoed|OW/RTT P99 ms|OW deadline misses +50/100/150ms|
|---|---:|---|---|---|---:|---:|---:|---:|---:|
|game2|0|284/300 405|8/8/802.647|voice-up|6000|78|5823|205.177/409.822|88/88/88|
|game2|0|284/300 405|8/8/802.647|voice-down|6000|104|5828|204.079/410.858|129/128/128|
|game2|0|284/300 405|8/8/802.647|voice-up-large|6000|70|5827|204.921/409.352|74/74/74|
|game2|0|284/300 405|8/8/802.647|voice-down-large|6000|99|5838|203.411/409.896|118/117/117|
|game2|0|284/300 405|8/8/802.647|direct-underlay|600|29|544|200.158/400.286|29/29/29|
|game2|1|278/300 839|8/6/2211.622|voice-up|6000|85|5843|204.531/407.142|94/94/94|
|game2|1|278/300 839|8/6/2211.622|voice-down|6000|86|5853|202.653/407.107|92/92/92|
|game2|1|278/300 839|8/6/2211.622|voice-up-large|6000|76|5858|204.592/407.633|87/87/87|
|game2|1|278/300 839|8/6/2211.622|voice-down-large|6000|80|5852|202.894/406.902|88/88/88|
|game2|1|278/300 839|8/6/2211.622|direct-underlay|600|37|529|200.132/400.33|37/37/37|
|game4-fec|0|290/290 418|8/8/825.503|voice-up|6000|0|5964|210.31/413.529|1/0/0|
|game4-fec|0|290/290 418|8/8/825.503|voice-down|6000|2|5998|208.714/413.273|2/2/2|
|game4-fec|0|290/290 418|8/8/825.503|voice-up-large|6000|0|5963|207.608/410.228|1/0/0|
|game4-fec|0|290/290 418|8/8/825.503|voice-down-large|6000|3|5997|206.538/410.405|3/3/3|
|game4-fec|0|290/290 418|8/8/825.503|direct-underlay|600|125|402|200.149/400.254|125/125/125|
|game4-fec|1|290/290 420|8/8/823.357|voice-up|6000|0|5995|210.36/412.666|0/0/0|
|game4-fec|1|290/290 420|8/8/823.357|voice-down|6000|0|6000|208.07/412.606|0/0/0|
|game4-fec|1|290/290 420|8/8/823.357|voice-up-large|6000|0|5992|207.141/410.019|0/0/0|
|game4-fec|1|290/290 420|8/8/823.357|voice-down-large|6000|0|6000|206.743/409.552|0/0/0|
|game4-fec|1|290/290 420|8/8/823.357|direct-underlay|600|139|377|200.132/400.23|139/139/139|

|mode|arm|role|bytes_sent|bytes_retrans|retx count|RTO timeouts|recoveries|DSACK duplicates|undos|region waves|
|---|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|
|game2|0|server|2686832841|224743625|170155|1|139|4461|13|2120|
|game2|0|client|4270153128|99572136|75380|1|150|5712|6|1664|
|game2|1|server|3815212227|393479363|298076|3|122|176953|2|1738|
|game2|1|client|3497453871|106292527|80470|1|182|63661|3|1809|
|game4-fec|0|server|957004516|102644452|78605|0|119|1324|4|1328|
|game4-fec|0|client|1599751722|39535146|30275|0|158|1104|1|727|
|game4-fec|1|server|699330300|72314620|55377|0|141|37556|1|1166|
|game4-fec|1|client|1645935528|10745768|8228|0|141|6309|7|477|

|mode|arm|role|original copied bytes|retx copied count/bytes|scheduled/dispatched|receipt/copied/noncopy|extra copied bytes / %|cap blocked|delay min/avg/max ms|peak packets/capacity B|cleared/pending|
|---|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
|game2|0|server|2792605313|170152/233591529|0/0|0/0/0|0/0.000|0|0.000/0.000/0.000|0/0|0/0|
|game2|0|client|4438248952|75378/103491792|0/0|0/0/0|0/0.000|0|0.000/0.000/0.000|0/0|0/0|
|game2|1|server|3965472675|298069/408978951|294549/294549|294549/294549/0|404147019/10.192|3520|20.000/20.148/33.953|512/702976|0/0|
|game2|1|client|3635131671|80467/110476811|80467/80467|80467/80467/0|110476811/3.039|0|20.000/20.302/64.424|511/701603|0/0|
|game4-fec|0|server|993649320|78534/106636800|0/0|0/0/0|0/0.000|0|0.000/0.000/0.000|0/0|0/0|
|game4-fec|0|client|1662412078|30246/41072676|0/0|0/0/0|0/0.000|0|0.000/0.000/0.000|0/0|0/0|
|game4-fec|1|server|726110426|55340/75143978|55340/55340|55340/55239/101|75006820/10.330|0|20.000/20.289/30.403|298/403488|0/0|
|game4-fec|1|client|1710105552|8222/11165476|8222/8222|8222/8216/6|11157328/0.652|0|20.000/20.478/28.201|171/232218|0/0|

|mode|arm|client physical RAW AF_PACKET offered/drops|server physical RAW AF_PACKET offered/drops|
|---|---:|---:|---:|
|game2|0|4478367/0|6800836/0|
|game2|1|7210863/0|6366946/0|
|game4-fec|0|7286243/0|9267255/0|
|game4-fec|1|7090240/0|9433679/0|

Game2 authenticated lanes2 Off profile0 both roles all arms. Game4 lanes4 Fixed6 authenticated both, true source+repair actual copies baseline client1,383,727+1,740,117→ON1,464,091+1,839,782; server967,659+1,222,202→932,477+1,179,935. Baseline receiver systematic+recovered sums for down967659 exact, up1383723 vs1383727 (four difference); ON down932476 vs932477 (one difference), up1464091 exact. Actual Grade6 conflicts baseline client374940/server525692→ON338710/528494; source/systematic conditions account almost all logical FEC blocks, no claim conflicts are TCP duplicates (preexisting lane/FEC weak behavior). Actual FEC capacity/codec/state/frame 0, raw AF_PACKET0 drop every arm, no app socket drops. B0 all added queue counters0, B1 actual copies actual M4 not copied 6/101 on Game4, Game2 all copied and cap-blocked server3520. User's no-budget policy actually exceeds 10% on Game2 server10.192% and Game4 server10.330%, not a hard fault; no extra cap besides retained queue512/1MiB. No pending/clear across matched. 
Final Linux outcome: 5 valid same-host pairs, 10 arms, 40/40 exact TCP, legitimate standalone ON Fixed/Game4 also8/8 exact. Eight zero-business fixture marker failures retained raw. No other actual Linux tests. Cross-platform scope still separate.