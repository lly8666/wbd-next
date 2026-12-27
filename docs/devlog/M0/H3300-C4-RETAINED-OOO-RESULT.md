# H3300 C4 retained out-of-order receive measurement repair — final crossed result

2026-12-27 UTC. C4 changes only experimental C3 estimator from in-order bytes_received (misses OFO insert/merge) to nondecreasing actual RecvBuf retained_progress (unique bytes incl OFO/consumed). No pressure-policy parameter change; existing C3 cap STOP log name retained. Clean final exact source cba0e8e6bdcd8df673c006b85af4e2bc68c9143a tree42a4e57c7307f31d2e1f9fcc1590df88a8b1415a. Initial preliminary 53e8e1e69d3d9346432643cf4f82fd037af4eb23 build [52070833768](https://github.com/lly8666/wbd-next/actions/runs/52070833768) obsolete before business because old two pressure tests directly injected stats instead of actual buffer; intermediate cf9e9b8a539305c8cd3eafa4aff7f430b595300c [52070947917](https://github.com/lly8666/wbd-next/actions/runs/52070947917) both ISA actual 233 conn pass, one new OFO test correctly failed (4096-byte range after offset100 in original 4096 buffer retained3996 rather than requested4096). Parent adjusted test only to valid 1024-byte OFO directly inserted at offset100, explicit actual receive capacity≥1124, duplicate does not add bytes, head merge adds exactly100; product source unchanged from cf9e. No preliminary business, no skipping new regression, no weakening product correctness.
Final exact [52071333390](https://github.com/lly8666/wbd-next/actions/runs/52071333390) dual ISA 2/2 native no-probe release PASS, all10 H3300 named tests and original H3299/H3286/Conn/mailbox regression, known baseline black-hole independent guard unchanged. Native x6417960199451 SHA2565904a6d325c57f220d86304da28ae2511c4de31841369319f4d70a479b620b9e, ARM17961170727 SHA2569134834bf1ad7249065138e6b6c63703987904dc2374d60414fc408a4c4aa2f4; units17960189227/17960811970.
Actual final [52071918718](https://github.com/lly8666/wbd-next/actions/runs/52071918718), 4/4 crossed same-host pairs, 8/8 formal arms, 32/32 actual independent bulk TCP exact SHA/EOF, true short/UDP/Ping and both Stop0/cleanup. Fixture commit5b94a46f5b8179ba560aced7f3d25a65b2442c3e. 120s RTT400ms GE20 Fixed6 2+2 unlimited TCP, normal flow-fair, H3271 normal defaults both, H3299 explicit0 both, C4 baseline both explicit0 vs client1/server0. Single core each role. No repeat or additional tests after this matrix.

## Raw artifacts (GitHub API SHA256 metadata; read-only extracted archive contents)
- h3300-x64-c4-a: 17961585109, sha256:97ecbe5ea4116ca78c2eda86bcedf2a61ea89a89f7f60b049dcde5d7db000fef
- h3300-arm-c4-b: 17961475235, sha256:69352c62a3badf7fb9ed18acdd6403c7920d4ea2a62461c6a565032732c2c036
- h3300-x64-c4-b: 17960992364, sha256:48b9a7a4dd82f1bf4ab84b797e5841680c390bedfbf1a6d61b9b67dc6c3db8c4
- h3300-arm-c4-a: 17960943161, sha256:bc283c984a950216cb20ceb070139f2e2f160f63215fae7d782133cfa43bbb7b

## Total business and quality
Logical retry = bytes_retrans/(bytes_sent−bytes_retrans), true lifetime Conn STOP, excludes outer FEC and 20ms copies, throughput formal window excludes tail. UDP each 6000 offers.

|pair arm|UP/DOWN/total Mbps|UP/DOWN retx %|UP/DOWN retx count|UP/DOWN RTO|small UDP miss UP/DOWN|large UDP miss UP/DOWN|short ≤2s/8; P99 ms|ping received/sent; P99 ms|
|---|---|---|---|---|---|---|---|---|
|h3300-arm-c4-a 00-0|120.903/189.657/310.561|0.0573/6.7430|790/146219|1/1|12/6|10/9|7; 915.9|290/293; 425|
|h3300-arm-c4-a 01-1|142.538/148.308/290.847|0.0434/3.6755|705/62498|0/0|16/6|2/18|8; 848.4|290/290; 426|
|h3300-arm-c4-b 00-1|156.046/147.105/303.151|0.0400/2.9701|713/49979|0/3|18/4|2/20|8; 840.8|290/293; 420|
|h3300-arm-c4-b 01-0|143.806/203.669/347.475|0.0372/4.7479|612/110090|0/0|3/5|14/3|8; 839.3|290/292; 428|
|h3300-x64-c4-a 00-0|135.383/174.728/310.111|0.0663/4.2753|1028/85642|1/1|13/9|6/12|8; 849.9|290/290; 439|
|h3300-x64-c4-a 01-1|147.822/147.030/294.852|0.0489/3.6857|825/62252|0/0|18/10|3/17|8; 842.2|290/297; 426|
|h3300-x64-c4-b 00-1|306.741/233.248/539.989|0.0280/3.0589|983/81908|0/1|21/6|5/24|8; 828.3|290/295; 426|
|h3300-x64-c4-b 01-0|249.388/309.916/559.304|0.0568/5.7778|1619/205091|0/1|13/11|12/4|8; 865.7|290/294; 424|

## Separate real flows (UP0,UP1,DOWN2,DOWN3)

|pair arm|per-flow Mbps|maximum receive gap ms|zero receive formal seconds|
|---|---|---|---|
|h3300-arm-c4-a 00-0|60.657/60.246/87.653/102.004|928.6/917.9/921.0/901.5|0/0/0/0|
|h3300-arm-c4-a 01-1|70.978/71.560/64.171/84.138|863.1/872.0/1328.3/928.3|0/0/0/0|
|h3300-arm-c4-b 00-1|69.050/86.996/75.005/72.100|895.4/894.6/1026.4/1010.1|0/0/0/0|
|h3300-arm-c4-b 01-0|72.187/71.619/88.276/115.393|918.6/919.1/960.1/912.2|0/0/0/0|
|h3300-x64-c4-a 00-0|66.231/69.152/92.415/82.313|1018.3/918.4/885.5/1048.7|0/0/0/0|
|h3300-x64-c4-a 01-1|76.525/71.297/69.339/77.691|884.7/868.7/873.1/1122.6|0/0/0/1|
|h3300-x64-c4-b 00-1|162.302/144.439/130.628/102.620|858.1/842.8/1053.1/966.1|0/0/0/0|
|h3300-x64-c4-b 01-0|125.317/124.071/139.821/170.095|884.4/874.7/1019.3/923.6|0/0/0/0|

## FEC→Middle admission boundary

|pair arm|server FEC source copied|client system+recovered|source delta (%)|server DATA/ACK generated|client DATA/ACK input|DATA delta|client Middle early/hard|client Local/UDP refused|server Middle early/hard|
|---|---:|---|---|---|---|---:|---|---|---|
|h3300-arm-c4-a 00-0|2760444|2208360+551115=2759475|969 (0.0351%)|2314633/416497|2169109/393103|145524|168025/0|14/0|0/0|
|h3300-arm-c4-a 01-1|2307331|1844863+461699=2306562|769 (0.0333%)|1762893/515122|1701287/503297|61606|72758/0|5/0|0/0|
|h3300-arm-c4-b 00-1|2292256|1834530+456942=2291472|784 (0.0342%)|1732662/530273|1683566/521361|49096|57329/0|3/0|0/0|
|h3300-arm-c4-b 01-0|2988783|2391325+596809=2988134|649 (0.0217%)|2428846/530618|2319327/509010|109519|130557/0|10/0|0/0|
|h3300-x64-c4-a 00-0|2545256|2035173+509417=2544590|666 (0.0262%)|2088893/427051|2003791/410049|85102|101540/0|10/0|0/0|
|h3300-x64-c4-a 01-1|2315876|1854290+460830=2315120|756 (0.0326%)|1751338/535221|1689867/520712|61471|75336/0|0/0|0/0|
|h3300-x64-c4-b 00-1|3719180|2977529+740503=3718032|1148 (0.0309%)|2758939/930926|2678094/915930|80845|94796/0|104/0|0/0|
|h3300-x64-c4-b 01-0|4417959|3534300+882671=4416971|988 (0.0224%)|3754699/633943|3550284/606831|204415|230606/0|64/0|104/0|

## Actual C4 maturity & cap receipt (C3 log name; measurement corrected)

|candidate arm|samples/high/peakMiddle/refusalDelta/admittedDelta/activePeak/lastActive|short no cap|
|---|---|---|
|h3300-arm-c4-a|1649/185/981/72758/2204617/4/0|8/8|
|h3300-arm-c4-b|1634/158/983/57329/2204966/4/0|8/8|
|h3300-x64-c4-a|1633/163/984/75336/2210610/4/0|8/8|
|h3300-x64-c4-b|1643/170/981/94796/3594062/4/0|8/8|

|candidate|flow|first/min/last cap bytes|epochs/high/RTT µs|max directional active epochs|mature peak BDP bytes|max directional original/unique bytes|max TX delivered bytes|
|---|---|---|---|---:|---:|---:|---:|
|h3300-arm-c4-a|UP0|5080233, 4047805, 9895077|328/108/405005|239|5961995|1066627174|1063217803|
|h3300-arm-c4-a|UP1|5620640, 4006249, 21812505|326/103/406298|239|6009374|1081529080|1081022371|
|h3300-arm-c4-a|DOWN2|3820577, 3820577, 17487311|328/112/404329|223|8231627|970994932|—|
|h3300-arm-c4-a|DOWN3|4890117, 4765776, 14648690|326/113/407142|227|10112137|1270457755|—|
|h3300-arm-c4-b|UP0|2550102, 2550102, 6842423|331/101/401888|234|5832282|1035309154|1031453932|
|h3300-arm-c4-b|UP1|8129676, 6821984, 8279359|324/98/408010|235|8468501|1305447550|1301782840|
|h3300-arm-c4-b|DOWN2|3699337, 3699337, 11239500|332/95/402909|232|8074195|1134951125|—|
|h3300-arm-c4-b|DOWN3|3609290, 3496500, 9437404|332/95/402909|226|6779612|1090972500|—|
|h3300-x64-c4-a|UP0|5019814, 4572015, 6781005|323/110/409410|237|6858023|1149792631|1146236407|
|h3300-x64-c4-a|UP1|4011149, 3264478, 5678457|321/99/403875|237|5742952|1076901226|1073243131|
|h3300-x64-c4-a|DOWN2|4967953, 3845627, 6191383|329/107/403463|228|6469088|1054074211|—|
|h3300-x64-c4-a|DOWN3|2654710, 2654710, 7537595|329/111/403499|225|7623207|1176220747|—|
|h3300-x64-c4-b|UP0|13815158, 10671883, 26770178|328/108/404664|235|13815158|2445792453|2435220360|
|h3300-x64-c4-b|UP1|7224878, 6999101, 10601769|330/110/407318|239|9030664|2184321951|2175371856|
|h3300-x64-c4-b|DOWN2|6940873, 6940873, 31457783|337/113/403445|238|14594361|1985303925|—|
|h3300-x64-c4-b|DOWN3|7493987, 7493987, 22199164|339/113/401637|225|11586337|1556022666|—|

The true unique receipt per downflow now 0.971–1.985GB instead of prior ~70–83MB undercount; mature RX peak 6.47–14.59MB instead of prior 2.06–2.69MB. These are observed mature-window maxima, not exact complete flow byte total if idle reset prior to Drop, nor guarantee cap always relates to final global max. Thus independently verified critical estimator correction, distinct from performance tuning.

## CPU & actual wire

|pair arm|client/server proc CPU cores|client/server s per delivered total GiB|client/server pinned core busy %, ≥95%/119|client/server WAN TX bytes|client/server AF_PACKET drops|
|---|---|---|---|---|---|
|h3300-arm-c4-a 00-0|0.916/0.887|25.039/24.258|0:92.36% 97/119/1:89.91% 84/119|4924778197/8059128227|0/0|
|h3300-arm-c4-a 01-1|0.928/0.803|27.076/23.432|0:93.75% 85/119/1:82.8% 26/119|5748656668/6243908707|0/0|
|h3300-arm-c4-b 00-1|0.935/0.806|26.188/22.566|0:94.28% 93/119/1:82.8% 31/119|6235146433/6113534596|0/0|
|h3300-arm-c4-b 01-0|0.925/0.902|22.619/22.040|0:93.34% 95/119/1:91.27% 85/119|5802135722/8444231643|0/0|
|h3300-x64-c4-a 00-0|0.912/0.869|24.970/23.792|0:92.39% 97/119/2:88.87% 70/119|5478522749/7272571059|190/0|
|h3300-x64-c4-a 01-1|0.917/0.818|26.400/23.557|0:93.13% 87/119/2:84.45% 46/119|5924797392/6180597892|0/0|
|h3300-x64-c4-b 00-1|0.911/0.757|14.345/11.912|0:92.25% 75/119/1:78.3% 7/119|12028902757/9702661680|0/0|
|h3300-x64-c4-b 01-0|0.891/0.860|13.540/13.078|0:90.06% 74/119/1:87.56% 53/119|9852291912/12841920416|0/0|

## Final selection
x64a DOWN retained84.1%, total −4.9%, retry4.275→3.686%; x64b DOWN75.3%, total −3.5%, retry5.778→3.059%; ARMa DOWN78.2%, total −6.35%, retry6.743→3.675%; ARMb DOWN72.2%, total −12.8%, retry4.748→2.970%. All four UP gains, but none preserves enough downstream throughput while bringing logical retry near1%; client ingress refusal improved but still 57k–95k packets. Real corrected maturity not enough to solve one-core service asymmetry. **Keep C4 (and predecessors) experimental OFF; no further repetitive parameter sweep, no two-end/default verification.** The causal baseline independent client additional physical CPU removes almost all excessive rejection and yields >12% aggregate throughput gain but observed direction redistribution, as previously documented. No release promotion. 

```feature-impact
{"kind":"none","ids":[],"reason":"Record final C4 real estimator-repair and negative engineering qualification without default selection."}
```
