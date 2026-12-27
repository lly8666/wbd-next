# H3303 C3 mature adaptive and guarded redundant-Game experiment

UTC 2026-12-27. [Action52102965223](https://github.com/lly8666/wbd-next/actions/runs/52102965223) 6/6 SUCCESS, fixture eabadf9de12ed76e4ced19b3d9f045ef6fbe08db, exact product f30d8436f2f1ed5b2b21c478d3840aa12a3e45a8, Windows native 52102095915 and Linux x64 52102095901 PASS. Six same-runner paired original CLI/Go/Rust W2Q WinXDP/Wintun upload sessions, two simultaneous same-direction unlimited TCP flows per arm; no reverse bulk and no application or line cap, 60s formal business window. GE5 Off, GE20 Auto/Fixed6, RTT400ms. Explicit H3299=0 both. 12/12 original actual product arms and owned Stop PASS, 24/24 bulk exact bytes/hash/EOF, 12/12 short bidirectional setup smoke and comparable UDP offers, both arms common DIAG, no physical CPU/production broadband claim. Auto negotiated final real grade6/revision2 (server requested=applied=2 pending=false both), FEC strength20 actual; Off strength0. Healthy genuine-unset comparison separately C2, not repeated here. Short smoke is not loaded-short p99.

|Mode|ZIP / order|SHA256 digest|
|---|---|---|
|Game2 Fixed6 GE20|[17973328422](https://github.com/lly8666/wbd-next/actions/runs/52102965223/artifacts/17973328422) / 1,0|sha256:16e6f93b667a4f7716fbe9d984dfff767b912c708ec74725d01f412926a0679e|
|Normal Off GE5|[17974155392](https://github.com/lly8666/wbd-next/actions/runs/52102965223/artifacts/17974155392) / 0,1|sha256:73327bf8d83cf54cb4b7a473d396384467d753aed7ca220c250dda84995c6481|
|Normal Auto GE20|[17973707914](https://github.com/lly8666/wbd-next/actions/runs/52102965223/artifacts/17973707914) / 1,0|sha256:892408e277513fa890eb81772cbc0ff0dde910cf088779debf38f48c6d670ca7|
|Game2 Off GE5|[17973572673](https://github.com/lly8666/wbd-next/actions/runs/52102965223/artifacts/17973572673) / 0,1|sha256:fafe372917f6417b998efee148322572c2c70b39511ad65b385f59eece5677a0|
|Game4 Fixed6 GE20|[17973738691](https://github.com/lly8666/wbd-next/actions/runs/52102965223/artifacts/17973738691) / 0,1|sha256:a0a6d37ed94a6bce3801ba2d4bf97aba90a72835b45620e883322522403b14df|
|Game4 Off GE5|[17973133975](https://github.com/lly8666/wbd-next/actions/runs/52102965223/artifacts/17973133975) / 1,0|sha256:a0df2e512a89d0921b2398936f07d4d6121842e6baeb068c059a0dfc79cf5a0d|

## Real business, logical retransmission and CPU

Terminal client Middle per-flow original dst45923/45924, denominator first=bytes_sent−bytes_retrans; Game actual positively copied bytes separate. Resource process CPU windows (~70s) are matched and longer than formal 60s. CPU/GiB actual delivered denominator. A0→A1.

|Mode|TCP Mbps (%change)|Per-flow Mbps|First bytes|Retx bytes|Logical retry %|RTO / DSACK|max silence s|
|---|---|---|---|---|---|---|---|
|Game2 Fixed6 GE20|146.70→132.42 (-9.73%)|97.90/48.81→63.30/69.13|1171849216→1016397824|299839738→57167263|25.587→5.624|3/545→2/498|1.216→0.836|
|Normal Off GE5|136.37→144.32 (5.83%)|87.25/49.13→47.25/97.07|1091567616→1153761280|60738409→66363657|5.564→5.752|3/4764→4/5083|1.073→0.819|
|Normal Auto GE20|208.60→193.66 (-7.16%)|95.83/112.77→94.73/98.93|1665269760→1496449024|421947724→70271237|25.338→4.696|5/478→4/435|1.453→1.008|
|Game2 Off GE5|209.64→171.14 (-18.37%)|106.02/103.62→53.81/117.33|1671430144→1366163456|238344286→96900775|14.260→7.093|2/1227→3/890|1.552→1.141|
|Game4 Fixed6 GE20|90.43→61.11 (-32.42%)|60.75/29.69→30.88/30.23|736100352→489095168|91717334→28771974|12.460→5.883|2/648→2/285|1.461→0.828|
|Game4 Off GE5|125.77→143.41 (14.03%)|44.45/81.32→112.21/31.20|1005256704→1162936320|75809270→102566372|7.541→8.820|2/928→2/520|1.039→1.377|

|Mode|Win process CPU s (%change)|Win CPU/GiB|Linux process CPU s (%change)|Linux CPU/GiB|Win whole-runner ≥95% samples|Linux whole-runner ≥95% samples|
|---|---|---|---|---|---|---|
|Game2 Fixed6 GE20|39.125→36.547 (-6.59%)|37.92→39.21|73.05→74.52 (2.01%)|70.81→79.95|0→0|0→0|
|Normal Off GE5|20.797→21.313 (2.48%)|21.68→21.00|22.22→21.85 (-1.67%)|23.16→21.53|0→0|0→0|
|Normal Auto GE20|48.906→42.344 (-13.42%)|33.42→31.14|70.38→64.48 (-8.38%)|48.10→47.42|3→0|0→0|
|Game2 Off GE5|36.641→35.313 (-3.62%)|24.90→29.37|63.11→54.92 (-12.98%)|42.89→45.67|0→0|0→0|
|Game4 Fixed6 GE20|35.828→30.766 (-14.13%)|56.09→70.89|79.92→73.98 (-7.43%)|125.11→170.47|0→0|0→0|
|Game4 Off GE5|37.063→40.203 (8.47%)|41.85→39.85|74.99→87.64 (16.87%)|84.68→86.87|0→1|0→0|

|Mode|Small UDP missing/accepted|Bulk UDP missing/accepted|Voice50 missing/echo missing|Voice100 missing/echo missing (/accepted)|Voice100 RTT p99 ms|Direct p99 ms|
|---|---|---|---|---|---|---|
|Game2 Fixed6 GE20|93/5996→8/6000|113/5997→3/6000|40/43/2999→3/4/3000|80/83/5997→7/10/6000|606.46→437.94|92.18→24.34|
|Normal Off GE5|194/5988→219/6000|203/5988→224/6000|111/197/2999→106/193/3000|204/395/5988→204/370/6000|834.73→835.18|5.28→2.17|
|Normal Auto GE20|562/5989→153/5995|765/5990→155/5997|299/311/3000→82/94/3000|584/617/5991→144/159/5996|845.92→594.85|215.51→19.69|
|Game2 Off GE5|47/5999→54/5999|59/5999→57/5999|24/45/3000→19/40/3000|48/102/5999→52/107/6000|834.48→831.14|17.79→13.37|
|Game4 Fixed6 GE20|0/6000→0/5985|7/6000→0/5986|1/65/3000→0/51/2998|4/161/6000→0/111/5986|457.50→438.15|118.60→30.46|
|Game4 Off GE5|0/6000→0/5998|0/6000→0/5997|0/196/3000→0/281/3000|0/408/5999→0/622/5999|456.33→462.21|17.35→16.73|

## Actual rate gate and copied receipts

Game redundant-lane concession tested, not inferred from final terminal average. All A1 end cap0. Wire_bytes=0 for Game indicates ledger unavailable, not no actual outside traffic.

|Mode|strength / lanes|windows/high/pressure|mature reference / last initial / max first / min cap B/s|low-valley protects|trigger/reduction/improved/unresponsive/recover/release|gate accept bytes / grants / gated|generated first/retx → actual first/retx|noncopy A0→A1|
|---|---|---|---|---|---|---|---|---|
|Game2 Fixed6 GE20|20/2|83/17/0|23282692/23045998/33014859/17284498|1|2/0/2/0/4/2|545983447/378848/84897|1016463462/57167263→1016463462/57167263|0→0|
|Normal Off GE5|0/0|83/0/0|0/0/32425934/0|0|0/0/0/0/0/0|0/0/0|1153826918/66363657→1153826918/66363657|0→0|
|Normal Auto GE20|20/0|85/20/0|34944779/34944779/38951939/23606507|0|3/2/5/0/9/3|856318097/256993/4711|1496514662/70271237→1496514662/70271237|0→0|
|Game2 Off GE5|0/2|81/9/0|37955032/30364025/44752583/25809421|1|1/0/1/0/2/1|325889922/146960/7508|1366229094/96900775→1366229094/96900775|0→0|
|Game4 Fixed6 GE20|20/4|81/19/0|14510571/13002625/16282298/6137569|0|3/1/4/0/9/3|280060541/340666/181847|489160806/28771974→465802390/27070490|51694→19731|
|Game4 Off GE5|0/4|86/16/0|25883436/24790026/29982136/19521855|1|3/0/3/0/4/3|428525034/221454/29139|1163001958/102566372→1163001958/102566372|0→0|

## Receiver pressure / native and underlay accounting

|Mode|WSL veth tx_drop|softnet drops per logical CPU A0→A1|Middle offered/full|AF_PACKET drop|WorkCredit peak/capacity|FEC sys+rec candidate|
|---|---|---|---|---|---|---|
|Game2 Fixed6 GE20|160688→5793|0/69394/0/91294→0/1409/0/4384|1100313/188054→858682/44543|775→0|139/160→126/160|1122528→881230|
|Normal Off GE5|0→0|0/0/0/0→0/0/0/0|841110/33→889685/427|0→0|985/1056→991/1056|0→0|
|Normal Auto GE20|323650→71971|0/0/0/323650→0/0/0/71972|1337284/56415→1179373/11445|10423→0|1028/1056→1002/1056|1357623→1201387|
|Game2 Off GE5|775→0|0/579/0/196→0/0/0/0|1708428/422109→1212661/155995|0→0|138/160→135/160|0→0|
|Game4 Fixed6 GE20|16458→828|0/1845/0/14613→0/0/0/828|643295/69991→414850/22480|0→0|120/128→120/128|665858→437390|
|Game4 Off GE5|1154→5665|803/351/0/0→1180/238/0/4248|1360108/586251→1717289/810493|0→0|120/128→120/128|0→0|

Normal Off H3271 all early33→427; Auto early56415→11445, exact native full counts; no hard remainder. Both Auto source/repair actual final strength20/profile6. Game Middle admission attempts sum per lanes; repeated authenticated copies may attempt after earlier refusal, not unique logical TCP loss. The mirrored veth and per-core softnet drops are independent observations of substantially same guest boundary and not summed. Game FEC decoder conflict from replay/duplicate lane data is not independently proven lost DATA. All WorkCredit terminal pending0, Win owned stop actual both PASS. C3 uses aggregate guest stats for Game rather than exact per-tuple external wire counters; WSL direct probes and occupancy remain measured confounders.

## Selection (C1–C3)

* Normal Off low random-loss gate remains dormant in C1 and C3; no evidence of speed cause or need for adaptive under GE5. Leave ordinary behavior. C2 true unset clean healthy process CPU and CPU/GiB essentially same, and no trigger, proving low observation overhead on tested healthy path.
* Normal Fixed6/Auto and Game2 Fixed6 represent the best candidate. Both C1 and later same-runner A/B demonstrate retry/UDP/tail reduction; C2 Normal Fixed6 two-flow −5.3/−8.1% throughput, one-flow −10.8/−20.6% despite maturity correction. Auto C3 −7.16%, retry25.34→4.70%, voice584→144; Game2 Fixed C3 −9.73%, retry25.59→5.62%, voice80→7. Absolute Win CPU fell in all these C3 cases. A scoped FEC default or opt-in depends on accepted single-flow quality tradeoff, not blanketing every mode. C2 single-b unit CPU +18.9% due smaller denominator. If requirement is under 10% in all cases current normal Fixed6 single evidence insufficient; do not advertise universal free improvement. C3 precise new GameOff guard did really trigger. Game2 Off no local pressure, trigger1, logical retry14.26→7.09 but throughput −18.37 and no voice benefit; Game4 Off trigger3, logical retry7.54→8.82 and echo misses408→622 even with higher throughput. Reject GameOff new guard as production default.
* Game4 Fixed6 C1 throughput −29.92%; C3 −32.42%, even mature rate, despite retry12.46→5.88 and better voice. Absolute Win CPU fell14%, unit CPU +26%; again quality/throughput tradeoff too large. Keep this path experimental until genuinely different limiter/receiver treatment; no third blind repeat. No current ring-size change and no inference from untested ring32. Existing owner work-turn/grant counters cannot prove timer wake loops; no added test. WSL changes can produce real repeated bottleneck and large baseline variance, so only matched pair comparisons count. Complete C1/C2/C3 actual evidence isolates scope; do not call every mode fixed or hide failures.

### Final scoped default selection
Recommended shipping selector: Normal Off monitor enabled, no speculative business limit unless genuine high logical retransmission plus independent local pressure; both current GE5 pairs never triggered. Normal Fixed and Auto, Game2 FEC enable adaptive according to verified quality-first policy (single-flow cost explicitly accepted only as tradeoff, not no-cost). Game2/4 Off and Game4 FEC off by default; explicit 1 retains experimental functionality. Real FEC grade applies runtime checks. Selector units and actual native-build confirmation remain separate from these exact C3 business artifacts. The ring32 experiment is a separate question/branch of evidence; none of H3303 C1–C3 changed ring size.
