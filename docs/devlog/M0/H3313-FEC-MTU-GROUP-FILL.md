# H3313 — FEC large-symbol group formation under real load

2026-12-28 UTC. User requested a common all-platform audit of non-full FEC groups at saturation, with real outer-byte/packet CPU comparison, and correction where evidence supports it. Do not change WinXDP backend or silently select H3312B. Exact original product baseline `2bae6891344e06cb6a9faa12eea9dc39eaf2e961`, whose runtime remains H3310B. Scratch branch reused for fixture-only work, main and central product unchanged.

## Prior true receipts (not an inferred MTU-class histogram)

- H3307 exact `6937f0cd` Linux Normal Auto representative formally-loaded windows: x64 DOWN 294494 sources with k16 groups18273/19084 =95.75%, 99.28% source mass in k16; UP 223968 sources, k16 groups13917, 99.42% of sources in k16. Auto aggregate window, three classes; windows may overlap and are not full-session independent observations. WinDivert Normal Auto Linux server DOWN artifact18035695423 high-load windows 96.76–97.28% source mass in k16 (all classes; not Windows client Game).
- H3307 historical Linux Fixed6 real planned/copied x64 DOWN2628236/2623475 UP2032169/2029441; ARM DOWN4043059/4041852 UP3962744/3962744. Linux Game4 x64 DOWN645847/636748 UP596640/591715 (artifact18018767738); Game2 ARM DOWN1263333/1262704 UP1242865/1242783 (18020200388). Android Fixed6 UP255591/255465, server DOWN827729/827683; Game2 UP259459/254868 DOWN429598/429598 (18019867332); Game4 UP173565/162401 DOWN380358/373608 (18020441994). Game4 Android UP planned fulfilment93.57%, expiry1626; pressure turns815/reserved1309. These are actual repair receipts, not group-size histograms.
- Android Game4 UP17.52M and 130967 source offered over entire session (>60s) means estimated about1685 large-data PPS at MSS1300, <=2183 total-source PPS using conservative 60s denominator; Game2 UP28.48M (~2738 large-data PPS) with 200333 aggregate source offers/60s ~3339. Linux Game2 ARM ~168M (~16k PPS); Game4 x64 ~78–84M (~7.5–8k PPS). Actual pressure, burst cadence, and independent small/medium class arrivals differ.
- H3312B WinDivert Game2/4 UP actual repair ledger greatly improved but only aggregate planned/copy, no k histogram by class. Do not infer k from repair/source because short-block rounding, pressure singleton, open groups and expiry. H3312B not selected.

## Actual mechanism and candidate (default OFF)

Common Fec2Owner separates length ≤256 (Small), ≤512 (Medium), >512 (Mtu; not all exactly MTU-size). With two alternating open groups, one full16-source group requires 30 same-class interarrival gaps, versus 15 for one group. Game trusted RTT cap4–12ms, actual owner startup cap8ms with no trusted RTT wired to Game/Fixed caller in inspected path; Normal cap8–24ms, startup16ms. Game original deadline min2ms; Normal4ms. Existing estimator 250ms class samples and EWMA. Rapid throughput or high actual outer rate (FEC/lanes) is not synonymous with sufficient same-class source PPS. With 8ms cap, P2 needs >3750 same-class PPS; P1 needs >1875; Normal with 16ms cap P2 needs >1875 and P1 >937.5. Sparse partial groups intentionally close on original deadline; Fixed6 r=ceil(5*k/4). Existing close pressure may cancel repair jobs, or retention failure force close then systematic singleton no repair; those are separate issues from formation. Actual repair M4 and peer receipt must be audited separately; no promise 100% on lossy wire.

Exact candidate `544faef83d816f3aa14d426af621ed0dc7c7b5a5`, only `runtime/fec2_owner.rs` and tests changed. Cold exact flag `WBD_H3313_FEC_MTU_GROUP_FILL=1` enabled, unset/0 original. Stable Mtu class band >=16/cap and <30/cap in both most recent non-overlapping real rate windows and EWMA. Cached decision recomputes only new existing 250ms sample, trusted RTT or policy update; no per-packet clock/multiply. While eligible, do not reopen vacant P2 slot until other old block completes at original deadline or full; no migration, no new delay. Then single Mtu open group only while stable band; switch back when old group finishes. Encoder two-flight capacity and existing repair scheduling, deadlines, low-frequency Small/Medium, packet format and software driver unchanged. All products share owner; only configured depth2 and eligible Mtu range affected. Keep original short group deadline at lower PPS. Five targeted selector/boundary, exact old deadline/transition, continuous real samples/recovery, OFF and Small/Medium isolation, cached RTT refresh tests. Existing in-flight repairs still settle before owner stop.

