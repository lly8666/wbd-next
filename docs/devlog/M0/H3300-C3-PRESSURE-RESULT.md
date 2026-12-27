# H3300 C3 mature-peak pressure feedback: final controlled qualification

2026-12-27 UTC. Clean immutable product 5c41ee6eab1021f3866500f88b4e168e3ff5132e tree69ab96830e9f28a2bcd8b84d397436ea994fca0c. C3 changes only Conn mature peak/qualified direction logic from C2; original first DATA-only control and reuse of standard ACK/RTO/TLP/FIN path unchanged. [52069055717](https://github.com/lly8666/wbd-next/actions/runs/52069055717) dual ISA native no-probe release PASS, nine named H3300 Conn tests original two revised + C2 four + C3 three, original H3299/H3286/Conn/mailbox regressions, inherited black-hole exception exactly guarded from old independently-proven receipt. Native x6417960117334 sha256:b17598baafe240cca450de7c7ec488f2c080df25d33bce362364ca980a29b9af; ARM17959668412 sha256:b0b1f8cb31f657c908ba0090fc027422e007083118c2a8778bf1653422f66858. Unit archives17960575204/17960217035. [x64 52069934521](https://github.com/lly8666/wbd-next/actions/runs/52069934521) [ARM 52070013815](https://github.com/lly8666/wbd-next/actions/runs/52070013815) 4/4 jobs and 8/8 actual arms green, 32/32 bulk TCP exact SHA/EOF, short exact, UDP/ping and true owned Stop0/cleanup; original Fixed6 GE20 RTT400ms 120s 2+2 unlimited TCP, normal flow-fair, default H3271 both, H3299 explicit0 both. C3 both explicit0 vs client1/server0; crossed order same runner, native process single core each. No repeated legs or additional tests after this final matrix.

## Actual raw artifact receipts (GitHub API SHA256 digest; read-only extracted contents)
- h3300-x64-c3-b: 17959924351, sha256:9424f433c9b96cdaaeea0e1a043b49c60b6d50ac22152bb8b69ccd150f2230bc
- h3300-x64-c3-a: 17959564857, sha256:889252151498458a6996632fab777c03a88fecda4f9263ff0e1d59aa09fc1c6e
- h3300-arm-c3-b: 17960301579, sha256:08393079dfde0a10811bf78b42c05c917f06a8a838eb326d7d681f16f79a34ad
- h3300-arm-c3-a: 17959954494, sha256:8e0a99c7983e57da7367b09f7df3b68025e210ab75e81f3c3441c46b3d1cd1a6

## Total business and quality

Logical retry den = bytes_retrans/(bytes_sent−bytes_retrans), actual lifetime Conn STOP, not outer FEC/h3299 extra. Throughput formal window; low UDP each 6000 offers; short P99 based on 8 true transactions.

|pair arm|UP/DOWN/total Mbps|UP/DOWN retx %|UP/DOWN retx count|UP/DOWN RTO|small UDP miss UP/DOWN|large UDP miss UP/DOWN|short ≤2s/8; P99 ms|ping received/sent; P99 ms|
|---|---|---|---|---|---|---|---|---|
|h3300-arm-c3-a 00-0|268.728/328.577/597.306|0.0205/5.1506|627/193070|0/0|13/7|9/7|8; 840.9|290/292; 435|
|h3300-arm-c3-a 01-1|280.429/320.398/600.827|0.0219/4.4743|700/163366|5/0|15/6|3/5|8; 840.9|290/291; 821|
|h3300-arm-c3-b 00-1|154.625/156.254/310.879|0.0330/3.4871|585/62575|2/2|15/9|7/15|8; 859.0|290/290; 425|
|h3300-arm-c3-b 01-0|131.799/204.800/336.599|0.0435/5.7801|656/135295|0/1|11/9|9/10|8; 888.6|290/294; 425|
|h3300-x64-c3-a 00-0|248.673/289.226/537.899|0.1614/4.5105|4561/148651|2/1|14/6|10/16|8; 820.7|290/293; 440|
|h3300-x64-c3-a 01-1|275.613/223.814/499.427|0.0432/3.9973|1358/101945|1/1|17/9|6/26|8; 871.4|290/292; 424|
|h3300-x64-c3-b 00-1|183.067/173.955/357.022|0.0716/3.1682|1493/62690|0/2|16/4|4/11|8; 877.0|290/294; 424|
|h3300-x64-c3-b 01-0|163.996/209.974/373.970|0.0458/4.8349|857/116326|0/0|7/18|6/5|8; 845.8|290/292; 829|

## Individual flows (UP0,UP1,DOWN2,DOWN3)

|pair arm|per-flow Mbps|maximum gap ms|zero receive formal seconds|
|---|---|---|---|
|h3300-arm-c3-a 00-0|134.926/133.802/168.351/160.226|892.3/894.6/867.7/836.2|0/0/0/0|
|h3300-arm-c3-a 01-1|140.785/139.645/166.140/154.258|1017.8/1233.2/856.0/869.4|0/0/0/0|
|h3300-arm-c3-b 00-1|76.234/78.391/70.673/85.580|1310.9/895.5/1046.4/1045.9|0/0/0/0|
|h3300-arm-c3-b 01-0|65.441/66.358/101.821/102.979|932.1/999.8/1003.9/908.3|0/0/0/0|
|h3300-x64-c3-a 00-0|125.037/123.636/141.628/147.598|1010.0/901.5/998.1/875.0|0/0/0/0|
|h3300-x64-c3-a 01-1|132.709/142.904/111.891/111.923|880.5/945.8/1006.4/1043.8|0/0/0/0|
|h3300-x64-c3-b 00-1|97.003/86.063/84.593/89.362|893.9/860.1/1065.8/1003.9|0/0/0/0|
|h3300-x64-c3-b 01-0|81.307/82.688/98.678/111.296|936.9/920.1/851.0/864.8|0/0/0/0|

## FEC→Middle admission boundary

|pair arm|server FEC source copied|client system+recovered|source delta (%)|server DATA/ACK generated|client DATA/ACK input|DATA delta|client Middle early/hard|client Local/UDP refused|server Middle early/hard|
|---|---:|---|---|---|---|---:|---|---|---|
|h3300-arm-c3-a 00-0|4936192|3948634+986321=4934955|1237 (0.0251%)|3941592/965289|3748951/923671|192641|233111/0|113/0|0/0|
|h3300-arm-c3-a 01-1|4835530|3867807+966527=4834334|1196 (0.0247%)|3814838/991374|3652010/949627|162828|203456/0|170/0|0/0|
|h3300-arm-c3-b 00-1|2473810|1978192+494900=2473092|718 (0.0290%)|1857030/587462|1795188/574689|61842|74002/0|2/0|0/0|
|h3300-arm-c3-b 01-0|2972046|2377375+593964=2971339|707 (0.0238%)|2475848/466884|2341124/443851|134724|157134/0|73/0|0/0|
|h3300-x64-c3-a 00-0|4062010|3250454+810262=4060716|1294 (0.0319%)|3444370/588343|3299290/566820|145080|165372/0|49/0|4503/0|
|h3300-x64-c3-a 01-1|3456627|2765913+689455=3455368|1259 (0.0364%)|2652301/775021|2551142/757856|101159|117193/0|84/0|126/0|
|h3300-x64-c3-b 00-1|2626278|2100638+524323=2624961|1317 (0.0501%)|2041478/555492|1979482/545412|61996|70846/0|41/0|474/0|
|h3300-x64-c3-b 01-0|3125848|2502270+622302=3124572|1276 (0.0408%)|2522464/574059|2406733/552496|115731|136116/0|48/0|0/0|

## Actual C3 pressure and maturity receipts

|candidate arm|samples/high/peakMiddle/refusalDelta/admittedDelta/activePeak/lastActive|short no cap|
|---|---|---|
|h3300-arm-c3-a|1649/212/977/203456/4601672/4/0|8/8|
|h3300-arm-c3-b|1645/170/980/74002/2369915/4/0|8/8|
|h3300-x64-c3-a|1629/180/982/117193/3309034/4/0|8/8|
|h3300-x64-c3-b|1634/152/981/70846/2524923/4/0|8/8|

|candidate|flow|first/min/last cap bytes|epochs/high/RTT µs|max directional active epochs|mature peak BDP bytes|max directional original/unique bytes|max TX delivered bytes|
|---|---|---|---|---:|---:|---:|---:|
|h3300-arm-c3-a|UP0|9671448, 6939809, 13248430|320/133/403820|236|11814429|2111861021|2111855729|
|h3300-arm-c3-a|UP1|9431520, 6844513, 18224662|320/132/404939|236|10580752|2097579456|2088740493|
|h3300-arm-c3-a|DOWN2|1644778, 1541980, 2605207|744/173/400353|170|2058436|77440774|—|
|h3300-arm-c3-a|DOWN3|710999, 666562, 2951341|736/173/403544|161|2331925|70423165|—|
|h3300-arm-c3-b|UP0|4391243, 3663079, 9728973|323/98/405251|239|6910578|1147656955|1147651663|
|h3300-arm-c3-b|UP1|4843177, 3745139, 8039946|323/98/405544|237|6776054|1181759672|1177777442|
|h3300-arm-c3-b|DOWN2|1613468, 1512627, 2795236|318/103/412245|132|2233667|77897721|—|
|h3300-arm-c3-b|DOWN3|2156694, 1665997, 2698911|327/105/403722|136|2156694|75977949|—|
|h3300-x64-c3-a|UP0|5955828, 5299309, 12644592|330/117/403433|236|11519632|1996393798|1990915255|
|h3300-x64-c3-a|UP1|9566765, 7076686, 12809067|325/113/406068|238|11385838|2143894914|2136061431|
|h3300-x64-c3-a|DOWN2|1776738, 1561587, 3121689|354/120/400951|130|2630954|80569143|—|
|h3300-x64-c3-a|DOWN3|2110856, 1855245, 3193713|355/118/400964|136|2691656|83510944|—|
|h3300-x64-c3-b|UP0|5147240, 4039112, 11633843|325/96/404157|234|11633843|1459892527|1454492041|
|h3300-x64-c3-b|UP1|5794192, 4417668, 13347833|330/91/401910|235|7576315|1293421717|1286863606|
|h3300-x64-c3-b|DOWN2|2053373, 1804724, 4441631|329/98/403330|132|2100916|76909242|—|
|h3300-x64-c3-b|DOWN3|1806570, 1587807, 4354482|329/98/403284|134|2059695|77411867|—|

The maxima are lifetime peak witnesses even where true-idle cleared current state before STOP. A cap history may have multiple separate qualified periods, so global minimum is not asserted to equal two thirds of global lifetime peak. No temporary startup-zero floor in x64 tested RX, min1.56–1.85MB, ARM minimum0.667–1.67MB; C2 baseline 170880 bytes floor was removed, but actual feedback still does not meet retry or symmetry targets.

## CPU & actual wire

|pair arm|client/server proc CPU cores|client/server s per delivered total GiB|client/server pinned core busy %, ≥95%/119|client/server WAN TX bytes|client/server AF_PACKET drops|
|---|---|---|---|---|---|
|h3300-arm-c3-a 00-0|0.912/0.890|12.977/12.668|0:91.77% 85/119/1:89.94% 82/119|10564734251/13642434579|1500/0|
|h3300-arm-c3-a 01-1|0.927/0.884|13.119/12.508|0:93.32% 88/119/1:89.42% 76/119|11028144645/13181611465|1326/0|
|h3300-arm-c3-b 00-1|0.922/0.825|25.170/22.519|0:93.15% 82/119/1:84.53% 37/119|6219871892/6592623426|0/0|
|h3300-arm-c3-b 01-0|0.911/0.891|22.994/22.470|0:91.89% 90/119/1:90.09% 82/119|5342651445/8559544977|0/0|
|h3300-x64-c3-a 00-0|0.900/0.850|14.227/13.434|0:91.04% 80/119/1:86.75% 44/119|9799897661/11826826885|0/0|
|h3300-x64-c3-a 01-1|0.878/0.757|14.953/12.881|0:89.26% 57/119/1:78.04% 27/119|10777211882/9258885194|0/0|
|h3300-x64-c3-b 00-1|0.914/0.804|21.738/19.117|0:92.53% 85/119/2:82.94% 42/119|7247800029/7181696281|31/0|
|h3300-x64-c3-b 01-0|0.913/0.886|20.735/20.128|0:92.15% 95/119/2:90.1% 79/119|6543188889/8761036334|77/0|

## Final disposition
- x64-a DOWN 289.23→223.81M (77.4% retained), retx4.511→3.997%, refusal165372→117193, total −7.15%; x64-b DOWN209.97→173.96M (82.8%), retx4.835→3.168%, refusal136116→70846, total −4.53%. ARM-a DOWN328.58→320.40M (97.5%), retx5.151→4.474%, refusal233111→203456, total +0.59%; ARM-b DOWN204.80→156.25M (76.3%), retx5.780→3.487%, refusal157134→74002, total −7.64%. All four retry outcomes still >3%. UP improved all, not evidence of symmetric full fix; some RTO counts worse even though all 32 bulk flows SHA/EOF exact.
- C3 maturity works (true real peak/epochs and substantial cap), eliminates C2 massive directional throttle in some samples, but it cannot satisfy both down retry near1% and directional throughput preservation on the one-core regime. Keep optional candidates off; no broad default or two-end confirmation. Causal baseline already established what a second independent CPU lane can remove. No further blind parameter sweeps from this qualification.

```feature-impact
{"kind":"none","ids":[],"reason":"Record final actual C3 crossed qualification and negative selection evidence only."}
```
