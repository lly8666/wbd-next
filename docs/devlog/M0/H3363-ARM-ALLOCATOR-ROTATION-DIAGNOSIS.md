# H3363 — Field ARM Linux RSS source and actual allocator accounting

2026-12-31. User provided live field measurements from the exact released H3361 ARM64 server `f2ef44f7d739c9b2e7e171837278f263024ab4bb`. No field host manipulation, restart or raw process memory read was performed. Only aggregate sanitized evidence is stored.

## Actual field site

- True process `smaps_rollup` RSS 173248KiB, anonymous/private dirty 160992KiB, PSS 171755KiB, zero swap. All native owners zero, last observed `malloc_trim` reduced anonymous RSS 175296→163616KiB, 18 minutes later 160992KiB. This is not merely cgroup/kernel cache or missing idle trigger.
- 15 anonymous high-address read/write mappings each paired with adjacent PROT_NONE tail and individually exactly 64MiB aligned and reserved, characteristic glibc non-main heap mappings ([glibc arena source](https://github.com/bminor/glibc/blob/release/2.39/master/malloc/arena.c)). Together actual resident 155312KiB =151.67MiB, 96.47% of all anonymous RSS. These are heap regions, not proof of exactly 15 distinct arenas. Typical Go low-address heap mapping 2828KiB, other anonymous mappings combined2852KiB. No raw addresses/identities stored.
- Ten Normal Fixed FEC4/5 generations, all ten FEC idle Stop reports remaining active/bytes=0, all actual work-credit and delayed retransmit Stop pending=0. Final three logical owners dropped all flows/sockets, actual XDP published=completed40265218 pending0, mixed Normal Stop remaining_flows=0. 14 file descriptors, no extra active interface/lease evidence, no OOM. This proves the ordinary native ownership and queues drained, not all arbitrary malloc allocations freed.

## Actual ARM AF_XDP diagnostic

[Action 52967314324](https://github.com/lly8666/wbd-next/actions/runs/52967314324), exact source manifest and independently downloaded artifact digest/CRC verified, two separate ARM64 runners. Test-only malloc_info observer (one idle pthread, no allocation interception; no product rebuild or policy change). Three sustained sessions Normal FEC6, Normal Off and Game4 FEC6, 400ms RTT clean, outer retrans OFF, four rounds of 35s bidirectional four-stream/side/client plus short TCP and actual UDP. With rotation 36 actual Normal Stop receipts incl final, 14 real Game lane replacements; without rotation two Normal final Stop receipts, no Game replacements. Each arm ends with three actual logical owner Stop, actual final XDP pending0, and exact zero attached flows.

| metric after true zero +120s | rotation | no rotation |
|---|---:|---:|
| Actual delivered TCP GiB | 9.693 | 9.937 |
| short TCP successes /1200 | 1197 | 1200 |
| RSS MiB | 189.16 | 86.20 |
| Anonymous RSS MiB | 177.07 | 74.11 |
| glibc arena virtual system current MiB | 501.16 | 200.40 |
| glibc arena estimated nonfree MiB | 1.175 | 0.972 |
| glibc direct mmap allocation bytes | 0 | 0 |

The glibc nonfree estimate is allocator system-current minus reported free fast+rest, includes allocator overhead/tcache; not a standalone exact live-object meter. Go natural GC live heap about1MiB both. RSS stayed far higher than all live allocations — strong actual evidence of retained resident heap pages/fragmentation after ordinary owner retirement, accelerated in the rotation arm. Inter-runner variation means not a precise causal treatment-effect percentage; virtually equal delivered volume and real rotation witnesses support the direction. The user field had no direct allocator XML, so infer the same mechanism from matching mappings/lifecycle, do not assert exact free/live split in that field process.

An independent audit identified a **separate** Game hot-replacement failure-only old bridge/epoch cleanup reference issue, not demonstrated in this all-Normal field case and not changed here. A candidate exists but not packaged or enabled. 

H3364 same-runner ARM AF_XDP exact Normal Fixed4/5/4, both outer replay ON, current release binary, paired baseline vs `MALLOC_MMAP_THRESHOLD_=131072` and `MALLOC_ARENA_MAX=4`, real memory and CPU/outer-byte diagnostics, is in progress [52968593218](https://github.com/lly8666/wbd-next/actions/runs/52968593218). No selected default or claimed performance benefit pending actual results.

```feature-impact
{"kind":"updated","ids":["idle-memory-reclaim"],"reason":"Archive actual field mapping identification and reproduced allocator retained-free pages with and without rotation; release bytes unchanged."}
```

