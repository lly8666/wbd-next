# H3370/H3371: reclaim exceptional high-water TCP flow tables on actual retirement

H3367B directly observed 40,121 live TCP flows in the abnormal same-host WSL feedback fixture and a native hash table of 57,337 reported slots. Windows isolation in H3369 removed the feedback storm and showed no old lane memory leak. Independently, `ClientOwner`, Linux `Owner` and `WindowsDirectOwner` used inline `HashMap` entries and removed retired objects without shrinking the table. A long-lived authenticated tunnel could therefore keep a former peak table backing allocation even after every individual flow was closed. H3370 confirms actual client value size 6448B; Linux server value size3264B. The Windows same unusually large client table measured by VirtualQueryEx (422,645,760B) matches its 65536-bucket backing at this value size plus control/rounding overhead. The allocator cannot free table capacity still owned by Rust.

## Selected logic

A shared amortized helper is invoked **only when a TCP flow is truly retired and removed**, in the common `ClientOwner` for Linux/Android/Windows tunnel TCP, Linux `Owner` for native server TCP and Windows `DirectOwner` for direct TCP. It does not run when entries are temporarily borrowed/reinserted for parallel ACK/service. For exceptionally large tables, shrink only at capacity≥4096 and live≤capacity/4, keeping a target at least 2×live or 256. H3370 actual map markers showed this first conservative threshold leaves residual 3584 slots after all flows are gone. H3371 adds one nearly-empty tail: at capacity≥1024 and live≤64, reduce to the same normal 256-element target (actual Rust capacity is rounded). Both indexes use independent capacity. No limit on active TCP flows, no idle established connection timeout, no timer/pacer/FEC/crypto/network changes, and no steady per-packet work. Rare actual reduction logs show old/new slots, remaining live and value size; no user address or payload.

## H3370 same-runner real short-connection stress

[H3370 real churn](https://github.com/lly8666/wbd-next/actions/runs/52976878226) passed both original and intermediate candidate actual real x64 AF_XDP Normal Off. Identical H3366 Go executable and no-probe original/candidate native library only. 4608 concurrent actual application TCP connections each completed exact request/response, then both sides actually retired all 4608 (not just app close). Native processes kept authenticated tunnel online for 125s; post-cool actual TCP echo and owned Stop both pass. Real orig sockets server FD4623 peak→15 idle. Paired user-plane opening wall time1.56→1.51s, closing0.66→0.69s; these include fixture sampling and are not a CPU/GiB benchmark.

| Actual RSS MiB | Original client | H3370 client | Original server | H3370 server |
|---|---:|---:|---:|---:|
| Cold connected | 21.52 | 21.47 | 21.28 | 21.62 |
| All 4608 live | 69.95 | 69.88 | 48.98 | 49.60 |
| All flows retired, still connected +125s | 69.98 | 49.26 | 47.29 | 38.25 |

Actual intermediate client table `value_bytes=6448`, `live=1720 capacity_before=6880 capacity_after=3584`; server `value_bytes=3264`, `live=1748 capacity_before=6992 capacity_after=3584`. Original idle trim reclaimed only small allocator pages because the large table was still live capacity. H3370 now returns a substantial fraction, without dropping business. Remaining ~3584 capacity is precisely the reason to add the final low-water tail. Both targeted unit and native no-probe Linux and Windows builds passed; initial Linux build NASM missing from runner was corrected without a product change.

- Intermediate candidate exact Rust source `6eaf9d1c886c734b534bccfd6c562c1119a5ef79`; [Linux build/unit](https://github.com/lly8666/wbd-next/actions/runs/52976826659), [Windows build](https://github.com/lly8666/wbd-next/actions/runs/52976500740).
- `docs/evidence/M0/H3370-TCP-FLOW-CHURN-MEMORY-ACTUAL.json` includes digest and actual receipt fields.
- H3371 exact refined source `fd55949398400cbfc78897b12b891d83e7c2b35d`; [final actual plus native builds](https://github.com/lly8666/wbd-next/actions/runs/52978099765).

## H3371 final exact qualification and selection

[Final H3371 run 52978099765](https://github.com/lly8666/wbd-next/actions/runs/52978099765) both jobs SUCCESS: exact Linux focused unit and no-probe native build + actual candidate churn, exact Windows production-feature native build. The final nearly-empty capacity unit adds retirement down to 42 live entries and asserts actual table capacity<=512 with all remaining entries preserved. Full Linux actual proof retained the same Go executable, same H3366 allocator policy and unchanged transport.

| Actual RSS MiB | H3371 client | H3371 server |
|---|---:|---:|
| Cold connected | 21.44 | 21.16 |
| All 4608 actually live | 69.70 | 49.08 |
| All 4608 native closed, authenticated tunnel online +125s | 35.99 | 29.68 |

The actual native logs confirm large value table shrink at 64 live: client value6448B capacity3558→448; server value3264B capacity3565→448. Key indexes also shrink to448. Both sides actual native Closed 4608/4608 before tunnel Stop, genuine post-cool exact TCP echo, process owned Stop0 and namespace cleanup. Final open/close measured 1.67s/0.68s. These are independent final qualification runner results, not another same-runner direct paired performance comparison; H3370 matched original/candidate table above is the paired evidence. No per-packet work, active connection termination or fixed new limit.

Selected H3371 shared helper on all common TCP-owner paths in the main experiment. Integrated product Rust files exactly match final qualified `fd559493`; Go overlay exactly matches independently qualified H3368 `006c9ec8`. Actual Linux representative and exact native Windows build, shared Android ClientOwner code; no new physical Android actual or complete cross-platform package requested. Source of the already delivered H3366 ARM package remains `cd3e2c66`, and the package therefore predates the H3368 and H3371 follow-up fixes. No claim of decades-long absence of every memory leak; this closes the observed arena and real retired-flow high-water cases.

`docs/evidence/M0/H3371-TCP-FLOW-TAIL-RECLAIM-ACTUAL.json` includes exact artifact digest, release source and measured receipts.

```feature-impact
{"kind":"updated","ids":["idle-memory-reclaim"],"reason":"Return large TCP index backing capacity only on true flow retirement, amortized thresholds and nearly-empty tail; real matched 4608-connection intermediate evidence and final exact actual Linux/native Windows builds. Preserve all active flows and unchanged steady state and allocator policy."}
```
