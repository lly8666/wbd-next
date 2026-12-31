# H3364–H3366: fixed glibc large-allocation threshold and client/server rotation residency

## Root cause and selection

The user supplied ARM64 H3361 `/proc` mappings and exact old-owner cleanup logs. H3363 identified 151.67 MiB of anonymous resident glibc nonmain heap segments (96.47% of anonymous residency). In real independent ARM AF_XDP tests, after 4 pressure/idle cycles, actual native owner zero +120s, rotation arm RSS 189.16 MiB with malloc_info nonfree arena bytes ~1.18 MiB, nonrotation arm RSS 86.20 MiB with ~0.97 MiB nonfree. This establishes released object storage still resident due to the allocator's noncompactable heap layout/high-water retention; the supplied site did not have allocator XML, so its exact nonfree bytes cannot be inferred. No change to TCP/FEC lifetime or protocol is required for this defect.

H3364 tested the exact H3361 binary paired on each ARM runner: three authenticated Normal FEC4/FEC5/FEC4 clients, real 400ms RTT, outer repair enabled, two 35s bidirectional eight-stream cycles with short TCP and UDP, real fast path renewal, connected idle and actual all-owner-zero +120s. Only one server environment setting changed per pair. H3365 repeated the paired experiment on client A only (other clients stock): real health loss forced owner teardown and retained the same native CLI PID in reconnect retry; after a zero-owner 120s observation restoration produced genuine fresh READY and exact echo success. No allocator purge forced by fixture; test-only malloc_info observer emitted independent accounting.

| Side / tested policy | Original RSS MiB | Tuned RSS MiB | Original CPU s/GiB outer | Tuned CPU s/GiB outer | Actual business bytes change |
| --- | ---: | ---: | ---: | ---: | ---: |
| Server fixed 128KiB mmap threshold | 147.27 | 35.08 | 9.099 | 8.899 | +1.89% |
| Server max 4 arenas | 212.60 | 35.80 | 5.358 | 5.448 | −0.87% |
| Client fixed 128KiB mmap threshold | 74.27 | 26.27 | 12.061 | 12.118 | +0.84% |
| Client max 4 arenas | 84.33 | 36.07 | 12.569 | 12.370 | +0.43% |

RSS is `/proc/<pid>/smaps_rollup` at actual zero+120s, not a cgroup shared runner total. CPU normalized by true outer bytes during complete business phase including startup/short/probe/drain; numbers are not a claim of identical peak steady-state performance. Each row is its own matched pair, so do not compare the two baseline runners as if identical hardware. Both policies lowered retained memory, but fixed 128KiB avoids limiting allocator arenas/parallel allocation and performed well on both sides. Select the threshold only; do not combine untested settings, cap arena count, disable glibc reclaim, or introduce hot-path allocations.

Connected idle after the second shorter pressure-cycle pause is distinct from no-owner residency: paired fixed-threshold server 379.11→210.69 MiB, client 195.51→106.31 MiB. The test intentionally rotates every ~20 seconds and this connected pause is under the 120s slow-trim window, so it cannot establish the ultimate several-minute online idle plateau. Importantly, after the shorter sample the fixed-threshold server actually logged connected-idle trim with all three logical owners still active: anonymous resident 199200→29328 KiB (194.53→28.64 MiB); paired baseline connected trim was 375836→186140 KiB (367.03→181.78 MiB). This directly shows recovery while connected, not only after disconnect. The threshold prevents persistent large-free-chunk arena fragmentation; existing idle trim still handles smaller retained arena pages.

H3366 exact product `cd3e2c663459ffb566651e602800066ac9836217`: Linux GNU client and server configure glibc `mallopt(M_MMAP_THRESHOLD, 128*1024)` once during cold process startup before native owner creation. The default is active without user environment variables; explicit `MALLOC_MMAP_THRESHOLD_` or `GLIBC_TUNABLES=glibc.malloc.mmap_threshold=...` and `WBD_LINUX_GLIBC_MMAP_POLICY=0` override it. Actual glibc selection is compile-time, runtime Android excluded; musl no-op. Directly mmap large chunks return on free instead of drifting into dynamically expanded arenas. Existing H3360 idle trim, H3361 RACK/cold reference fixes, controller behavior, FEC, timeouts and Go/Rust memory ownership unchanged. No promise to return to cold process minimum and no hard cap on active in-use BDP memory.

## Original run evidence

