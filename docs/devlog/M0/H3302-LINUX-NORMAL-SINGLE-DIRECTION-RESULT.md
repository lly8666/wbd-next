# H3302 Linux Normal Off/Fixed6/Auto and ARM one-core fallback actual result

Product immutable be597b4383564d63e7b1d5e967deba1b9b9968e7; exact native no-probe release build 52086656838; actual Actions [52087733277](https://github.com/lly8666/wbd-next/actions/runs/52087733277) 6/6 + [52087733334](https://github.com/lly8666/wbd-next/actions/runs/52087733334) 1/1. Test 120s 400ms RTT (200ms each direction), no physical rate or application pacing, four bulk TCP streams all **one** direction in each fresh authenticated session. UP and DOWN independently tested, never concurrent opposite-direction bulk. Four 50pps sparse UDP streams (small and >256B UP/DOWN), direct underlay control, ping to gateway, eight short TCP probes. Separate reversed-order same-host 0/1 comparisons; each arm same topology/mask and FEC mode. Gate original WBD_H3299_DELAYED_MIDDLE_RETRANS=0/1 both endpoints; new authenticated pair marker/dedup only enabled in ON.

28/28 qualified business arms; 112 bulk exact SHA/EOF, 224 short complete, 212/224 short ≤2s. Raw artifact digests:
- x64 Off [17968360247](https://github.com/lly8666/wbd-next/actions/artifacts/17968360247) sha256:7abe1c49d2fcdf9b7c44aa548467fa418ebaf09c91a5df59e88d9956b2a48709
- ARM Off [17968235526](https://github.com/lly8666/wbd-next/actions/artifacts/17968235526) sha256:0e4b3b951a573ba098071959fd54684acc4c6167b9c191bcdc5b2bff7c021f45
- ARM Fixed6 [17967648527](https://github.com/lly8666/wbd-next/actions/artifacts/17967648527) sha256:44bf920e00c4621885b2e41b284526fc6d340ae51df0ebbd8fba018574f65679
- ARM Auto [17966839380](https://github.com/lly8666/wbd-next/actions/artifacts/17966839380) sha256:c550637212e8cab7fc89344ede464531c7217748161fd80a8279fbfb20171cdc
- ARM Fixed6 1-core fallback [17967921459](https://github.com/lly8666/wbd-next/actions/artifacts/17967921459) sha256:8de089a4ac00ed836844870965bf14423635bf154cb7076eace532e271384e16
- x64 Fixed6 [17968212133](https://github.com/lly8666/wbd-next/actions/artifacts/17968212133) sha256:ef30aa3dbf02148838b7a2689b9ebb90300d9a13ef489d89c61c807f996e82df
- x64 Auto [17967812947](https://github.com/lly8666/wbd-next/actions/artifacts/17967812947) sha256:538e26c75307de6dfa918a4502f68eab83734b0a34c3cb0a485e7f8e28aa6b55

## Joint conclusion (Normal only)

All 28/28 actual arms and 112/112 four-stream SHA/EOF passed; 224/224 short exact, 212/224 ≤2s. Stop and namespace success all arms: true. Real ON extra M4 copies total 1190407, actual receiver suppressed 1100594, pair-marker rejected attempts 7637, invalid 0, max live peak 8636/32768; no receiver recommit/capacity fail-open across ON; however bound FIFO may cap-block extra (reported separately). Suppressed avoids admission of already committed pair and does not imply elimination of normal DSACK caused by unrelated retransmissions. Off GE5 four held pairs increased formal delivery ARM Off/down +33.06%; ARM Off/up +56.42%; x64 Off/down +45.73%; x64 Off/up +7.31%. This consistently validates the beneficial Off case, usually reducing DSACK and short tail, but x64 Off DOWN had more receiver pressure and UDP loss as actual throughput rose; ARM Off UP had one >2s short tail. Fixed6/Auto GE20 generally low retry and restrained performance differences; some lower retry/entry and some worse, app/CPU and host server saturation vary. Keep platform/mode default decision pending Game and other platforms; no universal FEC default claimed from these tests. One-core fallback works and preserves functional marker behavior without forcing dual core, not a substitute for the independent-core A/B. The final source6e1903b5 only changes Windows assembly manifest and private-peer guard code after this exact tested source; no ordinary public Normal packet path change. Do not repeat this matrix merely for identical ordinary-path code; record exact tested source.

Auto actual profile readbacks: starts at reported 5, transitions to6 and ends profile6 (requested=2 applied=2 pending=false) on both endpoints in all eight Auto legs. Periodic sample counts are diagnostic, not exact packet percentages:

|artifact/arm|client profile5/6 samples|server profile5/6 samples|
|---|---|---|
|17966839380/auto-ge20/down/00-1/receipt.json|11/61|8/64|
|17966839380/auto-ge20/down/01-0/receipt.json|12/59|9/63|
|17966839380/auto-ge20/up/00-0/receipt.json|8/64|14/58|
|17966839380/auto-ge20/up/01-1/receipt.json|10/61|12/60|
|17967812947/auto-ge20/down/00-1/receipt.json|12/60|9/63|
|17967812947/auto-ge20/down/01-0/receipt.json|12/60|9/62|
|17967812947/auto-ge20/up/00-0/receipt.json|9/63|9/63|
|17967812947/auto-ge20/up/01-1/receipt.json|16/56|14/58|

## Same-runner paired direction results

Logical retry = bulk sender retrans bytes / (bulk bytes_sent − bytes_retrans), only ports18480–18483; do not count reverse sparse short payload denominator. DSACK and RTO are state-machine statistics of those four bulk flows. CPU/GiB is measured process CPU per whole formal receiver delivered GiB (including sparse traffic); x64 SMT alias/insufficient independent physical groups pair-only, not proof of dual physical performance. ARM client [0,2] two independent groups, server[1], apps[3] when qualified; fallback separate same-one-core pair. All CPU saturation visible below.

|Pair|RX Mbit/s 0→1 (change)|bulk retry% 0→1|bulk RTO 0→1|bulk DSACK 0→1|client CPU s/GiB 0→1|server CPU s/GiB 0→1|receiver Middle/Local/Elastic refusals 0→1|
|---|---|---|---|---|---|---|---|
|ARM Auto/down|307.005→307.241 (0.08%)|0.1043→0.0702|2→5|629→687|18.710→18.868|25.122→25.937|2090, 0, 0→575, 0, 0|
|ARM Auto/up|312.816→325.395 (4.02%)|0.0128→0.1864|2→0|164→129|30.067→29.288|21.286→20.981|0, 0, 0→0, 0, 0|
|ARM Fixed6/down|549.091→542.695 (-1.16%)|0.2136→0.2880|0→0|594→542|11.586→11.947|14.421→14.416|11987, 47, 0→16840, 0, 0|
|ARM Fixed6/up|548.549→541.488 (-1.29%)|0.0613→0.0272|0→1|233→266|17.371→17.610|11.469→11.589|1604, 0, 0→924, 0, 0|
|ARM Fixed6 1-core fallback/down|333.050→325.214 (-2.35%)|4.0948→3.9539|0→0|935→951|17.344→17.813|23.665→24.635|153613, 0, 0→146154, 0, 0|
|ARM Fixed6 1-core fallback/up|252.902→258.336 (2.15%)|0.0292→0.0291|0→0|330→330|32.352→31.749|20.433→19.782|0, 0, 0→0, 0, 0|
|ARM Off/down|313.506→417.145 (33.06%)|5.5820→5.2311|1→1|25384→22946|10.060→9.757|16.231→15.040|1645, 0, 0→1296, 0, 0|
|ARM Off/up|260.437→407.388 (56.42%)|5.5185→5.1749|3→0|25015→22408|20.219→18.391|9.983→9.210|215, 0, 0→875, 0, 0|
|x64 Auto/down|264.159→264.527 (0.14%)|1.6973→1.0255|1→1|871→1149|19.096→19.326|29.570→29.960|49462, 0, 0→27860, 0, 0|
|x64 Auto/up|212.325→217.659 (2.51%)|0.0303→0.0299|0→1|276→304|38.197→37.848|23.883→23.612|0, 0, 0→0, 0, 0|
|x64 Fixed6/down|265.598→268.546 (1.11%)|2.1820→1.7232|1→0|1104→850|19.669→19.978|29.244→29.439|64032, 0, 0→51116, 0, 0|
|x64 Fixed6/up|215.821→214.547 (-0.59%)|0.0269→0.0223|0→2|254→215|38.123→38.285|23.716→23.750|0, 0, 0→0, 0, 0|
|x64 Off/down|259.029→377.480 (45.73%)|5.8019→6.3204|1→1|25582→21535|11.210→10.106|18.885→17.957|10941, 0, 0→50575, 0, 0|
|x64 Off/up|278.506→298.859 (7.31%)|5.4502→5.1500|5→1|26015→20595|23.422→23.947|10.626→10.869|0, 0, 0→0, 0, 0|

## Real paired extra-copy and receiver admission witness

TX marked counts pre-first-seal attempts, not wire delivery. H3299 original copied and actual delayed copied are M4 receipts; delay is from retained original receipt to due dispatch, not arrival. No additional 10% cap or capacity precheck; original bounded FIFO may cap_block a backup (primary unaffected). Suppressed means already committed unique pair, admitted means actual admission success; rejected does not commit. Aggregate counts alone cannot identify which specific prior reject was rescued by a backup. Keyed tests cover exact same-ID rejected-primary/accepted-backup sequence. `decoded = admitted + suppressed + rejected`, `tracked = expired + live`, no recommit on still tracked marker, invalid=0, capacity fail-open explicitly reported. `live` is before destruction at owner Stop, not a retained delayed send queue; original H3299 pending separately reported.

|Arm/endpoint|marked/refused/exhausted|retx originally copied|real extra / scheduled|cap_blocked/not_copied/cleared/pending|extra inner % first copied|dispatch min/max ms|RX decoded/admitted/suppressed/rejected|tracked/expired/live|invalid/recommit/capacity fail-open|peak/limit/TTL ms|
|---|---|---|---|---|---|---|---|---|---|---|
|ARM Auto/down/0/client|0/0/0|0|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|ARM Auto/down/0/server|0/0/0|3821|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|ARM Auto/down/1/client|0/0/0|0|0/0|0/0/0/0|0.0000|0.000/0.000|5198/2602/2594/2|2602/2574/28|0/0/0|305/32768/2000|
|ARM Auto/down/1/server|2603/0/0|2603|2603/2603|0/0/0/0|0.0704|20.000/27.877|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|ARM Auto/up/0/client|0/0/0|457|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|ARM Auto/up/0/server|0/0/0|0|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|ARM Auto/up/1/client|6901/0/0|6901|6788/6788|113/0/0/0|0.1830|20.000/25.086|2/1/1/0|1/0/1|0/0/0|1/32768/2000|
|ARM Auto/up/1/server|1/0/0|1|1/1|0/0/0/0|3.8400|20.003/20.003|13688/6901/6787/0|6901/6886/15|0/0/0|6613/32768/2000|
|ARM Fixed6/down/0/client|0/0/0|0|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|ARM Fixed6/down/0/server|0/0/0|13600|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|ARM Fixed6/down/1/client|0/0/0|0|0/0|0/0/0/0|0.0000|0.000/0.000|34663/18017/16630/16|18017/18011/6|0/0/0|2096/32768/2000|
|ARM Fixed6/down/1/server|18024/0/0|18024|16660/16660|1364/0/0/0|0.2654|20.000/26.881|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|ARM Fixed6/up/0/client|0/0/0|3831|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|ARM Fixed6/up/0/server|0/0/0|3|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|ARM Fixed6/up/1/client|1682/0/0|1682|1682/1682|0/0/0/0|0.0272|20.000/24.228|2/1/1/0|1/0/1|0/0/0|1/32768/2000|
|ARM Fixed6/up/1/server|1/0/0|1|1/1|0/0/0/0|3.8289|20.072/20.072|3362/1682/1680/0|1682/1646/36|0/0/0|689/32768/2000|
|ARM Fixed6 1-core fallback/down/0/client|0/0/0|0|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|ARM Fixed6 1-core fallback/down/0/server|0/0/0|155698|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|ARM Fixed6 1-core fallback/down/1/client|0/0/0|0|0/0|0/0/0/0|0.0000|0.000/0.000|291333/147375/143232/726|147375/144842/2533|0/0/0|6344/32768/2000|
|ARM Fixed6 1-core fallback/down/1/server|147564/0/0|147564|143830/143830|3734/0/0/0|3.7072|20.000/29.581|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|ARM Fixed6 1-core fallback/up/0/client|0/0/0|841|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|ARM Fixed6 1-core fallback/up/0/server|0/0/0|5|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|ARM Fixed6 1-core fallback/up/1/client|863/0/0|863|863/863|0/0/0/0|0.0291|20.000/23.095|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|ARM Fixed6 1-core fallback/up/1/server|0/0/0|0|0/0|0/0/0/0|0.0000|0.000/0.000|1726/863/863/0|863/839/24|0/0/0|64/32768/2000|
|ARM Off/down/0/client|0/0/0|0|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|ARM Off/down/0/server|0/0/0|203438|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|ARM Off/down/1/client|0/0/0|0|0/0|0/0/0/0|0.0000|0.000/0.000|477563/250022/227500/41|250022/245466/4556|0/0/0|6829/32768/2000|
|ARM Off/down/1/server|250561/0/0|250561|250254/250254|307/0/0/0|4.9649|20.000/26.672|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|ARM Off/up/0/client|0/0/0|167386|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|ARM Off/up/0/server|0/0/0|0|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|ARM Off/up/1/client|240476/0/0|240476|240313/240313|163/0/0/0|4.9169|20.000/26.062|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|ARM Off/up/1/server|0/0/0|0|0/0|0/0/0/0|0.0000|0.000/0.000|458561/239984/218546/31|239984/235078/4906|0/0/0|6244/32768/2000|
|x64 Auto/down/0/client|0/0/0|0|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|x64 Auto/down/0/server|0/0/0|51567|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|x64 Auto/down/1/client|0/0/0|0|0/0|0/0/0/0|0.0000|0.000/0.000|62265/31214/31030/21|31214/30025/1189|0/0/0|2196/32768/2000|
|x64 Auto/down/1/server|31219/0/0|31219|31104/31104|115/0/0/0|1.0115|20.000/31.017|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|x64 Auto/up/0/client|0/0/0|735|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|x64 Auto/up/0/server|0/0/0|3|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|x64 Auto/up/1/client|741/0/0|741|741/741|0/0/0/0|0.0299|20.001/25.234|3/2/1/0|2/0/2|0/0/0|2/32768/2000|
|x64 Auto/up/1/server|2/0/0|2|2/2|0/0/0/0|7.3961|20.043/20.043|1482/741/741/0|741/723/18|0/0/0|68/32768/2000|
|x64 Fixed6/down/0/client|0/0/0|0|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|x64 Fixed6/down/0/server|0/0/0|66155|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|x64 Fixed6/down/1/client|0/0/0|0|0/0|0/0/0/0|0.0000|0.000/0.000|105377/52969/52383/25|52969/51404/1565|0/0/0|3072/32768/2000|
|x64 Fixed6/down/1/server|52973/0/0|52973|52422/52422|551/0/0/0|1.6765|20.000/29.086|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|x64 Fixed6/up/0/client|0/0/0|666|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|x64 Fixed6/up/0/server|0/0/0|1|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|x64 Fixed6/up/1/client|545/0/0|545|545/545|0/0/0/0|0.0223|20.000/25.706|2/1/1/0|1/0/1|0/0/0|1/32768/2000|
|x64 Fixed6/up/1/server|1/0/0|1|1/1|0/0/0/0|3.8400|20.122/20.122|1090/545/545/0|545/536/9|0/0/0|45/32768/2000|
|x64 Off/down/0/client|0/0/0|1|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|x64 Off/down/0/server|0/0/0|173938|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|x64 Off/down/1/client|0/0/0|0|0/0|0/0/0/0|0.0000|0.000/0.000|513978/269068/238135/6775|269068/265728/3340|0/0/0|8636/32768/2000|
|x64 Off/down/1/server|272341/0/0|272341|267191/267191|5150/0/0/0|5.8322|20.000/31.029|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|x64 Off/up/0/client|0/0/0|176652|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|x64 Off/up/0/server|0/0/0|1|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|x64 Off/up/1/client|175403/0/0|175403|175403/175403|0/0/0/0|4.8977|20.000/27.020|6/3/3/0|3/0/3|0/0/0|3/32768/2000|
|x64 Off/up/1/server|3/0/0|3|3/3|0/0/0/0|8.1309|20.035/20.076|334944/175023/159921/0|175023/174954/69|0/0/0|4385/32768/2000|

## Service quality, load and host CPU for every arm

FEC source-candidate gap as sampled from sender `source_copied` vs receiver systematic+recovered candidates, unavailable in Off. This is not offered client admission refusal. UDP losses are exact missing in order small UP/DOWN, large UP/DOWN; offered each6000 under formal window; direct underlay 600. P99 based on the actual eight short observations and max listed separately. Core column is average busy% / interval count≥95% over sampled window, not CPU share of a thread. Native thread positive tick delta on its last sampled CPU is a placement witness, not exact residency; average process cores>1 proves concurrent aggregate usage.

|Arm|formal TX/RX Mbit/s|core0/1/2/3 busy% (≥95 intervals)|client dual physical mask/actual both active/process cores|short ≤2s P99/max ms|Ping received/sent P99/max ms|UDP lost (four+direct)|FEC source→candidate|server/client outer bytes active direction|
|---|---|---|---|---|---|---|---|---|
|ARM Auto/down/0|309.557/307.005|37.35(0)/91.71(95)/36.99(0)/12.12(0)|0,2; true/true/0.677|8/8 914.63/963.88|290/300 430/835|15/6000 71/6000 103/6000 9/6000 130/600|3556244→3554954|outer 11788995161|
|ARM Auto/down/1|309.138/307.241|37.34(0)/94.51(100)/37.5(0)/11.85(0)|0,2; true/true/0.683|8/8 977.349/977.467|286/300 431/839|18/6000 99/6000 106/6000 5/6000 109/600|3552484→3550887|outer 11836659755|
|ARM Auto/up/0|314.092/312.816|58.95(58)/81.21(0)/54.19(50)/17.79(0)|0,2; true/true/1.108|8/8 853.111/859.599|290/295 425/1339|93/6000 10/6000 3/6000 111/6000 128/600|3591913→—|outer 11946665182|
|ARM Auto/up/1|326.330/325.395|95.47(114)/82.82(0)/18.22(0)/16.33(0)|0,2; true/true/1.122|8/8 848.221/856.669|287/300 421/858|102/6000 11/6000 11/6000 112/6000 128/600|3743940→—|outer 12464306372|
|ARM Fixed6/down/0|551.503/549.091|40.78(0)/93.7(99)/40.92(0)/15.25(0)|0,2; true/true/0.748|8/8 859.99/871.296|290/293 422/438|15/6000 65/6000 114/6000 5/6000 115/600|6327244→6326037|outer 20778848150|
|ARM Fixed6/down/1|544.521/542.695|41.86(0)/92.75(97)/41.81(0)/16.66(0)|0,2; true/true/0.763|8/8 844.206/848.084|290/295 427/876|12/6000 62/6000 142/6000 4/6000 124/600|6269751→6268894|outer 20596612076|
|ARM Fixed6/up/0|550.572/548.549|21.47(0)/76.27(0)/95.58(112)/17.24(0)|0,2; true/true/1.121|8/8 851.502/865.417|290/292 434/840|96/6000 5/6000 6/6000 109/6000 121/600|6276447→—|outer 20686899843|
|ARM Fixed6/up/1|544.041/541.488|60.03(55)/76.01(0)/57.56(52)/16.75(0)|0,2; true/true/1.122|8/8 837.176/841.305|290/292 422/833|97/6000 7/6000 1/6000 127/6000 116/600|6201928→—|outer 20451452536|
|ARM Fixed6 1-core fallback/down/0|333.910/333.050|71.22(1)/93.83(96)/6.29(0)/6.4(0)|0; false/false/0.680|8/8 822.191/877.219|290/296 439/850|9/6000 66/6000 103/6000 0/6000 124/600|3984689→3983331|outer 13263445743|
|ARM Fixed6 1-core fallback/down/1|327.658/325.214|71.06(0)/95.03(101)/5.6(0)/5.94(0)|0; false/false/0.682|8/8 973.657/1004.023|290/293 425/859|14/6000 84/6000 109/6000 4/6000 131/600|4049859→4048616|outer 13467882828|
|ARM Fixed6 1-core fallback/up/0|254.205/252.902|96.75(111)/64.59(0)/7.82(0)/7.67(0)|0; false/false/0.964|7/8 857.919/3487.273|290/294 433/904|99/6000 14/6000 3/6000 105/6000 104/600|2913227→—|outer 9711596097|
|ARM Fixed6 1-core fallback/up/1|260.357/258.336|96.98(112)/63.87(0)/7.41(0)/7.6(0)|0; false/false/0.967|7/8 867.375/2266.352|288/300 421/425|108/6000 8/6000 3/6000 115/6000 122/600|2983862→—|outer 9961512350|
|ARM Off/down/0|324.451/313.506|20.15(0)/63.53(18)/19.95(0)/8.44(0)|0,2; true/true/0.371|6/8 2201.541/4708.539|275/300 826/847|181/6000 273/6000 155/6000 243/6000 29/600|—→—|outer 5799562372|
|ARM Off/down/1|425.399/417.145|26.29(0)/76.51(54)/26.01(0)/13.21(0)|0,2; true/true/0.479|7/8 1230.078/3403.903|280/300 827/831|186/6000 278/6000 191/6000 261/6000 37/600|—→—|outer 7880273429|
|ARM Off/up/0|270.336/260.437|34.73(2)/32.94(0)/33.24(0)/7.87(0)|0,2; true/true/0.621|8/8 802.503/802.538|282/300 835/863|245/6000 174/6000 231/6000 177/6000 32/600|—→—|outer 4817204852|
|ARM Off/up/1|414.183/407.388|40.58(21)/47.97(0)/51.49(32)/16.17(0)|0,2; true/true/0.882|7/8 802.366/3002.641|274/300 839/857|252/6000 168/6000 286/6000 181/6000 27/600|—→—|outer 7681640877|
|x64 Auto/down/0|266.740/264.159|63.36(0)/8.43(0)/93.5(92)/8.64(0)|0; false/false/0.594|7/8 899.065/2332.048|290/292 425/451|18/6000 66/6000 109/6000 1/6000 112/600|3113358→3111931|outer 10362526885|
|x64 Auto/down/1|267.090/264.527|64.72(0)/8.96(0)/94.66(99)/10.59(0)|0; false/false/0.602|8/8 920.177/954.457|290/292 440/952|5/6000 81/6000 119/6000 3/6000 130/600|3127626→3125133|outer 10439235071|
|x64 Auto/up/0|213.669/212.325|96.32(111)/10.34(0)/64.96(0)/10.13(0)|0; false/false/0.957|8/8 874.208/881.585|287/300 442/1333|86/6000 14/6000 5/6000 96/6000 117/600|2453572→—|outer 8214059874|
|x64 Auto/up/1|218.327/217.659|97.73(114)/10.59(0)/65.69(0)/10.26(0)|0; false/false/0.972|8/8 887.765/895.721|289/300 425/862|102/6000 8/6000 3/6000 106/6000 139/600|2507104→—|outer 8360873075|
|x64 Fixed6/down/0|266.670/265.598|65.81(0)/10.58(0)/92.9(99)/11.95(0)|0; false/false/0.616|8/8 953.74/975.801|290/294 865/1363|7/6000 63/6000 91/6000 0/6000 120/600|3127251→3126161|outer 10455769329|
|x64 Fixed6/down/1|270.035/268.546|66.83(0)/9.79(0)/94.44(98)/8.91(0)|0; false/false/0.632|8/8 865.854/894.109|290/296 426/1347|13/6000 69/6000 89/6000 7/6000 114/600|3204348→3203104|outer 10718982188|
|x64 Fixed6/up/0|218.113/215.821|97.51(114)/10.68(0)/65.5(0)/10.43(0)|0; false/false/0.970|8/8 878.648/881.997|290/297 439/1331|86/6000 9/6000 1/6000 105/6000 136/600|2503892→—|outer 8371084218|
|x64 Fixed6/up/1|215.286/214.547|97.33(114)/10.4(0)/65.12(0)/10.26(0)|0; false/false/0.969|8/8 873.862/881.893|290/297 439/1327|97/6000 11/6000 4/6000 102/6000 126/600|2472283→—|outer 8280565074|
|x64 Off/down/0|267.155/259.029|38.21(0)/6.79(0)/64.08(3)/10.14(0)|0; false/false/0.342|5/8 2735.102/6205.461|279/300 840/878|170/6000 211/6000 173/6000 228/6000 27/600|—→—|outer 4808679962|
|x64 Off/down/1|383.014/377.480|48.17(0)/9.41(0)/83.24(60)/10.09(0)|0; false/false/0.449|8/8 802.033/1232.152|271/300 831/857|170/6000 297/6000 187/6000 282/6000 30/600|—→—|outer 7271390624|
|x64 Off/up/0|288.878/278.506|80.34(51)/11.78(0)/38.19(0)/8.85(0)|0; false/false/0.768|6/8 3003.823/3803.432|285/300 832/868|253/6000 172/6000 233/6000 170/6000 26/600|—→—|outer 5126385809|
|x64 Off/up/1|303.558/298.859|86.22(79)/9.42(0)/41.4(0)/8.96(0)|0; false/false/0.843|8/8 1302.34/1625.451|285/300 829/844|270/6000 129/6000 266/6000 174/6000 31/600|—→—|outer 5677830551|

## Actual individual flow delivery and thread utilization

|Arm/flow|TX/RX Mbit/s|max RX gap ms|zero receive seconds|total exact|
|---|---|---:|---:|---|
|ARM Auto/down/0/0|78.136/77.608|1074.937|0|true|
|ARM Auto/down/0/1|78.648/78.115|1064.114|0|true|
|ARM Auto/down/0/2|76.363/75.619|1002.364|0|true|
|ARM Auto/down/0/3|76.411/75.663|1053.625|0|true|
|ARM Auto/down/1/0|75.891/75.381|1091.720|0|true|
|ARM Auto/down/1/1|77.066/76.826|1062.660|0|true|
|ARM Auto/down/1/2|79.526/78.984|1160.009|0|true|
|ARM Auto/down/1/3|76.655/76.050|1029.987|0|true|
|ARM Auto/up/0/0|78.617/78.274|823.589|0|true|
|ARM Auto/up/0/1|86.053/85.715|1655.223|0|true|
|ARM Auto/up/0/2|79.325/79.064|818.240|0|true|
|ARM Auto/up/0/3|70.097/69.763|833.184|0|true|
|ARM Auto/up/1/0|81.400/81.203|852.852|0|true|
|ARM Auto/up/1/1|82.125/81.924|815.579|0|true|
|ARM Auto/up/1/2|80.220/80.018|851.198|0|true|
|ARM Auto/up/1/3|82.584/82.250|852.835|0|true|
|ARM Fixed6/down/0/0|143.699/143.167|898.920|0|true|
|ARM Fixed6/down/0/1|133.589/132.995|956.213|0|true|
|ARM Fixed6/down/0/2|135.175/134.404|939.289|0|true|
|ARM Fixed6/down/0/3|139.041/138.525|960.766|0|true|
|ARM Fixed6/down/1/0|136.000/135.605|936.923|0|true|
|ARM Fixed6/down/1/1|139.338/138.617|978.783|0|true|
|ARM Fixed6/down/1/2|134.122/133.723|957.847|0|true|
|ARM Fixed6/down/1/3|135.061/134.749|924.716|0|true|
|ARM Fixed6/up/0/0|128.957/128.743|824.300|0|true|
|ARM Fixed6/up/0/1|139.780/139.267|836.651|0|true|
|ARM Fixed6/up/0/2|132.055/131.445|832.483|0|true|
|ARM Fixed6/up/0/3|149.780/149.094|841.498|0|true|
|ARM Fixed6/up/1/0|139.242/138.543|826.345|0|true|
|ARM Fixed6/up/1/1|136.983/136.694|830.727|0|true|
|ARM Fixed6/up/1/2|133.112/132.350|830.915|0|true|
|ARM Fixed6/up/1/3|134.703/133.901|831.870|0|true|
|ARM Fixed6 1-core fallback/down/0/0|83.576/83.345|993.007|0|true|
|ARM Fixed6 1-core fallback/down/0/1|82.090/81.871|951.935|0|true|
|ARM Fixed6 1-core fallback/down/0/2|84.869/84.671|967.659|0|true|
|ARM Fixed6 1-core fallback/down/0/3|83.375/83.163|907.543|0|true|
|ARM Fixed6 1-core fallback/down/1/0|81.916/81.288|930.445|0|true|
|ARM Fixed6 1-core fallback/down/1/1|80.981/80.391|930.042|0|true|
|ARM Fixed6 1-core fallback/down/1/2|83.729/83.139|932.132|0|true|
|ARM Fixed6 1-core fallback/down/1/3|81.033/80.397|930.307|0|true|
|ARM Fixed6 1-core fallback/up/0/0|48.186/47.988|836.070|0|true|
|ARM Fixed6 1-core fallback/up/0/1|67.096/66.766|832.841|0|true|
|ARM Fixed6 1-core fallback/up/0/2|67.471/67.138|818.398|0|true|
|ARM Fixed6 1-core fallback/up/0/3|71.452/71.011|831.510|0|true|
|ARM Fixed6 1-core fallback/up/1/0|64.474/63.790|818.615|0|true|
|ARM Fixed6 1-core fallback/up/1/1|68.450/68.288|834.161|0|true|
|ARM Fixed6 1-core fallback/up/1/2|63.919/63.390|833.844|0|true|
|ARM Fixed6 1-core fallback/up/1/3|63.513/62.867|824.590|0|true|
|ARM Off/down/0/0|106.112/103.738|826.712|0|true|
|ARM Off/down/0/1|59.105/57.399|1028.902|0|true|
|ARM Off/down/0/2|113.788/110.112|1063.843|0|true|
|ARM Off/down/0/3|45.447/42.258|833.568|0|true|
|ARM Off/down/1/0|133.859/131.004|812.430|0|true|
|ARM Off/down/1/1|117.441/114.777|1016.738|0|true|
|ARM Off/down/1/2|57.292/56.382|943.291|0|true|
|ARM Off/down/1/3|116.807/114.982|833.159|0|true|
|ARM Off/up/0/0|133.803/129.573|1074.891|0|true|
|ARM Off/up/0/1|43.123/41.789|1046.643|0|true|
|ARM Off/up/0/2|58.222/55.727|1604.986|0|true|
|ARM Off/up/0/3|35.188/33.349|991.502|0|true|
|ARM Off/up/1/0|120.197/118.860|824.065|0|true|
|ARM Off/up/1/1|95.639/94.502|812.082|0|true|
|ARM Off/up/1/2|67.174/65.495|806.680|0|true|
|ARM Off/up/1/3|131.172/128.531|840.362|0|true|
|x64 Auto/down/0/0|65.291/64.641|1089.976|0|true|
|x64 Auto/down/0/1|68.048/67.382|1096.843|0|true|
|x64 Auto/down/0/2|66.558/65.908|1082.728|0|true|
|x64 Auto/down/0/3|66.842/66.228|1095.775|0|true|
|x64 Auto/down/1/0|66.370/65.739|948.205|0|true|
|x64 Auto/down/1/1|65.387/64.750|963.375|0|true|
|x64 Auto/down/1/2|69.075/68.430|964.683|0|true|
|x64 Auto/down/1/3|66.257/65.609|1015.588|0|true|
|x64 Auto/up/0/0|46.059/45.909|832.492|0|true|
|x64 Auto/up/0/1|55.789/55.455|946.586|0|true|
|x64 Auto/up/0/2|57.091/56.567|820.986|0|true|
|x64 Auto/up/0/3|54.731/54.395|822.579|0|true|
|x64 Auto/up/1/0|53.080/52.890|838.678|0|true|
|x64 Auto/up/1/1|56.182/56.033|824.034|0|true|
|x64 Auto/up/1/2|53.233/53.049|1014.256|1|true|
|x64 Auto/up/1/3|55.832/55.686|841.333|0|true|
|x64 Fixed6/down/0/0|66.152/65.961|1016.776|0|true|
|x64 Fixed6/down/0/1|68.118/67.615|970.946|0|true|
|x64 Fixed6/down/0/2|66.143/65.951|1037.102|0|true|
|x64 Fixed6/down/0/3|66.257/66.071|969.054|0|true|
|x64 Fixed6/down/1/0|67.996/67.659|1058.312|0|true|
|x64 Fixed6/down/1/1|69.486/69.226|1065.130|0|true|
|x64 Fixed6/down/1/2|66.047/65.337|1079.515|0|true|
|x64 Fixed6/down/1/3|66.506/66.325|1003.106|0|true|
|x64 Fixed6/up/0/0|45.430/44.793|821.365|0|true|
|x64 Fixed6/up/0/1|56.890/56.223|822.894|0|true|
|x64 Fixed6/up/0/2|60.861/60.126|838.475|0|true|
|x64 Fixed6/up/0/3|54.932/54.678|820.695|0|true|
|x64 Fixed6/up/1/0|46.356/46.224|833.334|0|true|
|x64 Fixed6/up/1/1|54.015/53.866|820.501|0|true|
|x64 Fixed6/up/1/2|55.893/55.712|824.992|0|true|
|x64 Fixed6/up/1/3|59.022/58.745|822.884|0|true|
|x64 Off/down/0/0|53.980/53.757|969.657|0|true|
|x64 Off/down/0/1|109.209/106.122|1058.640|0|true|
|x64 Off/down/0/2|30.658/30.173|907.130|0|true|
|x64 Off/down/0/3|73.309/68.978|884.217|0|true|
|x64 Off/down/1/0|118.590/117.405|857.289|0|true|
|x64 Off/down/1/1|95.097/93.703|832.418|0|true|
|x64 Off/down/1/2|106.527/104.668|1018.190|0|true|
|x64 Off/down/1/3|62.801/61.705|798.769|0|true|
|x64 Off/up/0/0|57.995/56.788|1095.873|0|true|
|x64 Off/up/0/1|89.225/87.394|1012.475|0|true|
|x64 Off/up/0/2|117.847/111.117|946.466|0|true|
|x64 Off/up/0/3|23.811/23.207|1586.074|0|true|
|x64 Off/up/1/0|62.604/61.335|805.939|0|true|
|x64 Off/up/1/1|84.314/83.630|807.216|0|true|
|x64 Off/up/1/2|81.234/79.260|883.633|0|true|
|x64 Off/up/1/3|75.406/74.633|1004.291|0|true|

- ARM Auto/down/0: server:wbd-original-m4:4562 13.765% /ge95=0 last=1; server:wbd-original-m4:4563 76.361% /ge95=0 last=1; client:wbd-v4-shared-t:4547 1.588% /ge95=0 last=2,0; client:wbd-original-m4:4573 28.647% /ge95=0 last=2,0; client:wbd-original-m4:4574 36.975% /ge95=0 last=0,2. App TCP worker tcp-client 5.168/10.000%; tcp-origin 3.176/5.000%.
- ARM Auto/down/1: server:wbd-original-m4:3874 14.185% /ge95=0 last=1; server:wbd-original-m4:3875 78.866% /ge95=0 last=1; client:wbd-v4-shared-t:3860 1.555% /ge95=0 last=2,0; client:wbd-original-m4:3884 29.513% /ge95=0 last=2,0; client:wbd-original-m4:3886 36.681% /ge95=0 last=0,2. App TCP worker tcp-client 5.277/11.004%; tcp-origin 3.235/5.000%.
- ARM Auto/up/0: server:wbd-original-m4:2439 35.218% /ge95=0 last=1; server:wbd-original-m4:2440 42.471% /ge95=0 last=1; client:wbd-v4-shared-t:2425 5.748% /ge95=0 last=0,2; client:wbd-original-m4:2450 10.218% /ge95=0 last=0,2; client:wbd-original-m4:2451 94.487% /ge95=109 last=2,0. App TCP worker tcp-client 3.866/5.000%; tcp-origin 8.630/12.000%.
- ARM Auto/up/1: server:wbd-original-m4:3160 35.857% /ge95=0 last=1; server:wbd-original-m4:3161 43.874% /ge95=0 last=1; client:wbd-v4-shared-t:3146 5.975% /ge95=0 last=0,2; client:wbd-original-m4:3171 10.706% /ge95=0 last=0,2; client:wbd-original-m4:3172 95.261% /ge95=114 last=2,0. App TCP worker tcp-client 3.924/5.000%; tcp-origin 8.966/12.000%.
- ARM Fixed6/down/0: server:wbd-original-m4:2969 8.807% /ge95=0 last=1; server:wbd-original-m4:2970 83.798% /ge95=0 last=1; client:wbd-v4-shared-t:2955 1.370% /ge95=0 last=2,0; client:wbd-original-m4:2980 40.101% /ge95=0 last=2,0; client:wbd-original-m4:2981 33.101% /ge95=0 last=0,2. App TCP worker tcp-client 5.866/13.000%; tcp-origin 4.639/6.000%.
- ARM Fixed6/down/1: server:wbd-original-m4:2258 9.244% /ge95=0 last=1; server:wbd-original-m4:2259 82.311% /ge95=0 last=1; client:wbd-v4-shared-t:2245 1.563% /ge95=0 last=0,2; client:wbd-original-m4:2266 39.588% /ge95=0 last=0,2; client:wbd-original-m4:2267 34.866% /ge95=0 last=2,0. App TCP worker tcp-client 6.302/13.000%; tcp-origin 4.521/6.000%.
- ARM Fixed6/up/0: server:wbd-original-m4:3673 39.076% /ge95=0 last=1; server:wbd-original-m4:3674 34.471% /ge95=0 last=1; client:wbd-v4-shared-t:3659 6.723% /ge95=0 last=2,0; client:wbd-original-m4:3683 9.462% /ge95=0 last=0,2; client:wbd-original-m4:3684 95.756% /ge95=113 last=0,2. App TCP worker tcp-client 4.782/6.000%; tcp-origin 7.958/13.001%.
- ARM Fixed6/up/1: server:wbd-original-m4:4359 38.958% /ge95=0 last=1; server:wbd-original-m4:4360 34.387% /ge95=0 last=1; client:wbd-v4-shared-t:4346 6.773% /ge95=0 last=2,0; client:wbd-original-m4:4370 9.597% /ge95=0 last=2,0; client:wbd-original-m4:4371 95.614% /ge95=110 last=0,2. App TCP worker tcp-client 4.748/6.000%; tcp-origin 7.983/13.000%.
- ARM Fixed6 1-core fallback/down/0: server:wbd-original-m4:4585 10.655% /ge95=0 last=1; server:wbd-original-m4:4586 81.487% /ge95=0 last=1; client:wbd-v4-shared-t:4570 1.681% /ge95=0 last=0; client:wbd-original-m4:4596 33.866% /ge95=0 last=0; client:wbd-original-m4:4597 32.151% /ge95=0 last=0. App TCP worker tcp-client 4.622/12.000%; tcp-origin 3.697/5.000%.
- ARM Fixed6 1-core fallback/down/1: server:wbd-original-m4:3865 10.597% /ge95=0 last=1; server:wbd-original-m4:3866 83.092% /ge95=0 last=1; client:wbd-v4-shared-t:3850 1.647% /ge95=0 last=0; client:wbd-original-m4:3875 34.908% /ge95=0 last=0; client:wbd-original-m4:3876 31.311% /ge95=0 last=0. App TCP worker tcp-client 4.311/10.001%; tcp-origin 3.588/5.000%.
- ARM Fixed6 1-core fallback/up/0: server:wbd-original-m4:2437 26.723% /ge95=0 last=1; server:wbd-original-m4:2438 33.496% /ge95=0 last=1; client:wbd-v4-shared-t:2422 6.487% /ge95=0 last=0; client:wbd-original-m4:2448 12.454% /ge95=0 last=0; client:wbd-original-m4:2449 76.992% /ge95=0 last=0. App TCP worker tcp-client 3.286/5.000%; tcp-origin 7.857/13.000%.
- ARM Fixed6 1-core fallback/up/1: server:wbd-original-m4:3162 26.580% /ge95=0 last=1; server:wbd-original-m4:3163 33.042% /ge95=0 last=1; client:wbd-v4-shared-t:3147 6.546% /ge95=0 last=0; client:wbd-original-m4:3173 12.277% /ge95=0 last=0; client:wbd-original-m4:3174 77.412% /ge95=0 last=0. App TCP worker tcp-client 3.252/5.000%; tcp-origin 7.798/14.001%.
- ARM Off/down/0: server:wbd-original-m4:4566 7.849% /ge95=0 last=1; server:wbd-original-m4:4567 51.336% /ge95=0 last=1; client:wbd-v4-shared-t:4551 0.706% /ge95=0 last=2,0; client:wbd-original-m4:4577 14.521% /ge95=0 last=2,0; client:wbd-original-m4:4578 21.294% /ge95=0 last=0,2. App TCP worker tcp-client 3.101/8.000%; tcp-origin 3.218/7.001%.
- ARM Off/down/1: server:wbd-original-m4:3856 8.908% /ge95=0 last=1; server:wbd-original-m4:3857 64.143% /ge95=0 last=1; client:wbd-v4-shared-t:3843 1.034% /ge95=0 last=2,0; client:wbd-original-m4:3868 19.420% /ge95=0 last=0,2; client:wbd-original-m4:3869 26.857% /ge95=0 last=2,0. App TCP worker tcp-client 4.899/10.000%; tcp-origin 4.227/7.000%.
- ARM Off/up/0: server:wbd-original-m4:2437 13.000% /ge95=0 last=1; server:wbd-original-m4:2438 17.050% /ge95=0 last=1; client:wbd-v4-shared-t:2423 5.395% /ge95=0 last=2,0; client:wbd-original-m4:2446 3.891% /ge95=0 last=2,0; client:wbd-original-m4:2447 52.336% /ge95=2 last=0,2. App TCP worker tcp-client 2.790/6.000%; tcp-origin 3.101/9.000%.
- ARM Off/up/1: server:wbd-original-m4:3170 19.639% /ge95=0 last=1; server:wbd-original-m4:3171 23.899% /ge95=0 last=1; client:wbd-v4-shared-t:3155 7.109% /ge95=0 last=0,2; client:wbd-original-m4:3179 4.765% /ge95=0 last=0,2; client:wbd-original-m4:3180 75.882% /ge95=55 last=2,0. App TCP worker tcp-client 4.521/8.000%; tcp-origin 5.748/12.000%.
- x64 Auto/down/0: server:wbd-original-m4:3308 10.672% /ge95=0 last=2; server:wbd-original-m4:3309 80.580% /ge95=0 last=2; client:wbd-v4-shared-t:3293 1.756% /ge95=0 last=0; client:wbd-original-m4:3319 26.252% /ge95=0 last=0; client:wbd-original-m4:3320 31.008% /ge95=0 last=0. App TCP worker tcp-client 6.176/18.000%; tcp-origin 4.126/6.000%.
- x64 Auto/down/1: server:wbd-original-m4:2598 10.849% /ge95=0 last=2; server:wbd-original-m4:2600 81.664% /ge95=0 last=2; client:wbd-v4-shared-t:2584 1.697% /ge95=0 last=0; client:wbd-original-m4:2610 26.790% /ge95=0 last=0; client:wbd-original-m4:2611 31.277% /ge95=0 last=0. App TCP worker tcp-client 5.908/17.998%; tcp-origin 4.227/6.000%.
- x64 Auto/up/0: server:wbd-original-m4:4084 22.378% /ge95=0 last=2; server:wbd-original-m4:4085 36.664% /ge95=0 last=2; client:wbd-v4-shared-t:4069 7.336% /ge95=0 last=0; client:wbd-original-m4:4095 12.176% /ge95=0 last=0; client:wbd-original-m4:4096 75.639% /ge95=0 last=0. App TCP worker tcp-client 3.513/5.000%; tcp-origin 10.933/16.000%.
- x64 Auto/up/1: server:wbd-original-m4:4785 22.756% /ge95=0 last=2; server:wbd-original-m4:4786 37.076% /ge95=0 last=2; client:wbd-v4-shared-t:4770 7.504% /ge95=0 last=0; client:wbd-original-m4:4796 12.252% /ge95=0 last=0; client:wbd-original-m4:4797 76.882% /ge95=0 last=0. App TCP worker tcp-client 3.605/5.000%; tcp-origin 11.076/17.001%.
- x64 Fixed6/down/0: server:wbd-original-m4:4694 10.765% /ge95=0 last=2; server:wbd-original-m4:4695 79.966% /ge95=0 last=2; client:wbd-v4-shared-t:4679 1.975% /ge95=0 last=0; client:wbd-original-m4:4705 26.429% /ge95=0 last=0; client:wbd-original-m4:4706 32.723% /ge95=0 last=0. App TCP worker tcp-client 6.798/18.000%; tcp-origin 4.092/6.000%.
- x64 Fixed6/down/1: server:wbd-original-m4:3991 11.134% /ge95=0 last=2; server:wbd-original-m4:3992 81.244% /ge95=0 last=2; client:wbd-v4-shared-t:3976 2.109% /ge95=0 last=0; client:wbd-original-m4:4002 26.992% /ge95=0 last=0; client:wbd-original-m4:4003 33.681% /ge95=0 last=0. App TCP worker tcp-client 7.109/18.000%; tcp-origin 4.109/6.000%.
- x64 Fixed6/up/0: server:wbd-original-m4:2527 22.546% /ge95=0 last=2; server:wbd-original-m4:2528 37.025% /ge95=0 last=2; client:wbd-v4-shared-t:2512 7.487% /ge95=0 last=0; client:wbd-original-m4:2538 12.210% /ge95=0 last=0; client:wbd-original-m4:2539 76.798% /ge95=0 last=0. App TCP worker tcp-client 3.580/5.000%; tcp-origin 11.126/17.000%.
- x64 Fixed6/up/1: server:wbd-original-m4:3226 22.336% /ge95=0 last=2; server:wbd-original-m4:3227 36.950% /ge95=0 last=2; client:wbd-v4-shared-t:3211 7.521% /ge95=0 last=0; client:wbd-original-m4:3237 12.277% /ge95=0 last=0; client:wbd-original-m4:3238 76.504% /ge95=0 last=0. App TCP worker tcp-client 3.571/5.000%; tcp-origin 11.244/17.000%.
- x64 Off/down/0: server:wbd-original-m4:3213 5.983% /ge95=0 last=2; server:wbd-original-m4:3214 50.874% /ge95=0 last=2; client:wbd-v4-shared-t:3198 1.059% /ge95=0 last=0; client:wbd-original-m4:3222 12.118% /ge95=0 last=0; client:wbd-original-m4:3223 20.630% /ge95=0 last=0. App TCP worker tcp-client 4.025/10.000%; tcp-origin 4.109/9.000%.
- x64 Off/down/1: server:wbd-original-m4:2478 6.874% /ge95=0 last=2; server:wbd-original-m4:2479 72.109% /ge95=0 last=2; client:wbd-v4-shared-t:2463 1.529% /ge95=0 last=0; client:wbd-original-m4:2489 16.824% /ge95=0 last=0; client:wbd-original-m4:2490 26.109% /ge95=0 last=0. App TCP worker tcp-client 6.479/11.000%; tcp-origin 5.714/8.000%.
- x64 Off/up/0: server:wbd-original-m4:3920 13.000% /ge95=0 last=2; server:wbd-original-m4:3921 21.134% /ge95=0 last=2; client:wbd-v4-shared-t:3906 8.563% /ge95=0 last=0; client:wbd-original-m4:3932 5.496% /ge95=0 last=0; client:wbd-original-m4:3933 62.328% /ge95=0 last=0. App TCP worker tcp-client 4.630/8.000%; tcp-origin 5.748/11.000%.
- x64 Off/up/1: server:wbd-original-m4:4600 14.613% /ge95=0 last=2; server:wbd-original-m4:4601 22.924% /ge95=0 last=2; client:wbd-v4-shared-t:4585 9.109% /ge95=0 last=0; client:wbd-original-m4:4609 6.227% /ge95=0 last=0; client:wbd-original-m4:4610 68.462% /ge95=0 last=0. App TCP worker tcp-client 4.866/7.000%; tcp-origin 7.403/13.000%.