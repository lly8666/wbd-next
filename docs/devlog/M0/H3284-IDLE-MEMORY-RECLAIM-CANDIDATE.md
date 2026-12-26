# H3284 — candidate: return idle allocator pages after process-wide quiet, release aged FEC blocks

Baseline central H3282 source 01e342643a977b1f77404994044e3cba8abd5f47. H3283 actual investigation confirmed x64 weak Fixed6 third live idle RSS 189/170MiB server/client; server real retire RSS123.66MiB, diagnostic-only one `malloc_trim(0)` returned101.13MiB to OS in8.227ms. Complete evidence: [H3283 cross-platform](https://github.com/lly8666/wbd-next/blob/f1d49cdec5fce3243f16763a5c7121246902b418/docs/devlog/M0/H3283-CROSS-PLATFORM-MEMORY-INVESTIGATION.md), [causal weak-link census](https://github.com/lly8666/wbd-next/blob/7679eb0cc767b07149663ba968fdb07022b4b8db/docs/devlog/M0/H3283-A5-GLIBC-MEMORY-ATTRIBUTION.md). Do not label all RSS as leaks; active TCP memory/high-BDP peak and post-drain allocator high-water are separate problems.

Candidate scope:

- Bounded, process-wide quiet/high-water maintenance on Linux GNU and Android native; not per flow or per lane. Actual owner observations, no per-packet global coordination or forced Go GC. Keep all active siblings busy-gated, one decision per activity epoch, and release only allocator-owned free storage. Linux glibc `malloc_trim(0)`; Android Bionic API28+ `mallopt(M_PURGE,0)`; older unsupported version no-op. No new TCP window/pacing/queue/FEC rate changes. Rollback selector `WBD_H3284_MEMORY_RECLAIM=0`.
- FEC RX aged-cache maintenance across current Linux/Android Normal/Auto/Fixed, Game2/4 Fixed and Windows native Normal/Game. Reuse original receiver timer/serialized owner, strict elapsed >150ms, retain existing retired identities, actual_k and first-arrival contract. No shortened repair or changed selection. Empty receiver does not cause extra periodic Windows polling. Unit source c347755aa01335fc6ffffd6882865b683121d204 [51932521969](https://github.com/lly8666/wbd-next/actions/runs/51932521969), Linux FEC 14/14 and WinXDP native compile/new tests 2/2.
- No Windows process heap/working set purge. Actual native MSVC 1.85.1 LFH ABBA standalone [51932561893](https://github.com/lly8666/wbd-next/actions/runs/51932561893) showed HeapOptimizeResources returned only ~1.35–1.79MiB private commit under 68–76MiB allocation pressure; far less than user-observed scale. Do not add that complexity or substitute working-set eviction. Native Win FEC idle is still applied; true product validation explicitly removes old all-flow ACK probe inherited by H3283.
- Full native platform builds and actual candidate/baseline same-host memory/throughput/latency/UDP/EOF/Stop, multiple active leases, idle and rewarming are NOT_RUN until corresponding frozen build qualification. No central selection or packaged delivery until evidence.

```feature-impact
{"kind":"updated","ids":["idle-memory-reclaim"],"reason":"Candidate adds a low-frequency process-wide allocator return-to-OS policy and explicit rollback switch on glibc/Android, with real cross-platform scope and evidence tracked."}
```
```feature-impact
{"kind":"updated","ids":["fec-fixed","fec-auto","game-fixed-fec"],"reason":"Reuse existing authenticated receive owner to expire only already-aged FEC live payload while no new symbols arrive, preserving existing TTL and delivery identity."}
```
