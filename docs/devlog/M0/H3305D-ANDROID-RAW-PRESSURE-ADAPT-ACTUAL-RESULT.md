# H3305D Android Normal RAW pressure-adaptive send buffer actual final result

## Conclusion

**The targeted D design is the strongest qualified candidate for narrow Android Normal RAW scope; not evidence for broader default modes or a guaranteed throughput gain.** Two independent same-AVD 60s Fixed6 GE20 UP A/B pairs, opposite order, four actual completed arms. Both D arms began with the original effective buffer229376 and cold disabled, then one actual pressure-qualified partial send with true not-writable and outq at capacity caused a real resize to524288. No unconditional cold growth, no A1 credit or B relay. Both D arms reduced bulk logical retrans massively (15.63→0.302%,14.04→0.387%). In AB throughput +263%, small ordinary quality variation/no baseline physical noncopy; in BA throughput −7.77%, real baseline bad sender and two hard stalls, voice missing 551→65/6000, bulk1128→173/12000, Ping50→59/60. The pressure-aware conditional intervention is more persuasive than blind expansion, but actual growth occurred late in each formal window, so full-window gains cannot be wholly attributed to resizing. Bounded scope Android Normal client RAW upper direction qualification only; no D DOWN/Game/physical handset or post-growth reapply actual test. Code may be conservatively selected in its existing narrow scope, keep explicit rollback and H3285; never claim D universally faster or proven full duplex. No more test loops, no commits/actions from fixture analyst.

## Exact actual provenance and traffic

