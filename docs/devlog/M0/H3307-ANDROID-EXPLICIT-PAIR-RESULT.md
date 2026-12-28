# H3307 Android explicit delayed paired retransmission — representative actual crossover

## Provenance and independent fixture

Candidate `6937f0cdcaa8727b5673cfe0061c1b6019c81061`; same exact no-probe native [Android x64/ARM64 52214136517](https://github.com/lly8666/wbd-next/actions/runs/52214136517) and [Linux x64 peer 52214061083](https://github.com/lly8666/wbd-next/actions/runs/52214061083). All four real Android stock API36 x64 AVD jobs [52219286198](https://github.com/lly8666/wbd-next/actions/runs/52219286198) **SUCCESS**, 16 authenticated actual sessions, 8 independent same-host paired comparisons. Initial run 52218970035 failed fixture-only Python quote before product launch; no business repetition. [Offline aggregation 52221121482](https://github.com/lly8666/wbd-next/actions/runs/52221121482) SUCCESS, only original artifacts, exact same 16 business hashes/EOF, no additional product execution.

Original immutable artifacts (14-day retention):
- Normal Off [18020316547](https://github.com/lly8666/wbd-next/actions/runs/52219286198/artifacts/18020316547) SHA256 `335eee87635a6d7adf2a6626ba755113a2ebf73403c3c15016794ee7a6c60189`
- Normal Fixed6 [18020076484](https://github.com/lly8666/wbd-next/actions/runs/52219286198/artifacts/18020076484) SHA256 `7163dca9a814ba920739c10aa48e6721fe1ce8e6b13e0ea5d8bcabfae8f6358a`
- Game2 Fixed6 [18019867332](https://github.com/lly8666/wbd-next/actions/runs/52219286198/artifacts/18019867332) SHA256 `ba31c0edcddb0ab270e2f232601ef60457f6acfa64665758ab96b8ae13552ee3`
- Game4 Fixed6 [18020441994](https://github.com/lly8666/wbd-next/actions/runs/52219286198/artifacts/18020441994) SHA256 `6948e8aa2f6ebcd21a7ea511eb83bf8607cfeb35c2d2b3bb08c5464793ab87ee`

Each mode uses a single runner and fresh authenticated sessions: one unlimited TCP stream in one direction, 60 seconds each, OFF→ON or ON→OFF with crossed direction/order. Normal Off GE5; Fixed6 modes GE20. RTT400ms. Only actual outer endpoint IPv4 TCP flower class receives GE qdisc; origin LAN bypass has positive packets and zero qdisc drops; no physical bandwidth cap or unintended origin TCP shaping. Actual app voice and bulk UDP offered exactly 6000 and 12000 per arm; both pacing/offer controls qualified; independent gateway ping. CPU host/guest per-core samples, process ticks and formal receiver bins archived. Process actual /proc selected env is **only** `WBD_H3299_DELAYED_MIDDLE_RETRANS=0` or `1` on both endpoints. Android H3307 preference unset, default does not request server downlink (server1 explicit override here). H3305D actual product default preserved for both Normal arms, no H3305 cold/adapt override or prior rejected RAW/Game architecture, no RX stats probe setting, no ACK probe, no other selected override, no-probe production manifests; raw native counters remain. This tests explicit sender both directions on Android for comparison, not production promotion.

## All paired results (0 → 1)

Internal retry is actual bulk sender's aggregated native Middle logical `bytes_retrans / (bytes_sent - bytes_retrans)`; backup never added to logical attempts. Unit CPU seconds/formal delivered GiB, Android ticks at typical HZ100 as archived; client/server process values include their actual work and setup/drain sampling boundaries. Sender copy/receiver suppression are actual major-direction receipts, not predictions.

|Mode|TCP Mbps and change|Logical retry %|RTO|DSACK|Client CPU s/GiB|Server CPU s/GiB|Enabled actual extra / peer suppressed|
|---|---:|---:|---:|---:|---:|---:|---:|
|Normal Off UP|10.13→9.88 (-2.4%)|5.7296→5.4801|1→1|321→437|142.33→136.33|65.72→62.44|3658/3291|
|Normal Off DOWN|73.86→112.84 (52.8%)|7.7521→8.7700|1→1|4773→8256|32.62→30.16|25.55→25.62|63709/52185|
|Normal Fixed6 UP|16.70→28.27 (69.3%)|0.6615→0.2251|1→1|423→139|112.64→81.49|42.26→30.74|412/396|
|Normal Fixed6 DOWN|113.26→92.38 (-18.4%)|6.5705→5.8052|1→1|602→583|31.89→34.92|23.00→23.90|33397/25597|
|Game2 Fixed6 UP|27.95→28.48 (1.9%)|0.2478→0.1642|1→1|63→71|139.09→145.10|53.36→53.44|298/296|
|Game2 Fixed6 DOWN|43.27→46.66 (7.8%)|2.3183→3.3471|1→1|338→360|68.65→71.74|42.45→44.83|10003/8861|
|Game4 Fixed6 UP|16.93→17.52 (3.5%)|0.2296→0.1174|1→1|212→106|352.86→340.50|208.86→207.39|131/131|
|Game4 Fixed6 DOWN|37.81→38.77 (2.6%)|6.0644→6.8863|2→1|241→246|168.66→173.18|185.86→192.12|16869/15115|

All eight enabled major senders actually copied and peer suppressed. Both-end total actual extras 128482, receiver suppression 105877, actual backup non-copy 41 (Game4 Fixed DOWN only); all disabled sender/receiver counters zero. Game physical duplicates can also carry same identity, so do not equate every suppression to one unique delayed backup. Strict pair receipt conservation, bounded pending cleanup, no invalid/recommit, actual original copy→due dispatch minimum at least20ms; max 42.476ms Game4 Fixed DOWN. No fake zero fill for missing counters.

## Business quality and CPU capacity evidence

|Mode|Voice missed /6000|Bulk missed /12000|Voice RTT P99 ms|Ping /60|Ping P99 ms|First30 / last30 Mbps|Host core samples ≥95%|Guest core samples ≥95%|
|---|---:|---:|---:|---:|---:|---|---|---|
|Normal Off UP|280→295|558→557|830.8→830.8|56→56|835→840|1.78→1.54/18.48→18.23|0/0/0/0→0/0/0/0|0/0→0/0|
|Normal Off DOWN|240→300|445→579|831.2→832.0|53→54|409→829|35.60→74.49/112.13→151.19|0/0/0/0→1/1/1/1|0/0→1/1|
|Normal Fixed6 UP|98→83|211→164|441.1→435.1|58→60|434→826|2.05→2.30/31.36→54.24|0/0/0/0→0/0/0/0|0/0→0/0|
|Normal Fixed6 DOWN|126→129|301→245|432.6→432.2|59→58|433→436|75.59→50.68/150.94→134.07|1/1/1/1→1/1/1/1|1/2→1/1|
|Game2 Fixed6 UP|30→35|78→64|418.6→418.7|60→59|833→441|3.31→5.20/52.60→51.75|1/7/2/2→1/6/1/3|4/9→0/9|
|Game2 Fixed6 DOWN|73→89|167→181|418.0→419.6|57→60|410→423|38.80→41.24/47.74→52.07|0/1/1/1→1/1/1/1|1/0→1/1|
|Game4 Fixed6 UP|1→1|3→2|501.4→512.2|60→60|517→495|8.04→9.27/25.82→25.77|0/5/12/14→0/5/10/14|10/15→8/15|
|Game4 Fixed6 DOWN|256→299|503→617|588.6→592.6|59→59|586→555|34.98→36.23/40.63→41.32|7/14/15/15→13/17/19/19|6/15→16/19|

Host four logical cores / guest two vCPU; counts per actual sampled core, not proof physical core dedicated assignment. Game4 both directions show substantial saturation, especially ON DOWN; Game2 UP also pressure. Normal Off/Fixed UP neither arm has any ≥95% sample. Normal Fixed UP large throughput increase has very low startup delivery in both arms (first30 ~2M, second half sharply higher); not specific causal proof for the whole steady-state improvement. Normal Off DOWN and Normal Fixed UP gateway P99 increase ~400ms despite higher throughput. No physical phone test, no complete Android mode/FEC matrix, no global no-degradation claim.

Raw pressure from actual Android owner terminal counters and sampled exceptions, not lost UDP inference. “—” = this mode had no such terminal counter or no actual adaptation result; not numerically zero.

|Mode|Sampled RAW partial|Sampled RAW EAGAIN|Game terminal raw rejects|Native TCP M4 not-proven copied|Normal actual adapted SO_SNDBUF effective bytes|
|---|---:|---:|---:|---:|---:|
|Normal Off UP|0→0|0→0|—→—|0→0|—→—|
|Normal Off DOWN|0→0|0→0|—→—|0→0|—→—|
|Normal Fixed6 UP|2→3|0→0|—→—|19→18|524288→524288|
|Normal Fixed6 DOWN|1→1|0→0|—→—|0→0|524288→524288|
|Game2 Fixed6 UP|42→41|6→6|9766→7566|1266→816|—→—|
|Game2 Fixed6 DOWN|0→0|0→0|0→0|0→0|—→—|
|Game4 Fixed6 UP|8→6|2→1|83→90|12→0|—→—|
|Game4 Fixed6 DOWN|0→0|0→0|0→0|0→0|—→—|

No hard-stall recovery events in these actual arms. Both Normal Fixed UP and DOWN arms actually grow 229376→524288 bytes, same existing H3305D intervention. Normal Off did not need a real grow. Game2 UP raw rejects fall with ON while Game4 UP remain small. The Android runtime RAW/host resources are demonstrably workload-specific; cannot attribute all throughput deltas to the pair marker. No DNS business shaping/WSL used.

## Integrity

All 16 actual app/origin bytes and SHA exact, EOF true, both native readers joined, owned TUN removed. Formal window Mbps above excludes trailing drain; total hash bytes below include drain. Original run's outer fixture and actual business checks all green, unlike earlier Android exclusion adb unroot issue.

|Mode and arm|App/origin bytes|Exact SHA256|
|---|---:|---|
|Normal Off UP copy0|87736320|`75b82ef86d9e980eba496d22d9c2d37b42a9f1aeb2e8f4d5f7b0a404c3b675b9`|
|Normal Off UP copy1|81838080|`03da7ed2bcb375243611f9fa3c3f50617dcc948520f49e75c9001a562e8f50d9`|
|Normal Off DOWN copy0|579616768|`9d7cb7ec96a6615cce7e44f534545316d36b664d360c034b4d4c80a9028e0f21`|
|Normal Off DOWN copy1|891191296|`1a4b76c6e2cfe79ec15f0d3c58f3d0d6acef4c53ecc26a65887dcb029b3060fe`|
|Normal Fixed6 UP copy0|135446528|`7a428e5aeca0d57a221c368ab2d7b491cd1c5affa30c19daf1ce07731087a3fc`|
|Normal Fixed6 UP copy1|221970432|`934a31f107eeff5ec5ecb185880bb4d419e2f6d25f7146c1b3f93992851629c2`|
|Normal Fixed6 DOWN copy0|872890368|`9473498835150d0b0d73041788e6a349db3725f2b46becb33cd6b89ad031ae38`|
|Normal Fixed6 DOWN copy1|697810944|`44819db2ff29ed39106bbe473ec08fadf22d69903da956eced8319cee9cf1c4c`|
|Game2 Fixed6 UP copy0|213303296|`3d229317aadd3941db36e036a07d261da34bdab2e22b8c2f87b17165512a793f`|
|Game2 Fixed6 UP copy1|217006080|`c623a005b1eb792ba94d5222c8d79af9a9f15d1f050b80c70c14778894eabe7a`|
|Game2 Fixed6 DOWN copy0|328908800|`6095e70842a73802c0726c84b04ee9eacd3adbb78a37c033f261bd43bc0630cd`|
|Game2 Fixed6 DOWN copy1|357253120|`e7297a718fd73eb8e2a2ed9f4a8f9e98d1fc9614cab93eada7f2f3090f1451b7`|
|Game4 Fixed6 UP copy0|130154496|`cec748021f6574f0f1e1842f1485d33369e2bdd00b51d998ce420bb7388d7caf`|
|Game4 Fixed6 UP copy1|134430720|`3fe9721b8cd50c3ba5f35d37db73c3e1c86a970482de4a185a44404335556a81`|
|Game4 Fixed6 DOWN copy0|293371904|`b23bdf378a63149a8a821286f8d460155e43a45b80bb5ddf969b8e84f4873849`|
|Game4 Fixed6 DOWN copy1|294289408|`ffec8c3bef2b73ea8a169a9b11cc5322afb3e673a47a18cbecc88b8ca373bcc7`|

## Decision

Tagged pair/de-dup functionality works with real copy and suppression across tested Android mode/direction paths. Normal Fixed6 UP is promising quality/throughput/cost mixed positive except gateway tail; Normal Off DOWN strong speed increase but higher logical retry, UDP loss and gateway P99. Fixed6 DOWN throughput decreases substantially. Game2/4 UP generally lower logical retry, small throughput gains, but mixed CPU/voice effects; Game2/4 DOWN logical retry and quality costs grow. Keep Android default sender/receive preference as previously excluded, unless user explicitly directs new scope; no uniform Android benefit or physical device proof from this matrix. Original requested Android 4-mode representative tests done; no extra mode/direction/legacy tests. 
