# H3296 ordinary flow-fair exact live occupancy admission and queue-age evidence — 2026-12-27 UTC

## Conclusion
A is a meaningful size-neutral improvement to *admission*, not a latency solution. It removes severe low-flow loss for BOTH small and large UDP at equal 100pps without additional queue capacity and with ~1–2% TCP reductions. Equal high-small flows were already fairly balanced, so Jain improvement is modest; this is predominantly loss redistribution from sparse to bulk and more byte service for large bulk. Normal remains deeply queued with 170–210ms mailbox P99 and ~220ms end-to-end one-way P99. Consider separate B true across-ready-batch flow-service or age control, independently tested, not blindly shrinking Game (its ~22ms age already reasonable). Keep diag experimental; no additional actual business or default changes in this report.

## Immutable sources
Product `d4db6505bc1115674b8d091aa6a65e99b71d1bea` combines A source `9db9591d4be873bff9e1293af6f36084d4044363` and diagnostics (not for production selection).
Native Linux x64/ARM64 build fixture `fab7dbcc4835e8df5a108f6d9ebe84f614253b48`, [run 52034194646](https://github.com/lly8666/wbd-next/actions/runs/52034194646) both SUCCESS. Three targeted tests per arch, each one passed (fair all sizes pressure FIFO; legacy tail8 metadata; queue-age sample conservation/quantile bounds). Production manifest hashes, exact source, no probe exports.
Actual fixture `b862804429804b43af7dd32153a3388adb5c87e9`, tools/h3296_fair_linux_pairs.py and .github/workflows/qa-m0-h3296-fair-linux-pairs.yml, [run 52035031965](https://github.com/lly8666/wbd-next/actions/runs/52035031965) 2/2 SUCCESS; all four arms qualified, 16/16 TCP exact SHA/EOF:
- Normal Fixed6 DOWN x64 1→0 crossed order, artifact17946081296 sha256:68e1c4255325203ab15bf6534595619212eb3403159ec2e93835b02671b98074.
- Game2 Fixed6 DOWN ARM64 0→1, artifact17946520896 sha256:03a99a5e3f71c7ab13e63be8649dce9a1dfcfbd43261c1464ddf08342595dbda.

Both native endpoints actual authenticated flow-fair, D0, age1, Game RX1 same, client A0 fixed, sender server A0/1 only, /proc flags and actual START/STOP exact. Same-runner different physical core pinned sender/receiver; application generators other allowed cores, independent CPU receipts. 75s 4TCP unlimited underlay with netem25ms each, no rate shaping; original 12kpps tiny split into 2 independent same size/rate 6kpps/128B, high large 2kpps/1152B, two same-rate down voice100pps 128/1152B, UP voice50pps and direct5pps. Actual offered, received and echo sequence bitsets, monotonic clock time namespace, per-second progress, real ping, 8 short exact requests, actual FEC profile/Stop/TUN removal, same credit capacity. All qdisc and application UDP socket drops zero. Age1 diagnostic contributes same bounded sampling overhead in both arms, not production CPU absolute claim.

## Business throughput, CPU and source fairness
| Mode | A | TCP Mbps | server CPU s / CPU-s per GiB | client CPU s / CPU-s per GiB | ping /P99 ms | short exact /P99 ms | equal high tiny Jain delivery ratio |
|---|---:|---:|---:|---:|---:|---:|---:|
|fixed|0|445.929|72.490 / 18.108|69.850 / 17.448|200/200 /56.4|8/8 /329.103|0.999952121|
|fixed|1|438.871|72.930 / 18.283|69.310 / 17.375|200/200 /55.8|8/8 /423.379|0.999999979|
|game2-fec|0|137.026|73.750 / 54.804|62.550 / 46.481|200/200 /54.6|8/8 /156.983|0.999996357|
|game2-fec|1|135.623|73.790 / 53.096|63.250 / 45.512|200/200 /54.6|8/8 /164.065|0.999999195|

|mode|A|business|offered total|received total|formal forward misses|formal echo received|formal OW/RTT P99 ms|formal +50/+100/+150ms OW deadline misses|
|---|---:|---|---:|---:|---:|---:|---:|---:|
|fixed|0|voice-up|5000|5000|0|2905|26.04/233.842|0/0/0|
|fixed|0|voice-down|10000|6777|3223|4277|207.812/233.243|7116/5721/3991|
|fixed|0|voice-down-large|10000|6697|3303|4197|208.372/233.741|7119/5770/4057|
|fixed|0|direct-underlay|500|500|0|375|25.083/50.174|0/0/0|
|fixed|0|small-bulk-a|449576|159733|bulk|—|—/—|—|
|fixed|0|small-bulk-b|449560|157532|bulk|—|—/—|—|
|fixed|0|large-bulk|149900|62179|bulk|—|—/—|—|
|fixed|1|voice-up|5000|5000|0|3750|26.336/245.161|0/0/0|
|fixed|1|voice-down|10000|10000|0|7500|219.633/245.033|7158/4926/948|
|fixed|1|voice-down-large|10000|10000|0|7500|219.45/244.867|7160/4930/951|
|fixed|1|direct-underlay|500|500|0|375|25.088/50.219|0/0/0|
|fixed|1|small-bulk-a|449600|131463|bulk|—|—/—|—|
|fixed|1|small-bulk-b|449592|131499|bulk|—|—/—|—|
|fixed|1|large-bulk|149968|108801|bulk|—|—/—|—|
|game2-fec|0|voice-up|5000|5000|0|2489|27.33/73.001|0/0/0|
|game2-fec|0|voice-down|10000|7365|2635|4865|47.298/73.006|2635/2635/2635|
|game2-fec|0|voice-down-large|10000|7258|2742|4758|47.11/73.015|2742/2742/2742|
|game2-fec|0|direct-underlay|500|500|0|375|25.185/50.348|0/0/0|
|game2-fec|0|small-bulk-a|449616|229927|bulk|—|—/—|—|
|game2-fec|0|small-bulk-b|449512|230753|bulk|—|—/—|—|
|game2-fec|0|large-bulk|149956|82346|bulk|—|—/—|—|
|game2-fec|1|voice-up|5000|5000|0|3749|27.407/74.032|0/0/0|
|game2-fec|1|voice-down|10000|10000|0|7500|48.097/74.135|0/0/0|
|game2-fec|1|voice-down-large|10000|9999|1|7499|48.185/74.092|1/1/1|
|game2-fec|1|direct-underlay|500|500|0|375|25.099/50.211|0/0/0|
|game2-fec|1|small-bulk-a|449672|187217|bulk|—|—/—|—|
|game2-fec|1|small-bulk-b|449640|187540|bulk|—|—/—|—|
|game2-fec|1|large-bulk|149976|141349|bulk|—|—/—|—|

All voices planned/actually offered 7500 down, 3750 up in formal window; total voice includes clean 15s+10s phases. Normal source precise: A0 source refusal580225+evict96738=676963 equals all loaded down high tiny/large missing + both down voice misses + UP missing echo (289843+292028+87721+3223+3303+845). A1 490560+186837=677397 equals318137+318093+41167, no voice missing. Same source cap1056/peak1056. Low voice small42.97→0%, large44.04→0%; high large from41.48% to72.55% delivery while high tiny loss grows equally. Normal source A attempts581293 replaced90733 refused490560 protected_tail26891 consistent true, map invariants zero. Normal TCP −1.58%, server CPU/GiB+0.97%. Source AF_PACKET offered client8,034,193→7,912,227 drop0; server XSK published/completed8,034,196→7,912,230 full0 pending0; reverse raw3,621,123→3,572,386 drop0, reverse XSK published=completed3,621,117→3,572,380. Actual Normal FEC depth2 Fixed6 source copied3,564,658→3,510,617 repair4,460,498→4,392,521. No physical receiver loss.

Game source capacity160/peak160 both. A0 refusal343654+evicted168179=511833 vs loaded down forward+UP echo missing512696; A1 285492+247059=532551 vs533184; residual863→633 not claimed exact. Source Elastic served562269→541755 vs receiving TUN delivered561617→541332 difference652→423, different phase/semantic accounting not packet-by-packet proof. Source A attempts369291 replaced83799 refused285492 protected_tail78189 map consistent true no invariants. Source actual XSK published=completed7,067,382→6,931,805, receiver AF_PACKET offered7,067,380→6,931,804, drops0; reverse socket2,323,398→2,354,511 zero. Actual Fixed6 FEC source1,562,396→1,531,562 equals receiver systematic exact, repair offered/copied1,961,817→1,924,863 exact; reverse source508185→514265 vs systematic508184→514264, reverse parity644037→653520 offered/644035→653518 copied, no failed/invalid/conflict/capacity/codec/state/frame. FEC expired server272→216/client1→2. Native raw aead/invalid/stale/TUN/commit zero. Game low voice small35.13→0%, large36.56→0.013%; TCP −1.02%, server CPU/GiB −3.12%; high tiny data delivery lower and high large delivery higher. Gateway and direct stable.

## Actual queue residence (server source)
Age is sampled admission-to-service on original mailbox, separate sample evicted/not-served. Bucket upper bounds in ms, not point estimates. Sample ratio128, every actual full refusal1024 snapshot, pressure stratum odd≥75% base at admission, zero unknown UDP strata, zero overflow≥1s, all sampled pending0 and conservation exact. FNV1a64 on key [proto17, src IPv4, dst IPv4, ports big-endian] matched all six real known UDP tuples; no untracked samples. 
|mode|A|stratum (0/1 Middle;4/5 small UDP;6/7 large UDP)|sample admitted|served|evicted|served p50/p95/p99 upper ms|
|---|---:|---:|---:|---:|---:|---:|
|fixed|0|0|168|168|0|1.4/76/110|
|fixed|0|1|2911|2911|0|97/160/170|
|fixed|0|2|0|0|0|0/0/0|
|fixed|0|3|1|1|0|0.9/0.9/0.9|
|fixed|0|4|273|273|0|0.1/35/77|
|fixed|0|5|2898|2307|591|110/180/180|
|fixed|0|6|66|66|0|0.1/14/70|
|fixed|0|7|620|483|137|120/180/190|
|fixed|0|8|0|0|0|0/0/0|
|fixed|0|9|0|0|0|0/0/0|
|fixed|1|0|238|238|0|0.2/67/93|
|fixed|1|1|3088|3088|0|90/140/170|
|fixed|1|2|0|0|0|0/0/0|
|fixed|1|3|1|1|0|0.1/0.1/0.1|
|fixed|1|4|269|269|0|0.1/45/68|
|fixed|1|5|3244|1880|1364|110/160/190|
|fixed|1|6|65|65|0|0.1/19/110|
|fixed|1|7|994|871|123|110/180/200|
|fixed|1|8|0|0|0|0/0/0|
|fixed|1|9|0|0|0|0/0/0|
|game2-fec|0|0|150|150|0|1.3/3.6/5.4|
|game2-fec|0|1|3713|3713|0|2.1/4.4/6.7|
|game2-fec|0|2|0|0|0|0/0/0|
|game2-fec|0|3|1|1|0|0.9/0.9/0.9|
|game2-fec|0|4|225|224|1|12/19/21|
|game2-fec|0|5|4593|3516|1077|19/21/22|
|game2-fec|0|6|56|56|0|8.4/19/21|
|game2-fec|0|7|902|668|234|19/22/23|
|game2-fec|0|8|0|0|0|0/0/0|
|game2-fec|0|9|0|0|0|0/0/0|
|game2-fec|1|0|158|158|0|1.5/4.1/6.4|
|game2-fec|1|1|3713|3713|0|1.8/4.2/6.8|
|game2-fec|1|2|0|0|0|0/0/0|
|game2-fec|1|3|1|1|0|1.4/1.4/1.4|
|game2-fec|1|4|197|189|8|16/20/22|
|game2-fec|1|5|4784|2895|1889|19/22/23|
|game2-fec|1|6|56|55|1|10/20/21|
|game2-fec|1|7|1210|1155|55|19/22/23|
|game2-fec|1|8|0|0|0|0/0/0|
|game2-fec|1|9|0|0|0|0/0/0|

|mode|A|actual matched UDP tuple|sample admitted|served|evicted|served p50/p95/p99 upper ms|
|---|---:|---|---:|---:|---:|---:|
|fixed|0|voice-down-large|61|52|9|80/180/180|
|fixed|0|voice-up|35|32|3|66/170/180|
|fixed|0|voice-down|69|56|13|91/170/180|
|fixed|0|small-bulk-a|1548|1252|296|110/180/180|
|fixed|0|small-bulk-b|1519|1240|279|100/180/180|
|fixed|0|large-bulk|625|497|128|110/180/190|
|fixed|1|voice-down-large|73|73|0|120/180/210|
|fixed|1|voice-up|33|33|0|96/190/190|
|fixed|1|voice-down|68|68|0|98/180/200|
|fixed|1|small-bulk-b|1720|1029|691|110/160/190|
|fixed|1|small-bulk-a|1692|1019|673|110/160/190|
|fixed|1|large-bulk|986|863|123|110/170/190|
|game2-fec|0|voice-down-large|75|57|18|16/21/22|
|game2-fec|0|voice-up|42|32|10|17/21/22|
|game2-fec|0|voice-down|61|50|11|17/20/21|
|game2-fec|0|small-bulk-b|2367|1819|548|19/21/22|
|game2-fec|0|small-bulk-a|2348|1839|509|19/21/22|
|game2-fec|0|large-bulk|883|667|216|19/22/23|
|game2-fec|1|voice-down-large|78|78|0|18/21/22|
|game2-fec|1|voice-up|32|32|0|19/22/22|
|game2-fec|1|voice-down|78|78|0|18/22/22|
|game2-fec|1|small-bulk-a|2466|1518|948|19/22/23|
|game2-fec|1|small-bulk-b|2405|1456|949|19/22/23|
|game2-fec|1|large-bulk|1188|1132|56|19/22/23|

|mode|A|full refusals|snapshots|incoming mean live|largest mean live|Elastic mean live|base mean live|max largest share|incoming live<=1 sample count|
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
|fixed|0|580225|566|198.336|225.067|536.625|1016.028|47.2%|0|
|fixed|1|490560|479|172.545|172.871|536.674|1016.017|41.94%|0|
|game2-fec|0|343654|335|51.209|59.096|133.693|119.642|55.14%|2|
|game2-fec|1|285492|278|46.906|47.219|135.004|119.655|44.89%|0|

### Meaning and next decision
Normal ON samples all matched low-flow admissions served / zero sampled evictions: small68/68 and large73/73 vs baseline56/69 and52/61. Game similarly78/78 both vs50/61 and57/75. This is directly corroborated by actual per-flow delivery. Admission fairness chosen, but no service scheduling priority is inferred: Normal ON low voice actual one-way P99 grows ~208→220ms; +50ms deadline miss stays ~95.4% even with zero packet loss. +150ms miss improves sharply (small3991→948, large4057→951) mainly because loss eliminated but queued packets still late. Game ON +50/100/150 misses fall from2635→0 and2742→1 with ~48ms one-way P99; its mailbox ~22ms P99 relatively short. Normal deep queue needs real service design; H3296 age hist evidence separates service vs discard and shows high backlog (Middle P99 170ms, Elastic P99 190–200ms). Cross-batch DRR and bounded sparse service age experiments may be valuable but should independently maintain work/byte fairness, same original capacity and no static bandwidth cap; do not require symmetric Game changes unless tested. No further testing launched.