- Actual [run 52134930342](https://github.com/lly8666/wbd-next/actions/runs/52134930342); fixture `261a135c178970bf1b6854a8494d562fe00ffab1`; exact product `6f46cd80e6c03cacda5179fbfcf23bdb052f0583`, Android signed x64 native run52133907537, Linux x64 peer52133907518. Both jobs official SUCCESS: 161210158363 (AB 0→1), 161210158642 (BA 1→0). Native and workflow SHA256SUMS, exact product source, production/no test-probe feature checks passed; independently verified archived product-inputs-current/replayed files byte-identical including crates tree `3e9cb5b710acb1a76d5d766890c2a23c9151ac10`.
- AB artifact17986705875 SHA256 `80e79cc058b9c0da1cb45a44ac8b3bbaf2731f5ce0af387aa0d479c90179f2f7`; BA artifact17986627355 SHA256 `eb7781ae43a138cf6e1549d58eebe967879476b6bfce50a6af68b7837c52b244`. Downloaded bytes match advertised digests.
- Both pairs separate stock Android API36 x64 AVD/host, same AVD within pair with fresh authenticated ownership (generation1 each arm), 60s single unlimited ordinary-app TCP UP, 192B UDP100pps echo and UDP200pps bulk, both actual offers6000/12000,60 tunnel gateway pings. Actual fixed profile6 both roles, no pending. True Android RAW, Linux L4 AF_XDP copy mode slots256 actual_zerocopy0, original flow-fair. Actual live proc env H3299=0 RX_PACKET_STATS=1 on both, credit0/relay0/cold0 on all and both roles; **only client** ADAPT0→1, Linux0. No A1/B engine/relay/FD receipts. Outer-only 200ms each direction GE20 exact outer TCP src/dst 10.248.79.3/10.248.79.2 and reverse; no physical rate cap; LAN origin/server unshaped pfifo bypass real traffic zero drops, no origin contamination. All four full TCP SHA/EOF and both owned readers joined/TUN removed, error-free. A0 and C0 both unchanged initial buffer and real cold disabled marker; D1 uses same original before growth.

## Results (always A0→D1, even BA reversed order)

|Metric|AB|BA|
|---|---:|---:|
|Formal delivered TCP Mbps|5.53112→20.08519 (+263.13%)|21.89706→20.19604 (−7.77%)|
|Formal receiver bytes|41483387→150638940|164227945→151470280|
|Terminal exact TCP bytes|43941888→161316864|166723584→159744000|
|Bulk logical first-send bytes|43941889→161316865|166723585→159744001|
|Bulk logical retrans bytes|6868006→487626|23410900→617417|
|Bulk retry retrans/first|15.62975%→0.30228%|14.04174%→0.38650%|
|RTO|1→1|9→1|
|DSACK duplicates|4823→157|316→301|
|Voice missing /6000|94→103|551→65|
|Voice echo returned /6000|5855→5831|5410→5865|
|Voice p50/p95/p99 ms|400.746/420.823/436.901→400.861/420.852/440.769|401.687/421.571/441.006→401.455/421.475/441.148|
|Voice >1s count|0→0|0→0|
|Bulk UDP missing/12000|205→219|1128→173|
|Ping returned /60|59→59|50→59|
|Ping P99 ms|425→424|422→425|
|Android CPU ticks (approx100Hz)|651→1164 (+78.8%)|1823→1537 (−15.7%)|
|Android CPU sec/GiB formal (~100Hz)|168.50→82.97 (−50.76%)|119.19→108.95 (−8.59%)|
|Linux CPU seconds (host HZ100)|3.63→5.49|6.37→6.08|
|Linux CPU sec/GiB formal|93.96→39.13|41.65→43.10|

Bulk logical denom actual sender `H3299_MIDDLE_TCP_STOP dst=45940`, bytes_sent−bytes_retrans; separate small connection45912 excluded, not exactly same as aggregate summary. TCP exact hashes: AB A0 `f185a04c2902b9a523fbf4c5eb694fb108b6cc28d64cc8f9bfa48831938fa549`; AB D1 `d1e1654357d3b1af9ccf8ef752be820994a6d17336e44177c4c4ef27e5de7789`; BA A0 `9b4e7cf3d7347ea34f4f6a1b8fd9d9d4c4a8da58977b930814aa340e1eb57e0d`; BA D1 `56599dd2bd9116271e46d0a72ed51c2e11d8e1ff2edffcf30e192da302f4c25b`.

CPU measured 35 error-free samples/34 intervals each arm, inclusive setup/drain elapsed AB67.648→67.595s, BA67.532→67.675s; Android guest USER_HZ not queried so raw ticks primary and seconds/GiB approximate assuming100. Unit denominator formal receiver TCP, not offered or terminal. Absolute AB rises with much more delivered data, cannot say absolute CPU lower; BA absolute lower. Host mean busy per-core AB [15.5,17.8,17.9,17.4]→[20.6,23.7,25.3,25.5]%; guest[12.9,19.1]→[20.9,28.9]%, all sampled >=95% count0. BA host[26.0,35.4,33.1,34.2]→[23.9,29.7,29.2,30.3]%; host >=95% count[1,1,0,1]→[0,0,0,0], guest avg[23.7,39.0]→[22.9,33.8] and >=95 count[1,1]→[0,0]. Short guest CPU steal peaks BA baseline up to50%, candidate31%; no sustained high-core saturation, but AVD scheduling variance not excluded.

## Direct pressure and true buffer capacity

All initial cold receipts match: generation1 role client RAW IPv4 port44100 fd15, requested0 attempted0 before=after229376 apply_ok1 disabled. Both A0 ADAPT_STOP enabled0 probes/qualified/attempted/increased/effective all0. Linux server both all0; no sample/resize/reapply.
- AB D1 exact sample `trigger=partial submitted=25 copied=22 before_effective=229376 outq=231616 writable=0 poll_error=0 pressure=1 eligible=1`; actual RESULT `before_effective=229376 after_effective=524288 increased=1 apply_ok=1`, same generation1 port44100 fd15.
- BA D1 exact sample `trigger=partial submitted=25 copied=18 before_effective=229376 outq=229440 writable=0 poll_error=0 pressure=1 eligible=1`; actual RESULT same before→after and same role/gen/family/port/fd.
- Both D1 final STOP enabled1 probes1 qualified1 attempted1 increased1 effective524288. Both true not-writable and outq≥effective capacity, satisfying positive-short pressure predicate independently of unavailable errno. Requested adaptive1MiB code, actual kernel clamp524288 (+128.57%), not fictitious 1MiB. Trigger witnessed by explicit raw pressure/readback not every partial, no extra A1/B. Each at most one attempt per generation. No separate cold enqueue, no new protocol retry, no D reapply record because no actual route/stall re-open in either D1. Reapply unit guard verified in code/build tests, **actual reapply not exercised**. No dormant candidate arm.

## Actual M4/FEC, queue and raw fault scope

|Lifetime witness|AB0→D|BA0→D|
|---|---:|---:|
|Client TCP M4 positive copied/non-proven|41947/0→133450/0|137179/19627→132260/0|
|FEC source actual accepted/not_sent|60180/0→151679/0|154042/20983→150487/0|
|FEC actual repair copied|78904→192320|172238→190774|
|FEC M2 uncertain|0→0|0→0|
|Server TCP M4 copied/non-proven|114/0→114/0|114/0→114/0|
|Server FEC source/repair actual positive|41462/54443→49040/63490|49513/64298→52574/67898|
|Client work credit peak/capacity|140/1056→242/1056|88/1056→152/1056|
|Work refused / UDP evicted / pending|0/0/0→0/0/0|0/0/0→0/0/0|
|H3271 early/full both roles|0→0|0→0|
|H3285 attempts/reopened|0/0→0/0|2/2→0/0|
|Client raw AF_PACKET packets/drops|88012/0→101812/0|103459/0→108526/0|
|Server raw AF_PACKET packets/drops|114917/0→279607/0|264473/0→278536/0|

D source intentionally no A1 actual FD aggregate; do not synthesize it. M4/accepted/not_sent distinct owner counters; raw fault sampled count not equal lifetime lost packets. Receiver source FEC proof server unavailable, no extra probe, do not infer FEC recovery from mixed raw counts. AB baseline had no source non-send/physical noncopy and no sampled raw fault, yet logical retx15.63%; huge DSACK4823 indicates logical recovery/duplicate behavior but not specific outer cause. No attribution of AB entire improvement to avoided physical noncopy; BA noncopy evidence direct and strong.

Native raw fault classification independently read all actual sample logs: AB A0 none; D1 one positive-short PartialErrnoUnavailable25/22. BA0 23 sampled positive-short PartialErrnoUnavailable sum submitted513/copied255 and 5 explicit Backpressure submitted44/copied0; D1 two positive-short samples total54/45 and no explicit Backpressure. BA0 real H3285 two socket readbacks, old fd15 blocked actual229952B outq vs229376 effective, 21 samples age2048ms, poll_writable=false/poll_error=false, re-open fd19 with outq0, old fence drained positive5. Then fd19 outq230336, same effective, age2061ms/21 samples false writable, reopen fd15 actual0, copied1. Baseline cold readback FD initial and both replacement229376 unchanged requested0. D1 both no stall or replacement. AB both no hard stall. Do not claim all future stalls fixed or positive-short alone implies pressure: only D explicit outq/writable evidence qualifies.

Formal outer-only qdisc selected netem packets/drops client→server AB114617/29004→279304/69134, BA264195/66230→278243/67305; reverse AB87655/21912→101435/25349, BA103101/25669→108570/26754. LAN bypass real packet counts AB11382→15913, BA14737→17125 zero drops. These are formal netem counters, not generation M4 lifetime; no inappropriate cross-stage subtraction.

## Time-window causal caveat

Receiver 20-second bins Mbps (first/middle/last):
- AB A0 0.898/5.412/10.283, D1 1.739/6.343/52.174, all 60 bins positive. D1 early advantage before growth, strong last-window surge.
- BA A0 9.631/26.487/29.573, D1 0.822/4.746/55.020, baseline four zero-delivery seconds vs D1 none, C late surge but all-window −7.77%.
- AB actual D sample/result bracket guest LIVE16:11:11 (tx148672)→16:11:16(tx229702), host gate archive mtime16:10:20, roughly late seconds51–56; BA sample/result bracket guest16:09:21 tx83358→16:09:26 tx139131, gate16:08:36, roughly 45–50s. These are independent guest timestamps 5s and ZIP host coarse2s, not synchronized packet-level timestamp. BA baseline gate16:10:24, true hard-stall brackets16:10:55–16:11:00 and16:11:20–25. Therefore late growth and subsequent positive copies verified, cannot attribute all pre-growth delivery or retransmissions to D. Both true pressure-triggered growth replicates, late and quality outcome favorable; one BA slight throughput regression does not invalidate actual transport evidence but precludes universal performance guarantee. 
- Previous C-only `b489ebdb...` and B `5fbd90cb...` provide useful supporting Normal UP context (cold C direct improved actual M4, but other paths slower; independent B+C case removed true hard stall). D conditional avoids unnecessary blind cold expansion, but no actual D healthy-not-exercised mode was tested in this final pair, and no post-grow replacement observed.

**Stop.** Final requested actual round complete; no additional tests or branch modifications.
