# H3341 Normal Fixed6 short-group physical parity replication actual ARM GE20

2026-12-30 UTC. Candidate only. User requested existing encoded row repetition: k1→1+5, k2→2+10, k3→3+15, k4→4+20, total repair copy cap20, full 16+20 unchanged.

```feature-impact
{"kind":"none","ids":[],"reason":"Document H3341 experiment, genuine ARM three paired business results and exact candidate source; no selected product runtime/default, wire or driver change."}
```

## Candidate

Candidate `91172c4d84e9c7ef8698d3bc5e081329876931ba` based on central `ab9f5f7c0b31911f2bf986493affa8a6f1b6edd9`. Runtime changes only `v4_fixed_stream.rs` and `v4_embedded_go.rs`, cold explicit Linux Normal Fixed6 P2 experiment `WBD_H3341_SHORT_REPAIR=1`; default off. For k<16 targeted physical repair count max(r,min(5*k,20)), all existing independent coding r=ceil(5*k/4) unchanged, full16+20 unchanged. Reuses encoded plaintext rows evenly and rotates row selection by group ID; no added FEC math rows. Extra tails due +14…32ms after group close, expiry+34ms, queue cap128, distinct optional path after current original repairs and real available M4 slots; no delayed original, no new worker thread. Each repeat stages a fresh authenticated FEC repair record with same legitimate FEC block/row identity and a fresh PN/TCP sequence; not a replay of frozen ciphertext. Tagged local M4 settlement distinguishes logical base vs physical extra; staged admission is not receipt. Stock base plan/generation/M4 counters remain independent. Two new tests verify target shape and byte-identical source row reuse/independent staged settlement; no actual separate full wire capture.

## Actual test

