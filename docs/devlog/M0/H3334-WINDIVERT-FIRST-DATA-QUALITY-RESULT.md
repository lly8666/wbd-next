# H3334 WinDivert Game4: move game new DATA budget to actual Middle generation

H3333 report at `5c6ac698` established full-load source groups rose but healthy P99 exceeded four seconds with ample whole-machine CPU, and math/physical coverage regressed. Equal offered 10M H3333 did improve repair and P99 over H3332; at 20M it failed even with lower offered load. Root cause architecture: cohort final FIFO-head gate plus wholesale Local→Middle relay freeze are different control points; already-buffered Middle data can still be generated, filling FIFO, and the common can_accept predicate then stops Wintun, Middle RX, TCP service and timers. The group debt concept is useful but this HOL must not recur.

One independent experimental source `f34ab596ae03e05dabce7229f6e5caf53ea59227`, parent H3333 d005 (7 changed files). Cold actual WinDivert Game4 Fixed flag WBD_H3334_WIN_GAME_FIRST_DATA=1 implies existing cohort/diagnostics, with old A/H3332/H3333 and other platforms/modes unchanged. A uses same physical and work observer but old cold policy. No wire/FEC math/TTL/driver change. No new payload queues, threads, cross-end credit, complex GCRA/DRR, per-flow scan or fixed bandwidth limiter.

Real old FEC/M4 due work first, then existing physical source cap and actual current FIFO obligations yield one shared grant for that natural owner turn. Existing FIFO counted once and directly consumed with real physical seats; no second gate for already generated original and no entire relay Some0. Only Middle Conn cold-enabled; Local TCP remains normal. Owner-scoped thread-local grant covers pump/Wintun/local/source/M4 receipt production, absent scope is fail-closed with explicit fault. Exactly three send_new points (TLP/MTU probe/ordinary flush) charge actual len + true MTU source slot before marshaling or advancing sequence/score; private short/new-flow opportunity one shared seat, not per-flow unlimited, ACK/retx/FIN/persist existing behavior, no new DATA from prior buffers without scope. Retry uses existing native_resume and actual next opportunity, not per-flow retry polling. Actual byte counter capped by seats*MAX_IPV4, not an independent fixed bandwidth ceiling. Actual UDP/retx/already-generated excess charged as real unreserved group work rather than assumed free. Actual earliest open-group deadline refreshed after source acceptance.

Independent review confirms three real send_new call sites gated, actual WBD open emits plain SYN then enables only Middle, no real TFO bypass; source scope covers actual pump and all local generation; FIN/persist/ACK/retx independent. Risks to observe: reserving one of very few true seats can reduce ordinary big DATA; extra unreserved source tail cost may over-forecast a small remainder; native_resume may only reattempt previously blocked flow at actual next deadline, not every new epoch. No new speculative patches before actual.

