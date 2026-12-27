# H3297 ordinary flow-fair Elastic work-service same-host test — 2026-12-27 UTC

## Recommendation
B provides real low-use flow service fairness on top of A admission. In observed Normal Fixed6 DOWN, both small and large low-rate flows retain near-zero loss and their end-to-end OWD P99 decreases from 220ms to 44–46ms, with TCP+1.46%, source CPU/GiB−0.77%, no expanded inventory. This supports a narrow Linux Normal server default, subject to owner decision. High-volume large UDP sees service redistribution (throughput−8.3%, OWD P99+70ms), while equal-rate high tiny UDP improves ~16.7% throughput. Middle residence P99 still170ms and aggregate large high-pressure Elastic P99 rises200→260ms; this is loss and service fairness for low occupancy, not all-traffic queue age elimination. No broad claims beyond actual scope and no repeat tests.

## Exact source and gates
- Combined experimental A+B+age product `bd07c0eb021923ac52dafa49ff96e4ed414dbfcb`; clean B source distinct. Native build [52036635485](https://github.com/lly8666/wbd-next/actions/runs/52036635485) fixture `d4a8dcb9b9338e058bb722f160bc1e6daa95fc8e`, exact x64 production no-probe manifest/hash; peer17945639827 SHA256a06bd12aaaf816daf52bde1c16d992910e971692aa18a51c2199b2d3120cb9a1. Actual unit log17946936069: 32 mailbox tests passed incl both A, both B and both diag tests, 0 failed; external selected scope test separately 1 passed.
- Unique actual pair [52037301636](https://github.com/lly8666/wbd-next/actions/runs/52037301636) success, fixture `246371117da9276b6c7efa541fd0f535e54d48d8` (`tools/h3297_fair_linux_pair.py`, `.github/workflows/qa-m0-h3297-fair-linux-pair.yml`), artifact17947326549 SHA2564bf53532786e693e5ccfbeb6bccf0577389f8f0ec32e2014d0babb17c7a0861f. Both arms actual flow-fair normal authenticated, A1 server, A0 client, D0 both, age1 both, B0 then B1 server, client B0 fixed. Real /proc env/source manifest, separate physical sender/receiver core pin, same-host monotonic namespace, same H3296 4TCP 75s, underlay netem25ms both directions/no rate limit, two high equal6kpps tiny128B flows, high large2kpps/1152B, small/large 100pps down voice and 50pps reverse voice echo, direct5pps. 8/8 TCP SHA/EOF across arms, both 8/8 short exact ≤2s, real Fixed6, actual same credit capacity1056, owned Stop/TUN cleanup, no all-flow probe. Same age sampling instrumentation in both, not absolute production CPU benchmark. 
## Actual A1 B0 → B1
|Metric|B0|B1|
|---|---:|---:|
|TCP Mbps|273.238|277.240|
|Server cpu s / cpu s/GiB|72.35 / 28.677|72.68 / 28.455|
|Client cpu s / cpu s/GiB|65.64 / 26.018|65.45 / 25.625|
|Gateway Ping received/P99 ms|200/200 /59.4|200/200 /58.0|
|Short exact/P99 ms|8/8 /315.206|8/8 /407.618|
|Same-size high UDP Jain delivery ratio|0.999999999891|0.999999997931|

|B|flow|offered total|received total|formal forward misses|formal echo received|formal OWD/RTT P99 ms|formal relative +50/100/150ms OWD deadline miss|RTT deadline miss|
|---:|---|---:|---:|---:|---:|---:|---:|---:|
|0|voice-up|5000|5000|0|3750|27.347/246.07|0/0/0|3592/2835/1235|
|0|voice-down|10000|9998|2|7498|220.393/246.112|7178/5676/2438|7183/5702/2463|
|0|voice-down-large|10000|9995|5|7495|220.435/245.918|7177/5677/2434|7183/5704/2460|
|0|direct-underlay|500|500|0|375|25.208/50.356|0/0/0|0/0/0|
|0|small-bulk-a|449368|116731|bulk|—|214.601/—|—|—|
|0|small-bulk-b|449528|116775|bulk|—|215.248/—|—|—|
|0|large-bulk|149940|93450|bulk|—|216.721/—|—|—|
|1|voice-up|5000|5000|0|3750|27.986/67.016|0/0/0|0/0/0|
|1|voice-down|10000|9996|4|7496|44.069/70.899|5/4/4|5/4/4|
|1|voice-down-large|10000|9998|2|7498|45.843/72.315|3/2/2|3/2/2|
|1|direct-underlay|500|500|0|375|25.195/50.719|0/0/0|0/0/0|
|1|small-bulk-a|449560|136170|bulk|—|206.813/—|—|—|
|1|small-bulk-b|449496|136163|bulk|—|207.723/—|—|—|
|1|large-bulk|149872|85709|bulk|—|287.063/—|—|—|

All voice full formal offers 3750 UP and7500 each DOWN, 15s prelude+10s recovery included in total values. Direct375/375 formal echo and forward, ~50ms RTT P99 both. Application socket drops0, qdisc drops0. Two equal high bulk tiny same-rate shares remain almost exactly equal, delivery 116731/116775→136170/136163; total throughput3.1825→3.7125Mbps. High large delivery93450→85709, throughput11.460→10.508Mbps; OWD P99 216.721→287.063ms. This is a real workload tradeoff, not a zero-side-effect claim.
  
Actual B service: enabled only server candidate, H3297_FAIR_ELASTIC_SERVICE_START generation1 normal server; STOP activations9 barriers0 served342925 pending0 consistent=true. Baseline no B markers. A STOP attempts614013→580099, replacements77375→55632, refused536638→524467, protected tail36302→32156, consistent true. Real source cap1056 peak1056, total admitted Elastic537216→549479; served351968→383057; refused536638→524467, evicted185248→166422, pending0. Loaded application UDP missing (all high bulk+down voice+UP echo)721887→690892 vs actual source refuse+evict721886→690889, residual1→3 not exact causality. All actual received source driver publications completed pending0 full0: server5,175,423→5,304,527; client2,252,576→2,281,099. Receiver AF_PACKET offered5,175,420→5,304,524 kernel drops758→1162 (~0.0146→0.0219%); reverse2,252,582→2,281,105 drops0. Do not conflate physical socket drops with application loss; FEC active, measured app UDP residual small. 
## Actual server queue age samples
Both A-enabled source arms, true sampled stamps through original inventory and arena. All strata/flow sample pending=0, inferred=0, pending_consistent=true, inventory_items=expected=0 and inventory_consistent=true at real Stop. No >=1s overflow, no untracked flows. Served age hist excludes evicted; quantiles bucket upper ms. All six exact FNV identities matched. 
|B|stratum 0/1 Middle,2/3 Local,4/5 small Elastic,6/7 large Elastic,8/9 unknown; odd≥75%base|sample admitted|served|evicted|P50/P95/P99 upper ms|
|---:|---:|---:|---:|---:|---:|
|0|0|129|129|0|18/88/110|
|0|1|2675|2675|0|110/160/170|
|0|2|0|0|0|0/0/0|
|0|3|1|1|0|0.8/0.8/0.8|
|0|4|302|301|1|0.1/94/130|
|0|5|2932|1650|1282|130/180/190|
|0|6|69|69|0|0.1/110/130|
|0|7|914|768|146|130/190/200|
|0|8|0|0|0|0/0/0|
|0|9|0|0|0|0/0/0|
|1|0|167|167|0|11/63/98|
|1|1|2843|2843|0|95/160/170|
|1|2|0|0|0|0/0/0|
|1|3|1|1|0|1.3/1.3/1.3|
|1|4|334|333|1|0.1/120/200|
|1|5|3056|1939|1117|110/170/190|
|1|6|79|79|0|0.1/90/130|
|1|7|862|698|164|150/240/260|
|1|8|0|0|0|0/0/0|
|1|9|0|0|0|0/0/0|

|B|matched UDP tuple|sample admitted|served|evicted|P50/P95/P99 upper ms|
|---:|---|---:|---:|---:|---:|
|0|voice-down-large|91|91|0|130/190/240|
|0|voice-up|31|31|0|110/190/190|
|0|voice-down|71|71|0|110/190/200|
|0|small-bulk-a|1571|913|658|120/180/190|
|0|small-bulk-b|1561|936|625|120/180/190|
|0|large-bulk|892|746|146|130/190/190|
|1|voice-down-large|80|80|0|0.4/4.4/11|
|1|voice-up|49|49|0|0.9/5/8.2|
|1|voice-down|69|69|0|1.1/6.4/42|
|1|small-bulk-a|1602|1048|554|100/170/190|
|1|small-bulk-b|1670|1106|564|110/170/200|
|1|large-bulk|861|697|164|150/240/260|

Refusal snapshots 1/1024: 524→512, incoming live average171.85→181.70, largest172.23→182.00, max share42.07→43.73%, unknown0, incoming live<=1 sampled0. Base average1016.07→1016.02, Elastic539.43→539.24. The queue remains full; actual scheduler serves sparse small/larger flows quickly by fair work distribution across ready inventory rather than shrinking or rate-capping. B source low tuple sampled service (small71/71→69/69; large91/91→80/80; UP31/31→49/49) all sample evicted0. Small low P99 200→42ms, large240→11ms, UP190→8.2ms, strongly corroborated by full real business traces. Large bulk service latency rises, so do not claim all traffic age decreased. No actual unknown barrier occurred in this fixture (barriers0), unit separately exercised global-tail/unknown epoch semantics. No other business tests launched.