- [H3363 actual rotation diagnosis](https://github.com/lly8666/wbd-next/actions/runs/52967314324), [field/local diagnosis](H3363-ARM-ALLOCATOR-ROTATION-DIAGNOSIS.md)
- [H3364 server paired policies](https://github.com/lly8666/wbd-next/actions/runs/52968593218), `docs/evidence/M0/H3364-MMAP-ARENA-SERVER-ACTUAL.json`
- [H3365 client paired policies](https://github.com/lly8666/wbd-next/actions/runs/52969657619), `docs/evidence/M0/H3365-MMAP-ARENA-CLIENT-ACTUAL.json`
- [H3366 exact default-on binary build and actual qualification](https://github.com/lly8666/wbd-next/actions/runs/52971565873)

## Exact default-on qualification and decision

H3366 [52971565873](https://github.com/lly8666/wbd-next/actions/runs/52971565873) all four jobs succeeded, both native exact production architectures and both independent actual AF_XDP business runs. Each original client and server logged `threshold_bytes=131072 applied=1` once with no allocator environment selector; `TestH3366LinuxGlibcMmapPolicySelection` and inherited H3361 targeted lifetime regressions passed both ISAs. Native source `cd3e2c66` verified by manifest/SHA, and production build has no test probe exports.

| ISA | Actual TCP GiB | Short TCP | UDP echoes | Actual Normal stops | All-owner-zero +120s RSS / anon MiB | Before→after real connected trim anon MiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| ARM64 | 4.509 | 600/600 | 18/18 | 34 | 35.55 / 23.46 | 202.39 → 27.50 |
| x64 | 4.205 | 600/600 | 18/18 | 31 | 37.18 / 23.02 | 191.83 → 27.55 |

Both exact native L4 rings completed every published frame, no outstanding (`3665919/3665919`, `3643307/3643307`), 3 logical owners definitively stopped per ISA, FD9/thread13 after zero+120s. Allocator nonfree ~1MiB; no arena concurrency cap. Selected fixed-threshold cold policy on Linux client/server, all modes for the GNU process. Not claimed that a new architecture is faster from these independently hosted exact default tests; the paired H3364/H3365 comparisons are the performance evidence. Raw archive digests, exact policy/trim/Stop receipts in `docs/evidence/M0/H3366-LINUX-DEFAULT-MMAP-ACTUAL.json`.

## Other platform audit

Android API36 x64 AVD, stock H3359 `06e93cd4`, Normal Fixed6 raw client and AF_XDP peer. Same native process completed separate 60s UP/DOWN eight-stream transfer, 120s idle twice and 19 actual candidate promotions. Actual TCP 76.43M UP / 56.90M DOWN, exact byte/hash/EOF; post-cool actual TCP and all four UDP echoes passed; FD and thread count returned to low 19/15 after temporary 25/17 overlap. Native PSS 32.58MiB baseline, peak 89.94, first idle end 59.01, second idle end 45.77. The historical wrapper's strict terminal FEC gate used first match (initial empty retired incarnation pending), not actual subsequent data-bearing settled FEC generations; overall Action is red and must not be called strict PASS. No same-class sustained growth demonstrated. This was root native CLI ordinary Android app traffic, not product Java service or physical ARM device. Android Bionic/Scudo cannot use glibc policy. Existing H3284 purge remains explicit/nondefault, because real paired purge did not materially reduce long idle memory.

Windows x64 H3359 `0760bf35`, both WinXDP and WinDivert Normal Fixed6 real 15 old-generation exact Stops, then owned native Stop. Same process private commit increased from 86.65/48.65 MiB to 397.92/683.96 MiB respectively. Actual business UDP received 24250/24250 and 25050/25050. User probe stops during 120s cooldown but background native TCP and lane rotation continue; do not equate with complete zero business. Go live heap peaks ~3.6MiB and per-generation FEC retirement happens. Handles/threads did not scale with private commitment. Actual wrapper red from historical narrow rotation/MSS/gap gate; actual memory growth is independently valid. This is a separate Windows anomaly, not confirmed to be the same glibc mechanism. H3367 dedicated diagnostic-only exact H3359 Rust allocator/capacity + VirtualQueryEx instrumentation built successfully; its initial business job stopped at a fixture-only workflow-name guard before any native traffic. H3367B reuses the same exact diagnostic DLL and corrected guard, actual attribution underway; no Windows allocator purge or product behavior modification selected on this evidence.

- [Android actual](https://github.com/lly8666/wbd-next/actions/runs/52969957692), `docs/evidence/M0/H3363-ANDROID-ROTATION-MEMORY-OBSERVED.json`
- [Windows actual](https://github.com/lly8666/wbd-next/actions/runs/52970325267), `docs/evidence/M0/H3363-WINDOWS-ROTATION-MEMORY-OBSERVED.json`
- [Windows diagnostic-only build](https://github.com/lly8666/wbd-next/actions/runs/52972984128); [corrected fixture using the exact same diagnostic binary](https://github.com/lly8666/wbd-next/actions/runs/52973726446)

```feature-impact
{"kind":"updated","ids":["idle-memory-reclaim"],"reason":"Select verified Linux GNU client/server cold allocation threshold to mitigate retained free arena fragmentation; no protocol change, new packet work or Android/Windows purge. Record exact native default-on dual-ISA qualification and separate cross-platform limitations."}
```
