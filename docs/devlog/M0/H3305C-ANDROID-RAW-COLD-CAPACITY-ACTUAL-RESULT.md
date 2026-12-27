# H3305C Android RAW cold-capacity only: direct A0 vs cold C

## Conclusion

**Do not globally default the cold enlargement across Normal/Game or Android RX/TX.** All four independent same-AVD pairs and all eight actual business legs passed. The direct Normal Fixed6 UP result is strongly positive: 7.83→21.42Mbps, generated bulk retrans18.26→0.424%, RTO17→1, TCP M4 not-proven8084→9, no normal QoS degradation except one Ping tail variation. In previous H3305B independent C+A1 baseline pair, actual cold growth also removed one real hard stall, and improved quality/speed. But in this direct trial, DOWN and both Game UP samples show major total-delivery declines (−38%, −46%, −33%). The enlarged buffer eliminated or reduced local send noncopy, but that does not prove throughput decreases are solely caused by enlargement, because burst loss/flow startup and AVD CPU vary; one pair per mode is not enough to infer a platform-wide causal speed penalty or universal benefit. Treat Normal-UP benefit as real scoped evidence, not grounds for enabling a shared RAW socket unconditionally. Keep cold C explicitly gated until a qualified safe scope exists; A1 and B architecture are absent. No extra runs or commits.

## Provenance and actual test geometry