Cold `H3313_FEC_GROUP_STOP` one line/class reads existing class histogram/full/partial/accepted/r_planned/r_sent/pressure/expiry; explicit flag, effective depth, actual single/dual blocks and switches, last raw sample/EWMA and cap, open sources, pending/outstanding. No probe features, no per-packet timestamps or extra queue. Cold Stop before clearing pending/open state; report honest incomplete tail. Actual outer copied/received bytes and count, CPU seconds/GiB and CPU/MPPS where actual observations present; separate business throughput, retransmission, latency/drop, runner cores and WSL/direct confounds. No deriving wire TX from post-loss RX, no equating planned and offered. 
Native build trigger `70fad7985f95d2c0ccdf4a43b22857f1bf2a65ff`: Windows52293500610, Linux x64/ARM52293500750, Android x64/ARM52293500509. Initial scratch governance52293500897 missing this changed feature-impact block, not a native compile or product test failure. Source verified exact and artifact manifests pinned.
Actual planned narrow representative tests use same exact binary 0/1, fixed6 GE20 UP, WinDivert Game2/4; Linux x64 Normal/ARM Game2 high-rate controls; Android Game2/4 same-AVD AB/BA. Peer scope fixed 0, explicit inner-retry selectors controlled. Win native success (package artifact18050610071, 13,931,627B inner portable SHA256 d7ffa3ebb10645e7c268eb79324e2cfae3a3c7fa57fab6d2e8de87783cc0018f; GUI477; all5 targeted units) and Android native success (x64 18049940727, ARM64 18048777817; verified no-probe exact manifest/file hashes, ELF16KiB; five host units). Linux x64 artifact18050440531 available from same exact build; ARM artifact18049034481 also passed. Final actual results and decision follow.


## Actual same-binary results and selection (2026-12-28 UTC)

