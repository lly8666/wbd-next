# H3300 initial B1/B2 and C candidates — actual matched Linux pressure results

2026-12-27 UTC. These candidates are independently frozen, no shared product changes selected by this report. B1/B2 exact source d32e5b35cab2932b79e1a1fb199f9f0025818a79 tree94eca9cf97451ec6d382bab41b00cd9a782f613c, [52064991363](https://github.com/lly8666/wbd-next/actions/runs/52064991363) two no-probe native ISA builds, new tests ready_middle_run_delivers_same_flow_without_consuming_following_control, native_ready_data_key_excludes_control_and_other_flow, h3300_fec_rx_reuses_ready_delivery_storage_and_preserves_receipts, original H3299/Conn/H3286/mailbox regression checks. Native artifact x6417957569719 / ARM17957623470, units17958252802/17957783085. C-only exact c93dbe12b8ab6517d5d193aca5d848a407e7a993 tree d5e5bc3c862d1c48f10ec28cd0ac9f39b8b03de5, [52065092192](https://github.com/lly8666/wbd-next/actions/runs/52065092192) two native builds, new pressure_future_edge_only_and_short_flow_excluded and pressure_cap_changes_at_most_once_per_rtt_and_bounded_reduction plus original regression. Native artifacts17957833788/17958053314, units17958118708/17958422030. Both source manifest and no-probe exports verified. Known identical inherited black-hole test exception is guarded exactly by original H3299 independent baseline receipts.

Actual business: x64 B [52065704050](https://github.com/lly8666/wbd-next/actions/runs/52065704050), ARM B [52065839536](https://github.com/lly8666/wbd-next/actions/runs/52065839536), x64 C [52065704102](https://github.com/lly8666/wbd-next/actions/runs/52065704102), ARM C [52065904131](https://github.com/lly8666/wbd-next/actions/runs/52065904131). All eight jobs green, 17/17 formal legs, 68/68 independent TCP payload SHA/EOF, owned Stop0 both sides, cleanup, real UDP/short/ping and per-core CPU evidence. No unformed or repeated actual legs.

120s 2+2 TCP unlimited, RTT400ms GE20 Fixed6 flow-fair, original H3271 defaults on both sides, H3299 explicit0 observation both (no extra copies). B1 and B2 both default-off, actual experimental ON only client; B12 x64 three arms 0 baseline both off→2 B2 only→1 B1+B2, ARM B12 reverse 1→0; B1 0→1 only B1. C separate build, one endpoint control [both0 vs client1/server0], crossed order a/b. Actual native env and candidate startup/stop witnesses retained. No independent physical extra CPU here, all client/server single-core as original; each pair same runner, no cross-machine level comparison.

## Raw artifact receipts (GitHub API SHA256 archive digests; contents extracted)
- h3300-x64-c-b: 17958567715, sha256:c8178ecb3cc3093120d3e40605a63d774b447bc000074176cd0887d1a76fe7ce
- h3300-x64-c-a: 17958138686, sha256:220e82689465cb2d968e4f0d1a59d45606ecd7e1a17a2db96b112dd6cb306844
- h3300-x64-b1: 17958094925, sha256:6e729340357574981e7a4f4d2b9c00c05d369a28705633ffb6801978a787906c
- h3300-arm-b12: 17959050930, sha256:0a63a5222806f91f1f111254a64de380fa6ea773184589ff4191aa0ab8b8a21a
- h3300-arm-b1: 17958950780, sha256:fdba255c0409a9d381351cccc27b1c8f4ee243e2a0cfcdbdf419403bed392e79
- h3300-arm-c-a: 17958497795, sha256:45deed4643acfa20153da2f7e98a7e947b8a89e42f15bdc392e56c1339e98cfa
- h3300-arm-c-b: 17958448783, sha256:5347110c45a21a440be16ac0b07ece88743fdf85ff7ac132f024c4f2fcc775b1
- h3300-x64-b12: 17958822005, sha256:9f6bb97f8d5962b96ef93fe38f744f0270cd6f1edc8c4b70c3b0647d37b820aa

## Total business and quality

Logical retx rate = bytes_retrans/(bytes_sent−bytes_retrans), real Conn STOP cumulative bytes, not external wire FEC or H3299 copied bytes; throughput formal window, tail excluded. RTO and count separately. All 4 voice UDP types offered 6000, received calculated as offered−missing. Short P99 based on 8 exact transactions, not general web proxy. Ping true observed count and P99.

|pair arm|UP/DOWN/total Mbps|UP/DOWN retx %|UP/DOWN count|UP/DOWN RTO|UP/DOWN small UDP missing|UP/DOWN large UDP missing|short ≤2s/8, P99 ms|ping received/sent, P99 ms|
|---|---|---|---|---|---|---|---|---|
|h3300-arm-b1 00-0|250.325/315.586/565.911|0.0407/6.1361|1158/220276|0/1|6/6|3/10|8, 837.7|290/294, 425|
|h3300-arm-b1 01-1|242.024/317.721/559.745|0.2341/5.5094|6489/200090|0/1|18/13|16/12|8, 859.9|290/293, 426|
|h3300-arm-b12 00-1|137.524/197.263/334.787|0.0410/4.6307|643/104321|0/0|7/6|8/9|8, 884.4|290/291, 426|
|h3300-arm-b12 01-0|131.836/204.741/336.577|0.0481/5.9265|725/140038|0/0|5/5|4/6|8, 840.6|290/294, 432|
|h3300-arm-c-a 00-0|140.119/214.866/354.984|0.0590/5.9616|941/146842|2/0|3/4|10/3|8, 869.9|290/295, 425|
|h3300-arm-c-a 01-1|175.390/127.572/302.961|0.0309/1.7689|617/25719|0/1|10/10|3/10|8, 831.3|290/295, 438|
|h3300-arm-c-b 00-1|168.694/142.285/310.979|0.0301/2.3259|581/37935|0/3|17/10|8/18|8, 812.6|290/293, 426|
|h3300-arm-c-b 01-0|128.795/204.895/333.690|0.0571/6.0405|837/141616|1/0|7/6|8/7|8, 831.4|290/294, 425|
|h3300-x64-b1 00-0|212.198/288.331/500.529|0.1040/6.1118|2521/201558|2/2|10/13|12/12|8, 881.5|290/291, 483|
|h3300-x64-b1 01-1|220.408/285.020/505.428|0.0612/5.2791|1535/172204|0/0|6/10|6/2|8, 849.2|290/292, 442|
|h3300-x64-b12 00-0|130.151/172.561/302.711|0.1028/4.3748|1524/86197|1/1|8/11|9/9|8, 861.9|290/293, 425|
|h3300-x64-b12 01-2|131.638/175.616/307.254|0.0477/3.5818|715/72047|0/1|12/7|4/10|8, 855.0|290/291, 439|
|h3300-x64-b12 02-1|133.980/166.305/300.285|0.0651/4.2081|992/79937|1/0|13/2|8/7|8, 902.1|290/293, 447|
|h3300-x64-c-a 00-0|199.995/253.409/453.404|0.0698/4.6910|1601/136931|1/0|6/8|7/5|8, 843.6|290/293, 427|
|h3300-x64-c-a 01-1|298.997/86.064/385.061|0.0625/0.5226|2142/5125|0/1|17/13|3/28|8, 828.3|290/296, 426|
|h3300-x64-c-b 00-1|277.346/171.994/449.340|0.0752/1.9890|2373/39381|0/0|22/8|5/18|8, 832.1|290/292, 422|
|h3300-x64-c-b 01-0|214.653/263.510/478.163|0.1186/5.7316|2913/174046|1/3|57/9|55/8|8, 862.5|290/294, 437|

## Individual flows (UP0, UP1, DOWN2, DOWN3), no aggregate hides starved flow

|pair arm|UP0/UP1/DOWN2/DOWN3 Mbps|maximum receive gap per flow ms|zero receive formal seconds per flow|
|---|---|---|---|
|h3300-arm-b1 00-0|125.620/124.706/145.689/169.896|920.6/870.2/937.7/916.8|0/0/0/0|
|h3300-arm-b1 01-1|120.633/121.390/161.717/156.005|944.4/917.5/1011.6/1040.1|0/0/0/0|
|h3300-arm-b12 00-1|68.327/69.198/98.392/98.871|897.6/911.5/1002.9/857.5|0/0/1/0|
|h3300-arm-b12 01-0|66.199/65.637/101.326/103.415|935.6/935.4/862.3/876.3|0/0/0/0|
|h3300-arm-c-a 00-0|57.348/82.770/108.385/106.481|956.0/965.5/964.2/864.6|0/0/0/0|
|h3300-arm-c-a 01-1|88.267/87.123/84.344/43.228|912.6/910.3/867.7/1078.0|0/0/0/1|
|h3300-arm-c-b 00-1|85.988/82.707/75.586/66.699|866.1/855.6/1010.6/872.5|0/0/0/0|
|h3300-arm-c-b 01-0|60.982/67.813/101.537/103.358|1069.6/1487.3/1034.5/854.6|0/1/0/0|
|h3300-x64-b1 00-0|135.439/76.759/153.209/135.122|1252.6/900.6/1202.8/836.6|0/0/0/0|
|h3300-x64-b1 01-1|110.517/109.891/127.780/157.240|912.6/893.3/1196.6/933.5|0/0/1/0|
|h3300-x64-b12 00-0|62.951/67.200/91.941/80.620|1022.8/881.5/1012.4/870.0|0/0/0/0|
|h3300-x64-b12 01-2|66.808/64.830/79.594/96.022|908.0/905.7/871.4/873.3|0/0/0/0|
|h3300-x64-b12 02-1|68.156/65.824/82.006/84.299|932.7/1103.9/866.2/929.4|0/0/0/0|
|h3300-x64-c-a 00-0|100.791/99.204/129.853/123.556|877.2/927.5/856.5/868.8|0/0/0/0|
|h3300-x64-c-a 01-1|154.507/144.490/46.544/39.520|869.7/814.6/1171.1/835.0|0/0/0/0|
|h3300-x64-c-b 00-1|138.739/138.608/86.646/85.348|833.4/928.6/854.9/1073.8|0/0/0/0|
|h3300-x64-c-b 01-0|108.953/105.700/135.621/127.889|1740.1/1729.4/1530.0/2036.7|1/1/1/1|

## Native receive boundary and queue

|pair arm|server FEC source copied|client system+recovered|source delta (%)|server DATA/ACK generated|client DATA/ACK input|DATA delta|client Middle early/hard|client Local/UDP refused|server Middle early/hard|
|---|---:|---|---|---|---|---:|---|---|---|
|h3300-arm-b1 00-0|4647892|3715700+927907=4643607|4285 (0.0922%)|3810159/808411|3590487/774908|219672|248982/0|96/0|279/0|
|h3300-arm-b1 01-1|4655268|3724429+929326=4653755|1513 (0.0325%)|3832056/793921|3632388/754376|199668|237802/0|176/0|1656/0|
|h3300-arm-b12 00-1|2903463|2320906+581854=2902760|703 (0.0242%)|2356940/517208|2253119/494551|103821|125856/0|77/0|0/0|
|h3300-arm-b12 01-0|2976961|2383446+592762=2976208|753 (0.0253%)|2503033/444604|2363465/419055|139568|164421/0|32/0|0/0|
|h3300-arm-c-a 00-0|3120026|2494973+624495=3119468|558 (0.0179%)|2610065/480642|2463661/456566|146404|170005/0|16/0|0/0|
|h3300-arm-c-a 01-1|2158978|1729113+429028=2158141|837 (0.0388%)|1479516/650129|1454313/645609|25203|28980/0|2/0|0/0|
|h3300-arm-c-b 00-1|2346873|1877844+468146=2345990|883 (0.0376%)|1668869/648700|1631774/639550|37095|45484/0|0/0|0/0|
|h3300-arm-c-b 01-0|2945475|2354757+590112=2944869|606 (0.0206%)|2486103/430053|2344951/405425|141152|165262/0|53/0|88/0|
|h3300-x64-b1 00-0|4020319|3213489+804658=4018147|2172 (0.0540%)|3499490/491531|3298555/470876|200935|219525/0|36/0|867/0|
|h3300-x64-b1 01-1|4004392|3199655+801832=4001487|2905 (0.0725%)|3434182/540885|3262736/520749|171446|188750/0|40/0|0/0|
|h3300-x64-b12 00-0|2496215|1997125+498186=2495311|904 (0.0362%)|2056427/410471|1970632/394704|85795|100749/0|2/0|726/0|
|h3300-x64-b12 01-2|2554594|2043011+510694=2553705|889 (0.0348%)|2083503/441776|2011950/429181|71553|83341/0|10/0|0/0|
|h3300-x64-b12 02-1|2443166|1956281+486207=2442488|678 (0.0278%)|1979519/434339|1900058/419899|79461|93309/0|10/0|0/0|
|h3300-x64-c-a 00-0|3567539|2851893+713673=3565566|1973 (0.0553%)|3056033/482181|2919740/466004|136293|150581/0|44/0|0/0|
|h3300-x64-c-a 01-1|1608721|1287468+319946=1607414|1307 (0.0812%)|985673/593729|981045/592668|4628|4505/0|0/0|0/0|
|h3300-x64-c-b 00-1|2628766|2102598+524765=2627363|1403 (0.0534%)|2019189/580268|1980590/574313|38599|43247/0|8/0|0/0|
|h3300-x64-c-b 01-0|3724050|2978552+743834=3722386|1664 (0.0447%)|3210632/484199|3037509/465191|173123|190549/0|40/180|752/0|

## Actual candidate activation, not only compilation

|pair arm|B1 groups/packets/drive_saved/max|B1 packets and drive_saved per actual Middle DATA %|B2 cap/pending|C samples/high/peakMiddle/refusalDelta/activePeak/lastActive|
|---|---|---|---|---|
|h3300-arm-b1 00-0|off|off|off|off|
|h3300-arm-b1 01-1|95885/377369/281484/8|10.389/7.749|off|off|
|h3300-arm-b12 00-1|63289/240712/177423/8|10.684/7.875|16/0|off|
|h3300-arm-b12 01-0|off|off|off|off|
|h3300-arm-c-a 00-0|off|off|off|off|
|h3300-arm-c-a 01-1|off|off|off|1639/99/979/28980/2/0|
|h3300-arm-c-b 00-1|off|off|off|1629/172/983/45484/2/0|
|h3300-arm-c-b 01-0|off|off|off|off|
|h3300-x64-b1 00-0|off|off|off|off|
|h3300-x64-b1 01-1|123259/517811/394552/8|15.870/12.093|off|off|
|h3300-x64-b12 00-0|off|off|off|off|
|h3300-x64-b12 01-2|off|off|16/0|off|
|h3300-x64-b12 02-1|58226/210410/152184/8|11.074/8.009|16/0|off|
|h3300-x64-c-a 00-0|off|off|off|off|
|h3300-x64-c-a 01-1|off|off|off|1650/20/978/4505/2/0|
|h3300-x64-c-b 00-1|off|off|off|1630/129/978/43247/2/0|
|h3300-x64-c-b 01-0|off|off|off|off|

## CPU & actual wire

|pair arm|client/server proc CPU cores|client/server s per delivered total GiB|client/server pinned core busy %, ≥95%/119|client/server WAN TX bytes|client/server AF_PACKET drops|
|---|---|---|---|---|---|
|h3300-arm-b1 00-0|0.923/0.889|13.864/13.362|0:92.9% 90/119/1:89.93% 73/119|9847112356/13132224147|8753/706|
|h3300-arm-b1 01-1|0.904/0.882|13.730/13.405|0:91.1% 87/119/1:89.21% 84/119|9649372426/13167236252|1516/0|
|h3300-arm-b12 00-1|0.913/0.893|23.171/22.662|0:92.22% 91/119/1:90.48% 90/119|5534752302/8202752574|0/0|
|h3300-arm-b12 01-0|0.924/0.905|23.303/22.830|0:92.97% 95/119/1:91.41% 89/119|5348576778/8649980332|74/0|
|h3300-arm-c-a 00-0|0.924/0.906|22.112/21.686|0:93.05% 96/119/1:91.59% 90/119|5669644349/9063608416|0/0|
|h3300-arm-c-a 01-1|0.940/0.777|26.350/21.768|0:94.74% 100/119/1:80.54% 15/119|7018627554/5359060836|0/0|
|h3300-arm-c-b 00-1|0.937/0.808|25.593/22.071|0:94.32% 98/119/1:83.03% 17/119|6735335609/5976463400|0/0|
|h3300-arm-c-b 01-0|0.901/0.889|22.924/22.635|0:90.69% 95/119/1:89.85% 90/119|5226594497/8627938725|0/0|
|h3300-x64-b1 00-0|0.884/0.864|15.017/14.670|0:89.63% 68/119/2:88.08% 64/119|8407387612/11920004395|1945/108|
|h3300-x64-b1 01-1|0.895/0.851|15.047/14.321|0:90.53% 77/119/2:87.03% 46/119|8669237264/11734018961|3713/0|
|h3300-x64-b12 00-0|0.898/0.879|25.191/24.656|0:91.09% 91/119/2:89.5% 90/119|5251661170/7161271405|0/0|
|h3300-x64-b12 01-2|0.924/0.903|25.542/24.959|0:93.62% 92/119/2:91.85% 87/119|5335240114/7307329064|0/0|
|h3300-x64-b12 02-1|0.918/0.882|25.948/24.940|0:93.03% 92/119/2:89.95% 80/119|5417075601/6957442718|0/0|
|h3300-x64-c-a 00-0|0.906/0.886|16.992/16.611|0:91.7% 83/119/2:90.1% 66/119|7945013401/10466737774|134/9|
|h3300-x64-c-a 01-1|0.901/0.589|19.887/12.999|0:91.3% 84/119/2:62.34% 0/119|11636441639/3707357968|41/0|
|h3300-x64-c-b 00-1|0.918/0.712|17.366/13.471|0:92.9% 81/119/2:74.32% 10/119|10835770801/7103049028|0/851|
|h3300-x64-c-b 01-0|0.882/0.851|15.672/15.125|0:90.03% 75/119/2:86.61% 62/119|8489440878/10964400719|552/0|

## Decision for the tested source
- AF_PACKET receive drops differ across B1 pairs (ARM baseline client8753→1516, server706→0; x64 client1945→3713, server108→0), and CPU/RNG/throughput vary; B1 observed comparison cannot isolate every gain or loss from these inherited resource-pressure differences. No need to repeatedly select favorable runner; preserve true mixed data.
- B1 actual client-side same-flow batching covered a minority (hit and drive_saved above), x64 total +0.98%, ARM −1.09%, down retry −0.83/−0.63 percentage points; no broad claim. x64 B2 alone total +1.50%, down retry 4.375→3.582%, B1+B2 total −0.80%, down retry 4.375→4.208%; ARM B12 total −0.53%, down retry 5.926→4.631%. B2 real reuse capacity16 pending0, no automatic broad benefit. None cures receive oversubscription. Unit CPU and UDP tradeoffs vary; retain independent experiments unless selection separately justified.
- C genuine feedback engages in all four tested client legs (two active flows, samples/high/peak/real refusal above). Down retx 4.691→0.523%, 5.732→1.989%, 5.962→1.769%, 6.041→2.326%, refusal dramatic improvement, but down throughput −66/−35/−41/−31% against uplink gain, total −15/−6/−15/−7%. Individual down flows show exactly the penalty; do not default C1. Server CPU lacks saturation after reduced down load, client pinned remains near-saturated; no evidence of universal resource efficiency improvement. Fix future pressure logic must balance both directions, target low retry without unacceptable delivered direction/flow collapse. No H3271 rollback or additional transport retry needed to establish causal point.

```feature-impact
{"kind":"none","ids":[],"reason":"Initial B1/B2/C frozen-source business and counter evidence; no default product selection."}
```
