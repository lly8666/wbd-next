# H3298 Linux native ordinary flow-fair uplink actual qualification — 2026-12-27 UTC

## Conclusion
The Linux Game2 Fixed6 client A admission is clearly effective under real local upload pressure: both 100pps low-flow sizes go from ~25–27% loss to essentially zero, TCP improves +3.17%, CPU/GiB improves ~7%, with no new queue slots. Normal Fixed6 client already has H3221 small-flow protection and short residence under this sample: A removes the observed 8/7500 large low-flow misses and approximately halves bulk missing counts without sacrificing the small low flow, with TCP−0.82% and CPU/GiB+0.78%. B actually activates and consumes 3002 competing Elastic records, but only ~0.28% of the source Elastic serviced inventory. No substantial incremental B quality/CPU benefit is established because Normal source age was already ~2ms and loss rare. B shows no meaningful regression under this light source pressure; sustained Normal client contention not reproduced, so not proof of B's high-pressure effectiveness. Recommend Linux/Android selection by evidence and owner direction; Android evidence is separate. No new business tests.

## Immutable references
Product diagnostic `0be845f30a2a7ad0a0badbfdd8efd096e8a922f6` on shared `experiment/m0-h3298-uplink-fair`; clean candidate89a6a08acb76b5bb460cb899d346c092de3dfa23 separate from experimental age instrumentation. One shared native build `f718df2d4c747678b64f1c5044f606aa8cf0b6cb` [52041865583](https://github.com/lly8666/wbd-next/actions/runs/52041865583) 4/4 SUCCESS, both Linux full mailbox tests+named A/B/diag/scope hard tests and actual no-probe production manifest/hash; Android x64/ARM64 actual no-probe native build artifacts available for separate business validation.
Linux actual fixture `d969500ff48e2bf8bfeb2672df791b0a6f0c4037`, `.github/workflows/qa-m0-h3298-linux-uplink-fair.yml` and `tools/h3298_linux_uplink_fair.py`, [52042613042](https://github.com/lly8666/wbd-next/actions/runs/52042613042) both actual jobs SUCCESS, all five arms 20/20 exact TCP SHA/EOF, real Stop/TUN/native carrier ownership, same capacity. Normal x64 00→10→11 artifact17948473670 SHA256bc7cd9ec1d83d6b01ca5ea1924974d507427b93186730e42f4f3224d93627ede; Game2 ARM64 10→00 (tables normalized) artifact17949247280 SHA256cda56dc9df5662ae6052077cd1858a3d3c4e853cecc2d0636337cab04a48d87d. 

Method: exact same packet generator from H3296/H3297 reversed upload, 4 TCP + two tiny high 6kpps each128B + high large2kpps1152B + equal100pps low small/large opposite50pps voice + direct5pps and real ping+short. 75s formal load, 15s idle+10s recovery, unrestricted outer netem25ms each, no shaping, actual offered sequence/receive/echo bitsets and same-host monotonic time; source client CPU0, receiver server CPU1 on independent physical groups, apps CPU2/3 (x64 SMT overlap known; ARM separate physical cores). Actual /proc env and authenticated selectors flow-fair, D0 both, age1 both, Game RX1 both, server A1/B1 fixed Normal and A1/B0 fixed Game2, client A/B arms only. CPU includes bounded diagnostic on all arms and is same-host comparison, not absolute production CPU.

## Formal business and CPU
| mode | client arm | TCP Mbps | client CPU s / CPU/GiB | server CPU s / CPU/GiB | gateway ping received/sent P99 ms | short exact / P99 ms | equal high tiny Jain delivery ratio |
|---|---:|---:|---:|---:|---:|---:|---:|
|fixed|00|337.437|73.86 / 22.918|46.05 / 14.289|200/200 51.6|8/8 139.93|0.999999999957|
|fixed|10|334.679|73.89 / 23.096|46.39 / 14.500|200/200 51.3|8/8 141.654|0.999999998392|
|fixed|11|334.790|73.88 / 23.086|46.47 / 14.521|200/200 51.6|8/8 139.055|0.999999999848|
|game2-fec|00|69.794|73.68 / 91.968|45.75 / 57.106|200/201 70.6|8/8 124.09|0.999700199849|
|game2-fec|10|72.008|73.61 / 85.519|46.11 / 53.570|200/202 72|8/8 119.718|0.999994899476|

|mode|arm|business flow|offered total|received total|formal misses|formal echo returned|formal OWD/RTT P99 ms|relative +50/100/150 OWD deadline miss|relative +50/100/150 RTT deadline miss|
|---|---:|---|---:|---:|---:|---:|---:|---:|---:|
|fixed|00|voice-down|5000|5000|0|3750|25.598/53.568|0/0/0|0/0/0|
|fixed|00|voice-up|10000|10000|0|7500|28.247/53.522|0/0/0|0/0/0|
|fixed|00|voice-up-large|10000|9992|8|7492|28.081/53.412|8/8/8|8/8/8|
|fixed|00|direct-underlay|500|500|0|375|25.08/50.137|0/0/0|0/0/0|
|fixed|00|small-bulk-a|449624|448322|bulk|—|27.543/—|—|—|
|fixed|00|small-bulk-b|449664|448356|bulk|—|27.612/—|—|—|
|fixed|00|large-bulk|149964|149557|bulk|—|27.952/—|—|—|
|fixed|10|voice-down|5000|5000|0|3750|25.532/52.778|0/0/0|0/0/0|
|fixed|10|voice-up|10000|10000|0|7500|28.013/53.294|0/0/0|0/0/0|
|fixed|10|voice-up-large|10000|10000|0|7500|28.017/53.355|0/0/0|0/0/0|
|fixed|10|direct-underlay|500|500|0|375|25.078/50.132|0/0/0|0/0/0|
|fixed|10|small-bulk-a|449696|448909|bulk|—|27.462/—|—|—|
|fixed|10|small-bulk-b|449696|448945|bulk|—|27.472/—|—|—|
|fixed|10|large-bulk|149936|149879|bulk|—|27.991/—|—|—|
|fixed|11|voice-down|5000|5000|0|3750|25.532/52.92|0/0/0|0/0/0|
|fixed|11|voice-up|10000|10000|0|7500|27.516/52.925|0/0/0|0/0/0|
|fixed|11|voice-up-large|10000|10000|0|7500|27.604/53|0/0/0|0/0/0|
|fixed|11|direct-underlay|500|500|0|375|25.087/50.139|0/0/0|0/0/0|
|fixed|11|small-bulk-a|449608|448851|bulk|—|27.353/—|—|—|
|fixed|11|small-bulk-b|449648|448902|bulk|—|27.287/—|—|—|
|fixed|11|large-bulk|149904|149824|bulk|—|27.606/—|—|—|
|game2-fec|00|voice-down|5000|5000|0|2984|26.608/59.504|0/0/0|766/766/766|
|game2-fec|00|voice-up|10000|8100|1900|5600|34.137/59.583|1900/1900/1900|1900/1900/1900|
|game2-fec|00|voice-up-large|10000|7979|2021|5479|34.263/59.7|2021/2021/2021|2021/2021/2021|
|game2-fec|00|direct-underlay|500|500|0|375|25.134/50.253|0/0/0|0/0/0|
|game2-fec|00|small-bulk-a|449760|296766|bulk|—|33.715/—|—|—|
|game2-fec|00|small-bulk-b|449552|286530|bulk|—|33.869/—|—|—|
|game2-fec|00|large-bulk|149896|107479|bulk|—|33.705/—|—|—|
|game2-fec|10|voice-down|5000|5000|0|3750|27.151/59.984|0/0/0|0/0/0|
|game2-fec|10|voice-up|10000|9999|1|7499|34.833/60.356|1/1/1|1/1/1|
|game2-fec|10|voice-up-large|10000|10000|0|7500|34.719/60.34|0/0/0|0/0/0|
|game2-fec|10|direct-underlay|500|500|0|375|25.147/50.249|0/0/0|0/0/0|
|game2-fec|10|small-bulk-a|449624|270445|bulk|—|34.132/—|—|—|
|game2-fec|10|small-bulk-b|449640|271679|bulk|—|33.896/—|—|—|
|game2-fec|10|large-bulk|149992|147367|bulk|—|34.02/—|—|—|

All formal low UP actual offers7500 each, reverse DOWN3750. Direct375/375 pressure forward+echo all, app RX/TX socket drops0 all arms. Normal A0 high tiny loss1302/1308, large407, low large8; sum3025 equals client source refusal1696+evict1329. A1B0 high tiny787/751, large57, low0, sum1595 equals874+721. A1B1 high tiny757/746, large80, low0, sum1583 equals952+631. Existing small low flow already perfect in A0, A protects large low without size discrimination and improves both high tiny + high large. B actual small-bulk + small sample age differences not material to end-to-end OWD; large low source age upper P99 3.2→1.9ms but small1.4→4.3ms small sampled populations. TCP337.44→334.68→334.79M, source CPU/GiB22.918→23.096→23.086, no material quality regressions. All actual source XSK published/completed7,818,585→7,773,098→7,774,553 full0/pending0, server actual AF_PACKET offered7,818,591→7,773,104→7,774,559 drop0; client reverse actual2,029,336→2,067,718→2,047,756 drop0.
Game A0 high tiny152994/163022, large42417, low UP misses1900+2021, reverse echo766; sum363120 equals253923+109197. A1 high tiny179179/177961, large2625, low UP miss1, reverse echo0; sum359766 equals188431+171335. Redistribution protects low and large bulk while tiny high loses some data, actual total TCP+3.17%, source CPU/GiB−7.01%. AF_PACKET receiver offered5,490,045→5,576,572 drop0 and source XSK published/completed5,490,033→5,576,560 full0 pending0. Reverse client socket979,897→1,006,533 drop0. Fixed6 FEC client source1,213,530→1,232,792, server systematic1,213,529→1,232,791, parity offered1,521,966→1,545,963 copied1,521,964→1,545,961. Server reverse source206,848→212,089 matches client systematic exactly; reverse parity offered/copied273,587→281,671 exact. No invalid/conflict/capacity/codec/state/frame, no AEAD/TUN/commit errors. Normal profiles fixed6 actual authenticated readback.

## Actual A/B source activation and credit

- fixed 00: A off; B off; WBD_M0_WORK_CREDIT_STOP capacity=1056 peak=1056 admitted=[867640, 2398876, 1072574] served=[867640, 2398876, 1071245] refused=[993, 905, 1696] udp_evicted=1329 pending=0 work=[1735304, 7195399, 2302045].

- fixed 10: H3296_FAIR_ADMISSION_STOP attempts=1063 replaced=189 refused=874 protected_tail=295 active=false consistent=true; B off; WBD_M0_WORK_CREDIT_STOP capacity=1056 peak=1056 admitted=[885138, 2376696, 1073472] served=[885138, 2376696, 1072751] refused=[639, 364, 874] udp_evicted=721 pending=0 work=[1770300, 7129500, 2305387].

- fixed 11: H3296_FAIR_ADMISSION_STOP attempts=1089 replaced=137 refused=952 protected_tail=257 active=false consistent=true; H3297_FAIR_ELASTIC_SERVICE_STOP activations=36 barriers=0 served=3002 pending=0 consistent=true; WBD_M0_WORK_CREDIT_STOP capacity=1056 peak=1056 admitted=[876167, 2377405, 1073225] served=[876167, 2377405, 1072594] refused=[741, 575, 952] udp_evicted=631 pending=0 work=[1752358, 7131732, 2305018].

- game2-fec 00: A off; B off; WBD_M0_WORK_CREDIT_STOP capacity=160 peak=160 admitted=[185241, 502429, 820302] served=[185241, 502429, 711105] refused=[299, 1838, 253923] udp_evicted=109197 pending=0 work=[370507, 1506962, 1537674].

- game2-fec 10: H3296_FAIR_ADMISSION_STOP attempts=256000 replaced=67569 refused=188431 protected_tail=44128 active=false consistent=true; B off; WBD_M0_WORK_CREDIT_STOP capacity=160 peak=160 admitted=[186509, 518282, 885843] served=[186509, 518282, 714508] refused=[353, 1800, 188431] udp_evicted=171335 pending=0 work=[373042, 1554522, 1586389].

Normal B source actual START client normal generation1 and STOP activations36 barriers0 served3002 pending0 consistent true, 3002 of 1,072,594 Elastic total served. Server A/B active selection fixed every arm, server B has activation0 and served0; Game B0 both. Game A source actual activation opportunities substantial, 256000 attempts/replaced67569/refused188431/protected44128, map consistent, no invariants. Actual cap1056 peak1056 Normal and160 peak160 Game unchanged. Full refusals are sparse in time for Normal: snapshot count1→0→0 with 1/1024 interval, no sustained pressure evidence despite peak cap and pinned CPU. Game source continuously contended. 

## Actual queue-age source diagnostic
Sample ratio128; every 1024 refusal snapshot; pressure stratum odd≥75%base; all true inventory pending/no untracked row preserved in actual qualification. All known FNV tuples matched. Hist served only, separated evictions, zero pending and inferred pending, consistency true.
|mode|arm|stratum 0/1 Middle,2/3 Local,4/5 small Elastic,6/7 large Elastic,8/9 unknown|sample admitted|served|evicted|P50/P95/P99 bucket upper ms|
|---|---:|---:|---:|---:|---:|---:|
|fixed|00|0|533|533|0|0.2/1.1/5.1|
|fixed|00|1|6324|6324|0|0.3/1/2.1|
|fixed|00|2|1643|1643|0|22/28/62|
|fixed|00|3|17141|17141|0|29/33/37|
|fixed|00|4|595|595|0|0.4/1.7/3.3|
|fixed|00|5|6658|6649|9|0.4/1.5/2.5|
|fixed|00|6|112|112|0|0.3/1.8/3.8|
|fixed|00|7|1156|1154|2|0.4/1.5/2.3|
|fixed|00|8|0|0|0|0/0/0|
|fixed|00|9|0|0|0|0/0/0|
|fixed|10|0|290|290|0|0.3/2.2/5.1|
|fixed|10|1|6702|6702|0|0.3/0.9/1.7|
|fixed|10|2|950|950|0|21/33/46|
|fixed|10|3|17681|17681|0|30/33/37|
|fixed|10|4|343|343|0|0.4/1.8/4.2|
|fixed|10|5|6902|6897|5|0.4/1.3/2.2|
|fixed|10|6|79|79|0|0.3/1.6/2|
|fixed|10|7|1202|1201|1|0.4/1.3/1.9|
|fixed|10|8|0|0|0|0/0/0|
|fixed|10|9|0|0|0|0/0/0|
|fixed|11|0|318|318|0|0.2/1.2/4.7|
|fixed|11|1|6610|6610|0|0.3/0.9/1.6|
|fixed|11|2|991|991|0|23/33/41|
|fixed|11|3|17635|17635|0|29/33/37|
|fixed|11|4|370|370|0|0.3/1.6/3.2|
|fixed|11|5|6878|6873|5|0.4/1.4/2.2|
|fixed|11|6|81|81|0|0.1/1/4|
|fixed|11|7|1199|1199|0|0.4/1.5/2.1|
|fixed|11|8|0|0|0|0/0/0|
|fixed|11|9|0|0|0|0/0/0|
|game2-fec|00|0|26|26|0|1.1/1.9/2|
|game2-fec|00|1|1401|1401|0|0.6/1.6/2|
|game2-fec|00|2|146|146|0|13/16/18|
|game2-fec|00|3|3942|3942|0|16/18/21|
|game2-fec|00|4|173|173|0|2.8/5.7/6.9|
|game2-fec|00|5|5315|4553|762|4.8/7.2/8.7|
|game2-fec|00|6|45|45|0|1.6/4.9/5.1|
|game2-fec|00|7|1009|857|152|4.7/7.1/9.3|
|game2-fec|00|8|0|0|0|0/0/0|
|game2-fec|00|9|0|0|0|0/0/0|
|game2-fec|10|0|26|26|0|0.8/1.6/2.2|
|game2-fec|10|1|1410|1410|0|0.6/1.5/1.9|
|game2-fec|10|2|176|176|0|13/16/18|
|game2-fec|10|3|4027|4027|0|15/18/22|
|game2-fec|10|4|190|188|2|2.9/5.6/8.6|
|game2-fec|10|5|5598|4236|1362|4.8/7.1/8.5|
|game2-fec|10|6|51|51|0|2.3/4.9/6.7|
|game2-fec|10|7|1228|1216|12|4.8/7.2/8.6|
|game2-fec|10|8|0|0|0|0/0/0|
|game2-fec|10|9|0|0|0|0/0/0|

|mode|arm|matched tuple|sample admitted|served|evicted|P50/P95/P99 upper ms|
|---|---:|---|---:|---:|---:|---:|
|fixed|00|voice-up-large|84|84|0|0.2/1.4/4.5|
|fixed|00|voice-down|37|37|0|0.1/1.1/1.3|
|fixed|00|voice-up|86|86|0|0.2/1.1/1.7|
|fixed|00|small-bulk-b|3602|3599|3|0.4/1.6/2.8|
|fixed|00|small-bulk-a|3528|3522|6|0.4/1.5/2.4|
|fixed|00|large-bulk|1184|1182|2|0.4/1.5/2.3|
|fixed|10|voice-up-large|73|73|0|0.1/1.2/3.2|
|fixed|10|voice-down|38|38|0|0.1/1.2/1.5|
|fixed|10|voice-up|76|76|0|0.3/1/1.4|
|fixed|10|small-bulk-b|3584|3583|1|0.4/1.3/2.3|
|fixed|10|small-bulk-a|3547|3543|4|0.4/1.3/2.3|
|fixed|10|large-bulk|1208|1207|1|0.4/1.4/1.9|
|fixed|11|voice-up-large|88|88|0|0.2/1.2/1.9|
|fixed|11|voice-up|88|88|0|0.3/1.2/4.3|
|fixed|11|voice-down|40|40|0|0.1/1.1/2.8|
|fixed|11|small-bulk-a|3453|3450|3|0.4/1.3/2.2|
|fixed|11|small-bulk-b|3667|3665|2|0.4/1.4/2.2|
|fixed|11|large-bulk|1192|1192|0|0.4/1.5/2.2|
|game2-fec|00|voice-up-large|69|61|8|4.4/7.7/11|
|game2-fec|00|voice-up|68|59|9|4.1/7.7/11|
|game2-fec|00|voice-down|38|36|2|4.4/6.6/6.7|
|game2-fec|00|small-bulk-b|2666|2306|360|4.8/7.2/8.7|
|game2-fec|00|small-bulk-a|2716|2325|391|4.7/7.2/8.7|
|game2-fec|00|large-bulk|985|841|144|4.7/7/9|
|game2-fec|10|voice-up-large|79|79|0|4.3/7.4/12|
|game2-fec|10|voice-down|38|38|0|4.6/6.9/7.9|
|game2-fec|10|voice-up|72|72|0|4.5/7.1/8.5|
|game2-fec|10|small-bulk-a|2840|2170|670|4.7/7.2/8.9|
|game2-fec|10|small-bulk-b|2838|2144|694|4.7/6.9/8.2|
|game2-fec|10|large-bulk|1200|1188|12|4.8/7.1/8.6|

|mode|arm|true full refusals|snapshots|incoming avg live|largest avg live|max largest share|incoming live<=1 count|
|---|---:|---:|---:|---:|---:|---:|---:|
|fixed|00|1696|1|23.00|23.00|43.39%|0|
|fixed|10|874|0|n/a|n/a|n/a|0|
|fixed|11|952|0|n/a|n/a|n/a|0|
|game2-fec|00|253923|247|19.28|24.21|61.22%|4|
|game2-fec|10|188431|184|19.40|19.77|47.82%|0|

## Limitations
Normal upload actual source age 1.6–2.5ms aggregate pressured, voice OW P99~27–28ms vs physical25ms; no sustained 170ms source queue like prior Normal DOWN. A improves rare drops, B low-pressure functional path qualified but does not establish high-pressure uplift. Game A under true source debt unambiguously protects both sizes. Unknown barrier not exercised (B actual barriers0). No Android/Win claims in this Linux report; separate teams' actual data. No repeated runs.