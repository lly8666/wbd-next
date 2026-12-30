# H3347–H3349 — Linux short repair, Game fairness, Game4 copy capacity

2026-12-30 UTC. [Build 52734365090](https://github.com/lly8666/wbd-next/actions/runs/52734365090): 52 targeted unit tests, exact source 9fff1bad69895118aff263c2911e8d8bed9b6aac, no-probe ARM release artifact 18234237554. [Actual 20-job run 52735867641](https://github.com/lly8666/wbd-next/actions/runs/52735867641), 48/48 actual business arms, 42/48 strict; same-host sequential arms, independent runner per job, actual CPU, link and native submission receipts. Each policy tested in isolation. Six nonstrict arms retained with explicit reasons.

## H3347: Fixed4/5 short-group enhancement
Normal cutoff k<=12 multiplier 5; Game2 k<=8 multiplier4; Game4 k<=4 multiplier3. Cap uses legitimate redundancy of first unenhanced group: Normal F4/F5/F6=10/13/17, G2=7/9/12, G4=4/5/7. Existing r(k)=ceil(3k/4), k, ceil(5k/4) respectively. Actual group closure, ordinary math, original repair deadlines, independent sealing and real physical receipt unchanged; optional extra copies separately accounted and may be refused under pressure. Linux fixed P2 only, Auto/lower grades excluded.

50pps GE20/400ms outer replay OFF, 6000 offered per formal arm:
| Mode | Echo missing A→B | Missing or RTT>450ms | Formal pair actual outer TX MB |
|---|---:|---:|---:|
| Normal F4 |1355→46|1355→55|6.30→19.37|
| Normal F5 |1320→60|1320→66|6.31→19.36|
| Game2 F4 |704→10|705→14|14.16→35.03|
| Game2 F5 |648→5|648→6|14.21→35.05|
| Game4 F4 |4→0|277→0|30.16→57.98|
| Game4 F5 |3→0|238→1|30.16→57.96|

Four TCP UP, GE20/400ms 90s, outer replay ON; timely bidirectional voice failure and pair CPU sec per actual native TX GiB:
| Mode | Voice missing or>450ms A→B | CPU sec/outer GiB |
|---|---:|---:|
| N F4 |3.622→1.574%|20.59→20.81|
| N F5 |2.470→.630%|19.38→19.88 (B nonstrict)|
| G2 F4 |.578→.100%|9.073→9.182|
| G2 F5 |.541→.026%|18.062→18.627|
| G4 F4 |.393→.319%|9.097→9.112|
| G4 F5 |.285→.163%|16.080→16.063|

24/24 actual,21 strict. N F5 mixed B transient cgroup extra PID; G2 F4 sparse A/G4 F5 sparse B existing server RX batch data witness requires nonzero data despite actual business valid, all owned socket drops0. Optional extra plan and base math/first M4/each lane reported separately. Sparse overhead substantial proportionally but very small absolute bandwidth. Mixed supports Linux short repair F4/5/6; H3345/46 F6 prior evidence also recorded minor adverse G4 saturated GE20 UP signal. Do not claim zero side effects.

## H3348: Game fairness
[Dedicated 15-arm report](H3348-GAME-PER-FLOW-FAIRNESS-RESULT.md). Old Game server epoll ready service stops once shared output budget fills, letting a few ready flows monopolize it. RR rotates actual ready set using persistent last served flow; no new thread/queue, no BBR modification. A legacy, B RR only, C RR+low-water. 15/15 strict. Two Game2 clean 8 DOWN both order reversals: Jain .507/.474→approximately1, all flows active every second, max gap17–18s→15–35ms. Game4 Jain .858→1, max gap31.6s→72.7ms, short P99 7185→92ms. B total throughput unchanged and pair outer CPU/GiB +.13%,+.54%,-.35% respectively. Fixed160, each of eight flows20M, all three exact. G2 GE20 90s A/B/C163.30/161.88/158.36M, Jain .99889/.99911/.99954, all90s active, short P99 874/876/887ms. B selected Linux Game server; C inconsistent/no added benefit, low-water remains OFF.

## H3349: Game4 fourth lane
140ms copy retention plus 4096 logical slots causes prior jobs still not due to be evicted; not a math expiry or driver submission problem. B8192 capacity, C plus near-full source cap. Same copy offsets and5ms scheduling expiry. Mode2 eager payload slabs increase8→16MiB per session plus metadata; 32MiB charged budget is not RSS.
| ARM Game4 F6 | A/B/C Mbps | client lane4 base repair A/B/C | capacity eviction A/B/C | pair CPU sec/outer GiB |
|---|---|---|---|---|
| Clean single UP |164.82/123.52/125.46|.887/99.923/99.949%|2170559/0/0|13.516/13.127/12.887|
| GE20 single UP |89.78/89.56/87.58|97.712/99.443/99.509%|28620/0/0|15.483/15.567/15.691|
| GE20 sender .35core |18.609/18.589/18.561|97.56/97.88/97.95%|0/0/0|22.023/22.260/22.324|

Clean B/C peak5449/5559; GE20 peak7579/7699; quota1659/1808. Pressure never triggered in any C, zero limited turns and withheld sources, so no evidence to select it. Extra 4th physical copies correct previous inflated inner speed; actual outer wire efficiency preserved. Clean ping P99 7.7→10.1ms, short 8/8, voice approximately2.3→3.2ms; GE20 ping P99 423→419ms, short827→824ms. 9/9 actual and6 strict; GE20 A and quota A/C instantaneous cgroup member contamination, not product failure. Existing deadline expiration not dominated by capacity, no reason to extend 5ms. Select Linux mode2 cache-only, explicit0 rollback. Non-Linux defaults stay old.

## Selection
Candidate 1265f70dcb7313dd82687d30c605d8b3af299e97 chooses only Linux F4–6 P2 short repair, Linux Game server RR, Linux Game4 mode2 cache8192. Low-water and near-pressure remain OFF, no BBR/lifetime/Windows/Android default change. Exact selected build and unset selector smoke pending at archive time; central runtime unchanged. H3350 dynamic weak-network tests separate, no reproduction.

Full [H3347 evidence](../../evidence/M0/H3347-COMPACT.json), [H3349 evidence](../../evidence/M0/H3349-CAPACITY-COMPACT.json), H3348 report and original raw receipts. All metrics use actual physical TX unique bytes, not nominal FEC or TX+RX.
