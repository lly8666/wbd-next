# H3343 Normal/Game2/Game4 Fixed6 short-repair rate audit, ARM 100/150/200 PPS

2026-12-30 UTC. User requested three rates for each mode after H3341/H3342. No source or default change.

```feature-impact
{"kind":"none","ids":[],"reason":"Archive H3343 existing-candidate ARM64 sparse traffic rate audit and explicit offline correction of a fixture-only observer; selected runtime, default, protocol and driver unchanged."}
```

## Scope, provenance and correction

[52682471995](https://github.com/lly8666/wbd-next/actions/runs/52682471995),9/9 parallel same-runner A/B pairs,18/18 actual formal business arms. Existing exact ARM64 no-probe release bundles reused; no recompilation: Normal source H3341 `91172c4d84e9c7ef8698d3bc5e081329876931ba`, [52676302215 artifact18209313530](https://github.com/lly8666/wbd-next/actions/runs/52676302215/artifacts/18209313530); Game source H3342 `d2c50be3a61dcc1a2755a7f56d19a167d4c0a13d`, [52679097841 artifact18210839102](https://github.com/lly8666/wbd-next/actions/runs/52679097841/artifacts/18210839102). Historical product fixture manifest/checksum verified before actual business in all9 jobs. H3343 fixture-only `758260c1ae31dcdee0182acfba955e17fb1c347d`, selected release unchanged.

Each mode at 100/150/200 PPS AB/BA/AB respectively, 128B UDP payload client requests and immediate server echo, 120s formal (12000/18000/24000 exact accepted, respectively), no other formal business. Both sides true ARM AF_XDP, GE20 bidirectional actual TCP carrier impairment at200ms each way, no CPU/bandwidth cap. True observed GE19.26–20.67% across arms. A explicit candidate OFF; B H3341/H3342 ON. Both outer repair OFF in both modes according to respective native stop witnesses; Game normal first per-lane copies preserved. Formal generator missed/blocked/owned socket drops=0, endpoint scoped link and host softnet drops=0, no host saturation. CPU comparison is same-runner within each cell, not cross-machine, no fixed loss seed.

Workflow raw result: Normal3 jobs green, all Game6 jobs red solely because a newly added PPS qualification observer used the variable q overwritten by the existing per-role base-quality object before evaluating the game echo receipt. The actual business receipt recorded correct independent data. All18 original H3288_RESULT business_qualification=true and real accepted exactly requested*120; no error array, same exact original offer and actual product/candidate/outer/base/physical ledger. Corrected compact reconstructs h3343_offer_exact from actual cycle UDP receipt rather than overwritten local variable, retaining unchanged raw flags and recalculating the prior strict conditions. Offline17/18 strict: Game2 100pps B one instantaneous cgroup process membership mismatch remains non-strict CPU comparison; its complete actual UDP and repair result preserved. No rerun or cherry-picking. Do not report Game jobs as originally green.

## Business results

| Mode | PPS / requests per arm | A→B single-direction lost | A→B roundtrip lost | A→B lost or RTT>450ms | A→B successful RTT P99 ms | A→B successful max RTT ms |
|---|---:|---:|---:|---:|---:|---:|
| Normal F6 |100 /12000|377→10|767→15|767→80|435.624→445.510|445.831→481.556|
| Normal F6 |150 /18000|654→0|1284→5|1284→26|433.658→438.871|445.602→467.007|
| Normal F6 |200 /24000|754→2|1521→4|1521→40|430.465→435.814|445.714→465.260|
| Game2 F6 |100 /12000†|258→1|556→1|556→1|404.233→418.285|405.113→441.346|
| Game2 F6 |150 /18000|153→0|317→0|317→0|416.219→422.216|416.323→444.328|
| Game2 F6 |200 /24000|237→1|537→2|537→2|416.384→422.346|417.912→439.427|
| Game4 F6 |100 /12000|0→0|0→0|154→0|450.116→406.348|590.220→425.217|
| Game4 F6 |150 /18000|0→0|0→0|40→0|412.241→412.229|462.281→435.307|
| Game4 F6 |200 /24000|0→0|0→0|43→8|412.423→412.423|540.400→454.423|

† Game2 100pps B single cgroup observation mismatch; exact business and true M4 receipts valid; CPU contrast diagnostic. Other cells strict after correcting fixture observer. Rates independent, one same-runner pair per cell. Baseline400ms. No candidate successful RTT≥500ms; final missing and timely missing must both be reported. Normal 100/150/200 B final roundtrip0.125/.0278/.0167%, absolute450 deadline failure0.667/.144/.167%. Game2 B final 0.00833/0/.00833%; Game4 B ultimate and forward no loss in all six arms but at200pps 8/24000 (0.0333%) late>450ms. G4 200pps max454.4ms, not zero deadline misses. Previous H3341/H3342 50pps separate independent tests. Zero observed loss is not deterministic guaranteed reliability.

## Actual physical FEC and groups

Native whole-session counters include setup/pre/post. Original math configured unchanged; Normal base actual M4 count, Game full configured lane denominator and actual positive base M4 per lane (total-minus-extra). Candidate extra plan/actual true physical distinct copy counts and eligible short group counts aggregate both endpoints; k4+ includes eligible k4…15 rather than exact k4.

| Mode/PPS | A base repair plan/actual | B base repair plan/actual | B extra planned/actual M4 | B extra fulfillment | B short groups k1/k2/k3/k4+ |
|---|---:|---:|---:|---:|---:|
| N100 |48801/48801|49024/49024|81151/81149|99.9975%|19995/2942/52/0|
| N150 |58093/58093|59175/59175|136055/136052|99.9978%|2001/17362/743/23|
| N200 |75669/75666|76404/76404|183746/183745|99.9995%|805/19685/3569/287|
| G2 100† |103068/103066|104180/104176|156270/156264|99.9962%|26045/0/0/0|
| G2 150 |151334/151330|151768/151766|238692/238690|99.9992%|34630/2208/0/0|
| G2 200 |198068/198068|198286/198282|322164/322149|99.9953%|42162/4925/11/0|
| G4 100 |208368/208368|208368/208364|312552/312547|99.9984%|26046/0/0/0|
| G4 150 |309112/309112|309568/309562|471352/466581|98.9878%|37646/700/0/0|
| G4 200 |398564/398541|398460/398418|642460/341169|53.1035%|43111/4439/19/0|

Normal group mix clearly moves toward k2/k3 at rising packet rate; Game deadline more aggressive, so mostly singleton even200pps. Not a benchmark full-group histogram for Normal; shown candidate eligible group counts. Game4 200 extra drops are real optional physical copy deficit, not fixture failure nor base FEC corruption. Candidate explicitly bounds optional spare room (<128 Game TX held work and <256 extra live IDs), so missing extra is consistent with optional scheduling/admission pressure, not CPU saturation; exact separate causal breakdown of bound vs expiry unavailable. Original configured base Game4 200 B still99.9895% positive all-lane, close to A99.9942%; no reason to degrade primary protections to fulfill optional copies. Game4 150 extra≈98.99%. Other modes/rates next-to-complete extra physical.

## CPU and actual outer bandwidth

CPU seconds per outer TX GiB = summed native endpoint CPU seconds / summed actual outer TX bytes. Actual client outer TX Mbps shown for the formal 119s sample window; echo server comparable. No artificial division by nominal business rate.

| Mode/PPS | A→B combined process CPU s | A→B outer TX CPU seconds/GiB | Unit cost change | A→B actual client outer TX Mbps |
|---|---:|---:|---:|---:|
| N100 |4.94→7.97|289.86→226.05|-22.0%|.64→1.27|
| N150 |5.40→9.19|246.14→175.70|-28.6%|.80→1.89|
| N200 |6.63→11.09|231.66→160.00|-30.9%|1.06→2.50|
| G2 100† |2.13→3.64|55.53→48.19|-13.2% diagnostic|1.40→2.73|
| G2 150 |2.87→5.15|51.68→46.10|-10.8%|2.05→4.03|
| G2 200 |9.52→14.96|130.82→101.11|-22.7%|2.72→5.34|
| G4 100 |3.91→6.72|49.91→44.34|-11.2%|2.83→5.47|
| G4 150 |5.58→10.05|48.94→45.10|-7.9%|4.14→8.08|
| G4 200 |15.71→21.62|106.91→95.58|-10.6%|5.45→8.17|

Absolute CPU increased in all cells while real outer TX increased more, so unit cost improved for each strict within-machine comparison. G2 100 B CPU diagnostic despite effect. Native maximum per endpoint B ≈.093 core; sampled host peak≤11.33%, no CPU saturation. G4 200 candidate outer increase~54% due optional limiting; not evidence of higher throughput with same repair output. Latest measured line cost at 200pps approx2.50Mbps Normal,5.34Mbps Game2,8.17Mbps Game4 upload, bidirectional echo roughly doubles.

## Conclusion

H3341/H3342 short repair copy candidate has strong quality benefit for Normal and Game2 across 100–200 PPS. Game4 base already extremely protective; extra improves tail at all tested rates but reaches spare capacity guard at200pps. At that point extra line cost and actual deadline benefit deserve an explicit tradeoff rather than forcing optional tail over the primary repair queue. No universal default, new code, repeated tests, higher grades or platform expansion here. Preserve candidate and selected central runtime unchanged.

Evidence files attached alongside. Artifact pairs N100 [18213280548](https://github.com/lly8666/wbd-next/actions/runs/52682471995/artifacts/18213280548), N150 [18213121921](https://github.com/lly8666/wbd-next/actions/runs/52682471995/artifacts/18213121921), N200 [18212733480](https://github.com/lly8666/wbd-next/actions/runs/52682471995/artifacts/18212733480); G2 100 [18212571833](https://github.com/lly8666/wbd-next/actions/runs/52682471995/artifacts/18212571833),150 [18212088186](https://github.com/lly8666/wbd-next/actions/runs/52682471995/artifacts/18212088186),200 [18212980834](https://github.com/lly8666/wbd-next/actions/runs/52682471995/artifacts/18212980834); G4 100 [18212072656](https://github.com/lly8666/wbd-next/actions/runs/52682471995/artifacts/18212072656),150 [18212348709](https://github.com/lly8666/wbd-next/actions/runs/52682471995/artifacts/18212348709),200 [18212012802](https://github.com/lly8666/wbd-next/actions/runs/52682471995/artifacts/18212012802).
