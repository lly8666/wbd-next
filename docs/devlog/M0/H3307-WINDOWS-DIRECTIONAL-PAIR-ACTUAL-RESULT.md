# H3307 Windows actual directional pair qualification

Exact product `6937f0cdcaa8727b5673cfe0061c1b6019c81061`. [Windows x64 native52213988869](https://github.com/lly8666/wbd-next/actions/runs/52213988869) SUCCESS, six H3307 targeted Rust tests (including actual owner retry provenance), original H3302/H3303/health/fair unit regressions, direct packaged ABI95/95, GUI468 checks PASS, no-probe WinXDP release. Exact portable package sha256 `a1a33395af9c38febaa70dab0438f7261c62045e4a44959cff8170656b52456d`; [Linux x64 exact peer52214061083](https://github.com/lly8666/wbd-next/actions/runs/52214061083) no-probe production manifest source same. Earlier 61aaa0a3 native build was not used for Windows business.

## Fixture boundary and business integrity

- 7 same-host DOWN pairs (Normal Off, Fixed6, Auto, Game2/4 Off/Fixed6): baseline both local environment explicit0, candidate BOTH genuine unset; WSL server invocation `env -u WBD_H3299_DELAYED_MIDDLE_RETRANS`, Windows child no override, `WBD_H3307_DOWNLINK_PAIR` also unset. Baseline server explicit0 suppresses send despite client preference; no PENDING/ACCEPT/FINAL, typed disabled sender receipt. Every candidate server exact authenticated PENDING→ACCEPT→FINAL accepted=1 enabled=1 and positive actual 20ms source copies, distinct normal/FEC carrier receipts. All Win unset local senders have no H3299 START/STOP, RX pair dedup active; no fake zero counter for absent sender log. 4 additional representative UP pairs explicit0 vs explicit1 on both endpoints, separate manual experiment only: does **not** default Windows UP.
- Each fresh authenticated arm actual two unlimited same-direction WinXDP / Wintun / Rust TCP bulk flows, 60s formal receive bins, exact bytes+SHA/EOF both roles, native owned Stop, no fixed line or app rate, existing Win adaptive policy unchanged (no override). Independent UDP 100pps small and bulk plus voice50/100 reverse echo, direct UDP underlay 5pps; UDP remains uplink/echo on DOWN, not a downstream UDP or ICMP Ping test. Outer IPv6, MTU1460 request, RTT400ms constant, GE5 Off/GE20 FEC/Auto. WSL Windows hosted VM, not real handset/physical NIC or independent physical-core proof.
- Strict live kernel outer-only impairment: exact IPv6 endpoint pair TCP port443 flower on each direction, source/destination host prefixes, one actual flower keys row, class41:2 only, prio16 entries all map0 unshaped band41:1, actual pre/post filters, netem profile and restore. Direct UDP and origin inner TCP/TUN addresses do not match classifier. No extra traffic shaping or blanket qdisc. Per-arm formal bins sums, sustained UDP offered cadence≥70%, absolute/unit CPU/per-core, direct pressure p99/echo misses captured. Flags are evidence limitations, not silent sample rejection or a claim that a flagged difference is causal. Direct RTT flag threshold ≥100ms or between-arm p99 shift≥20ms; direct loss any missing; CPU flag ≥3 sampled intervals ≥95%. Original [52218958051](https://github.com/lly8666/wbd-next/actions/runs/52218958051) stopped with a fixture AssertionError during baseline startup smoke, consistent with the new strict readback encountering a metadata-only flower stub, before formal traffic or candidate start. Narrow fixture-only schema correction retained exact rule checks; one valid sentinel retry. No repeated valid performance sample.
- All 11 pairs/22 valid actual arms/44 bulk exact TCP hashes+EOF and owned Stop, 7/7 DOWN and 4/4 explicit UP qualified. Every candidate admitted/suppressed typed receipt consistency, no invalid/recommit; Game receiver suppression includes tagged lane duplicates, may exceed actual delayed copies (not one-to-one proof). Bulk logical retrans=state machine bytes_retrans / (bytes_sent−bytes_retrans) on bulk src/dst45923,45924 only, excluding actual delayed copies. CPU normalized to formal delivered GiB including sparse UDP, sampled resource window longer than throughput window; absolute CPU may increase with delivered bytes. One pair per mode, independent runner between modes, no ranking by absolute throughput across runners.

## DOWN — explicit0 → genuine unset product default

Normal Off [52219403412](https://github.com/lly8666/wbd-next/actions/runs/52219403412) success; Fixed6 [52220192276](https://github.com/lly8666/wbd-next/actions/runs/52220192276) success; remaining five [52220849003](https://github.com/lly8666/wbd-next/actions/runs/52220849003) 5/5 success.

|Mode|Formal TCP Mbps 0→1|Bulk logical retry %|RTO / DSACK|Actual sender extra / receiver suppressed|Win CPU s/GiB|Linux CPU s/GiB|
|---|---|---|---|---|---|---|
|Normal Off|70.23→136.49 (94.35%)|5.2473→5.4120|2→3 / 3517→4634|44706/41202|19.79→16.17|38.48→34.47|
|Normal Fixed6|132.50→131.00 (-1.13%)|0.2814→0.2695|2→2 / 478→385|2097/2091|30.55→32.89|67.76→68.28|
|Normal Auto|221.72→240.48 (8.46%)|0.1452→0.1328|3→3 / 295→320|1883/1879|17.32→16.76|38.55→38.15|
|Game2 Off|189.01→170.48 (-9.80%)|0.8162→0.8514|2→2 / 1005→1058|8642/8466|15.93→16.75|37.40→38.94|
|Game2 Fixed6|100.93→96.44 (-4.45%)|0.0552→0.0443|2→2 / 166→121|257/257|40.40→42.51|89.90→94.03|
|Game4 Off|86.96→93.42 (7.43%)|0.4361→0.2957|2→2 / 362→393|1501/1554|38.42→37.28|103.98→98.94|
|Game4 Fixed6|45.97→45.51 (-1.00%)|0.0226→0.0211|2→2 / 31→26|57/58|87.59→89.75|227.28→227.68|

|Mode|Max formal silence s|Small/bulk UDP missing|Voice100 forward/echo missing|Voice100 RTT p99 ms|Direct UDP p99 ms; echo missing|Fixture confound flags|
|---|---|---|---|---|---|---|
|Normal Off|0.938→0.828|155/173→178/174|145/323→173/395|834.78→833.20|4.03→3.22; 0→0|none|
|Normal Fixed6|1.000→0.828|16/125→16/125|14/88→21/102|442.68→444.41|12.08→17.16; 0→0|none|
|Normal Auto|0.937→0.828|26/147→28/143|29/113→20/74|433.42→432.77|7.74→7.86; 0→0|none|
|Game2 Off|1.157→1.203|58/53→58/55|49/117→54/114|831.08→831.84|4.42→3.22; 0→0|none|
|Game2 Fixed6|0.860→0.829|3/24→0/17|1/30→1/34|421.41→419.16|9.35→6.83; 0→0|none|
|Game4 Off|0.875→0.859|1/0→0/0|0/57→0/28|481.84→456.59|16.70→8.28; 0→0|UDP generator cadence (B0 both failed 70% cadence threshold)|
|Game4 Fixed6|0.860→0.828|0/0→0/0|0/21→0/11|423.02→425.51|5.30→4.81; 0→0|none|

Normal Off strongest +94.35% speed, both unit CPU lower, no fixture flags, but internal retry ratio slightly higher and sparse UDP/voice100 missing increased. Auto modest +8.46%, retry and unit CPU improve. Fixed6 essentially flat speed and quality, small Win cost. Game2 Off genuinely adverse −9.80%, retry and unit CPU rise, no confound flags. Game2 Fixed6 −4.45%, better retry/small UDP at unit cost tradeoff. Game4 Off positive speed/quality but baseline UDP source cadence failed70% guard (5926/5920 offers vs6000/6000), not causal claim; Game4 Fixed6 essentially flat speed/retry and sparse UDP zero loss. Broad user-directed default scope not universally higher throughput.

## UP — explicit0 → explicit1 existing sender option; not new default

Normal Off [52221414106](https://github.com/lly8666/wbd-next/actions/runs/52221414106) success; remaining three [52222069145](https://github.com/lly8666/wbd-next/actions/runs/52222069145) 3/3 success.

|Mode|Formal TCP Mbps 0→1|Bulk logical retry %|RTO / DSACK|Actual sender extra / receiver suppressed|Win CPU s/GiB|Linux CPU s/GiB|
|---|---|---|---|---|---|---|
|Normal Off|172.37→198.60 (15.22%)|5.6690→5.3368|2→3 / 5640→4241|63134/57891|17.60→18.41|20.70→22.44|
|Normal Fixed6|247.04→220.38 (-10.79%)|1.5174→5.7189|2→2 / 525→457|68698/45187|22.37→24.94|33.72→39.61|
|Game2 Fixed6|99.92→94.63 (-5.29%)|5.9108→6.0561|2→2 / 401→432|36554/32901|55.25→59.45|113.40→120.95|
|Game4 Fixed6|86.88→90.15 (3.76%)|14.8659→12.6811|2→3 / 629→479|57600/53626|57.39→57.81|128.72→127.97|

|Mode|Max formal silence s|Small/bulk UDP missing|Voice100 forward/echo missing|Voice100 RTT p99 ms|Direct UDP p99 ms; echo missing|Fixture confound flags|
|---|---|---|---|---|---|---|
|Normal Off|0.950→1.170|233/230→246/235|207/363→230/392|835.42→836.16|3.27→6.41; 0→0|none|
|Normal Fixed6|0.897→1.201|75/73→218/254|66/83→233/251|498.39→646.64|84.45→14.76; 4→8|direct RTT/loss|
|Game2 Fixed6|0.853→1.180|8/3→6/4|5/8→10/12|467.39→467.77|11.89→19.14; 0→0|Windows core + runner pressure|
|Game4 Fixed6|1.192→1.407|0/1→3/2|3/216→1/207|454.03→475.28|16.49→14.24; 1→1|direct UDP loss both|

Normal Off explicit extra improves throughput/retry but unit CPU and sparse/tail quality worsen modestly even clean external measurement. Fixed6 adverse throughput/retry/CPU and UDP tails, direct underlay actual loss and large RTT difference preclude precise causal attribution. Game2 Fixed6 adverse throughput/CPU, runner genuinely pressure flagged. Game4 Fixed6 modest throughput/retry gain but worse voice/tail and direct loss both arms. No evidence to default-enable Windows UP. Retain genuine unset Windows local sender OFF; all verified DOWN default arms only Linux server sends copies. No additional jobs/reruns.

