# H3300 C2 new DATA flight control, client-only exact candidate outcome

2026-12-27 UTC. Immutable clean product 810704c323569c08469e5ef53cb56034b7ff1fb3 tree d7a02627fb139365ec5572f8e695a778b37adb2b, C1 parent. [52067006853](https://github.com/lly8666/wbd-next/actions/runs/52067006853) x64/ARM native no-probe release both PASS; seven H3300 Conn tests (original two, new flight cap/retrans, pipe pending vs SACK/loss, original window+ACK, FIN/RTO/TLP, duplex cap) + original H3299/H3286/Conn/mailbox regressions, inherited black-hole baseline exception pinned and guarded. x64 native17959117771, ARM17958668044, unit17959406558/17959346020. [x64 actual 52067773106](https://github.com/lly8666/wbd-next/actions/runs/52067773106), [ARM actual 52067886719](https://github.com/lly8666/wbd-next/actions/runs/52067886719) four same-host crossed order pairs, 4/4 jobs green, 8/8 actual arms, 32/32 independent TCP exactly SHA/EOF, all short8 exact, UDP/ping true, both Stop0 and cleanup. Original H3271 default both, H3299 explicit0 (no extra), H3300 RX pressure flag explicit0 both in control and client1/server0 candidate. Same Fixed6 GE20 400ms RTT 120s 2+2 unlimited TCP + small/large UDP and actual short/ping, single core both role, ordinary scheduler. No repeat or selection by outcome. All candidate START/STOP witnessed.

## Raw artifacts (GitHub API SHA256 metadata; raw archive contents extracted)
- h3300-x64-c2-b: 17959471267, sha256:d36a99899461562126cd27c59a239449a4e84f27437e8ed2850dac2dd66dce50
- h3300-x64-c2-a: 17958784508, sha256:da307d634c3230dd53b0c26ffeca466140d296381431485f5a4d50be8fe8a62a
- h3300-arm-c2-b: 17959262872, sha256:b88b66377a33256ea2569c23c8942b125cef926ef4fead9f353bde4b71c23e36
- h3300-arm-c2-a: 17958954033, sha256:344b2c8f9ae6e333551dec701968fd456fbab02df99888bdebdf116f412082c7

## Total business and quality

Logical retry denominator bytes_retrans/(bytes_sent−bytes_retrans) at Conn STOP, not outer FEC nor H3299 extra; original payload per direction, throughput in formal window. UDP each 6000 actual offers.

|pair arm|UP/DOWN/total Mbps|UP/DOWN retx %|UP/DOWN retx count|UP/DOWN RTO|small UDP miss UP/DOWN|large UDP miss UP/DOWN|short ≤2s/8; P99 ms|ping received/sent; P99 ms|
|---|---|---|---|---|---|---|---|---|
|h3300-arm-c2-a 00-0|157.743/211.767/369.510|0.1972/4.6609|3539/113136|0/3|8/9|8/9|8; 818.2|290/291; 829|
|h3300-arm-c2-a 01-1|208.652/92.701/301.352|0.0221/1.2555|524/13273|0/2|20/12|4/21|8; 821.6|290/294; 422|
|h3300-arm-c2-b 00-1|181.018/130.019/311.037|0.2551/1.0107|5255/15023|1/1|20/9|21/8|8; 818.1|290/293; 434|
|h3300-arm-c2-b 01-0|148.721/213.898/362.619|0.1809/4.9801|3073/121893|1/0|6/10|2/8|8; 845.2|290/292; 425|
|h3300-x64-c2-a 00-0|169.816/219.229/389.046|0.0666/5.3687|1287/135364|0/1|13/8|4/9|8; 864.8|290/290; 423|
|h3300-x64-c2-a 01-1|212.524/94.487/307.011|0.0418/0.4266|1013/4590|0/2|24/9|7/18|8; 823.2|290/295; 435|
|h3300-x64-c2-b 00-1|212.195/103.561/315.756|0.0325/0.7283|785/8584|0/0|6/5|4/11|8; 828.0|290/290; 425|
|h3300-x64-c2-b 01-0|166.949/213.732/380.681|0.1194/4.5645|2268/112414|1/0|4/8|6/8|8; 1314.1|290/293; 425|

## Individual real flows (UP0,UP1,DOWN2,DOWN3)

|pair arm|per-flow Mbps|maximum gap ms|zero receive formal seconds|
|---|---|---|---|
|h3300-arm-c2-a 00-0|80.777/76.966/105.103/106.663|914.9/921.9/906.8/887.2|0/0/0/0|
|h3300-arm-c2-a 01-1|105.340/103.312/45.333/47.368|820.2/837.6/1009.1/1011.7|0/0/0/0|
|h3300-arm-c2-b 00-1|119.293/61.725/63.367/66.652|1004.8/832.5/899.3/862.5|0/0/0/0|
|h3300-arm-c2-b 01-0|73.585/75.136/108.271/105.627|1013.0/941.9/1067.4/903.2|0/0/0/0|
|h3300-x64-c2-a 00-0|85.972/83.845/105.464/113.765|895.4/893.1/903.5/1026.5|0/0/0/0|
|h3300-x64-c2-a 01-1|100.761/111.763/51.888/42.599|876.1/960.6/1041.1/937.4|0/0/0/0|
|h3300-x64-c2-b 00-1|109.391/102.804/66.554/37.007|837.3/865.3/874.4/849.6|0/0/0/0|
|h3300-x64-c2-b 01-0|83.339/83.610/75.589/138.143|981.8/901.0/930.8/917.3|0/0/0/0|

## FEC to Middle admission boundary

|pair arm|server FEC source copied|client system+recovered|source delta (%)|server DATA/ACK generated|client DATA/ACK input|DATA delta|client Middle early/hard|client Local/UDP refused|server Middle early/hard|
|---|---:|---|---|---|---|---:|---|---|---|
|h3300-arm-c2-a 00-0|3183724|2548790+634423=3183213|511 (0.0161%)|2540581/613828|2427855/588554|112726|137550/0|21/0|3658/0|
|h3300-arm-c2-a 01-1|1901243|1519727+380347=1900074|1169 (0.0615%)|1070123/801798|1057329/798442|12794|15102/0|0/0|0/0|
|h3300-arm-c2-b 00-1|2178760|1744620+433169=2177789|971 (0.0446%)|1501393/648082|1486840/645338|14553|16425/0|0/0|0/0|
|h3300-arm-c2-b 01-0|3140197|2512807+626748=3139555|642 (0.0204%)|2569532/541344|2448159/517437|121373|144704/0|35/0|2874/0|
|h3300-x64-c2-a 00-0|3265578|2610765+653208=3263973|1605 (0.0491%)|2656827/579435|2521959/554408|134868|158370/0|20/0|570/0|
|h3300-x64-c2-a 01-1|1782120|1424592+356568=1781160|960 (0.0539%)|1079762/673067|1075618/671976|4144|4371/0|3/0|0/0|
|h3300-x64-c2-b 00-1|1949103|1560306+387649=1947955|1148 (0.0589%)|1187081/732693|1178936/731510|8145|8263/0|6/0|0/0|
|h3300-x64-c2-b 01-0|3129762|2503874+624800=3128674|1088 (0.0348%)|2575175/525266|2464250/507091|110925|128081/0|8/0|1868/0|

## C2 active cap receipts (bytes, not rate; histories first/min/last; endpoint-at-drop may be uncapped)

|candidate arm|samples/high/peakMiddle/refusalDelta/admittedDelta/activePeak/lastActive|UP0 cap|UP1 cap|DOWN2 cap|DOWN3 cap|short flows no nonzero cap|
|---|---|---|---|---|---|---|
|h3300-arm-c2-a 01-1|1645/28/979/15102/1855805/4/0|4304634, 4304634, 10562808; ep=324/high19/RTTus406774|4536157, 4536157, 9036205; ep=326/high21/RTTus404699|215056, 170880, 36176559; ep=365/high19/RTTus403361|241322, 170880, 56148594; ep=377/high19/RTTus400764|8/8|
|h3300-arm-c2-b 00-1|1658/33/958/16425/2132206/4/0|10733199, 3404349, 46141058; ep=335/high19/RTTus402323|415968, 389970, 47640651; ep=332/high19/RTTus403139|474830, 170880, 66492235; ep=377/high24/RTTus401150|902028, 170880, 8380870; ep=377/high21/RTTus401132|8/8|
|h3300-x64-c2-a 01-1|1624/17/937/4371/1747624/4/0|2613085, 2613085, 64620822; ep=325/high14/RTTus403177|5531527, 4982876, 66779592; ep=317/high14/RTTus404619|497057, 170880, 5571142; ep=349/high12/RTTus401529|426164, 170880, 10155771; ep=350/high13/RTTus401429|8/8|
|h3300-x64-c2-b 00-1|1656/21/975/8263/1910480/4/0|6799454, 4909783, 60881010; ep=331/high14/RTTus406171|5349051, 4133026, 62082141; ep=331/high15/RTTus404886|231349, 170880, 3044838; ep=376/high16/RTTus405157|243174, 170880, 7517440; ep=333/high14/RTTus403194|8/8|

## CPU & actual wire

|pair arm|client/server proc CPU cores|client/server s per delivered total GiB|client/server pinned core busy %, ≥95%/119|client/server WAN TX bytes|client/server AF_PACKET drops|
|---|---|---|---|---|---|
|h3300-arm-c2-a 00-0|0.922/0.899|21.201/20.660|0:93.01% 92/119/1:91.04% 86/119|6347540147/8883397178|0/0|
|h3300-arm-c2-a 01-1|0.920/0.725|25.925/20.411|0:92.95% 86/119/1:75.57% 10/119|8192096428/4010981694|0/0|
|h3300-arm-c2-b 00-1|0.881/0.740|24.061/20.202|0:89.24% 75/119/1:76.58% 14/119|7219403183/5445740331|339/0|
|h3300-arm-c2-b 01-0|0.922/0.900|21.604/21.075|0:93.08% 94/119/1:91.19% 84/119|6019998884/8954955170|0/0|
|h3300-x64-c2-a 00-0|0.912/0.891|19.917/19.454|0:92.38% 91/119/2:90.65% 85/119|6757845317/9209843004|1540/0|
|h3300-x64-c2-a 01-1|0.903/0.657|24.982/18.173|0:91.88% 81/119/2:70.09% 5/119|8386101962/4037620558|144/49|
|h3300-x64-c2-b 00-1|0.915/0.672|24.599/18.062|0:92.79% 84/119/2:71.91% 3/119|8313984938/4426025596|392/0|
|h3300-x64-c2-b 01-0|0.891/0.871|19.892/19.436|0:90.21% 90/119/2:88.64% 75/119|6645132001/8915769798|396/63|

## Assessment
All C2 pairs show real severe ingress-retry relief but unacceptable directional outcome. x64-a down 219.23→94.49M (−56.9%), retry5.369→.427%, ingress158370→4371; x64-b 213.73→103.56M (−51.5%), retry4.565→.728%, ingress128081→8263. ARM-a 211.77→92.70M (−56.2%), retry4.661→1.256%, ingress137550→15102; ARM-b 213.90→130.02M (−39.2%), retry4.980→1.011%, ingress144704→16425. Throughput totals respectively −21.1%, −17.1%, −18.4%, −14.2%, uplink increased but is not a compensation for directional collapse. New TX cap is genuinely applied but far less constraining than RX (RX first ~0.215–0.902MB, all minimum170880B; cap recovery can end >56MB, does not repair early underdelivery). Short flows have 0 active cap in all 4 samples. No zero delivery seconds in any of eight formal arms, but RTO not universally improved. Client single-core often still busy while server load becomes lower under reduced downlink. **Do not select C2 or launch two-end unset confirmation on this source.** Future control must avoid overly low bootstrap estimate and protect directional capacity; test as separate exact source if warranted. No new default or product branch promotion.

```feature-impact
{"kind":"none","ids":[],"reason":"Record complete rejected C2 qualification and exact raw evidence; no default selection."}
```