Native exact build [52505970792](https://github.com/lly8666/wbd-next/actions/runs/52505970792) PASS 3 H3334,3 H3333,6 H3332,2 shared terminal units, ABI99/99. Unique actual four-arm [52507324602](https://github.com/lly8666/wbd-next/actions/runs/52507324602), same runner healthy A→D, hard cap D→A, 35s mixed two TCP, small/large UDP, voice50/100, gateway Ping and direct. Independent configured k histogram/r(k), full physical lane ledger and actual M4, CPU path byte/PPS, peer RX, exact business SHA/EOF/Stop, firstData grant seats/mtu/short and actual bytes, missing-scope must be zero. Corrected prior peak/cumulative observer inequality. No GE20 or broad rollout before joint criteria; user prioritizes quality/actual outer CPU and full protection, not added extreme inner throughput.

2026-12-29 UTC. 
```feature-impact
{"kind":"none","ids":[],"reason":"Archive H3334 scoped first DATA admission, clean and GE20 quality evidence; no selected runtime, default, wire or driver change."}
```

## Clean path, healthy and hard CPU-cap outcome

All four actual real business SHA/EOF and owned Stop PASS, artifact [18138458702](https://github.com/lly8666/wbd-next/actions/runs/52507324602/artifacts/18138458702). Workflow red solely because new observation incorrectly required a single STOP line: Rust temporary Default destructor printed all-zero group=0, then one actual authenticated group=21474854733. Offline correction only permits all-zero extra group, selects nonzero authenticated group, preserves original trace; no business rerun. Source, backend, cap membership and true path retained. Scope actual unintended drops zero; direct all175/175. Host overall load decreased, not a worse saturated test. Cap Job1316 = .5264 actual target core and accurate membership; stage healthy max0.494ms and no >5ms; capped D max147.117ms one >5ms, a whole-process pause can exceed all 5ms per-copy deadlines irrespective of algorithm.

| Metric | Healthy A → D | CPU cap A → D |
|---|---:|---:|
| TCP window Mbps | 37.115 → 36.485 | 18.435 → 19.115 |
| Win actual cores | .9571 → .8785 | .5308 → .5399 |
| peer actual cores | 1.3154 → .9404 | .6919 → .4898 |
| Win CPU s/actual path GiB | 19.64 → 18.63 | 23.72 → 23.47 |
| both CPU s/actual path GiB | 46.55 → 38.59 | 54.55 → 44.70 |
| Win CPU s/1m path packets | 19.66 → 20.47 | 20.94 → 23.62 |
| both CPU s/1m path packets | 46.59 → 42.40 | 48.16 → 44.99 |
| Actual MTU full % | 75.292 → 89.326 | 51.920 → 80.087 |
| Configured generation % | 97.160 → 99.312 | 96.901 → 98.489 |
| Configured first M4 % | 97.158 → 99.275 | 96.901 → 98.460 |
| Configured all 4-lane physical % | 96.805 → 99.277 | 84.431 → 89.043 |
| Voice100 P99 (ms) | 105.087 → 13.504 | 273 → 180 |
| Voice100 >50ms misses | 63 → 17 | 1410 → 632 |
| Gateway P99 (ms) | 27 → 16 (35/35) | 256 → 171 |
| Small/large UDP loss | 0 → 0 | 0 → 0 |

Healthy logical configured/planned/source→math→first copy A 219741→213501→213497; D 196780→195427→195354. Physical configured lane A 97.160/96.880/96.606/96.573%; D99.310/99.299/99.246/99.252%. Physical repair deadline expiry by lane A0/615/1219/1290; D4/26/130/119. Cap A137036→132789→132789; D122017→120173→120138; configured lane A96.901/95.523/83.752/61.550%; D98.479/97.548/88.145/71.999%; deadline expired A0/1888/18019/48442, D12/1148/12621/32322. No future-at-stop; latter lanes remain exposed to OS cap suspension. Formal path healthy 1,830,759,787→1,771,392,503 bytes, 1,703,364→1,501,621 packets; cap841,114,523→865,053,174 bytes, 887,239→800,526 packets. Raw actual physical copied and actual path metrics independently conserved, not all claims of peer receipt. Win CPU by wire bytes -5.1%/-1.1%, both ends -17.1%/-18.0%; per packet Win +4.1%/+12.8% but both -9.0%/-6.6% due peer reduction and packet size distribution.

Real grant D healthy 100469 turns, total grant_seats1604877, grant_mtu740455, actual new DATA 139076 records/178847846 bytes, MTU139074, short5, blocked36358/cache24099; cap95783 turns,1530887/502604, actual80012 records/102891622bytes, MTU80009, short6, blocked33588/cached15016. Missing scope zero, all actual grants conserved. A no new selector. Unreserved actual source1932/2457 and additional work0.753/1.240sec, relative cumulative group reservation29.20/28.88sec. Candidate group starts4703/2710, finished4283/2419, partial420/291, actual FEC hist remains authoritative.

HOL evidence healthy ingress peak71→32, tunnel_peak31→28, source pressure scans/deferrals41→0 versus H3333 healthy tunnel47 / 442; cap tunnel33→16, deferrals478→197. Source_not_ready/refusals and stop pending zero. Healthy voice50 P99 105.366→16.453ms, zero forward voice loss; however voice100 echo misses3→12 and 50Hz echo1→3 must not be hidden, peer Middle refused[32,0,2]→[180,0,14], UDP evictions2→1. Cap peer decoder failed5003→1471, Middle refused[43,0,2]→[0,0,0]. Direct P99 healthy8.96→4.034ms, cap4.769→3.619ms. Host healthy pressure A93–94% versus D84–85%, no D per-core>=95 sample; cap paired path healthy enough. Joint healthy configured math/physical/P99/outer efficiency dramatically improve while business about unchanged. Cap improves but does not meet absolute protection target, and high-load MTU full89.33% remains below the research 95% target, not silently declared full.

Future efficiency opportunity, no implementation: fixed one short reserve per nonzero owner grant rarely used (5/6 actual uses). A natural 16-seat grant with reserved one implies 15 regular, interleaved 32 source can need third turn; inspect if borrowable unused short seat under healthy real work can improve full groups without removing low-latency protection. Do not force artificial waiting for small groups or raise FEC deadlines.

## Actual constrained network GE20/400ms, no CPU cap

[52509158726](https://github.com/lly8666/wbd-next/actions/runs/52509158726), [artifact 18139812591](https://github.com/lly8666/wbd-next/actions/runs/52509158726/artifacts/18139812591). Same exact f34 candidate binary and selected Linux peer, one runner A then D, 35s each, 2/2 actual SHA/EOF/owned Stop and full observation PASS (workflow green, no prior observer error). Outer path not bandwidth shaped; independently configured netem child 42 under prio 41, 200ms each direction with zero jitter, limit262144, GE p .0710714 r .25 (1-h .9, 1-k .001), TCP443 only. Same configured parameters, separate random loss draws, not claimed identical packets. Formal children UP A delivered372526/drop94045=20.1566%, D281126/71330=20.2380%; DOWN A195783/49663=20.2338%, D133778/33380=19.9691%. Per-link unintended drop zero (parent and child counters not double-counted), global softnet squeeze separate; exact path byte/PPS scope UP pre-netem/DOWN post-netem, same scope A/B, not driver transmit byte estimate. Direct unshaped175/175 P99 12.237→13.850ms; host core peaks A95.15/93.59/94.56/93.59%, D95.02/94.92/94.60/93.65%, each only core0 one >=95 sample. Lifetime loss also ~20%.

| Metric | A → D |
|---|---:|
| TCP window Mbps | 7.339 → 6.094 (−16.96%) |
| Win cores | .81479 → .62946 |
| peer cores | .97644 → .66146 |
| Win actual outer CPU s/GiB | 56.70 → 55.90 (−1.42%) |
| peer actual outer CPU s/GiB | 68.17 → 58.69 (−13.90%) |
| both actual outer CPU s/GiB | 124.87 → 114.58 (−8.2%) |
| both CPU s/1m actual path packets | 87.21 → 86.57 |
| configured generation / first M4 % | 98.553 → 98.878 |
| all configured 4-lane physical % | 98.220 → 98.529 |
| MTU full % | .461 → 2.508 (**low delivered workload; not high-load full criterion**) |
| voice100 P99 ms | 452.474 → 463.030 |
| voice100 additional 50ms misses | 62 → 43 |
| additional 100/150ms misses | 37/30 → 17/1 |
| voice50 P99 ms | 460.453 → 458.333 |
| Gateway Ping successful P99 ms | 457 → 421 (both 29 replies then harness cutoff; actual_sent unknown) |

Voice100 actual accepted3478→3461; all actual source accepted received in both; echo misses28→0. Generator misses22→39; not network loss. Voice50 both1748 accepted/forward all, echo12→0. Small/large UDP 3468/3468→3458/3450 actually accepted, forward missing0. Good weak-network quality despite lower business throughput; P99 voice100 +10.56ms, more generator misses, math remains just below 99, no claim of universal all-metric improvement. Logical planned85841→69599, generated and actual first M4 84599→68818. Each configured physical lane A98.553/98.208/98.045/98.073%, D98.878/98.559/98.338/98.340%; all D lanes ≥98%. Actual formal path537,616,473→423,197,834 bytes,716866→521693 packets. Peer systematic55111→45691/recovered5964→4322, decoder failure15059→11003, reduced traffic as well; independent Middle refusals[238,0,27]→[112,0,11], UDP evictions13→5. Physical M4 is not per-lane peer receipt. First grant D 120100 turns,1921502 seats,924897 MTU,35932 actual generated/46202982bytes, MTU35927/short6, conserved and zero missing scope. No stage pause >5ms (max.7803ms), cohort cumulative reservation42.905s, max103.709ms, unreserved actual2662/1.813s, low throughput naturally leaves many partial groups. No artificially extending group deadline or sacrificing short-group configured repairs to attain 16.

## Decision

H3334 provides actual evidence that source generation (not an after-generation FIFO gate) is the correct local backpressure boundary. Healthy math and physical coverage exceeded99%, voice P99 about13.5ms under maximum offered load, outer CPU efficiency and both-end unit processing improved dramatically, outer true work and business roughly matched. Hard quota case improved all main protection/delay indicators but remains below absolute full-group/physical targets due to real long OS scheduling pauses. GE20 400ms weak-network proof has materially better protection and echo completeness with lower CPU cost, slightly higher voice100 P99 and lower application throughput (allowed secondary metric). This is a valuable candidate and next architecture base, **not fully qualified for selecting all Game modes/platforms**. Keep H3331 selected defaults unchanged for now; no further run in this round. Remaining meaningful validation covers natural full-cohort batching without artificial short-traffic waiting or permanent unused reserved seat, mixed short connection probe, and Game2/4 multiple fixed grades, Linux/Android and WinXDP actual backend-specific M4 adapters, with same configured work tracking and no mechanical per-grade tuning. No inference that cap physical89% meets an absolute 98% requirement; no per-grade default or all-platform rollout on one tested configuration.