[52676302215](https://github.com/lly8666/wbd-next/actions/runs/52676302215), exact source build and 3/3 independent ARM64 same-runner paired jobs passed (6/6 strict actual). Scratch combined candidate fixture `0869f756f6f4b670c71ea30b72075ab6c5413b8a`. ARM64 production/no-probe exact source build and checksum manifest pass, all45 targeted tests pass incl H3341 2/2. All arms both endpoints true AF_XDP, Normal FEC6 P2, flow-fair, no bandwidth/CPU cap, `--outer-repair off` both ends; strict actual M2 original frozen repeats/repair bytes=0 in all six arms. A explicit candidate off, B explicit on; three independent runners, two A/B and one B/A. Same H3340 workload: one client 128B UDP request every20ms (50pps), immediate server echo, 120s formal/6000 actually accepted each, no formal bulk; 5s pre/post outside formal. All generator missed/blocked/drop=0, endpoint scoped loss free apart from true bidirectional GE20 correlated packet loss with200ms each way. Actual random GE draws differ per arm; no exact per-packet paired loss sequence.

## Actual business, each job same runner

| Job/order | Actual GE UP/DOWN A→B % | Forward missing A→B (6000 each) | Roundtrip missing A→B (6000 each) | Echo late >idle RTT+50ms or missing A→B | OWD P99 A→B ms | RTT P99 A→B ms | RTT max B ms |
|---|---|---:|---:|---:|---:|---:|---:|
| 163021743494 A/B |19.628/17.896→19.893/19.428|531→24|855→49|855→56|213.422→227.376|420.336→436.533|463.533|
| 163021743508 A/B |20.502/20.283→20.014/19.808|555→33|937→60|937→66|213.428→227.375|420.341→436.653|460.629|
| 163021743558 B/A |19.002/20.174→19.288/20.320|493→22|885→45|885→52|213.452→227.342|420.357→436.576|463.615|

Aggregate18,000 A and18,000 B requests:
- Unique forward arrivals16,421→17,921; final one-way loss1,579→79 (8.772%→0.439%, -95.0%).
- Unique echoes15,323→17,846; final roundtrip missing2,677→154 (14.872%→0.856%, -94.25%); per B arm0.817%,1.000%,0.750%.
- Conditional reverse missing1,098/16,421→75/17,921 (6.687%→0.419%).
- Timely echo deadline failure >idle RTT+50ms or missing2,677→174 (14.872%→0.967%); B late successes20, all successful RTT<464ms. Per B arm0.933%,1.100%,0.867%. At +100/+150ms the B failures equal final missing.
- Successful RTT median almost unchanged400.32–400.34ms; B P95 427.38–427.44ms vs A413.58–413.61ms; B P99≈436.6ms vs420.3ms. No >500ms successful reply or H3339 late outer-replay spike. Successful latency conditional on delivery; timely missing is the complete metric.
- Longest missing accepted sequence forward5/5/4→2/2/2, echo7/5/7→2/2/2. True interior forward max receive gap120/133/113→93/93/76ms; echo173/140/173→93/93/87ms. All reconstructed response OWD<250ms.

## True FEC ledger and outer CPU

Whole-session FEC logical base configured/actual generated/M4 A74866/74854/74854→B78055/78031/78031 (99.984%→99.969%). No original M4 gap among generated, missing12/24 expired flight rows. B extra physical planned117,160, cached117,124, true M4 copies117,120=99.966%, expired40, not_sent0, uncertain0, pending0; independent from base. Selected extras groups1=38,981, groups2=31, groups3/4plus=0, showing sparse singleton geometry. A extra ledger all zero. Logical repair count is not a receiver delivered count. No local CPU overload or scoped losses.

| Job | A/B base planned→M4 | B extra planned→M4 | A/B combined CPU seconds (formal sample window) | A/B combined outer TX bytes | A/B CPU seconds per outer TX GiB |
|---|---|---|---|---|---|
| 163021743494 |24948→24944 / 26024→26010|39066→39044|3.29 / 4.69|9405150 / 19352336|375.60 / 260.22|
| 163021743508 |24910→24906 / 26004→25996|39031→39017|3.14 / 4.76|9383199 / 19343492|359.32 / 264.22|
| 163021743558 |25008→25004 / 26027→26025|39063→39059|3.49 / 4.78|9437673 / 19374291|397.06 / 264.91|

Combined native process CPU9.92→14.23s (+43.45%), actual combined outer TX28.226→58.070MB (+105.73%), combined CPU/outer TX GiB377.37→263.12 (-30.27%). Endpoint summed TX+RX byte metric CPU/GiB209.11→146.01 (-30.18%); both denominators explicitly different. Absolute CPU remains tiny: B client0.0202…0.0210 core/server0.0184…0.0198 core; host sampled peak≤10.58%. Actual outer TX average client0.329→0.652 Mbps, echo server0.304→0.650 Mbps (119s formal sampling windows), both directions total0.632→1.301Mbps. Result fits doubling singleton three→six physical rows including original; overhead acceptable for this sparse example, not a universal CPU efficiency proof.

## Model and decision

Under actual GE(p=.0710714,r=.25,bad-drop=.9,good-drop=.001), k1 original+5 repeated repair physical attempts have ~2.794% loss for six consecutive packets, ~0.776% with one other packet between each, ~0.257% with two other packets between. Actual candidate 0.439% is within this range; packet-count interleaving and other traffic matter, not elapsed time alone. Distinct-row rank-state model for balanced repeated existing rows yields k2/3/4 contiguous residual≈.941/.328/.124% and gap2≈.106/.0204/.0052%; illustrative theoretical, not measured other k sizes. No independent rank added by repeating parity, but existing rows more likely to reach decoder.

Strong result for the exact sparse Normal F6 ARM weak-network mode, with outer replay disabled; recommend preserve this candidate as direction. Do not claim all short groups, saturated/mixed traffic, RAW/other architectures, other grades/Auto/Game or combined external replay are validated. Full groups unchanged by target formula. Actual high-load CPU impact of short-group tail and cross-platform behavior not yet verified; optional row cache can avoid cloning non-selected rows before future expansion. No further tests or default change in H3341. Main unchanged, selected H3331 runtime unchanged.

Full raw and compact actual evidence retained alongside this report.

Artifacts: replica1 job163021743508 [18209718168](https://github.com/lly8666/wbd-next/actions/runs/52676302215/artifacts/18209718168); replica2 job163021743558 [18210402796](https://github.com/lly8666/wbd-next/actions/runs/52676302215/artifacts/18210402796); replica3 job163021743494 [18210153858](https://github.com/lly8666/wbd-next/actions/runs/52676302215/artifacts/18210153858); production build [18209313530](https://github.com/lly8666/wbd-next/actions/runs/52676302215/artifacts/18209313530); targeted unit evidence [18209738927](https://github.com/lly8666/wbd-next/actions/runs/52676302215/artifacts/18209738927).
