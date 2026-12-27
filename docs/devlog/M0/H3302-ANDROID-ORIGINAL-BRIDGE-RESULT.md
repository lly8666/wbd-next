# H3302 Android original bridge actual receipts — UP complete; DOWN external bottleneck retained

## Identity and qualification
- Exact product `6e1903b56f54b501f3bf1eff98864f7293191fd0` compiled Android x64/ARM64 [52088929230](https://github.com/lly8666/wbd-next/actions/runs/52088929230) and Linux final peer [52088929164](https://github.com/lly8666/wbd-next/actions/runs/52088929164), all successful. Real [52089859179](https://github.com/lly8666/wbd-next/actions/runs/52089859179), Normal Fixed6 job161065852527 **SUCCESS** artifact17969020658 SHA256 af9eb65ea19b0e43fc7f6878d779d84b83b6608dcaeae917b69d02b32d52d2cb; Game2 Fixed6 job161065852797 **FAILURE only strict summary parser** artifact17968293630 SHA256 95a615e118b8c499ae4faf82bfff49b637e2f65c220c10fdb1baa19d6cc9ebe0. Both ZIPs independently downloaded, digest and CRC matched. Root result for both status PASS_SCOPED, business qualification PASS_SCOPED_STOCK_ROOTED_CLI, product source exact.
- Stock Android API36 x64 userdebug stock Wi-Fi TAP/ordinary UID10150, actual app sockets, Linux native server. One unlimited TCP in one direction only, 60s formal receiver bins, 100pps/192B voice-shaped UDP with reverse echo, 200pps/192B distinct UDP one-way, gateway ICMP60. No opposite-direction bulk TCP, no additional short-flow latency probes. Same AVD runner within each direction/mode pair, actual client AND server process selector explicit0/1, exact authenticated Fixed6 mode; Game2 two genuine lanes. Guest 2 vCPU, host 4 logical CPUs, no forced native CPU affinity. Android ARM64 build alone is not physical/ARM runtime evidence.
- **8/8 actual TCP application same bytes/hash/EOF both endpoints, all eight root direct_cli_business stop entries Android/Linux joined_reader=true / owned_tuns_removed=true, actual logical owner STOP.** Actual formal TCP bytes distinguished from all TCP including drain. No manual rate cap.
- Game2 DOWN0 failure: original client Rust START is interleaved with the Go line, exactly:
```
H3299_DELAYED_RETRANS_START carrier=game2 role=2026/12/27 09:45:39 V4_PUBLIC_GAME_GROUP_LANE_READY role=client group_generation=1 lane=1 local_port=44100 server_port=443 protected_TLS=1 original_Rust_M4=1 grouped_commit=1
client enabled=0 generation=3
```
Exact continuation reconstructs intended `carrier=game2 role=client enabled=0 generation=3`. Independently actual /proc client and server selector0, complete enabled=false H3299 STOP, zero pair TX/RX, actual Game mode/lanes, app exact bytes/EOF and both owned Stop establish this original leg. Original verdict KeyError('enabled') retained, **not reported official green**. No missing evidence imputed as zeros.

## App outcomes (original mixed bridge)
|mode direction arm|TCP Mbps|formal bytes|lifetime bytes|positive 1s bins|voice miss/6000 (%)|bulk miss/12000 (%)|echo returned / RTT P99 ms|gateway ping received/60 P50/P95/P99 ms|
|---|---:|---:|---:|---:|---|---|---|---|
|normal down-0|0.154|1152608|1261568|57/60|1287 (21.450%)|2578 (21.483%)|4607 / 645.911|58 / 400/437/873|
|normal down-1|0.209|1571080|1916928|59/60|1301 (21.683%)|2556 (21.300%)|4576 / 1030.885|58 / 400/425/442|
|normal up-0|8.433|63246729|71139328|60/60|662 (11.033%)|1100 (9.167%)|4262 / 1026.652|54 / 400/416/425|
|normal up-1|13.670|102521547|106938368|56/60|592 (9.867%)|1157 (9.642%)|4269 / 659.463|55 / 400/425/438|
|game2 down-0|0.119|893416|966656|55/60|1185 (19.750%)|2412 (20.100%)|4698 / 611.262|60 / 400/402/408|
|game2 down-1|0.121|907896|999424|59/60|1246 (20.767%)|2468 (20.567%)|4645 / 610.798|60 / 400/408/883|
|game2 up-0|31.621|237160000|246562816|60/60|35 (0.583%)|89 (0.742%)|4742 / 618.221|60 / 402/426/434|
|game2 up-1|31.149|233620660|238141440|60/60|37 (0.617%)|78 (0.650%)|4753 / 620.878|60 / 406/433/440|

Exact application SHA256 (same in app and origin), lifetime bytes and both EOF true in every row:
- normal down-0: 1261568B `bfa54963dd6886dd74d3cafa49ed60af022d4d6b975ec7fe7bc522e9a04a4dc2`.
- normal down-1: 1916928B `a2c5a63df1d01d8beee2c2c20f5fb2ea24a64e33aeb026eeef9f940e4e8e1a6d`.
- normal up-0: 71139328B `e3a8e38b2f078944c86c94284d47c3b74e80842e67fb88285c829b5dd562f5c0`.
- normal up-1: 106938368B `690713b8f6ab7158d0859068ca8e51c0de5ae3a5e489957d0a1fa1e0b0cb3649`.
- game2 down-0: 966656B `d069c6ad9249ebcad0df6fc41c0578769545fb1b2ff10ebded0a945e08fcb600`.
- game2 down-1: 999424B `c90ddd9c8e256f96d4c8617cb5bdd21e788a9a462732b83ce9ae9634c49224f6`.
- game2 up-0: 246562816B `e40ea4f99f7aaaf36dfea19bb45fdbc2bb168637c8abec39feb0d5fccfc08182`.
- game2 up-1: 238141440B `b1221363d1beeb362d168bac8db2b515ae2b9551c2cd91436d75917a54953dc5`.

Normal UP formal throughput +62.10%; Game2 UP -1.49%. Original DOWN Normal 0.153681→0.209477Mbps and Game2 0.119122→0.121053Mbps are **valid functional pair receipts but INVALID for intended maximum tunnel-only downstream comparison** due independently impaired origin socket. No performance percentage for these Down tests is eligible for selected defaults. The historical source also shapes app echo on the extra LAN return, explaining ~600ms application echo vs gateway ~400ms. See exact topology below.

## Actual pair and TCP receipt accounting
Sender-side copied-original and ordinary Conn retry counters are separate: logical retries may fail before actual-copy; extra backup never enters logical local resend statistics. Inner extra byte ratio is actual `actual_copied_inner_bytes/original_copied_inner_bytes`, not on-wire FEC or limit. Duration is actual positive original copy→existing delayed ready insertion, not physical delivery time. All OFF legs both roles true zero extra/marked/decoded. All ON per-role reports `consistent=true`, old H3299 retained/scheduled/receipt consistency true, pending/cleared/cap_blocked=0, no PairRx invalid/capacity_fail_open/recommit. All actual marked originals and extras use genuine existing carrier/FEC.

|ON leg sender|marked / refused|actual copied original Retx packets/bytes|retained/scheduled/dispatched/receipts|actual extra packets/inner bytes|noncopy|extra inner ratio|delay min/avg/max ms|peer decoded=admitted+suppressed+rejected|peer tracked/expired/live/peak|
|---|---|---|---|---|---:|---:|---|---|---|
|normal down-1 client|1/0|1/53|1/1/1/1|1/53|0|0.077%|20.094/20.094/20.094|0=0+0+0|0/0/0/0|
|normal down-1 server|46/0|46/51034|46/46/46/46|46/51034|0|2.324%|20.039/20.084/21.051|92=46+46+0|46/45/1/14|
|normal up-1 client|13650/0|7827/9901155|7827/7827/7827/7827|7199/9106735|628|8.102%|20.000/20.159/22.896|14201=7743+6458+0|7743/7713/30/2147|
|normal up-1 server|1/0|1/53|1/1/1/1|1/53|0|0.039%|20.071/20.071/20.071|2=1+1+0|1/0/1/1|
|game2 down-1 client|0/0|0/0|0/0/0/0|0/0|0|0.000%|—|0=0+0+0|0/0/0/0|
|game2 down-1 server|5/0|5/3913|5/5/5/5|5/3913|0|0.329%|20.024/20.053/20.063|10=5+5+0|5/2/3/3|
|game2 up-1 client|539/0|539/672672|539/539/539/539|539/672672|0|0.272%|20.003/20.499/22.040|1078=539+539+0|539/527/12/159|
|game2 up-1 server|7/0|7/7438|7/7/7/7|7/7438|0|5.149%|20.062/20.672/21.261|14=7+7+0|7/6/1/6|

Normal UP marked13650 retrans attempts vs actual copied-original7827. Positive source copied does not prove peer acceptance: Normal UP extra7199/7827 and peer decoded14201=7743 admitted+6458 suppressed, exactly including real candidate loss; cannot label every missing copy as queue rejection. No marker accepted as second logical TCP DATA. Normal DOWN reverse copy1 (53B) peer decoded0; genuine sender positive copy but absent peer receipt. Game UP 539+539 fully accounted at server; all 539 original Retx actual and 539 extras, each pair suppressed once. Reverse diagnostic seven pairs both copies arrived and client suppresses7. Game DOWN server five copied pairs both arrived, client 5 suppressions; low-load functional only.

|mode direction arm|bulk sender Conn bytes_sent|logical retrans bytes / % first send|retx count|RTO|DSACK|recoveries/undos/region waves|
|---|---:|---|---:|---:|---:|---|
|normal down-0|1296716|35147 / 2.7860%|37|2|21|15/9/11|
|normal down-1|1965571|48642 / 2.5375%|46|2|28|15/7/9|
|normal up-0|78139552|7000223 / 9.8402%|5771|6|136|41/8/155|
|normal up-1|123495819|16557450 / 15.4832%|13651|9|142|34/7/159|
|game2 down-0|972262|5605 / 0.5798%|10|0|6|5/3/1|
|game2 down-1|1003078|3653 / 0.3655%|5|0|4|1/0/1|
|game2 up-0|247358157|795340 / 0.3226%|665|1|153|76/46/76|
|game2 up-1|238786085|644644 / 0.2707%|539|1|117|72/52/48|

**Normal UP** logical retry first-send ratio 9.84→15.48%, RTO6→9, DSACK136→142, despite throughput increase; source pressure separate. Android client RAW actual H3285 send stalls 1→2 (age2002ms /2046+2058ms, poll_writable=false; outq229440/230976/229888 B vs effective sndbuf229376; same-port reopen and real copy recovery). Actual FEC source M4 noncopy6122→15067, parity noncopy21326→41434, native original logical M4 not-proven4833→13005; these are not claimed network loss. Both ends Middle admission full0 and RAW RX socket drops0. H3299 extra 628 real noncopy / 794420B. No implication that the intentional duplicate alone caused pressure or fixed it. Normal UDP primary loss remains high (~10%). **Game UP** logical retries665→539, byte ratio .3226→.2707%, DSACK153→117, RTO1→1; client real Middle full90→163 and TUN queue35→74. Peer Middle full0. All RAW RX AF_PACKET drops0. No broad default based on these pairs.

## CPU and original qdisc
Thread CPU seconds are actual native role receipts where available (Normal client RX/TX; Game per-lane RX1/RX2); Normal server worker split and Game TX separate thread receipts absent in this artifact, not imputed from process minus RX. Process CPU from raw ticks (host HZ100; stock Android raw ticks typically100, as historical fixture); guest busy excludes idle+iowait, includes steal; host max 2s interval and count>=95 retained. The process and thread observation boundaries differ (threads include setup/teardown); don't subtract to claim TX CPU. 
|mode direction arm|client/server CPU s (sample elapsed)|client/server RX threads or RX/TX CPU s|guest average busy c0/c1 %|guest max interval % / count >=95|host max interval % / count >=95|tap egress toward client sent/drop (loss%)|server veth egress sent/drop (loss%)|
|---|---|---|---|---|---|---|---|
|normal down-0|1.96/1.75 (67.67)|0.851/0.984 ; not logged|5.91/6.49|75.12 / 0|83.08 / 0|35147/9011 (20.406%)|31209/7764 (19.921%)|
|normal down-1|2.48/2.36 (85.46)|1.027/1.184 ; not logged|6.43/7.76|73.43 / 0|81.28 / 0|36576/9238 (20.164%)|32269/8021 (19.908%)|
|normal up-0|9.65/4.35 (71.03)|1.160/7.913 ; not logged|15.63/22.36|98.21 / 1|100.00 / 4|60164/15066 (20.027%)|138743/34981 (20.136%)|
|normal up-1|13.01/5.62 (67.72)|1.335/11.046 ; not logged|14.56/27.40|87.32 / 0|91.58 / 0|77838/19272 (19.846%)|200373/50008 (19.973%)|
|game2 down-0|2.99/2.89 (70.54)|0.585/0.394 ; 0.392/0.260|8.15/11.52|74.40 / 0|79.60 / 0|78598/20232 (20.472%)|49270/12158 (19.792%)|
|game2 down-1|2.45/2.04 (67.68)|0.431/0.335 ; 0.297/0.199|7.80/11.35|86.34 / 0|90.59 / 0|78268/19530 (19.970%)|48625/12267 (20.146%)|
|game2 up-0|26.95/11.41 (67.51)|1.641/1.591 ; 3.671/2.683|44.68/54.06|100.00 / 12|100.00 / 11|272701/68008 (19.961%)|840132/210051 (20.001%)|
|game2 up-1|30.03/12.16 (67.66)|1.931/1.841 ; 3.811/2.733|46.78/54.87|100.00 / 15|100.00 / 11|284470/71427 (20.070%)|823159/204845 (19.926%)|

Actual netem GE20 p .0710714, r .25, bad .9, good .001, 200ms each direction, limit262144 unfiltered root on both devices. Qdisc denominator sent+dropped is not actual independent TCP or FEC residual. Down CPU very low; Game UP some guest/host intervals saturated (guest >=95 count12→15 across cores, host11→11); no claim CPU clean absolute pair. Normal UP process CPU client9.65→13.01s, server4.35→5.62s; speed gain cost normalized CPU/GiB improves but RAW source stall count worsens. Game UP client26.95→30.03 s and server11.41→12.16s at similar/slightly lower throughput: normalized cost worse. All actual UDP offers correct 6000/12000, no >10ms lateness.

## Why historical DOWN bridge must be repaired independently
Exact historical fixture `tools/m0_android_root_fixture.py` lines179–188: Linux namespace SERVER `wan0` peer m0droids0 and ORIGIN `wan0` peer m0droido0 share isolated bridge m0droidbr0, server 10.248.79.2, actual emulator wlan0 10.248.79.3, origin 198.19.79.2. Server→origin and origin→server /32 direct `wan0` routes. Existing `tools/h3299_android_mixed.py` lines183–198 runs full-device root netem on both m0droids0 and m0droidtap0. m0droids0 egress **also** carries origin's DATA from 198.19.79.2, so DOWN separate ordinary Linux TCP origin sender has additional 200ms GE20 **before** data enters Rust Middle. This is not the tunnel and cannot be repaired by copy policy. Raw origin namespace `/proc/net/snmp` TCP OutSegs/RetransSegs deltas from network-before/after: Game DOWN0 671/184, DOWN1 698/167; Normal DOWN0 876/189, DOWN1 1331/256; all UP origin RetransSegs0. Exact origin sender totals only 0.967/0.999MB Game, 1.262/1.917MB Normal in60s; sender already underoffering, downstream CPU/queue low and primary UDP loss around20% because origin path impaired. These figures are independent pre-Middle origin kernel TCP, not Middle retries. Therefore Down functional (positive pair proof and hash/EOF) but **not accepted as maximum tunnel-only Down**. Historical UP origin TCP ACK plus reverse UDP echo still passes extra GE20/200ms path; keep this evidence and topology caveat, no repeated UP requested.

A surgical fixture-only correction (same exact product and archived packages) classifies actual outer IPv4 TCP endpoint pair not origin/ARP. Root prio handle1: 2 bands all 16 priorities map 1:2; exact src/dst /32 flower ip_proto tcp to 1:1, child GE20/200ms unchanged, pfifo20: 1:2 unshaped; actual bridge/namespace/route/IP and exact filters verified; child netem real packet/drop positive, m0droids0 bypass positive with no drops. Corrected DOWN-only follow-up 52091357259 tracked separately; this document does not repeat or replace earlier real business arms. Parser exact interleave reconstruction only. No new default or physical handset conclusion.

