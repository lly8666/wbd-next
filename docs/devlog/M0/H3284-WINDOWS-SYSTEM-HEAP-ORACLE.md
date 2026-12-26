# H3284 Windows System allocator: documented LFH optimization oracle

Scope: standalone native Windows process, not WBD tunnel or driver. Exact product compiler pin Rust 1.85.1 x86_64-pc-windows-msvc (commit 4eb161250e340c8f48f66e2b929ef4a5bed7c181), fixture source 9cb64f0bb80a1f3b561bc22f8a06664cd8aaae41, [Action51932561893](https://github.com/lly8666/wbd-next/actions/runs/51932561893) SUCCESS, artifact17905713807. Eight separate executable trials, same runner ABBA for each small/mixed pattern, two cycles per executable. All native ABI, payload and heap validity checks PASS. The oracle confirms a normal Vec pointer is a valid allocation in GetProcessHeap and HeapQueryInformation reports LFH compatibility 2.

Official sources: [Rust 1.85.1 Windows System source](https://github.com/rust-lang/rust/blob/1.85.1/library/std/src/sys/alloc/windows.rs) uses GetProcessHeap, HeapAlloc/HeapReAlloc/HeapFree; [Microsoft HeapOptimizeResources](https://learn.microsoft.com/en-us/windows/win32/api/heapapi/nf-heapapi-heapsetinformation) class 3 accepts a particular heap and may decommit LFH free caches; [8-byte version/flags ABI](https://learn.microsoft.com/en-us/windows/win32/api/winnt/ns-winnt-heap_optimize_resources_information) version 1; [HeapCompact](https://learn.microsoft.com/en-us/windows/win32/api/heapapi/nf-heapapi-heapcompact) normally reports largest free block rather than guaranteeing additional return. We specifically target the default process heap, not NULL/all heaps; avoid global allocator changes or EmptyWorkingSet.

Each cycle allocated 68MiB small or 76MiB mixed test buffers, plus separate live baseline 4MiB. Free 63/64 blocks; preserve sparse legitimate live allocations during 3s idle; then either sham or documented optimization, sample private bytes/working set/process commit, retain live data exactly. Then release remaining ephemeral blocks and re-run next cycle. No driver, Go runtime or actual WBD owner allocations claimed.

| Pattern | Treatment | PrivateUsage before/after (MiB, all four cycles) | Private bytes returned | Working-set decrease | API time |
|---|---|---|---|---|---|
| small | sham | 71.035–71.258 unchanged | 0 | 0 | no API |
| small | optimize | 71.215→69.578;71.121→69.770;71.219→69.582;71.125→69.773 | 1.352–1.637 MiB | 1.277–1.500 MiB | 191–251us |
| mixed | sham | 43.812–44.254 unchanged | 0 | 0 | no API |
| mixed | optimize | 43.824→42.031;43.973→42.273;43.832→42.039;43.922→42.223 | 1.699–1.793 MiB | 1.664–1.758 MiB | 219–253us |

PrivateUsage and process commit moved together; working set was separately read. After all actual ephemeral live allocations released, natural PrivateUsage via ordinary deallocation fell to 5–6MiB in control as well, while 4MiB live baseline retained. There was no claim of removing still-live application buffers. The immediate savings persisted to the measured 3s sample, and payload validation after optimization succeeded. Native real product active throughput/p99/Stop were not tested by this standalone mechanism.

Decision: **do not select heap optimization as a default or add it to H3284 integration.** It is a real documented and working decommit hint, but the observed incremental 1.35–1.79MiB on synthetic 68–76MiB dynamic work is too small to justify process-heap synchronization and uncertain mixed Go/Rust runtime side effects. Correct the concrete owner-level reclaim paths (A1/TCP, A2/FEC) and verify actual clean product behavior rather than forcing Windows global memory purges.