All three native builds successful: [Windows 52293500610](https://github.com/lly8666/wbd-next/actions/runs/52293500610), [Linux 52293500750](https://github.com/lly8666/wbd-next/actions/runs/52293500750), [Android 52293500509](https://github.com/lly8666/wbd-next/actions/runs/52293500509), exact source544faef8. Windows, Linux two architectures and Android host all five tests exact PASS. Native no-probe production source verified; Linux bundle x64 18050440531 and ARM64 18049034481, Android and Windows artifacts as above. Scratch changed doc/feature accounting passed governance52294848906 and 52294910131. 
Actual 16 planned arms, 14 actual business arms with exact TCP integrity and owned Stop; 13 passed all observer gates, Android one additional true business arm offline verified after old interleaved log observer failure. Android Game4 BA both arms failed ordinary-app foreground focus **before actual load**, excluded; no reruns. 
Fixed6 real 60s same-direction UP, paired 0→1 unless explicitly AB/BA; same exact binary, app rates unlimited. Linux route GE20 RTT400ms includes scope direct-control loss; Windows/Android outer classified fixture, direct controls separate. Do not interpret cross-run baseline variance as candidate causal gain. The tested sender's large (>512B) class closed-source mass in k16 is `16*k_hist[16]/sum(k*k_hist[k])`, group fraction `full/closed`; report both, because many low-population partial groups can have few sources. Plan/copy rate below excludes pressure singleton without planned rows (pressure_sources/jobs zero in all listed actual). No use of observed RX recovered count as unique parity arrival probability.

### Linux [52294910221](https://github.com/lly8666/wbd-next/actions/runs/52294910221), 2/2 jobs, all4 true arms

| Sender large class / business / same formal 59s WAN RX+TX CPU | x64 Normal Fixed6 [18050186665](https://github.com/lly8666/wbd-next/actions/runs/52294910221/artifacts/18050186665) | ARM64 Game2 Fixed6 [18049537454](https://github.com/lly8666/wbd-next/actions/runs/52294910221/artifacts/18049537454) |
|---|---:|---:|
| TCP Mbps |309.80→306.49|170.03→167.53|
| closed/full |114816/111701→113773/110686|65591/61525→64096/60083|
| full-group % |97.287→97.287|93.801→93.739|
| full-source % |99.575→99.593|98.520→98.524|
| MTU source / actual candidate single / switch |1794836→1778215 / 0 / 0|999188→975730 / 0 / 0|
| r_planned / r_sent |2245616/2238257→2224842/2218904|1251559/1247378→1222238/1222086|
| r_sent % |99.672→99.733|99.666→99.988|
| Middle logical retry % bytes_retrans/bytes_sent |0.0825→0.0747|0.3829→0.0794|
| Client CPU s/GiB actual WAN RX+TX |9.716→9.855|9.836→10.007|
| Client CPU s/million WAN RX+TX packets |11.436→11.510|10.471→10.690|
| Client WAN TX/RX PPS |69196/13061→68517/13666|77903/26195→77060/25476|
| Server CPU s/GiB WAN RX+TX |6.543→6.680|8.747→8.875|
| Server CPU s/million WAN RX+TX packets |7.162→7.231|8.355→8.510|
| Client peak core>=95% samples |50→52|cpu0/2 13/20→11/26|
| UDP small UP / DOWN, large UP / DOWN missing (4250 each) |63/18/16/78→62/21/16/59|21/0/13/20→17/0/5/30|
| Ping P99 ms |431→438|412→413|

WAN interface TX/RX drops0 each. Large-class pressure_sources/jobs0 each; reverse peer large class mostly sparse singleton, not loaded direction. Neither candidate ever switched, so these are high-source-load no-op controls; the retransmission/throughput differences are not claimed caused by unexercised candidate. High-load Linux source groups are already near full in the business-important weighted measure.

### WinDivert [52294848912](https://github.com/lly8666/wbd-next/actions/runs/52294848912), 2/2 jobs, all4 true arms

| Sender large class / real driver IP TX+RX work | Game2 Fixed6 [18051195649](https://github.com/lly8666/wbd-next/actions/runs/52294848912/artifacts/18051195649) | Game4 Fixed6 [18050137277](https://github.com/lly8666/wbd-next/actions/runs/52294848912/artifacts/18050137277) |
|---|---:|---:|
| TCP Mbps |60.69→55.63|82.26→99.52|
| accepted / closed / full |389843/25324/22973→356915/23900/21017|581769/38159/33659→716051/48319/41905|
| full-group % |90.716→87.937|88.207→86.726|
| full-source % |94.286→94.216|92.570→93.636|
| candidate single / switches |117 (~0.49%)/2|0/0|
| r_planned / r_sent |488398/108017→447505/115874|729268/140903→897860/103064|
| r_sent % |22.117→25.893|19.321→11.479|
| queued expired jobs |4256→3084|2201→3732|
| actual copied Middle retry % |2.252→1.807|17.29→39.29 (generated12.35→14.84)|
| missing small/bulk UDP |61/60→61/30|13/24→49/43|
| voice P99 ms (50/100pps) |820/810→656/655|566/571→574/565|
| Win CPU s/GiB actual L3 TX+RX, approximate |37.34→39.03|13.58→14.16|
| Win CPU s/million actual TX+RX, approximate |37.60→37.95|13.91→14.09|
| driver TX packets/bytes |1123992/1519148271→1075340/1447263533|3121946/4325190506→2994299/4155415405|
| driver RX packets/bytes |354215/78899062→395110/87572051|1013143/223684430→1128046/248316873|
| Direct P99 ms |26.32→14.75|9.51→9.53|
| runner whole >=95% samples |5→1|5→1|

Win CPU sample ~70s around workload and whole-generation actual driver receipts, not precisely aligned windows; outer cost ratios are approximate, not Linux same-window metric. Linux peer reverse sparse FEC actual controlled flag0; Game2 Middle full3803/380934→2522/348080; Game4 59055/572327→82060/701155, stagger deadline324933/3345988→1015703/3898052. Peer real RAW RX drops0; total peer TX/byte unavailable. Source/repair pressure counters0, no Stop pending/open. All six classes per arm cold conserved. Exit rate divergence/WSL and runner CPU differences matter. Baseline high-rate source group fullness is not the principal cause of WinDivert FEC deficit: the groups were formed, but **most of their planned repair rows did not actually depart**. H3312B separate repair-debt candidate showed genuine repair improvement (exact planned all-class 88–92%) at reduced TCP throughput and some latency cost. H3313 cannot replace it. No new WinXDP backend modifications or tests.

### Android [52294849124](https://github.com/lly8666/wbd-next/actions/runs/52294849124)

Actual same-AVD Fixed6 Game2 AB [18049262952](https://github.com/lly8666/wbd-next/actions/runs/52294849124/artifacts/18049262952), Game2 BA [18049682697](https://github.com/lly8666/wbd-next/actions/runs/52294849124/artifacts/18049682697), Game4 AB [18051041035](https://github.com/lly8666/wbd-next/actions/runs/52294849124/artifacts/18051041035). Game2 BA copy1 actual exact app+origin330514432B SHA256 66dabc64606cffcb4b0ab2cfa45dde33ae69fe25ec6f8a610ff59b466cd7e88d, both EOF and owned stop, formal323633552B, profile6 and proc flag1 client/0 peer verified, both H3299 STOP enabled=false, all zeros and consistent, H3302 valid zeros. Old observer START split with Go COLD_RTO_STOP log, so that job failure is historical observer qualification only, actual verified offline; no fabricated START. Game4 BA artifact [18050616056](https://github.com/lly8666/wbd-next/actions/runs/52294849124/artifacts/18050616056) has no real load either arm: ordinary app foreground focus not proven, app_window_focused=false independent of group selector. Exclude performance; no rerun.

| Android sender large class and business | Game2 AB 0→1 | Game2 BA 0→1 | Game4 AB 0→1 |
|---|---:|---:|---:|
| TCP Mbps |46.79→56.75|49.23→43.15|25.07→17.52|
| accepted |302216→366289|327365→281070|160120→113988|
| closed/full groups |20604/17463→23272/22051|20859/19702→18919/16359|12000/7726→9979/5672|
| full-group % |84.755→94.753|94.453→86.467|64.383→56.839|
| full-source % |92.453→96.322|96.294→93.124|77.202→79.615|
| actual single blocks/switches |0/0|505/2|2956/12|
| r_planned / r_sent |378996/361191→458324/438040|409655/379294→352391/334877|201876/179804→144362/135524|
| r_sent % |95.302→95.574|92.589→95.030|89.067→93.878|
| client CPU seconds |33.16→40.47|35.63→34.04|38.41→31.84|
| client CPU s/GiB delivered business |101.47→102.10|103.61→112.94|219.37→260.17|
| generation actual TX bytes |1771291806→2142589636|1855676760→1645824634|1885338952→1402734798|
| generation actual TX records |1385510→1660645|1446059→1291680|1541636→1185897|
| logical retx/first % |1.327→1.674|4.080→1.687|0.0187→0.1890|
| UDP voice/bulk missing (6000/12000) |39/94→46/89|122/257→63/122|2/3→0/5|
| voice P99 ms |419.50→421.18|422.33→422.27|421.44→419.16|
| ping success / P99 ms |57→59 /434→834|58→60 /431→845|60→60 /456→469|

Android CPU sampled ~67–68s and whole-generation native actual TX bytes/records only (not same window bidirectional physical bytes, strict CPU/outerGiB NA; no guessing RX). A descriptive TX-only decimal-GB ratio from those mismatched scopes is 18.72→18.89, 19.20→20.68, 20.37→22.70s/GB, consistent with no observed unit-cost win, not definitive same-scope CPU proof. Game4 AB actually switches29.6% of blocks but +2.41pp source mass in full groups comes at −30.1% throughput and higher delivered-cost; Game2 BA actually switches2.67% of blocks but group/source mass and throughput worsen, reduced UDP loss but ping long-tail worsens. Game2 AB throughput improvement not related to candidate because it activates zero times. AVD CPU and runner pressure are limitations; do not infer physical phone regression. No repeat after app-focus failure.

## Final decision

**No default promotion of H3313.** We investigated the actual group membership and implemented the bounded common candidate; real results do not warrant deployment. Keep exact source and cold ledger experiment in scratch, no silent central product change. Useful future low-cost diagnostic is the cold class k histogram + exact planned/actual repair ledger; no need for a new hot probe. In genuine high-source-rate Linux/WinDivert large classes most business sources already fall in full blocks. Android Game4 low logical PPS is genuinely partial; preserving short-block FEC deadline matters more than filling 16 at any cost. User priority is real repair delivery and fair actual wire work: WinDivert repair deficit must be addressed at repair generation/dispatch/admission rather than pretending an already formed group is short. H3312B separately shows repair-debt quality gains with honest throughput and latency tradeoff; do not implicitly promote it here. Default H3310B product, WinXDP, Normal and other endpoint runtime stay unchanged. No additional tests, scope expansion or releases.

```feature-impact
{"kind":"updated","ids":["fec-fixed","fec-auto","game-fixed-fec"],"reason":"Archive H3313 exact common group-formation candidate and complete actual evidence; candidate unselected, product defaults unchanged."}
```