- Actual [run 52132294161](https://github.com/lly8666/wbd-next/actions/runs/52132294161), fixture `7c5ffa615edbc2b613bbed9b36a7df926f1e7410`, product `f01b598d954f790d656aa63d130fc63149d0b555`, exact Android x64 native 52131478604, Linux x64 peer 52131478603. All 4 jobs SUCCESS: UP161201758951, DOWN161201759359, Game2 161201759604, Game4 161201759332. Product based on central c6233... with just cold sizing (three source files, +98 lines); no old A1/B. Workflow source/SHA256SUMS/prod-release/no-probe checks passed. Every archive product-inputs-current/replayed byte-identical, crates tree `cdbcf3576ecf575a9d09e01d30a750f49766b315`. Downloaded archive SHA256 matches Actions digests:
  - Normal Fixed6 UP17985356971 `4e0fbae6418160128b5ad6250db9d97d49c3485494e7ced2dd07baf65e6ced9c`
  - Normal Fixed6 DOWN17985502824 `630a30ac45b47b36fef33fc1a7b030ac7a9527e8ce182d072c9fe14440267d9f`
  - Game2 Off UP17985462766 `29683f2dea3c226397e300fa74b1b2f3b2e8f1ebe8823a6bb7f1963abd66b5cc`
  - Game4 Fixed6 UP17984379898 `509815037300cc8072d60a6d6590cac72e21f0ed2edc90382a486c1c605e4f1c`
- Each pair independent stock rooted Android API36 x64 AVD in a single exact workflow job/running host; two arms fresh authenticated session same AVD, no cross-run comparison. Normal UP and Game4 UP 0→1; Normal DOWN and Game2 UP 1→0. One ordinary-app 60s unlimited TCP in specified direction, 192B 100pps echo voice and 200pps bulk UDP, 60 Ping (all actual UDP sent6000/12000). Actual endpoint modes Normal Fixed6 applied profile6 (no pending) / Game2 Off profile0 / Game4 Fixed6 profile6. Client true RAW and server L4; Normal server actual AF_XDP copy mode slots256 actual_zerocopy0. Game actual lane counts2/4 and QoS raw/l4 receipt. Both endpoints H3299=0, RAW_CREDIT=0, RAW_RELAY=0, RX_PACKET_STATS=1, only client SNDBUF0/1, Linux all0. Verified live process env and **no H3305_RAW_ENGINE/RELAY/FD_STOP** actual logs. All eight exact TCP bytes/hash/EOF and both owned reader joined/TUN removed; Native generation Normal1, Game2 logical3, Game4 logical5.
- Formal outer-only bidirectional netem 200ms per direction, GE20 for Normal Fixed6/Game4 fixed, GE5 Game2 Off. Exact IPv4 outer TCP IP filters 10.248.79.3↔10.248.79.2 over dedicated TAP/veth; no line caps, positive unshaped server/origin LAN bypass with zero drops every arm. Not injection of local RAW stall. Actual port changes e.g. Game2 candidate59950/59951 vs baseline44100/44101, another flow/random impairment sample, same topology. No fixed seeded netem paired per-packet trace; direction order counterbalanced. Source timestamps/gate ZIP mtime (coarse 2s): UP0 15:47:10→UP1 15:49:46; DOWN1 15:47:20→DOWN0 15:49:08; G2 C1 15:47:12→G2 A0 15:48:28; G4 A0 15:47:12→G4 C1 15:48:28. Both ordering signs show negative cases; no consistent first/second arm explanation. AVD same within pair, separate hosts between modes.

## Delivery, quality and actual logical retry

Always A0→C despite actual reversed orders. Logical retrans ratio bulk socket `H3299_MIDDLE_TCP_STOP` src/dst45940, first-send denominator bytes_sent−bytes_retrans, excludes auxiliary short flow; fixture's all-logical summary differs slightly.

|Actual metric|Normal UP|Normal DOWN|Game2 Off UP|Game4 Fixed6 UP|
|---|---:|---:|---:|---:|
|Formal delivered TCP Mbps|7.83169→21.42359 (+173.55%)|103.09601→63.84912 (−38.07%)|25.67415→13.86638 (−45.99%)|32.18076→21.46150 (−33.31%)|
|Formal received bytes|58737643→160676950|773220078→478868382|192556147→103997818|241355668→160961268|
|Terminal exact bytes|66584576→176078848|797376512→493879296|216842240→111869952|243810304→165183488|
|Bulk retrans bytes|12159112→747208|44509823→16678751|2725961→1887949|782184→63388|
|Bulk first bytes|66584577→176078849|797376513→493879297|216842241→111869953|243810305→165183489|
|Bulk logical retry %|18.26115→0.42436|5.58203→3.37709|1.25712→1.68763|0.32082→0.03837|
|RTO|17→1|1→1|1→1|1→1|
|DSACK duplicates|497→281|399→359|316→301|520→47|
|Voice missing /6000|94→79|115→103|157→156|2→0|
|Voice echo returned /6000|5841→5862|5827→5812|5769→5780|5998→6000|
|Voice P99 ms|445.994→440.078|432.704→435.153|830.671→830.709|422.901→419.299|
|Bulk UDP missing /12000|229→192|271→219|340→341|11→1|
|Gateway Ping returned /60|59→59|60→59|54→60|60→60|
|Gateway Ping P99 ms|864→931|425→429|832→829|460→446|

No voice >1s in any arm. TCP hashes A0/C:
- UP `df8c3f74b93909c1dd4872e109b13d4fdbfe8478fe23dcafd553d6e1002aa144` / `155906c63ed08330c9dbb1694395db6075498a92ba21adf858fd7e8a0408225c`.
- DOWN `91a9c26abaaeecce60350177d94bce6f70dc08f6a9818c0e492b9b1345ee9bd8` / `99fa82e9425d7e3bed0b376697be2fa79e77481496ab6a367d69e9da4962ed92`.
- G2 `843cc6311ff644795ec22671faa126ad86268caedd4c686a957035b5a5011270` / `581c289201e299e3810d1edd4b08ecb7768a92de92e01ebabfebc0bd23f13bec`.
- G4 `6528ce58d88808e14cd12e1e469d3cfae84654ec3249ad6300b2da66f973988c` / `08d8f41b53578ddb992e7652d82dd42530e1abe79f0f52ba0d91c49ce1838576`.

### Time-window behavior and CPU

Formal receiver 20-second subwindows Mbps (first/middle/last), actual receiver bins all 60 >0 each arm:
- Normal UP A0 0.712/2.604/20.179 vs C 1.783/7.714/54.774.
- Normal DOWN A0 40.451/119.280/149.557 vs C 24.051/83.189/84.308. Lower throughput persisted after startup despite allcopy control and no hard stall.
- G2 A0 1.567/6.293/69.163 vs C 1.303/4.419/35.877; late-window loss strongest, not just initial settling.
- G4 A0 20.784/37.912/37.846 vs C 2.165/27.981/34.239. Difference mainly early startup, narrowing in last 20s (~−9.53%), still not a passing total. Large host/guest saturation (below) means raw capacity changes not the only plausible determinant.

|CPU raw ticks and formal unit delivery|Normal UP|Normal DOWN|Game2 UP|Game4 UP|
|---|---:|---:|---:|---:|
|Android ticks (~100Hz)|1044→1481|2582→2052|1193→796|4481→3505|
|Android CPU s/GiB (~100Hz)|190.85→98.97|35.86→46.01|66.52→82.18|199.35→233.81|
|Linux CPU seconds (host HZ100)|5.33→7.64|19.39→13.25|5.71→4.31|17.59→13.87|
|Linux CPU s/GiB|97.43→51.06|26.93→29.71|31.84→44.50|78.25→92.52|
|Android sampling span sec|115.045→67.653|68.375→67.930|67.601→67.473|67.418→67.396|
|Sample count (no errors)|58→35|35→35|35→35|34→34|

Android actual ticks primary; guest userspace clock HZ not independently measured, assuming100 for seconds only. CPU absolute includes actual drain (UP0 took much longer, RTO17 and terminal delivered tail), unit denominator formal received payload, not offered or terminal. UP raw absolute Android +41.9%, unit −48.1%; lower total cost per delivered GiB but not lower CPU absolute. UP host >=95% counts0 on all four cores across57→34 sample intervals; guest0/0→0/1. DOWN host >=95 counts [1,1,1,2]→[1,1,1,1]/34; guest[1,3]→[0,1]/34. Game2 host+guest no >=95% across34 each; host avg 17.6/22.4/23.3/23.3→16.3/19.1/18.8/19.2%, guest19.2/24.7→14.0/20.0%. Game4 host avg36.3/76.6/76.2/75.3→30.8/61.5/60.0/61.4%; >=95 counts [0,15,13,9]→[0,9,7,8]/33; guest avg76.3/79.7→61.1/68.0%, >=95 count17/18→12/12. Saturated Game4 evidence is confounded by host/AVD scheduling, smaller offered delivery also means lower load. Guest steal spikes ~20–45% in some cases, 2s sampled; cannot resolve transient thread bottleneck from per-core averages.

## Real kernel send buffer, M4, FEC, pressure

All eight actual client cold buffer readback rows were IPv4, expected initial lane counts exactly Normal1 per arm / G2 2 / G4 4. A0 requested0 attempted0 before=after229376 apply_ok1 result=disabled. C requested1048576, attempted1, actual before229376 after524288 adjusted_effective524288 apply_ok1 result=adjusted, **+128.57% actual kernel effective** across every actual FD. Candidate Normal ports44100 fd15; G2 ports59950/59951 FD16/19; G4 ports44100–44103 FD22/25/27/29. Baseline G2 ports44100/44101 FD16/19; other same. No L4 server cold markers. Every lane `H3286_GAME_RAW_STALL_RECOVERY_STOP attempts=0 reopened=0`; Normal H3285 attempts/reopened0 both directions. No fresh actual lane rekey/replacement occurred, so those lifecycle code paths are not exercised by this run. All scope receipts EXERCISED (actual readback enlargement), no faux requested-only success.

|Actual generation sender witness|Normal UP|Normal DOWN|Game2 UP|Game4 UP|
|---|---:|---:|---:|---:|
|Android TCP M4 copied / not-proven|56891/8084→145824/9|58/0→58/0|181367/2→93995/0|202550/1693→137864/0|
|Server TCP M4 copied / not-proven|115/0→114/0|694167/0→421020/0|114/0→114/0|136/0→115/0|
|Android FEC source actual copied / not_sent|75087/8143→164053/9|101864/5→87159/0|FEC Off|source offered222821→156464, not actual copied|
|Android FEC repair actual copied|81423→207949|128676→110724|FEC Off|247548→184856|
|Android Game RAW rejects/backpressure|N/A|N/A|1203/651→0/0|4011/2431→0/0|
|Client work peak /capacity|140/1056→159/1056|812/1056→632/1056|118/128→112/128|128/128→128/128|
|Client work refused [DATA,Local,UDP]|[0,0,0]→[0,0,0]|[0,0,0]→[0,0,0]|[0,27,0]→[0,5,0]|[447,127,13]→[108,36,1]|

All actual work pending0, all UDP evicted0. Normal H3271 early/final full0 both roles. Game separate work credits above. FEC effective actual readback; Game4 parity offered248241→184856, copied247548→184856, repair planned285953→204300, retained bytes0 after stop. Game4 M4 no_same_turn325→361 (not the not-proven count); M4 source offered is not verified source copies. Linux server Normal positive source/repair UP29850/40308→56411/72758, DOWN712343/892408→439187/551072. G4 server source offered89335→66737/positive repair116322→88450; server systematic_candidate188188→136489/recovered_candidate34607→19975, do not equate offered with copied. Pure C source intentionally has no A1 engine/FD counters, so do not invent same-scope FD total. Local sender not-proven, FEC source not_sent, raw reject and repair counts are different layers, not additive independent losses.

Raw AF_PACKET Android/Server all UP paths drops0; Normal DOWN client packets1207034/drops1843→769770/drops399; server189411/0→162288/0. Lower load contributes to lower drops and is not proof of faster receiver. Game2 all both lanes and roles drops0; Game4 all four lanes and roles drops0. UP Normal Android detailed FEC RX proof relates reverse ACK/UDP; server detailed proof unavailable, no extra probe. No actual hard stall; do not promote lower missing M4 as complete stall prevention.

### Direct Normal UP local fault category and timing caveat

Original `android-root-client.log`: 48 sampled H3285_ANDROID_RAW_TX_FAULT lines in A0, ALL `PartialErrnoUnavailable`, actual sample submitted528/copied147 (noncopied381, positive short prefix); candidate 1 same category submitted23/copied12 (difference11). **No explicit Backpressure/EAGAIN line, no standalone `RawTxSocketReadback` outq/POLLOUT, no H3285 hard-stall detection/reopen.** Logs sampled, not all M4; source not_sent8143→9 and M4 non-proof8084→9 reflect true wider generation-layer improvement, not those 48 samples alone. The first sampled baseline fault follows 15:48:00 LIVE tx79166, candidate lone sampled fault follows 15:50:42 LIVE tx228268. ZIP host gate times coarse and guest LIVE wall clock samples 5s, not exact synchronized per-packet times. Cannot classify a positive short with unavailable errno as true EAGAIN or known queue full; do not infer actual writable or outq from receipt. If future pressure-triggered buffer changes considered, need independently valid true local pressure evidence and deliberate guard, not every positive short. This trial evaluated cold only, no added hot controls/probes. 

### Formal underlay scope (egress netem packets/drops, never subtract from lifetime FEC)

|Mode|client→server netem A0→C|server→client netem A0→C|unshaped LAN server-side packets, zero drops|
|---|---|---|---|
|Normal UP|129272/31983→301753/74553|65681/16329→115849/29089|11402→17602|
|Normal DOWN|189111/46644→162001/40967|1337392/333013→825538/207685|571435→360910|
|G2 Off UP|387591/20632→222999/11594|75643/4060→64341/3260|9899→8756|
|G4 Fixed6 UP|1503399/377168→1103504/279150|729634/182762→555236/139702|36101→31751|

Netem random GE observed similar ratios, but individual bursts/ACK and TCP startup trajectories differ. Reduced throughput in DOWN/Games may itself lower noncopy/backpressure, and Game4 CPU saturation additionally confounds. A direct quality benefit here: Normal UP throughput increased while noncopy and retx dropped much more, not merely less offered load. H3305B independent C+A1 also had strong UP effect with real stall removed. Thus explicit scope Normal UP is promising, but cannot mirror application-direction classification onto one shared physical RAW socket without validating user impact. No universal-default approval and no unrequested extra tests. 
