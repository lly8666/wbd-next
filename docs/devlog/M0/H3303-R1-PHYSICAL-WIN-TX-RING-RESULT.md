# H3303 R1 physical Windows WinXDP transmit ring 32 vs 2048

UTC 2026-12-27, [actual Action52105466369](https://github.com/lly8666/wbd-next/actions/runs/52105466369), fixture63267cd5f403485c58015a12edcccdd4d651e213. Exact Windows source7a610620d43022c925537779a2c0340eec190a58, native package run52104565977/art17974750826 (SHA256 4347e9726d6761be4881d0a4a4bb161aa269bf6e8da73307e300ebe29e6d49f2). Linux unchanged exact peer f30d8436f2f1ed5b2b21c478d3840aa12a3e45a8 run52102095901; platform product diff solely C++ WinXDP native shim, separate source manifest validation. 4/4 paired jobs, 8/8 actual business arms, 16/16 two parallel unlimited UP TCP exact hash and EOF, actual W2Q both, RTT400ms constant GE20 Fixed6 across Normal and Game4, IPv6 outer; no reverse bulk/no application or line cap. H3299=0 and H3303 adaptive=0 BOTH arms with genuine zero rate triggers/reductions/grants/gated/endcap. Short setup smoke, UDP offers and both owned Stop passed. No new production default change.

|Pair|ZIP and order|SHA digest|
|---|---|---|
|g4-b|[17974738110](https://github.com/lly8666/wbd-next/actions/runs/52105466369/artifacts/17974738110) / 1,0|sha256:d2ce7892c68ba5a75b716ab8930e03c7a43cb470715ab6176edb77cc2dc397b6|
|normal-b|[17974738013](https://github.com/lly8666/wbd-next/actions/runs/52105466369/artifacts/17974738013) / 1,0|sha256:be0d2cab8d61483e209b52a09f72542b7229af8d753042016822c475ad9774d4|
|g4-a|[17974288694](https://github.com/lly8666/wbd-next/actions/runs/52105466369/artifacts/17974288694) / 0,1|sha256:fe54cd7fe1fd07e383879b08b09d85eafc57ff5902e406d1ead1fb7fc8dcd8e8|
|normal-a|[17973654829](https://github.com/lly8666/wbd-next/actions/runs/52105466369/artifacts/17973654829) / 0,1|sha256:12977353d91ba9d3bda2cbc10b5d2131ebd6a34e6134c35a730e734e91c37383|

## Physical size: actual credit and completion, not per-turn budget

All four A1 have exactly one successful native readback requested32 tx_size32 completion_size32 umem_frames32 umem_bytes131072, final tx_size32 completion_size32 free_frames32, and standard TX READY slots32. A0 standard slots2048. Same generic provider, one product TX owner each; Normal RX ports1, Game4 RX ports4 on one shared owner; RX queues1 slots_per_queue16384 unchanged. No DNS/bootstrap ring counted, no abandoned-provider readbacks, no attach fallback, no invalid descriptors, published=completed_before_close for all eight. No failed or residual ownership. A1 physically reduced TX/COMP/UMEM, not nominal software quota. Evidence per source preserved in ring_receipt in arm.json.

|Pair|Slots|actual published and completed|pokes|credit_limited|completion_waits|A1 free_frames|
|---|---|---|---|---|---|---|
|g4-b|2048→32|4708459→4183145|333024→572113|0→1086233|0→43306|32|
|normal-b|2048→32|4090359→4771680|248941→364219|0→343106|0→16898|32|
|g4-a|2048→32|4985533→5206072|328153→553079|0→987351|0→62764|32|
|normal-a|2048→32|4478214→4101496|256310→319696|0→312563|0→21561|32|

## Actual application/quality

A0→A1. Terminal inner client sender Middle DATA denominator first=bytes_sent−bytes_retrans, only 45923/45924; do not count retries on outer TCP/FEC or copy-vs-generated difference as physical loss. Game actual wire bytes ledger unavailable.

|Pair|TCP Mbps/change|Per-flow formal Mbps|First bytes|Retx bytes|Logical retry %|RTO / DSACK|Max TCP silence sec|
|---|---|---|---|---|---|---|---|
|g4-b|66.43→59.32 (-10.70%)|47.40/19.03→43.37/15.95|542048256→483983360|113160460→65121754|20.876→13.455|2/632→3/550|1.274→1.150|
|normal-b|275.32→314.78 (14.34%)|93.76/181.56→147.85/166.93|2165833728→2435776512|160292715→284711589|7.401→11.689|3/404→2/446|0.999→1.111|
|g4-a|69.94→89.55 (28.04%)|33.68/36.26→17.00/72.56|600244224→755040256|195260793→308315858|32.530→40.834|2/436→3/542|2.038→1.257|
|normal-a|261.86→262.46 (0.23%)|137.99/123.87→96.22/166.24|2057437184→2090401792|491756383→242389682|23.901→11.595|3/417→3/508|1.409→1.310|

|Pair|Small UDP miss/accepted|Bulk UDP miss/accepted|voice100 missed/echo missed/accepted|voice100 p99 ms|direct WSL p99 ms|Win abs CPU s / change|Win CPU/GiB|Linux abs CPU s / change|Linux CPU/GiB|
|---|---|---|---|---|---|---|---|---|---|
|g4-b|0/5999→0/6000|0/5999→0/6000|0/294/5999→0/246/6000|464.08→441.28|25.08→19.02|37.813→38.500 (1.82%)|80.26→91.35|87.40→90.42 (3.46%)|185.52→214.55|
|normal-b|170/5940→233/5998|186/5935→336/5996|135/157/5946→241/255/5998|545.52→579.07|19.67→17.29|40.078→45.578 (13.72%)|20.77→20.67|68.95→76.32 (10.69%)|35.73→34.60|
|g4-a|8/5999→6/6000|8/5999→7/6000|15/325/6000→12/483/5999|542.92→559.68|28.81→22.64|39.484→43.031 (8.98%)|79.66→68.02|83.11→86.78 (4.42%)|167.68→137.17|
|normal-a|578/5997→319/6000|828/5997→406/5999|621/659/5997→332/358/5999|838.57→575.45|171.73→27.48|45.328→40.344 (-11.00%)|24.70→21.93|62.98→63.73 (1.19%)|34.32→34.64|

## Guest receive and native admission

|Pair|WSL veth drop|guest softnet per CPU drop|Middle offered/full|AF_PACKET drops|WorkCredit peak/cap|FEC actual systematic+recovered candidate|Data noncopy|
|---|---|---|---|---|---|---|---|
|g4-b|15823→1405|871/1970/0/12983→0/1216/0/189|509630/87226→427239/50069|0→0|120/128→120/128|532205→449805|52371→50280|
|normal-b|140782→259161|0/0/0/140785→0/0/0/259162|1711462/48102→1939527/68244|3528→16191|1012/1056→1014/1056|1733275→1961131|0→0|
|g4-a|82515→40671|1399/21565/0/59551→499/11237/0/28936|614412/146906→825872/237674|764→212|120/128→120/128|636944→848426|48382→276845|
|normal-a|311472→224417|0/0/0/311473→0/0/0/224417|1605201/24407→1633599/28435|0→297|1048/1056→1008/1056|1625410→1654953|0→0|

Normal each stage genuine H3271 early matches full (Normal-a24,407→28,435; Normal-b48,102→68,244), hard remainder zero, all WorkCredit pending0, no queue leak. Game Middle attempt count may include duplicate-lane retry, not unique TCP drop; no claim normal early rule applies. WSL veth/softnet independent observations of same guest boundary not summed. Direct P99 Normal-a 172→27ms signals substantial WSL variability with ring change; Normal-b has similar direct P99 but veth drop rises. Ring32 reliably increases true driver credit pressure and completion waits, but quality and throughput act inconsistently (Normal-a and Game4-b lower retry; Normal-b and Game4-a higher). No robust qualified benefit or matching downlink logical-retry baseline. Strong FEC downlink H3302 W2Q same GE20/400ms two unlimited flows (source6e1903b5, both copies off) Normal artifact17968980163 server logical retry2,905,690 / first1,036,189,696 =0.28042%, 134.09M, Game4Fixed artifact17968184147 retry106,738 / first233,111,552 =0.045788%,29.24M. Different host/run and observed speeds, not direct causal same runner. The R1 UP retx11.6–40.8% remains orders above. Reject ring32 as default, retain 2048; no additional blind small-ring repetition. Quality C4 separate actual test (ring2048 both) remains independent.
