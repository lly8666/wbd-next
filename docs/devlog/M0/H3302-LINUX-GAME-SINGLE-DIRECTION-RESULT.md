# H3302 Linux Game2/4 Off/Fixed6 single-direction actual result and independent raw reconstruction

Product immutable 6e1903b56f54b501f3bf1eff98864f7293191fd0; exact native no-probe release build 52088929164; actual Actions [52089859143](https://github.com/lly8666/wbd-next/actions/runs/52089859143) original official 0/6 (two fixture readback mistakes, no repeats). Test 120s 400ms RTT (200ms each direction), no physical rate or application pacing, four bulk TCP streams all **one** direction in each fresh authenticated session. UP and DOWN independently tested, never concurrent opposite-direction bulk. Four 50pps sparse UDP streams (small and >256B UP/DOWN), direct underlay control, ping to gateway, eight short TCP probes. Separate reversed-order same-host 0/1 comparisons; each arm same topology/mask and FEC mode. Gate original WBD_H3299_DELAYED_MIDDLE_RETRANS=0/1 both endpoints; new authenticated pair marker/dedup only enabled in ON.

24/24 independently reconstructed raw-artifact valid business arms (original official 0/24); 96 bulk exact SHA/EOF, 192 short complete, 186/192 short ≤2s. Raw artifact digests:
- ARM Game2 Fixed6 [17968877152](https://github.com/lly8666/wbd-next/actions/artifacts/17968877152) sha256:7616f80c8d013d3f50caa65351884df901e7990eb002ab5ace2c5782fd01bdab
- ARM Game2 Off [17968622459](https://github.com/lly8666/wbd-next/actions/artifacts/17968622459) sha256:4b69ba162764402d9bbef7da52bce847d567bfcfb2d3b848624bdaf287e4bb91
- ARM Game4 Fixed6 [17968173470](https://github.com/lly8666/wbd-next/actions/artifacts/17968173470) sha256:1ff487ae1e53defb64d0458da07c007987a4822f259d8456f7fb36b497db0c26
- ARM Game4 Off [17968124403](https://github.com/lly8666/wbd-next/actions/artifacts/17968124403) sha256:0029963a3da9a7fc3df96b2372d2ed49c3487ae273f89738e9ab2af3f0e4dfe7
- x64 Game2 Fixed6 [17969680147](https://github.com/lly8666/wbd-next/actions/artifacts/17969680147) sha256:b0614e928e5c2ac5edf21d55c8d87c9d6bbe39bce0dc0f7cbb647ea67bd4d7cf
- x64 Game4 Fixed6 [17969096735](https://github.com/lly8666/wbd-next/actions/artifacts/17969096735) sha256:1b86f8238d50e97c8d95a5ca699047561517e973837821047b22578b57784fea

## Raw reconstruction and selection (official results unchanged)

Original workflow remains **0/6 official success**. This is not a product/business failure: all 24 actual business legs completed both directions independently, and original raw receipts retained. Two precise false qualification predicates:

1. H3299 per-mode carrier reports Game2/Game4 (game2/game4), but H3302 shared logical owner deliberately reports carrier=game across all lanes. Fixture mistakenly applied the H3299 label rule to H3302 owner scope. Independent reconstruction validates carrier=game, exact client/server role and original session generation (Game2=3, Game4=5), one TX/RX Stop per owner, every required counter and all same original conservation rules.
2. The original fixture demanded H3271 Normal-only admission gate START/STOP in Game. Game uses its existing WorkCredit mailbox, not that Normal-only instrumentation. Independent reconstruction uses real WBD_M0_WORK_CREDIT_STOP on both endpoints: positive capacity, peak<=capacity, pending=0, admitted.Middle=served.Middle, admitted.Local=served.Local, admitted.Elastic-served.Elastic=actual UDP evicted. Actual Game lane and FEC/QoS witnesses remain original strict checks. No Normal guard disabled for Normal. Future fixture-only repair blob dc495694f8a753da1e1c38bb52eb23a515aa4d45; not used to replace old raw files and no new Actions run.

All independent checks: actual exact four same-direction TCP streams, app UDP and ping offers/receipts, both TUNs removed and all namespaces cleaned, both owner start/stop, true per-lane AF_PACKET/recvmmsg/FEC/QoS runtime scope, physical process/host/core snapshots, CPU masks, original H3299 real copy receipts, explicit both endpoint selectors, complete no product errors. Every separate UP/DOWN pair has unchanged actual WorkCredit capacity and matched CPU affinity, independently confirmed. All raw corrected legs 24/24, bulk exact 96, short exact 192 and 186/192 ≤2s. ON actual extra delayed M4 copied 157202, receiver suppression 153390, marker rejected attempts 4941, invalid 0, maximum dedup table peak 7558/32768; no recommits or capacity fail-open. Game lane redundancy can duplicate the original marked packet as well as its delayed backup; therefore suppression count can exceed emitted delayed extras (e.g. Game4 Off ARM DOWN 973 vs930), not evidence of duplicated logical admissions.

**Do not enable delayed second copy by default in Game based on these results.** Four ARM dual-core same-host pairs per mode direction (Game2/4 Off/Fixed) show no consistent throughput gain; several CPU/GiB and QoS trades, e.g. ARM Game2 Off DOWN −5.6% throughput but lower ingress refusal/retx; DSACK rises 6742→18529 despite confirmed pair suppression because unrelated retransmission/lane behavior can still generate DSACK. ARM Game4 Off UP −4.75% with CPU/GiB increase; x64 Game2 Fixed DOWN −3.96%, short max2981ms vs840ms; x64 Game4 Fixed DOWN retransmission rate rises 0.333%→0.518% and entry rejection rises. Most FEC legs show already-low source retrans, real mechanism works but extra source duplication has insufficient general business value. x64 only two physical sibling groups: legacy one-client-core mask with app SMT overlap, valid paired gate comparison but not proof of independent dual-core efficiency. ARM actual two independent client cores used; often server bottleneck DOWN, client bottleneck UP. Keep per-platform evidence separate and preserve no forced CPU affinity behavior in production.

|Artifact/arm|original qualification|independent reconstructed scope|other original strict criteria|Game WorkCredit both endpoints|same-runner pair capacity/affinity|
|---|---|---|---|---|---|
|ARM Game2 Fixed6/down/0|false|true|true|true/true|true/true|
|ARM Game2 Fixed6/down/1|false|true|true|true/true|true/true|
|ARM Game2 Fixed6/up/0|false|true|true|true/true|true/true|
|ARM Game2 Fixed6/up/1|false|true|true|true/true|true/true|
|ARM Game2 Off/down/0|false|true|true|true/true|true/true|
|ARM Game2 Off/down/1|false|true|true|true/true|true/true|
|ARM Game2 Off/up/0|false|true|true|true/true|true/true|
|ARM Game2 Off/up/1|false|true|true|true/true|true/true|
|ARM Game4 Fixed6/down/0|false|true|true|true/true|true/true|
|ARM Game4 Fixed6/down/1|false|true|true|true/true|true/true|
|ARM Game4 Fixed6/up/0|false|true|true|true/true|true/true|
|ARM Game4 Fixed6/up/1|false|true|true|true/true|true/true|
|ARM Game4 Off/down/0|false|true|true|true/true|true/true|
|ARM Game4 Off/down/1|false|true|true|true/true|true/true|
|ARM Game4 Off/up/0|false|true|true|true/true|true/true|
|ARM Game4 Off/up/1|false|true|true|true/true|true/true|
|x64 Game2 Fixed6/down/0|false|true|true|true/true|true/true|
|x64 Game2 Fixed6/down/1|false|true|true|true/true|true/true|
|x64 Game2 Fixed6/up/0|false|true|true|true/true|true/true|
|x64 Game2 Fixed6/up/1|false|true|true|true/true|true/true|
|x64 Game4 Fixed6/down/0|false|true|true|true/true|true/true|
|x64 Game4 Fixed6/down/1|false|true|true|true/true|true/true|
|x64 Game4 Fixed6/up/0|false|true|true|true/true|true/true|
|x64 Game4 Fixed6/up/1|false|true|true|true/true|true/true|

Raw two-end WorkCredit receipts (no H3271 fabricated):
- ARM Game2 Fixed6/down/0: client WBD_M0_WORK_CREDIT_STOP capacity=160 peak=130 admitted=[2012667, 919623, 28989] served=[2012667, 919623, 28989] refused=[329, 139, 0] udp_evicted=0 pending=0 work=[6016216, 1839246, 72482]; server WBD_M0_WORK_CREDIT_STOP capacity=160 peak=124 admitted=[1016797, 310, 28961] served=[1016797, 310, 28961] refused=[238, 0, 0] udp_evicted=0 pending=0 work=[2033594, 620, 72379].
- ARM Game2 Fixed6/down/1: client WBD_M0_WORK_CREDIT_STOP capacity=160 peak=132 admitted=[2010926, 917077, 28972] served=[2010926, 917077, 28972] refused=[79, 17, 0] udp_evicted=0 pending=0 work=[6010126, 1834154, 72436]; server WBD_M0_WORK_CREDIT_STOP capacity=160 peak=124 admitted=[1035183, 313, 28977] served=[1035183, 313, 28977] refused=[222, 0, 0] udp_evicted=0 pending=0 work=[2070366, 626, 72429].
- ARM Game2 Fixed6/up/0: client WBD_M0_WORK_CREDIT_STOP capacity=160 peak=132 admitted=[700598, 2103954, 28979] served=[700598, 2103954, 28979] refused=[7024, 8880, 0] udp_evicted=0 pending=0 work=[1401220, 6308059, 72433]; server WBD_M0_WORK_CREDIT_STOP capacity=160 peak=124 admitted=[2102413, 312, 28990] served=[2102413, 312, 28990] refused=[3758, 0, 0] udp_evicted=0 pending=0 work=[6306324, 624, 72480].
- ARM Game2 Fixed6/up/1: client WBD_M0_WORK_CREDIT_STOP capacity=160 peak=132 admitted=[793280, 2034039, 28867] served=[793280, 2034039, 28867] refused=[6739, 8387, 0] udp_evicted=0 pending=0 work=[1586584, 6101239, 72154]; server WBD_M0_WORK_CREDIT_STOP capacity=160 peak=124 admitted=[2034343, 312, 28986] served=[2034343, 312, 28986] refused=[917, 0, 0] udp_evicted=0 pending=0 work=[6102060, 624, 72477].
- ARM Game2 Off/down/0: client WBD_M0_WORK_CREDIT_STOP capacity=160 peak=144 admitted=[3841626, 140516, 28891] served=[3841626, 140516, 28891] refused=[115166, 4602, 0] udp_evicted=0 pending=0 work=[11504911, 281032, 72233]; server WBD_M0_WORK_CREDIT_STOP capacity=160 peak=144 admitted=[322004, 310, 28842] served=[322004, 310, 28842] refused=[2371, 0, 0] udp_evicted=0 pending=0 work=[644008, 620, 72111].
- ARM Game2 Off/down/1: client WBD_M0_WORK_CREDIT_STOP capacity=160 peak=140 admitted=[3639561, 140815, 28899] served=[3639561, 140815, 28899] refused=[51259, 1483, 0] udp_evicted=0 pending=0 work=[10901308, 281630, 72249]; server WBD_M0_WORK_CREDIT_STOP capacity=160 peak=160 admitted=[379445, 313, 28863] served=[379445, 313, 28860] refused=[9281, 0, 18] udp_evicted=3 pending=0 work=[758890, 626, 72154].
- ARM Game2 Off/up/0: client WBD_M0_WORK_CREDIT_STOP capacity=160 peak=132 admitted=[350679, 3395531, 28888] served=[350679, 3395531, 28888] refused=[1018, 13599, 0] udp_evicted=0 pending=0 work=[701382, 10151895, 72220]; server WBD_M0_WORK_CREDIT_STOP capacity=160 peak=124 admitted=[3374728, 314, 28912] served=[3374728, 314, 28912] refused=[7268, 0, 0] udp_evicted=0 pending=0 work=[10123244, 628, 72279].
- ARM Game2 Off/up/1: client WBD_M0_WORK_CREDIT_STOP capacity=160 peak=136 admitted=[358856, 3418606, 28879] served=[358856, 3418606, 28879] refused=[1106, 12467, 0] udp_evicted=0 pending=0 work=[717736, 10216773, 72197]; server WBD_M0_WORK_CREDIT_STOP capacity=160 peak=144 admitted=[3394497, 313, 28899] served=[3394497, 313, 28899] refused=[16779, 0, 0] udp_evicted=0 pending=0 work=[10182576, 626, 72238].
- ARM Game4 Fixed6/down/0: client WBD_M0_WORK_CREDIT_STOP capacity=160 peak=124 admitted=[901331, 383505, 29010] served=[901331, 383505, 29010] refused=[122, 0, 0] udp_evicted=0 pending=0 work=[2698498, 767010, 72525]; server WBD_M0_WORK_CREDIT_STOP capacity=128 peak=128 admitted=[533818, 310, 29002] served=[533818, 310, 29002] refused=[467, 0, 10] udp_evicted=0 pending=0 work=[1067636, 620, 72506].
- ARM Game4 Fixed6/down/1: client WBD_M0_WORK_CREDIT_STOP capacity=160 peak=124 admitted=[915427, 367546, 29008] served=[915427, 367546, 29008] refused=[82, 0, 0] udp_evicted=0 pending=0 work=[2740661, 735092, 72520]; server WBD_M0_WORK_CREDIT_STOP capacity=128 peak=120 admitted=[541849, 310, 29003] served=[541849, 310, 29003] refused=[316, 0, 9] udp_evicted=0 pending=0 work=[1083698, 620, 72508].
- ARM Game4 Fixed6/up/0: client WBD_M0_WORK_CREDIT_STOP capacity=160 peak=133 admitted=[483085, 1046744, 29001] served=[483085, 1046744, 29001] refused=[3365, 6444, 0] udp_evicted=0 pending=0 work=[966197, 3139101, 72503]; server WBD_M0_WORK_CREDIT_STOP capacity=128 peak=120 admitted=[1046940, 310, 28988] served=[1046940, 310, 28988] refused=[1368, 0, 23] udp_evicted=0 pending=0 work=[3139834, 620, 72471].
- ARM Game4 Fixed6/up/1: client WBD_M0_WORK_CREDIT_STOP capacity=160 peak=132 admitted=[473186, 1048586, 29008] served=[473186, 1048586, 29008] refused=[2988, 6124, 0] udp_evicted=0 pending=0 work=[946399, 3145172, 72520]; server WBD_M0_WORK_CREDIT_STOP capacity=128 peak=120 admitted=[1049104, 310, 28996] served=[1049104, 310, 28996] refused=[1193, 0, 16] udp_evicted=0 pending=0 work=[3146319, 620, 72490].
- ARM Game4 Off/down/0: client WBD_M0_WORK_CREDIT_STOP capacity=128 peak=128 admitted=[2296546, 437522, 29004] served=[2296546, 437522, 29004] refused=[2769, 509, 5] udp_evicted=0 pending=0 work=[6865950, 875044, 72509]; server WBD_M0_WORK_CREDIT_STOP capacity=128 peak=128 admitted=[564339, 311, 29007] served=[564339, 311, 29007] refused=[197, 0, 4] udp_evicted=0 pending=0 work=[1128678, 622, 72517].
- ARM Game4 Off/down/1: client WBD_M0_WORK_CREDIT_STOP capacity=128 peak=128 admitted=[2296950, 402732, 29008] served=[2296950, 402732, 29008] refused=[2444, 478, 4] udp_evicted=0 pending=0 work=[6868589, 805464, 72520]; server WBD_M0_WORK_CREDIT_STOP capacity=128 peak=120 admitted=[541564, 311, 29012] served=[541564, 311, 29012] refused=[139, 0, 0] udp_evicted=0 pending=0 work=[1083128, 622, 72530].
- ARM Game4 Off/up/0: client WBD_M0_WORK_CREDIT_STOP capacity=128 peak=128 admitted=[477863, 2354793, 29010] served=[477863, 2354793, 29010] refused=[933, 9736, 0] udp_evicted=0 pending=0 work=[955750, 7062852, 72525]; server WBD_M0_WORK_CREDIT_STOP capacity=128 peak=128 admitted=[2355010, 311, 28988] served=[2355010, 311, 28988] refused=[7599, 0, 24] udp_evicted=0 pending=0 work=[7064087, 622, 72470].
- ARM Game4 Off/up/1: client WBD_M0_WORK_CREDIT_STOP capacity=128 peak=128 admitted=[476337, 2245008, 29008] served=[476337, 2245008, 29008] refused=[868, 8798, 4] udp_evicted=0 pending=0 work=[952698, 6733506, 72520]; server WBD_M0_WORK_CREDIT_STOP capacity=128 peak=120 admitted=[2245381, 310, 29004] served=[2245381, 310, 29004] refused=[2740, 0, 8] udp_evicted=0 pending=0 work=[6735195, 620, 72510].
- x64 Game2 Fixed6/down/0: client WBD_M0_WORK_CREDIT_STOP capacity=160 peak=132 admitted=[1669162, 105365, 28992] served=[1669162, 105365, 28992] refused=[47186, 6716, 0] udp_evicted=0 pending=0 work=[5002903, 210730, 72483]; server WBD_M0_WORK_CREDIT_STOP capacity=160 peak=107 admitted=[280330, 312, 28987] served=[280330, 312, 28987] refused=[0, 0, 0] udp_evicted=0 pending=0 work=[560660, 624, 72457].
- x64 Game2 Fixed6/down/1: client WBD_M0_WORK_CREDIT_STOP capacity=160 peak=132 admitted=[1603100, 116115, 28988] served=[1603100, 116115, 28988] refused=[39343, 5902, 0] udp_evicted=0 pending=0 work=[4804295, 232230, 72478]; server WBD_M0_WORK_CREDIT_STOP capacity=160 peak=122 admitted=[282251, 311, 28962] served=[282251, 311, 28962] refused=[45, 0, 0] udp_evicted=0 pending=0 work=[564502, 622, 72389].
- x64 Game2 Fixed6/up/0: client WBD_M0_WORK_CREDIT_STOP capacity=160 peak=132 admitted=[542049, 1249802, 28973] served=[542049, 1249802, 28973] refused=[7638, 5384, 0] udp_evicted=0 pending=0 work=[1084122, 3748815, 72415]; server WBD_M0_WORK_CREDIT_STOP capacity=160 peak=114 admitted=[1250254, 312, 28997] served=[1250254, 312, 28997] refused=[55, 0, 0] udp_evicted=0 pending=0 work=[3749763, 624, 72498].
- x64 Game2 Fixed6/up/1: client WBD_M0_WORK_CREDIT_STOP capacity=160 peak=132 admitted=[545703, 1272294, 28970] served=[545703, 1272294, 28970] refused=[7919, 5592, 0] udp_evicted=0 pending=0 work=[1091433, 3816316, 72405]; server WBD_M0_WORK_CREDIT_STOP capacity=160 peak=124 admitted=[1272753, 309, 28988] served=[1272753, 309, 28988] refused=[158, 0, 0] udp_evicted=0 pending=0 work=[3817256, 618, 72480].
- x64 Game4 Fixed6/down/0: client WBD_M0_WORK_CREDIT_STOP capacity=160 peak=127 admitted=[1071329, 318899, 29011] served=[1071329, 318899, 29011] refused=[3036, 246, 0] udp_evicted=0 pending=0 work=[3211476, 637798, 72528]; server WBD_M0_WORK_CREDIT_STOP capacity=128 peak=128 admitted=[448127, 310, 29010] served=[448127, 310, 29010] refused=[109, 0, 2] udp_evicted=0 pending=0 work=[896254, 620, 72525].
- x64 Game4 Fixed6/down/1: client WBD_M0_WORK_CREDIT_STOP capacity=160 peak=132 admitted=[1081326, 287335, 29002] served=[1081326, 287335, 29002] refused=[5019, 270, 0] udp_evicted=0 pending=0 work=[3241178, 574670, 72505]; server WBD_M0_WORK_CREDIT_STOP capacity=128 peak=120 admitted=[422272, 310, 28987] served=[422272, 310, 28987] refused=[860, 0, 25] udp_evicted=0 pending=0 work=[844544, 620, 72468].
- x64 Game4 Fixed6/up/0: client WBD_M0_WORK_CREDIT_STOP capacity=160 peak=135 admitted=[425447, 1002327, 29012] served=[425447, 1002327, 29012] refused=[8091, 7099, 0] udp_evicted=0 pending=0 work=[850919, 3006388, 72530]; server WBD_M0_WORK_CREDIT_STOP capacity=128 peak=128 admitted=[1002891, 310, 28987] served=[1002891, 310, 28987] refused=[2102, 0, 14] udp_evicted=0 pending=0 work=[3007743, 620, 72468].
- x64 Game4 Fixed6/up/1: client WBD_M0_WORK_CREDIT_STOP capacity=160 peak=137 admitted=[411412, 994371, 29010] served=[411412, 994371, 29010] refused=[7957, 6945, 0] udp_evicted=0 pending=0 work=[822848, 2982532, 72525]; server WBD_M0_WORK_CREDIT_STOP capacity=128 peak=128 admitted=[994951, 310, 28993] served=[994951, 310, 28993] refused=[2279, 0, 19] udp_evicted=0 pending=0 work=[2983922, 620, 72482].

## Same-runner paired direction results

Logical retry = bulk sender retrans bytes / (bulk bytes_sent − bytes_retrans), only ports18480–18483; do not count reverse sparse short payload denominator. DSACK and RTO are state-machine statistics of those four bulk flows. CPU/GiB is measured process CPU per whole formal receiver delivered GiB (including sparse traffic); x64 SMT alias/insufficient independent physical groups pair-only, not proof of dual physical performance. ARM client [0,2] two independent groups, server[1], apps[3] when qualified; fallback separate same-one-core pair. All CPU saturation visible below.

|Pair|RX Mbit/s 0→1 (change)|bulk retry% 0→1|bulk RTO 0→1|bulk DSACK 0→1|client CPU s/GiB 0→1|server CPU s/GiB 0→1|receiver Middle/Local/Elastic refusals 0→1|
|---|---|---|---|---|---|---|---|
|ARM Game2 Fixed6/down|173.036→172.953 (-0.05%)|0.0214→0.1905|0→0|144→131|42.253→42.010|47.303→47.713|329, 139, 0→79, 17, 0|
|ARM Game2 Fixed6/up|182.481→176.528 (-3.26%)|0.1915→0.0510|1→4|243→107|51.250→53.816|36.068→39.693|3758, 0, 0→917, 0, 0|
|ARM Game2 Off/down|332.901→314.401 (-5.56%)|2.3576→1.9180|4→2|6742→18529|15.508→16.188|22.792→23.609|115166, 4602, 0→51259, 1483, 0|
|ARM Game2 Off/up|293.736→294.160 (0.14%)|0.8722→1.0123|0→0|3570→3887|29.544→29.545|14.996→15.142|7268, 0, 0→16779, 0, 0|
|ARM Game4 Fixed6/down|77.665→78.810 (1.47%)|0.0189→0.0122|0→0|43→21|91.224→89.360|103.596→102.819|122, 0, 0→82, 0, 0|
|ARM Game4 Fixed6/up|90.819→91.010 (0.21%)|0.1397→0.1231|0→0|90→87|106.007→105.662|79.491→78.393|1368, 0, 23→1193, 0, 16|
|ARM Game4 Off/down|199.802→200.598 (0.40%)|0.1061→0.0471|0→0|2080→761|31.132→30.863|40.855→40.442|2769, 509, 5→2444, 478, 4|
|ARM Game4 Off/up|206.780→196.963 (-4.75%)|0.0245→0.0316|0→0|517→672|44.837→47.414|29.873→31.386|7599, 0, 24→2740, 0, 8|
|x64 Game2 Fixed6/down|143.871→138.180 (-3.96%)|2.9013→2.5270|1→3|1177→2070|32.710→34.449|54.428→56.238|47186, 6716, 0→39343, 5902, 0|
|x64 Game2 Fixed6/up|108.510→110.368 (1.71%)|0.0056→0.0149|0→0|15→28|75.790→74.534|49.597→49.342|55, 0, 0→158, 0, 0|
|x64 Game4 Fixed6/down|92.576→93.594 (1.10%)|0.3330→0.5178|0→0|490→562|58.765→57.536|83.001→83.168|3036, 246, 0→5019, 270, 0|
|x64 Game4 Fixed6/up|87.004→85.984 (-1.17%)|0.3155→0.2495|0→0|185→172|93.549→94.612|59.102→59.367|2102, 0, 14→2279, 0, 19|

## Real paired extra-copy and receiver admission witness

TX marked counts pre-first-seal attempts, not wire delivery. H3299 original copied and actual delayed copied are M4 receipts; delay is from retained original receipt to due dispatch, not arrival. No additional 10% cap or capacity precheck; original bounded FIFO may cap_block a backup (primary unaffected). Suppressed means already committed unique pair, admitted means actual admission success; rejected does not commit. Aggregate counts alone cannot identify which specific prior reject was rescued by a backup. Keyed tests cover exact same-ID rejected-primary/accepted-backup sequence. `decoded = admitted + suppressed + rejected`, `tracked = expired + live`, no recommit on still tracked marker, invalid=0, capacity fail-open explicitly reported. `live` is before destruction at owner Stop, not a retained delayed send queue; original H3299 pending separately reported.

|Arm/endpoint|marked/refused/exhausted|retx originally copied|real extra / scheduled|cap_blocked/not_copied/cleared/pending|extra inner % first copied|dispatch min/max ms|RX decoded/admitted/suppressed/rejected|tracked/expired/live|invalid/recommit/capacity fail-open|peak/limit/TTL ms|
|---|---|---|---|---|---|---|---|---|---|---|
|ARM Game2 Fixed6/down/0/client|0/0/0|0|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|ARM Game2 Fixed6/down/0/server|0/0/0|536|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|ARM Game2 Fixed6/down/1/client|0/0/0|0|0/0|0/0/0/0|0.0000|0.000/0.000|7836/3918/3918/0|3918/3899/19|0/0/0|3656/32768/2000|
|ARM Game2 Fixed6/down/1/server|3920/0/0|3920|3920/3920|0/0/0/0|0.1903|20.000/24.797|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|ARM Game2 Fixed6/up/0/client|0/0/0|4024|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|ARM Game2 Fixed6/up/0/server|0/0/0|0|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|ARM Game2 Fixed6/up/1/client|1037/0/0|1037|1037/1037|0/0/0/0|0.0510|20.003/21.982|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|ARM Game2 Fixed6/up/1/server|0/0/0|0|0/0|0/0/0/0|0.0000|0.000/0.000|2073/1037/1036/0|1037/999/38|0/0/0|266/32768/2000|
|ARM Game2 Off/down/0/client|0/0/0|0|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|ARM Game2 Off/down/0/server|0/0/0|90418|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|ARM Game2 Off/down/1/client|0/0/0|0|0/0|0/0/0/0|0.0000|0.000/0.000|135787/69295/64402/2090|69295/68394/901|0/0/0|7558/32768/2000|
|ARM Game2 Off/down/1/server|69409/0/0|69409|66237/66237|3172/0/0/0|1.7958|20.000/229.198|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|ARM Game2 Off/up/0/client|0/0/0|29395|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|ARM Game2 Off/up/0/server|0/0/0|0|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|ARM Game2 Off/up/1/client|34313/0/0|34313|34175/34175|138/0/0/0|0.9981|20.000/72.606|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|ARM Game2 Off/up/1/server|0/0/0|0|0/0|0/0/0/0|0.0000|0.000/0.000|68820/33998/33085/1737|33998/33039/959|0/0/0|4104/32768/2000|
|ARM Game4 Fixed6/down/0/client|0/0/0|0|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|ARM Game4 Fixed6/down/0/server|0/0/0|171|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|ARM Game4 Fixed6/down/1/client|0/0/0|0|0/0|0/0/0/0|0.0000|0.000/0.000|223/112/111/0|112/34/78|0/0/0|78/32768/2000|
|ARM Game4 Fixed6/down/1/server|112/0/0|111|111/111|0/0/0/0|0.0121|20.035/21.399|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|ARM Game4 Fixed6/up/0/client|0/0/0|1458|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|ARM Game4 Fixed6/up/0/server|0/0/0|3|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|ARM Game4 Fixed6/up/1/client|1290/0/0|1290|1290/1290|0/0/0/0|0.1230|20.001/25.798|6/3/3/0|3/0/3|0/0/0|3/32768/2000|
|ARM Game4 Fixed6/up/1/server|3/0/0|3|3/3|0/0/0/0|10.5802|20.002/20.753|2580/1290/1290/0|1290/1287/3|0/0/0|249/32768/2000|
|ARM Game4 Off/down/0/client|0/0/0|0|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|ARM Game4 Off/down/0/server|0/0/0|2240|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|ARM Game4 Off/down/1/client|0/0/0|0|0/0|0/0/0/0|0.0000|0.000/0.000|2061/1083/973/5|1083/1074/9|0/0/0|360/32768/2000|
|ARM Game4 Off/down/1/server|1083/0/0|975|930/975|0/45/0/0|0.0562|20.000/29.335|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|ARM Game4 Off/up/0/client|0/0/0|569|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|ARM Game4 Off/up/0/server|0/0/0|0|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|ARM Game4 Off/up/1/client|710/0/0|706|705/706|0/1/0/0|0.0320|20.000/20.503|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|ARM Game4 Off/up/1/server|0/0/0|0|0/0|0/0/0/0|0.0000|0.000/0.000|1416/710/706/0|710/706/4|0/0/0|528/32768/2000|
|x64 Game2 Fixed6/down/0/client|0/0/0|0|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|x64 Game2 Fixed6/down/0/server|0/0/0|48395|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|x64 Game2 Fixed6/down/1/client|0/0/0|0|0/0|0/0/0/0|0.0000|0.000/0.000|81062/40357/39609/1096|40357/39665/692|0/0/0|2276/32768/2000|
|x64 Game2 Fixed6/down/1/server|40531/0/0|40531|40531/40531|0/0/0/0|2.4650|20.000/29.821|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|x64 Game2 Fixed6/up/0/client|0/0/0|71|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|x64 Game2 Fixed6/up/0/server|0/0/0|0|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|x64 Game2 Fixed6/up/1/client|189/0/0|189|189/189|0/0/0/0|0.0149|20.007/21.269|8/4/4/0|4/0/4|0/0/0|4/32768/2000|
|x64 Game2 Fixed6/up/1/server|4/0/0|4|4/4|0/0/0/0|11.3234|20.054/20.175|378/189/189/0|189/185/4|0/0/0|105/32768/2000|
|x64 Game4 Fixed6/down/0/client|0/0/0|0|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|x64 Game4 Fixed6/down/0/server|0/0/0|3557|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|x64 Game4 Fixed6/down/1/client|0/0/0|0|0/0|0/0/0/0|0.0000|0.000/0.000|11198/5600/5585/13|5600/5511/89|0/0/0|522/32768/2000|
|x64 Game4 Fixed6/down/1/server|5601/0/0|5597|5591/5597|0/6/0/0|0.5159|20.000/24.896|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|x64 Game4 Fixed6/up/0/client|0/0/0|3151|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|x64 Game4 Fixed6/up/0/server|0/0/0|1|0/0|0/0/0/0|0.0000|0.000/0.000|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|x64 Game4 Fixed6/up/1/client|2480/0/0|2479|2479/2479|0/0/0/0|0.2489|20.000/24.315|0/0/0/0|0/0/0|0/0/0|0/32768/2000|
|x64 Game4 Fixed6/up/1/server|0/0/0|0|0/0|0/0/0/0|0.0000|0.000/0.000|4959/2480/2479/0|2480/2306/174|0/0/0|434/32768/2000|

## Service quality, load and host CPU for every arm

Game shared multi-lane FEC receipts are verified separately; normal-only source-candidate gap, where available, is sampled from sender `source_copied` vs receiver systematic+recovered candidates, unavailable in Off. This is not offered client admission refusal. UDP losses are exact missing in order small UP/DOWN, large UP/DOWN; offered each6000 under formal window; direct underlay 600. P99 based on the actual eight short observations and max listed separately. Core column is average busy% / interval count≥95% over sampled window, not CPU share of a thread. Native thread positive tick delta on its last sampled CPU is a placement witness, not exact residency; average process cores>1 proves concurrent aggregate usage.

|Arm|formal TX/RX Mbit/s|core0/1/2/3 busy% (≥95 intervals)|client dual physical mask/actual both active/process cores|short ≤2s P99/max ms|Ping received/sent P99/max ms|UDP lost (four+direct)|FEC source→candidate|server/client outer bytes active direction|
|---|---|---|---|---|---|---|---|---|
|ARM Game2 Fixed6/down/0|173.727/173.036|48.1(0)/97.19(109)/47.5(0)/16.71(0)|0,2; true/true/0.863|8/8 847.232/848.413|290/290 406/408|0/6000 18/6000 44/6000 2/6000 132/600|—→—|outer 13586188512|
|ARM Game2 Fixed6/down/1|173.513/172.953|47.68(0)/97.78(113)/47.44(0)/15.79(0)|0,2; true/true/0.858|8/8 839.327/843.493|290/293 407/830|2/6000 24/6000 30/6000 10/6000 127/600|—→—|outer 13668020233|
|ARM Game2 Fixed6/up/0|182.933/182.481|56.08(28)/80.58(0)/55.48(35)/12.43(0)|0,2; true/true/1.104|8/8 811.226/813.986|290/295 837/888|13/6000 1/6000 2/6000 27/6000 119/600|—→—|outer 14382656533|
|ARM Game2 Fixed6/up/1|177.013/176.528|54.06(26)/85.44(0)/59.39(38)/13.21(0)|0,2; true/true/1.122|8/8 814.517/814.747|290/296 412/488|23/6000 44/6000 0/6000 72/6000 106/600|—→—|outer 13958158858|
|ARM Game2 Off/down/0|336.794/332.901|33.95(0)/91.4(87)/33.54(0)/14.36(0)|0,2; true/true/0.608|7/8 995.065/2233.341|290/293 830/848|79/6000 51/6000 64/6000 42/6000 22/600|—→—|outer 12088547379|
|ARM Game2 Off/down/1|317.976/314.401|35.23(0)/90.49(88)/34.49(0)/17.18(0)|0,2; true/true/0.599|7/8 802.339/2202.712|290/297 844/887|59/6000 49/6000 52/6000 46/6000 28/600|—→—|outer 11633518197|
|ARM Game2 Off/up/0|296.782/293.736|50.98(15)/56.09(0)/53.3(20)/11.87(0)|0,2; true/true/1.022|8/8 826.517/1226.354|290/298 836/864|40/6000 51/6000 38/6000 47/6000 40/600|—→—|outer 10655902144|
|ARM Game2 Off/up/1|298.495/294.160|48.59(9)/56.68(0)/56.21(16)/12.62(0)|0,2; true/true/1.024|8/8 811.509/818.439|287/300 840/859|35/6000 58/6000 50/6000 56/6000 30/600|—→—|outer 10817295369|
|ARM Game4 Fixed6/down/0|78.101/77.665|45.79(0)/96.64(102)/48.49(0)/15.7(0)|0,2; true/true/0.843|8/8 902.465/909.105|290/290 411/452|0/6000 1/6000 0/6000 1/6000 114/600|—→—|outer 11974013039|
|ARM Game4 Fixed6/down/1|79.325/78.810|46.32(0)/97.3(106)/47.9(0)/14.7(0)|0,2; true/true/0.837|8/8 881.196/916.317|290/290 409/410|0/6000 2/6000 0/6000 2/6000 104/600|—→—|outer 12143651293|
|ARM Game4 Fixed6/up/0|91.043/90.819|63.17(63)/88.79(0)/52.7(47)/15.46(0)|0,2; true/true/1.143|8/8 842.664/852.729|290/292 425/435|1/6000 6/6000 0/6000 5/6000 130/600|—→—|outer 14239903112|
|ARM Game4 Fixed6/up/1|91.230/91.010|71.73(76)/87.9(0)/43.22(35)/14.3(0)|0,2; true/true/1.142|8/8 823.266/826.211|290/291 425/429|0/6000 2/6000 0/6000 2/6000 127/600|—→—|outer 14288250472|
|ARM Game4 Off/down/0|201.091/199.802|41.96(0)/97.25(109)/40.69(0)/12.27(0)|0,2; true/true/0.734|8/8 837.48/838.46|290/290 407/450|0/6000 1/6000 1/6000 2/6000 48/600|—→—|outer 13302946030|
|ARM Game4 Off/down/1|201.300/200.598|42.16(0)/96.62(109)/41.11(0)/14.2(0)|0,2; true/true/0.731|8/8 842.292/845.275|290/290 410/453|0/6000 0/6000 0/6000 0/6000 35/600|—→—|outer 13240824115|
|ARM Game4 Off/up/0|207.251/206.780|36.81(28)/77.76(0)/73.92(77)/11.55(0)|0,2; true/true/1.094|8/8 814.738/828.579|290/292 412/455|0/6000 1/6000 0/6000 1/6000 29/600|—→—|outer 14321966060|
|ARM Game4 Off/up/1|197.582/196.963|75.76(83)/78.08(0)/36.15(29)/12.33(0)|0,2; true/true/1.102|8/8 814.008/819.368|290/291 411/455|0/6000 0/6000 0/6000 0/6000 23/600|—→—|outer 13766162289|
|x64 Game2 Fixed6/down/0|144.909/143.871|60.33(0)/6.35(0)/95.22(95)/6.84(0)|0; false/false/0.556|8/8 837.213/840.419|290/294 409/836|2/6000 11/6000 22/6000 5/6000 112/600|—→—|outer 11728391949|
|x64 Game2 Fixed6/down/1|139.050/138.180|61.24(0)/6.72(0)/94.73(93)/7(0)|0; false/false/0.563|7/8 1369.357/2981.059|289/300 410/858|9/6000 20/6000 38/6000 2/6000 108/600|—→—|outer 11487347698|
|x64 Game2 Fixed6/up/0|108.750/108.510|98.42(116)/13.64(0)/70.4(0)/11.86(0)|0; false/false/0.975|6/8 2212.471/2221.784|290/300 423/425|13/6000 1/6000 0/6000 34/6000 140/600|—→—|outer 8660292206|
|x64 Game2 Fixed6/up/1|110.708/110.368|98.44(116)/9.62(0)/70.59(0)/9.79(0)|0; false/false/0.975|8/8 817.792/822.726|289/300 423/850|22/6000 0/6000 1/6000 41/6000 101/600|—→—|outer 8792879691|
|x64 Game4 Fixed6/down/0|93.044/92.576|72.21(0)/6.49(0)/94.83(102)/5.49(0)|0; false/false/0.646|8/8 866.213/866.285|290/290 411/453|0/6000 1/6000 0/6000 0/6000 103/600|—→—|outer 14080240945|
|x64 Game4 Fixed6/down/1|93.891/93.594|70.99(0)/6.43(0)/95.86(103)/5.52(0)|0; false/false/0.639|8/8 880.587/886.52|290/290 410/452|0/6000 5/6000 0/6000 5/6000 117/600|—→—|outer 14351678749|
|x64 Game4 Fixed6/up/0|87.202/87.004|98.87(117)/5(0)/69.19(0)/5.12(0)|0; false/false/0.967|7/8 825.683/3498.334|290/290 427/460|6/6000 0/6000 5/6000 0/6000 121/600|—→—|outer 13300647176|
|x64 Game4 Fixed6/up/1|86.512/85.984|98.86(116)/9.26(0)/68.68(0)/9.06(0)|0; false/false/0.966|8/8 826.987/839.917|290/291 427/542|0/6000 1/6000 0/6000 1/6000 120/600|—→—|outer 13189629763|

## Actual individual flow delivery and thread utilization

|Arm/flow|TX/RX Mbit/s|max RX gap ms|zero receive seconds|total exact|
|---|---|---:|---:|---|
|ARM Game2 Fixed6/down/0/0|43.389/43.162|822.443|0|true|
|ARM Game2 Fixed6/down/0/1|44.215/44.041|811.550|0|true|
|ARM Game2 Fixed6/down/0/2|42.642/42.545|813.508|0|true|
|ARM Game2 Fixed6/down/0/3|43.481/43.289|810.667|0|true|
|ARM Game2 Fixed6/down/1/0|42.105/41.966|817.436|0|true|
|ARM Game2 Fixed6/down/1/1|42.712/42.575|1144.183|0|true|
|ARM Game2 Fixed6/down/1/2|44.075/43.928|813.476|0|true|
|ARM Game2 Fixed6/down/1/3|44.621/44.483|812.522|0|true|
|ARM Game2 Fixed6/up/0/0|46.867/46.795|1011.630|0|true|
|ARM Game2 Fixed6/up/0/1|44.731/44.646|836.436|0|true|
|ARM Game2 Fixed6/up/0/2|45.438/45.262|813.708|0|true|
|ARM Game2 Fixed6/up/0/3|45.897/45.778|837.823|0|true|
|ARM Game2 Fixed6/up/1/0|44.141/44.000|813.561|0|true|
|ARM Game2 Fixed6/up/1/1|44.451/44.349|1009.156|0|true|
|ARM Game2 Fixed6/up/1/2|45.054/44.934|1611.049|0|true|
|ARM Game2 Fixed6/up/1/3|43.367/43.246|812.520|0|true|
|ARM Game2 Off/down/0/0|95.822/94.285|889.593|0|true|
|ARM Game2 Off/down/0/1|28.530/28.349|895.976|0|true|
|ARM Game2 Off/down/0/2|99.921/98.674|1012.664|0|true|
|ARM Game2 Off/down/0/3|112.521/111.594|1001.756|0|true|
|ARM Game2 Off/down/1/0|102.874/101.821|800.912|0|true|
|ARM Game2 Off/down/1/1|32.467/32.053|1189.783|0|true|
|ARM Game2 Off/down/1/2|81.863/81.090|890.319|0|true|
|ARM Game2 Off/down/1/3|100.773/99.436|809.836|0|true|
|ARM Game2 Off/up/0/0|66.755/65.669|827.660|0|true|
|ARM Game2 Off/up/0/1|71.867/71.364|834.961|0|true|
|ARM Game2 Off/up/0/2|77.730/76.991|804.903|0|true|
|ARM Game2 Off/up/0/3|80.430/79.712|807.777|0|true|
|ARM Game2 Off/up/1/0|74.597/74.049|844.768|0|true|
|ARM Game2 Off/up/1/1|57.143/55.944|813.472|0|true|
|ARM Game2 Off/up/1/2|91.781/90.569|805.418|0|true|
|ARM Game2 Off/up/1/3|74.973/73.597|805.660|0|true|
|ARM Game4 Fixed6/down/0/0|20.111/19.967|796.154|0|true|
|ARM Game4 Fixed6/down/0/1|18.424/18.334|1541.962|1|true|
|ARM Game4 Fixed6/down/0/2|19.289/19.212|1596.371|1|true|
|ARM Game4 Fixed6/down/0/3|20.277/20.151|596.765|0|true|
|ARM Game4 Fixed6/down/1/0|19.324/19.194|794.135|0|true|
|ARM Game4 Fixed6/down/1/1|20.517/20.332|810.109|0|true|
|ARM Game4 Fixed6/down/1/2|20.434/20.313|700.185|0|true|
|ARM Game4 Fixed6/down/1/3|19.049/18.971|610.058|0|true|
|ARM Game4 Fixed6/up/0/0|22.540/22.499|809.036|0|true|
|ARM Game4 Fixed6/up/0/1|22.933/22.874|812.593|0|true|
|ARM Game4 Fixed6/up/0/2|22.933/22.891|823.526|0|true|
|ARM Game4 Fixed6/up/0/3|22.636/22.555|812.169|0|true|
|ARM Game4 Fixed6/up/1/0|22.741/22.670|810.341|0|true|
|ARM Game4 Fixed6/up/1/1|23.112/23.069|820.486|0|true|
|ARM Game4 Fixed6/up/1/2|22.689/22.651|819.694|0|true|
|ARM Game4 Fixed6/up/1/3|22.689/22.620|811.161|0|true|
|ARM Game4 Off/down/0/0|51.441/51.284|841.119|0|true|
|ARM Game4 Off/down/0/1|47.723/47.175|854.247|0|true|
|ARM Game4 Off/down/0/2|50.039/49.857|831.320|0|true|
|ARM Game4 Off/down/0/3|51.887/51.486|815.488|0|true|
|ARM Game4 Off/down/1/0|51.870/51.798|822.606|0|true|
|ARM Game4 Off/down/1/1|51.642/51.450|830.236|0|true|
|ARM Game4 Off/down/1/2|49.842/49.597|852.829|0|true|
|ARM Game4 Off/down/1/3|47.946/47.753|819.824|0|true|
|ARM Game4 Off/up/0/0|54.801/54.711|807.086|0|true|
|ARM Game4 Off/up/0/1|50.568/50.449|785.695|0|true|
|ARM Game4 Off/up/0/2|50.091/49.938|807.315|0|true|
|ARM Game4 Off/up/0/3|51.791/51.682|852.826|0|true|
|ARM Game4 Off/up/1/0|50.760/50.524|764.887|0|true|
|ARM Game4 Off/up/1/1|48.794/48.731|812.265|0|true|
|ARM Game4 Off/up/1/2|50.214/50.062|805.449|0|true|
|ARM Game4 Off/up/1/3|47.815/47.645|711.910|0|true|
|x64 Game2 Fixed6/down/0/0|27.857/27.665|830.195|0|true|
|x64 Game2 Fixed6/down/0/1|29.098/28.813|1006.263|0|true|
|x64 Game2 Fixed6/down/0/2|42.415/42.168|821.481|0|true|
|x64 Game2 Fixed6/down/0/3|45.539/45.224|814.696|0|true|
|x64 Game2 Fixed6/down/1/0|39.553/39.309|845.675|0|true|
|x64 Game2 Fixed6/down/1/1|21.544/21.416|1015.378|0|true|
|x64 Game2 Fixed6/down/1/2|37.648/37.402|892.206|0|true|
|x64 Game2 Fixed6/down/1/3|40.305/40.053|829.702|0|true|
|x64 Game2 Fixed6/up/0/0|27.984/27.929|624.070|0|true|
|x64 Game2 Fixed6/up/0/1|27.438/27.392|604.673|0|true|
|x64 Game2 Fixed6/up/0/2|26.061/25.976|605.587|0|true|
|x64 Game2 Fixed6/up/0/3|27.267/27.213|593.850|0|true|
|x64 Game2 Fixed6/up/1/0|27.547/27.477|799.684|0|true|
|x64 Game2 Fixed6/up/1/1|27.543/27.447|807.003|0|true|
|x64 Game2 Fixed6/up/1/2|27.490/27.401|802.643|0|true|
|x64 Game2 Fixed6/up/1/3|28.128/28.043|815.996|0|true|
|x64 Game4 Fixed6/down/0/0|26.048/25.931|829.505|0|true|
|x64 Game4 Fixed6/down/0/1|23.191/23.080|836.367|0|true|
|x64 Game4 Fixed6/down/0/2|20.058/19.934|820.729|0|true|
|x64 Game4 Fixed6/down/0/3|23.746/23.630|820.430|0|true|
|x64 Game4 Fixed6/down/1/0|25.052/24.979|836.323|0|true|
|x64 Game4 Fixed6/down/1/1|24.253/24.175|831.020|0|true|
|x64 Game4 Fixed6/down/1/2|23.147/23.072|954.850|0|true|
|x64 Game4 Fixed6/down/1/3|21.439/21.368|877.625|0|true|
|x64 Game4 Fixed6/up/0/0|21.863/21.811|833.309|0|true|
|x64 Game4 Fixed6/up/0/1|22.003/21.951|816.562|0|true|
|x64 Game4 Fixed6/up/0/2|21.692/21.634|821.440|0|true|
|x64 Game4 Fixed6/up/0/3|21.644/21.609|851.944|0|true|
|x64 Game4 Fixed6/up/1/0|21.256/21.105|848.710|0|true|
|x64 Game4 Fixed6/up/1/1|22.252/22.117|816.253|0|true|
|x64 Game4 Fixed6/up/1/2|21.780/21.641|851.317|0|true|
|x64 Game4 Fixed6/up/1/3|21.225/21.122|881.296|0|true|

- ARM Game2 Fixed6/down/0: server:wbd-v4-game-tx:4001 74.824% /ge95=0 last=1; server:wbd-v4-game-rx-:4002 9.513% /ge95=0 last=1; server:wbd-v4-game-rx-:4003 11.513% /ge95=0 last=1; client:wbd-v4-shared-t:3977 3.798% /ge95=0 last=2,0; client:wbd-v4-game-tx:4007 44.983% /ge95=0 last=2,0; client:wbd-v4-game-rx-:4008 19.353% /ge95=0 last=0,2; client:wbd-v4-game-rx-:4009 17.370% /ge95=0 last=2,0. App TCP worker tcp-client 10.101/14.000%; tcp-origin 1.849/3.000%.
- ARM Game2 Fixed6/down/1: server:wbd-v4-game-tx:3143 75.370% /ge95=0 last=1; server:wbd-v4-game-rx-:3144 9.529% /ge95=0 last=1; server:wbd-v4-game-rx-:3145 11.723% /ge95=0 last=1; client:wbd-v4-shared-t:3120 3.655% /ge95=0 last=2,0; client:wbd-v4-game-tx:3153 45.067% /ge95=0 last=2,0; client:wbd-v4-game-rx-:3154 19.101% /ge95=0 last=0,2; client:wbd-v4-game-rx-:3155 17.176% /ge95=0 last=2,0. App TCP worker tcp-client 10.202/13.000%; tcp-origin 1.908/3.001%.
- ARM Game2 Fixed6/up/0: server:wbd-v4-game-tx:4767 36.916% /ge95=0 last=1; server:wbd-v4-game-rx-:4768 21.521% /ge95=0 last=1; server:wbd-v4-game-rx-:4769 18.597% /ge95=0 last=1; client:wbd-v4-shared-t:4744 3.723% /ge95=0 last=0,2; client:wbd-v4-game-tx:4774 96.933% /ge95=112 last=2,0; client:wbd-v4-game-rx-:4775 5.395% /ge95=0 last=0,2; client:wbd-v4-game-rx-:4776 3.975% /ge95=0 last=2,0. App TCP worker tcp-client 2.176/3.000%; tcp-origin 6.437/9.000%.
- ARM Game2 Fixed6/up/1: server:wbd-v4-game-tx:5575 41.487% /ge95=0 last=1; server:wbd-v4-game-rx-:5577 21.471% /ge95=0 last=1; server:wbd-v4-game-rx-:5579 19.017% /ge95=0 last=1; client:wbd-v4-shared-t:5550 3.840% /ge95=0 last=0,2; client:wbd-v4-game-tx:5576 97.176% /ge95=114 last=2,0; client:wbd-v4-game-rx-:5578 6.185% /ge95=0 last=2,0; client:wbd-v4-game-rx-:5580 4.555% /ge95=0 last=0,2. App TCP worker tcp-client 2.168/4.000%; tcp-origin 7.420/9.004%.
- ARM Game2 Off/down/0: server:wbd-v4-game-tx:4830 77.866% /ge95=0 last=1; server:wbd-v4-game-rx-:4831 3.706% /ge95=0 last=1; server:wbd-v4-game-rx-:4832 6.588% /ge95=0 last=1; client:wbd-v4-shared-t:4803 0.950% /ge95=0 last=0,2; client:wbd-v4-game-tx:4826 26.420% /ge95=0 last=2,0; client:wbd-v4-game-rx-:4827 18.832% /ge95=0 last=0,2; client:wbd-v4-game-rx-:4828 13.605% /ge95=0 last=2,0. App TCP worker tcp-client 3.866/7.000%; tcp-origin 3.597/5.002%.
- ARM Game2 Off/down/1: server:wbd-v4-game-tx:4028 75.353% /ge95=0 last=1; server:wbd-v4-game-rx-:4029 4.025% /ge95=0 last=1; server:wbd-v4-game-rx-:4030 6.840% /ge95=0 last=1; client:wbd-v4-client:3987 0.513% /ge95=0 last=0,2; client:wbd-v4-shared-t:3998 1.000% /ge95=0 last=2,0; client:wbd-v4-game-tx:4021 25.941% /ge95=0 last=0,2; client:wbd-v4-game-rx-:4022 18.555% /ge95=0 last=0,2; client:wbd-v4-game-rx-:4023 13.412% /ge95=0 last=2,0. App TCP worker tcp-client 3.840/6.000%; tcp-origin 3.571/5.000%.
- ARM Game2 Off/up/0: server:wbd-v4-game-tx:2443 21.714% /ge95=0 last=1; server:wbd-v4-game-rx-:2444 17.235% /ge95=0 last=1; server:wbd-v4-game-rx-:2445 12.168% /ge95=0 last=1; client:wbd-v4-shared-t:2419 5.706% /ge95=0 last=0,2; client:wbd-v4-game-tx:2451 91.815% /ge95=94 last=0,2; client:wbd-v4-game-rx-:2452 2.168% /ge95=0 last=0,2; client:wbd-v4-game-rx-:2453 1.966% /ge95=0 last=2,0. App TCP worker tcp-client 3.437/5.000%; tcp-origin 4.160/7.000%.
- ARM Game2 Off/up/1: server:wbd-v4-game-tx:3212 21.941% /ge95=0 last=1; server:wbd-v4-game-rx-:3213 17.420% /ge95=0 last=1; server:wbd-v4-game-rx-:3214 12.336% /ge95=0 last=1; client:wbd-v4-shared-t:3190 5.706% /ge95=0 last=0,2; client:wbd-v4-game-tx:3220 91.857% /ge95=91 last=2,0; client:wbd-v4-game-rx-:3221 2.210% /ge95=0 last=0,2; client:wbd-v4-game-rx-:3222 2.008% /ge95=0 last=2,0. App TCP worker tcp-client 3.487/5.000%; tcp-origin 4.235/7.000%.
- ARM Game4 Fixed6/down/0: server:wbd-v4-server:3490 0.529% /ge95=0 last=1; server:wbd-v4-game-tx:3543 71.664% /ge95=0 last=1; server:wbd-v4-game-rx-:3544 7.899% /ge95=0 last=1; server:wbd-v4-game-rx-:3545 5.151% /ge95=0 last=1; server:wbd-v4-game-rx-:3546 4.773% /ge95=0 last=1; server:wbd-v4-game-rx-:3547 4.933% /ge95=0 last=1; client:wbd-v4-client:3496 0.773% /ge95=0 last=2,0; client:wbd-v4-shared-t:3508 2.261% /ge95=0 last=0,2; client:wbd-v4-game-tx:3552 47.429% /ge95=0 last=0,2; client:wbd-v4-game-rx-:3553 11.429% /ge95=0 last=0,2; client:wbd-v4-game-rx-:3554 7.857% /ge95=0 last=2,0; client:wbd-v4-game-rx-:3555 6.992% /ge95=0 last=2,0; client:wbd-v4-game-rx-:3556 6.765% /ge95=0 last=0,2. App TCP worker tcp-client 6.538/8.001%; tcp-origin 1.084/2.000%.
- ARM Game4 Fixed6/down/1: server:wbd-v4-game-tx:2622 72.428% /ge95=0 last=1; server:wbd-v4-game-rx-:2623 7.857% /ge95=0 last=1; server:wbd-v4-game-rx-:2624 5.000% /ge95=0 last=1; server:wbd-v4-game-rx-:2625 4.882% /ge95=0 last=1; server:wbd-v4-game-rx-:2626 4.941% /ge95=0 last=1; client:wbd-v4-client:2570 0.748% /ge95=0 last=0,2; client:wbd-v4-shared-t:2581 2.202% /ge95=0 last=0,2; client:wbd-v4-game-tx:2616 47.041% /ge95=0 last=2,0; client:wbd-v4-game-rx-:2617 11.454% /ge95=0 last=2,0; client:wbd-v4-game-rx-:2618 7.765% /ge95=0 last=2,0; client:wbd-v4-game-rx-:2619 6.983% /ge95=0 last=0,2; client:wbd-v4-game-rx-:2620 6.798% /ge95=0 last=0,2. App TCP worker tcp-client 7.336/10.001%; tcp-origin 1.176/3.000%.
- ARM Game4 Fixed6/up/0: server:wbd-v4-game-tx:4533 41.756% /ge95=0 last=1; server:wbd-v4-game-rx-:4534 16.126% /ge95=0 last=1; server:wbd-v4-game-rx-:4535 9.235% /ge95=0 last=1; server:wbd-v4-game-rx-:4536 8.723% /ge95=0 last=1; server:wbd-v4-game-rx-:4537 8.807% /ge95=0 last=1; client:wbd-v4-shared-t:4499 2.681% /ge95=0 last=2,0; client:wbd-v4-game-tx:4545 98.302% /ge95=115 last=0,2; client:wbd-v4-game-rx-:4546 4.689% /ge95=0 last=2,0; client:wbd-v4-game-rx-:4547 2.824% /ge95=0 last=2,0; client:wbd-v4-game-rx-:4548 2.563% /ge95=0 last=0,2; client:wbd-v4-game-rx-:4549 2.454% /ge95=0 last=0,2. App TCP worker tcp-client 1.521/3.000%; tcp-origin 5.706/8.000%.
- ARM Game4 Fixed6/up/1: server:wbd-v4-game-tx:5428 40.941% /ge95=0 last=1; server:wbd-v4-game-rx-:5430 16.109% /ge95=0 last=1; server:wbd-v4-game-rx-:5432 9.202% /ge95=0 last=1; server:wbd-v4-game-rx-:5434 8.672% /ge95=0 last=1; server:wbd-v4-game-rx-:5436 8.773% /ge95=0 last=1; client:wbd-v4-shared-t:5391 2.681% /ge95=0 last=2,0; client:wbd-v4-game-tx:5427 98.361% /ge95=116 last=0,2; client:wbd-v4-game-rx-:5429 4.597% /ge95=0 last=2,0; client:wbd-v4-game-rx-:5431 2.756% /ge95=0 last=2,0; client:wbd-v4-game-rx-:5433 2.538% /ge95=0 last=0,2; client:wbd-v4-game-rx-:5435 2.437% /ge95=0 last=0,2. App TCP worker tcp-client 1.395/3.000%; tcp-origin 4.832/6.000%.
- ARM Game4 Off/down/0: server:wbd-v4-game-tx:5208 78.252% /ge95=0 last=1; server:wbd-v4-game-rx-:5209 4.983% /ge95=0 last=1; server:wbd-v4-game-rx-:5210 3.824% /ge95=0 last=1; server:wbd-v4-game-rx-:5211 3.908% /ge95=0 last=1; server:wbd-v4-game-rx-:5212 4.286% /ge95=0 last=1; client:wbd-v4-client:5161 0.597% /ge95=0 last=2,0; client:wbd-v4-shared-t:5173 2.008% /ge95=0 last=0,2; client:wbd-v4-game-tx:5218 35.840% /ge95=0 last=0,2; client:wbd-v4-game-rx-:5219 11.630% /ge95=0 last=2,0; client:wbd-v4-game-rx-:5220 8.084% /ge95=0 last=0,2; client:wbd-v4-game-rx-:5221 7.899% /ge95=0 last=0,2; client:wbd-v4-game-rx-:5222 6.824% /ge95=0 last=2,0. App TCP worker tcp-client 5.815/8.001%; tcp-origin 2.008/3.000%.
- ARM Game4 Off/down/1: server:wbd-v4-game-tx:4323 78.160% /ge95=0 last=1; server:wbd-v4-game-rx-:4324 4.908% /ge95=0 last=1; server:wbd-v4-game-rx-:4325 3.689% /ge95=0 last=1; server:wbd-v4-game-rx-:4326 3.756% /ge95=0 last=1; server:wbd-v4-game-rx-:4327 4.084% /ge95=0 last=1; client:wbd-v4-client:4277 0.597% /ge95=0 last=2,0; client:wbd-v4-shared-t:4289 1.916% /ge95=0 last=0,2; client:wbd-v4-game-tx:4335 35.471% /ge95=0 last=2,0; client:wbd-v4-game-rx-:4336 11.697% /ge95=0 last=0,2; client:wbd-v4-game-rx-:4337 8.067% /ge95=0 last=2,0; client:wbd-v4-game-rx-:4338 8.000% /ge95=0 last=0,2; client:wbd-v4-game-rx-:4339 6.790% /ge95=0 last=0,2. App TCP worker tcp-client 5.546/9.000%; tcp-origin 2.059/3.000%.
- ARM Game4 Off/up/0: server:wbd-v4-game-tx:2454 31.941% /ge95=0 last=1; server:wbd-v4-game-rx-:2455 14.328% /ge95=0 last=1; server:wbd-v4-game-rx-:2456 9.185% /ge95=0 last=1; server:wbd-v4-game-rx-:2457 8.370% /ge95=0 last=1; server:wbd-v4-game-rx-:2458 8.218% /ge95=0 last=1; client:wbd-v4-shared-t:2420 4.160% /ge95=0 last=0,2; client:wbd-v4-game-tx:2466 96.807% /ge95=113 last=2,0; client:wbd-v4-game-rx-:2467 2.378% /ge95=0 last=2,0; client:wbd-v4-game-rx-:2468 1.916% /ge95=0 last=2,0; client:wbd-v4-game-rx-:2469 1.790% /ge95=0 last=2,0; client:wbd-v4-game-rx-:2470 1.739% /ge95=0 last=0,2. App TCP worker tcp-client 2.370/4.000%; tcp-origin 5.874/8.000%.
- ARM Game4 Off/up/1: server:wbd-v4-game-tx:3428 32.622% /ge95=0 last=1; server:wbd-v4-game-rx-:3429 14.261% /ge95=0 last=1; server:wbd-v4-game-rx-:3430 9.008% /ge95=0 last=1; server:wbd-v4-game-rx-:3431 8.252% /ge95=0 last=1; server:wbd-v4-game-rx-:3432 8.042% /ge95=0 last=1; client:wbd-v4-shared-t:3394 4.034% /ge95=0 last=2,0; client:wbd-v4-game-tx:3440 97.840% /ge95=116 last=0,2; client:wbd-v4-game-rx-:3441 2.345% /ge95=0 last=2,0; client:wbd-v4-game-rx-:3442 1.874% /ge95=0 last=0,2; client:wbd-v4-game-rx-:3443 1.765% /ge95=0 last=2,0; client:wbd-v4-game-rx-:3444 1.773% /ge95=0 last=2,0. App TCP worker tcp-client 2.311/4.000%; tcp-origin 5.924/8.000%.
- x64 Game2 Fixed6/down/0: server:wbd-v4-game-tx:4902 78.992% /ge95=0 last=2; server:wbd-v4-game-rx-:4903 5.445% /ge95=0 last=2; server:wbd-v4-game-rx-:4904 6.916% /ge95=0 last=2; client:wbd-v4-shared-t:4878 1.185% /ge95=0 last=0; client:wbd-v4-game-tx:4911 23.555% /ge95=0 last=0; client:wbd-v4-game-rx-:4912 16.882% /ge95=0 last=0; client:wbd-v4-game-rx-:4913 13.387% /ge95=0 last=0. App TCP worker tcp-client 3.647/8.000%; tcp-origin 2.454/4.000%.
- x64 Game2 Fixed6/down/1: server:wbd-v4-game-tx:4097 78.109% /ge95=0 last=2; server:wbd-v4-game-rx-:4098 5.529% /ge95=0 last=2; server:wbd-v4-game-rx-:4099 6.924% /ge95=0 last=2; client:wbd-v4-shared-t:4073 1.294% /ge95=0 last=0; client:wbd-v4-game-tx:4104 24.252% /ge95=0 last=0; client:wbd-v4-game-rx-:4105 16.773% /ge95=0 last=0; client:wbd-v4-game-rx-:4106 13.328% /ge95=0 last=0. App TCP worker tcp-client 3.807/18.000%; tcp-origin 2.445/4.000%.
- x64 Game2 Fixed6/up/0: server:wbd-v4-game-tx:2550 36.244% /ge95=0 last=2; server:wbd-v4-game-rx-:2551 14.824% /ge95=0 last=2; server:wbd-v4-game-rx-:2552 11.739% /ge95=0 last=2; client:wbd-v4-shared-t:2527 5.782% /ge95=0 last=0; client:wbd-v4-game-tx:2560 74.555% /ge95=0 last=0; client:wbd-v4-game-rx-:2561 7.429% /ge95=0 last=0; client:wbd-v4-game-rx-:2562 8.689% /ge95=0 last=0. App TCP worker tcp-client 1.958/3.000%; tcp-origin 10.882/13.000%.
- x64 Game2 Fixed6/up/1: server:wbd-v4-game-tx:3318 36.639% /ge95=0 last=2; server:wbd-v4-game-rx-:3319 15.050% /ge95=0 last=2; server:wbd-v4-game-rx-:3320 11.916% /ge95=0 last=2; client:wbd-v4-shared-t:3296 5.765% /ge95=0 last=0; client:wbd-v4-game-tx:3329 74.571% /ge95=0 last=0; client:wbd-v4-game-rx-:3330 7.521% /ge95=0 last=0; client:wbd-v4-game-rx-:3331 8.655% /ge95=0 last=0. App TCP worker tcp-client 1.950/3.000%; tcp-origin 10.908/13.000%.
- x64 Game4 Fixed6/down/0: server:wbd-v4-game-tx:3279 70.118% /ge95=0 last=2; server:wbd-v4-game-rx-:3280 6.681% /ge95=0 last=2; server:wbd-v4-game-rx-:3281 4.387% /ge95=0 last=2; server:wbd-v4-game-rx-:3282 4.269% /ge95=0 last=2; server:wbd-v4-game-rx-:3283 4.303% /ge95=0 last=2; client:wbd-v4-shared-t:3243 1.798% /ge95=0 last=0; client:wbd-v4-game-tx:3289 32.639% /ge95=0 last=0; client:wbd-v4-game-rx-:3290 10.101% /ge95=0 last=0; client:wbd-v4-game-rx-:3291 6.496% /ge95=0 last=0; client:wbd-v4-game-rx-:3292 6.277% /ge95=0 last=0; client:wbd-v4-game-rx-:3293 6.269% /ge95=0 last=0. App TCP worker tcp-client 4.269/9.000%; tcp-origin 1.244/2.000%.
- x64 Game4 Fixed6/down/1: server:wbd-v4-game-tx:2345 71.605% /ge95=0 last=2; server:wbd-v4-game-rx-:2347 6.479% /ge95=0 last=2; server:wbd-v4-game-rx-:2349 4.429% /ge95=0 last=2; server:wbd-v4-game-rx-:2351 4.185% /ge95=0 last=2; server:wbd-v4-game-rx-:2353 4.227% /ge95=0 last=2; client:wbd-v4-shared-t:2308 1.655% /ge95=0 last=0; client:wbd-v4-game-tx:2346 31.605% /ge95=0 last=0; client:wbd-v4-game-rx-:2348 10.345% /ge95=0 last=0; client:wbd-v4-game-rx-:2350 6.605% /ge95=0 last=0; client:wbd-v4-game-rx-:2352 6.412% /ge95=0 last=0; client:wbd-v4-game-rx-:2354 6.345% /ge95=0 last=0. App TCP worker tcp-client 3.874/9.000%; tcp-origin 1.277/2.000%.
- x64 Game4 Fixed6/up/0: server:wbd-v4-game-tx:4172 31.798% /ge95=0 last=2; server:wbd-v4-game-rx-:4173 10.025% /ge95=0 last=2; server:wbd-v4-game-rx-:4174 6.378% /ge95=0 last=2; server:wbd-v4-game-rx-:4175 6.134% /ge95=0 last=2; server:wbd-v4-game-rx-:4176 5.882% /ge95=0 last=2; client:wbd-v4-shared-t:4137 3.445% /ge95=0 last=0; client:wbd-v4-game-tx:4184 73.815% /ge95=0 last=0; client:wbd-v4-game-rx-:4185 5.933% /ge95=0 last=0; client:wbd-v4-game-rx-:4186 4.134% /ge95=0 last=0; client:wbd-v4-game-rx-:4187 3.975% /ge95=0 last=0; client:wbd-v4-game-rx-:4188 3.983% /ge95=0 last=0. App TCP worker tcp-client 1.202/2.001%; tcp-origin 3.950/6.000%.
- x64 Game4 Fixed6/up/1: server:wbd-v4-game-tx:5034 31.403% /ge95=0 last=2; server:wbd-v4-game-rx-:5035 10.034% /ge95=0 last=2; server:wbd-v4-game-rx-:5036 6.345% /ge95=0 last=2; server:wbd-v4-game-rx-:5037 6.109% /ge95=0 last=2; server:wbd-v4-game-rx-:5038 5.882% /ge95=0 last=2; client:wbd-v4-shared-t:4998 3.429% /ge95=0 last=0; client:wbd-v4-game-tx:5044 73.992% /ge95=0 last=0; client:wbd-v4-game-rx-:5045 5.908% /ge95=0 last=0; client:wbd-v4-game-rx-:5046 4.050% /ge95=0 last=0; client:wbd-v4-game-rx-:5047 3.899% /ge95=0 last=0; client:wbd-v4-game-rx-:5048 3.983% /ge95=0 last=0. App TCP worker tcp-client 1.218/2.000%; tcp-origin 3.916/6.000%.