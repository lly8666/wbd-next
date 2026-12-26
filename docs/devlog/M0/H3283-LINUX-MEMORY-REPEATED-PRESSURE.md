# H3283 Linux actual memory pressure / idle / retire (2026-12-26 UTC)

Frozen selected central source `01e342643a977b1f77404994044e3cba8abd5f47`. Proven byte-identical native input scope built as `5715585dd3c9738f6aac12fa77f8e6893c3c3043`, [51924040223](https://github.com/lly8666/wbd-next/actions/runs/51924040223), verified Git product/build trees and immutable artifact checksums in each job. Final [actual run 51928205877](https://github.com/lly8666/wbd-next/actions/runs/51928205877), fixture `143763f2a011ba25d0691da9e479e3437274c92d`. No product source change, no allocator trim, forced GC, GOGC or GOMEMLIMIT change. Standard native process GODEBUG=gctrace=1 only, no expensive per-flow ACK probe. Earlier run 51928001853 never entered business (fixture syntax error; all eight source locks passed), excluded.

## Bottom line
- Real memory retention after load reproduced. Clean Normal x64/ARM connected client RSS ~20–22MiB → peak 61–79MiB → ~55–71MiB after 45s idle; server cold ~12–13MiB, connected ~19–21MiB, peak ~52–64MiB, and **42–47MiB still resident even after genuine remote lease retirement**. Game4 Fixed has higher connected baseline (~44–46MiB RSS) but smaller incremental pressure growth; remote server ~38–39MiB.
- Fixed6 high BDP weak link (400ms RTT, actual GE20 loss) substantially raises private anonymous memory: x64 client peak259.5MiB / idle192.2MiB; server peak200.9MiB / idle175.2MiB / final remote119.7MiB. ARM client peak389.9MiB / idle188.6MiB and server peak326.1MiB / idle194.6MiB / final remote190.0MiB. ARM weak cycle1 four upload TCP socket deadlines expired; not fully qualified throughput or matched comparable load. Retained values and later cycle evidence still real.
- Initial queue/memory capacity and real pending counts do not explain all retained memory: final work-credit pending 0 all 20 roles; 19/20 admitted=served, remaining ARM weak client admitted−served=1 accounted by udp_evicted=1; Normal M1 fixed 2048 slots / 4,390,912 bytes (~4.19MiB), Middle known0, no invariant error. Process RSS/PSS and anonymous/private grow together, fd/socket and thread count plateau, not growing fd count or hundreds of MiB still in flight. Strong evidence of high-water residency and possible native allocation retention; **not proof of an unbounded leak or proof every retained page is logically live**. Repeated clean modes mostly bounded over three observed rounds; weak idle stair-step remains material. Focus on allocator/live-capacity diagnosis, not blind trim or buffer reductions.

## Actual workload and sample qualification
One real ordinary client to separate external routed LAN origin (10.90.0.2, outside authenticated lease subnet; not private-peer bypass), eight independently connected native TCP (4 up + 4 down simultaneously), UDP192B at1302pps each direction, three 30s source windows, 45s idle each (including final client idle), server cold10s, connected baseline20s, final Stop client then same original server PID125s. Source/receiver hash exact/EOF per flow; actual native TCP M4 copied nonzero both roles. Zero-loss or real netem200ms each direction+GE20. All 10 runs captured 3987 one-second samples, zero sampler errors, same PID/starttime, owned routes retired and Stop/cleanup valid. 236/240 TCP exact (ARM weak four initial UP timeouts); 60/60 UDP offer windows qualified, 2,343,600 offered /2,342,997 received. No client connected-idle ≥120s claim: only45s in main matrix, so 60s TIME_WAIT and longer cleanup may remain. Dedicated allocator diagnosis separate.

## Process memory, MiB
Each cell RSS/PSS/Anonymous from `/proc/PID/smaps_rollup`, independent peak maxima during load+drain; baseline and idle are last-five-samples medians, cycles in order. Remote end last-five-samples median after observed actual remote retirement within125s. Full private dirty+clean, maps, stat, fd, thread CPU, netdev, namespace sockstat/packet sockets, cgroup stat, GC logs retained in original artifacts.

| Case | Role | Cold server | Connected baseline | Load peak 1 ; 2 ; 3 | 45s idle end 1 ; 2 ; 3 | Remote end |
|---|---|---|---|---|---|---|
| aarch64-auto-clean | server | 12.0/10.5/2.2 | 19.3/16.5/7.9 | 56.1/53.3/44.6 ; 59.8/57.0/48.3 ; 59.3/56.4/47.7 | 54.7/51.9/43.3 ; 56.6/53.8/45.1 ; 58.0/55.2/46.4 | 45.9/44.3/34.2 |
| aarch64-auto-clean | client | — | 19.9/17.2/8.3 | 63.9/61.0/52.1 ; 70.1/67.3/58.3 ; 72.7/69.8/60.9 | 63.1/60.3/51.4 ; 64.4/61.5/52.6 ; 64.7/61.8/52.9 | — |
| aarch64-fixed-clean | server | 11.9/10.4/2.1 | 19.4/16.6/8.0 | 57.8/55.0/46.4 ; 58.9/56.1/47.5 ; 59.8/57.0/48.4 | 55.0/52.2/43.6 ; 56.8/54.0/45.4 ; 56.2/53.4/44.8 | 44.8/43.2/33.3 |
| aarch64-fixed-clean | client | — | 20.0/17.2/8.4 | 69.5/66.6/57.7 ; 69.6/66.8/57.9 ; 71.4/68.5/59.6 | 62.8/60.0/51.0 ; 62.9/60.0/51.1 ; 62.0/59.1/50.2 | — |
| aarch64-fixed-weak | server | 11.9/10.4/2.1 | 19.5/16.7/8.1 | 228.4/225.6/216.9 ; 326.1/323.3/314.5 ; 316.1/313.3/304.5 | 102.4/99.5/90.8 ; 139.9/137.1/128.3 ; 194.6/191.7/182.9 | 190.0/188.4/178.3 |
| aarch64-fixed-weak | client | — | 20.1/17.4/8.6 | 198.1/195.2/186.3 ; 389.9/387.0/378.1 ; 345.0/342.1/333.2 | 103.0/100.1/91.2 ; 248.0/245.2/236.3 ; 188.6/185.7/176.8 | — |
| aarch64-game4-fec-clean | server | 12.4/10.9/2.5 | 43.7/40.9/32.0 | 49.6/46.8/37.8 ; 50.5/47.7/38.7 ; 50.9/48.1/39.1 | 48.0/45.2/36.2 ; 48.7/46.0/37.0 ; 48.6/45.8/36.8 | 38.3/36.7/26.5 |
| aarch64-game4-fec-clean | client | — | 45.3/42.5/33.7 | 51.6/48.6/39.7 ; 53.2/50.3/41.4 ; 54.8/51.9/43.0 | 51.6/48.6/39.7 ; 53.2/50.3/41.4 ; 52.3/49.3/40.4 | — |
| aarch64-normal-clean | server | 11.8/10.3/2.0 | 19.1/16.3/7.9 | 51.7/48.9/40.3 ; 53.2/50.4/41.8 ; 54.3/51.5/42.9 | 46.7/43.9/35.4 ; 53.2/50.4/41.8 ; 54.3/51.5/42.9 | 42.4/40.8/30.9 |
| aarch64-normal-clean | client | — | 20.2/17.5/8.6 | 61.7/58.9/50.0 ; 63.0/60.2/51.3 ; 61.2/58.4/49.4 | 56.4/53.5/44.6 ; 55.1/52.2/43.3 ; 55.2/52.3/43.4 | — |
| x86_64-auto-clean | server | 13.2/11.1/2.2 | 20.9/17.4/8.1 | 62.8/59.1/49.6 ; 62.8/59.1/49.6 ; 64.4/60.7/51.2 | 58.2/54.5/45.0 ; 58.7/55.0/45.5 ; 61.0/57.4/47.8 | 46.3/44.0/32.9 |
| x86_64-auto-clean | client | — | 21.6/18.1/8.6 | 76.9/73.1/63.4 ; 76.9/73.1/63.3 ; 79.3/75.5/65.7 | 68.6/64.8/55.1 ; 67.5/63.7/54.0 ; 71.2/67.4/57.7 | — |
| x86_64-fixed-clean | server | 13.3/11.1/2.2 | 21.0/17.4/8.1 | 59.1/55.4/45.9 ; 62.9/59.1/49.6 ; 62.1/58.3/48.8 | 56.9/53.1/43.6 ; 57.4/53.6/44.1 ; 58.0/54.3/44.7 | 45.2/42.9/31.8 |
| x86_64-fixed-clean | client | — | 21.5/18.0/8.5 | 73.5/69.8/60.1 ; 76.0/72.2/62.5 ; 77.7/74.0/64.3 | 63.2/59.5/49.7 ; 69.4/65.7/56.0 ; 69.0/65.3/55.6 | — |
| x86_64-fixed-weak | server | 13.0/11.0/2.1 | 20.8/17.4/8.1 | 155.3/151.7/142.1 ; 200.9/197.3/187.7 ; 175.2/171.6/162.1 | 109.1/105.5/95.9 ; 123.1/119.5/110.0 ; 175.2/171.6/162.1 | 119.7/117.5/106.5 |
| x86_64-fixed-weak | client | — | 21.1/17.7/8.2 | 201.0/197.3/187.6 ; 259.5/255.8/246.1 ; 192.2/188.5/178.8 | 162.1/158.4/148.7 ; 161.8/158.1/148.4 ; 192.2/188.5/178.8 | — |
| x86_64-game4-fec-clean | server | 13.1/10.9/2.1 | 44.7/41.1/31.6 | 50.3/46.5/36.8 ; 50.9/47.2/37.5 ; 51.3/47.6/37.8 | 48.7/45.0/35.2 ; 49.8/46.1/36.4 ; 49.2/45.5/35.7 | 39.4/37.1/25.8 |
| x86_64-game4-fec-clean | client | — | 46.3/42.7/33.2 | 51.9/48.0/38.3 ; 52.9/49.1/39.4 ; 53.2/49.3/39.6 | 51.9/48.0/38.3 ; 52.9/49.1/39.4 ; 52.5/48.6/38.9 | — |
| x86_64-normal-clean | server | 13.2/11.0/2.1 | 20.9/17.3/8.1 | 53.3/49.6/40.2 ; 54.3/50.6/41.2 ; 59.4/55.7/46.2 | 49.0/45.3/35.9 ; 51.2/47.5/38.1 ; 51.5/47.9/38.4 | 47.0/44.7/33.7 |
| x86_64-normal-clean | client | — | 21.4/17.9/8.4 | 63.7/59.9/50.3 ; 66.2/62.5/52.8 ; 69.0/65.3/55.6 | 55.3/51.6/41.9 ; 54.5/50.8/41.1 ; 61.4/57.6/48.0 | — |

### Server actual remote retirement (same PID, not fresh process)
| Case | Pre-retire last5s | Post-retire first5s | Remote end last5s | Remote end minus cold | Actual route removal after client Stop s | Before/after samples |
|---|---|---|---|---|---|---|
| aarch64-auto-clean | 58.7/57.1/47.1 | 45.9/44.3/34.2 | 45.9/44.3/34.2 | 33.8/33.8/32.0 | 75.5 | 76/50 |
| aarch64-fixed-clean | 56.2/54.7/44.8 | 44.8/43.2/33.3 | 44.8/43.2/33.3 | 32.9/32.8/31.2 | 81.5 | 82/43 |
| aarch64-fixed-weak | 194.6/193.0/183.0 | 190.0/188.4/178.3 | 190.0/188.4/178.3 | 178.1/178.0/176.2 | 82.9 | 83/42 |
| aarch64-game4-fec-clean | 48.2/46.7/36.4 | 38.3/36.7/26.5 | 38.3/36.7/26.5 | 25.9/25.9/23.9 | 80.5 | 80/45 |
| aarch64-normal-clean | 54.3/52.8/42.9 | 42.4/40.8/30.9 | 42.4/40.8/30.9 | 30.5/30.5/28.9 | 77.5 | 78/47 |
| x86_64-auto-clean | 60.7/58.5/47.5 | 46.3/44.0/32.9 | 46.3/44.0/32.9 | 33.0/32.9/30.7 | 76.4 | 77/48 |
| x86_64-fixed-clean | 58.0/55.8/44.7 | 45.2/42.9/31.8 | 45.2/42.9/31.8 | 31.9/31.8/29.6 | 87.5 | 88/37 |
| x86_64-fixed-weak | 175.2/173.1/162.1 | 119.7/117.5/106.5 | 119.7/117.5/106.5 | 106.7/106.5/104.3 | 85.1 | 86/40 |
| x86_64-game4-fec-clean | 49.1/46.9/35.7 | 39.4/37.1/25.8 | 39.4/37.1/25.8 | 26.4/26.2/23.8 | 83.5 | 84/41 |
| x86_64-normal-clean | 51.5/49.3/38.4 | 47.0/44.7/33.7 | 47.0/44.7/33.7 | 33.8/33.7/31.6 | 79.4 | 80/45 |

RSS/PSS deltas not interchangeable with system free memory. Shared file mappings become less shared when client exits; PSS may shift without additional resident pages. Weak x64 server mappings RSS anonymous7.8→161.8→106.2MiB (connected/45s idle3/remote end), client anon149.7+[heap]28.8MiB at idle3; weak ARM server remote still anon165.5+[heap]12.5MiB. Whole-runner cgroup weak x64 anon99.7→440.1→206.2MiB (cold/idle3/remote), kernel96.3→98.1→96.7MiB, sock reported0; ARM kernel121.0→122.4→121.1MiB. Weak ARM remote TCP mem0, UDP mem256 (Linux pages), x64 remote TCP/UDP mem0, packet sockets shrink 2→1 at retirement. Cgroup includes other runner/helper processes and file cache; not attributed entirely to WBD. Physical NIC driver allocation not tested.

## Actual throughput, CPU and raw artifacts
CPU cores-equivalent computed from Linux USER_HZ100 process ticks over each load interval, server/client; max host single-core busy via /proc/stat (not service-specific). UDP missing up/down; each directional offer39,060 packets. Raw artifacts of actual run51928205877, archive digest and CRC independently verified.

| Case | Artifact ID | Business qualification | Samples/errors | TCP exact cycles | Mbps up/down cycles | CPU core equiv S/C | Max host core busy % each | UDP missing up/down |
|---|---:|---|---|---|---|---|---|---|
| aarch64-auto-clean | 17904876745 | PASS | 397/0 | 8/8, 8/8, 8/8 | 111.8/272.2; 119.4/260.4; 138.6/241.7 | 1.17/1.32; 1.19/1.33; 1.19/1.32 | 100.0/100.0/99.0 | 0/0; 0/0; 0/0 |
| aarch64-fixed-clean | 17904961270 | PASS | 396/0 | 8/8, 8/8, 8/8 | 111.4/279.5; 120.8/261.7; 150.4/245.8 | 1.19/1.34; 1.19/1.34; 1.23/1.35 | 100.0/99.0/100.0 | 0/0; 0/0; 0/0 |
| aarch64-fixed-weak | 17904503568 | INCOMPLETE TCP | 417/0 | 4/8, 8/8, 8/8 | 4.9/328.9; 196.6/161.4; 48.7/305.9 | 1.01/0.90; 1.07/1.18; 1.07/0.99 | 100.0/99.0/100.0 | 113/33; 45/25; 74/22 |
| aarch64-game4-fec-clean | 17904677072 | PASS | 397/0 | 8/8, 8/8, 8/8 | 58.0/55.7; 57.6/52.8; 56.2/54.5 | 1.45/1.56; 1.44/1.55; 1.43/1.55 | 100.0/100.0/100.0 | 0/30; 0/23; 0/6 |
| aarch64-normal-clean | 17905075694 | PASS | 397/0 | 8/8, 8/8, 8/8 | 314.5/383.7; 290.7/367.1; 288.7/372.5 | 1.15/1.33; 1.14/1.32; 1.14/1.32 | 98.0/98.0/98.0 | 0/0; 0/0; 0/0 |
| x86_64-auto-clean | 17904403935 | PASS | 396/0 | 8/8, 8/8, 8/8 | 240.3/402.5; 215.5/417.2; 201.7/450.6 | 1.26/1.41; 1.26/1.41; 1.26/1.42 | 100.0/100.0/99.0 | 0/0; 0/0; 0/0 |
| x86_64-fixed-clean | 17904626518 | PASS | 396/0 | 8/8, 8/8, 8/8 | 170.7/437.6; 165.6/430.0; 165.4/432.2 | 1.27/1.43; 1.27/1.42; 1.27/1.42 | 100.0/100.0/100.0 | 0/0; 0/0; 0/0 |
| x86_64-fixed-weak | 17905010723 | PASS | 398/0 | 8/8, 8/8, 8/8 | 137.6/84.7; 139.4/84.0; 141.3/78.6 | 1.07/1.22; 1.07/1.21; 1.06/1.20 | 98.0/97.0/98.0 | 42/39; 32/77; 11/31 |
| x86_64-game4-fec-clean | 17904506861 | PASS | 397/0 | 8/8, 8/8, 8/8 | 38.5/38.7; 38.5/38.4; 39.4/40.0 | 1.33/1.46; 1.34/1.46; 1.34/1.46 | 100.0/100.0/100.0 | 0/0; 0/0; 0/0 |
| x86_64-normal-clean | 17904571573 | PASS | 396/0 | 8/8, 8/8, 8/8 | 525.7/619.4; 513.9/619.8; 508.5/597.0 | 1.18/1.35; 1.18/1.37; 1.20/1.37 | 100.0/100.0/100.0 | 0/0; 0/0; 0/0 |

Weak real qdisc count: x64 rc0 2,803,887 delivered +703,250 dropped (20.052%), rs0 2,738,219 +684,436 (19.997%); ARM rc0 5,111,200 +1,277,210 (19.993%), rs0 2,983,583 +745,631 (19.994%). Clean not rate/loss shaped. ARM weak first round upload source timed out4/4, down4 exact; cycles2/3 all8 exact, all UDP offer, complete417-sample memory and final remote retirement. Preserve failure, do not fold into 9/10 fully qualified results.

## Native queue and Go memory limits
| Case | Work-credit peak/capacity S/C | Pending S/C at Stop | M1 max loaned/charged bytes S;C | Native TCP M4 copied/nonproof S;C |
|---|---|---|---|---|
| aarch64-auto-clean | 436/1056 / 1026/1056 | 0 / 0 | 166/4390912 ; 167/4390912 | 2206243/0 ; 1064645/0 |
| aarch64-fixed-clean | 406/1056 / 1026/1056 | 0 / 0 | 200/4390912 ; 190/4390912 | 2242139/0 ; 1098087/0 |
| aarch64-fixed-weak | 1014/1056 / 1056/1056 | 0 / 0 | 205/4390912 ; 197/4390912 | 2472242/0 ; 906620/0 |
| aarch64-game4-fec-clean | 120/128 / 141/160 | 0 / 0 | — ; — | 560013/0 ; 495777/0 |
| aarch64-normal-clean | 475/1056 / 1026/1056 | 0 / 0 | 35/4390912 ; 34/4390912 | 3192701/0 ; 2513133/0 |
| x86_64-auto-clean | 329/1056 / 1025/1056 | 0 / 0 | 167/4390912 ; 167/4390912 | 3618959/0 ; 1877433/0 |
| x86_64-fixed-clean | 471/1056 / 1026/1056 | 0 / 0 | 201/4390912 ; 192/4390912 | 3696206/0 ; 1437149/0 |
| x86_64-fixed-weak | 1007/1056 / 1043/1056 | 0 / 0 | 194/4390912 ; 199/4390912 | 899646/0 ; 1218000/0 |
| x86_64-game4-fec-clean | 114/128 / 143/160 | 0 / 0 | — ; — | 407320/0 ; 335132/0 |
| x86_64-normal-clean | 511/1056 / 1027/1056 | 0 / 0 | 35/4390912 ; 33/4390912 | 5283788/0 ; 4350158/0 |

Go actual GC traces only (no forced collection, no continually exported heap gauge; absence is not zero heap).
| Case | Server observed GC | Client observed GC |
|---|---|---|
| aarch64-auto-clean | 1 events, max 1 MiB live, last 1 MiB | no actual GC trace observed |
| aarch64-fixed-clean | no actual GC trace observed | no actual GC trace observed |
| aarch64-fixed-weak | no actual GC trace observed | no actual GC trace observed |
| aarch64-game4-fec-clean | 3 events, max 1 MiB live, last 1 MiB | 4 events, max 4 MiB live, last 4 MiB |
| aarch64-normal-clean | no actual GC trace observed | no actual GC trace observed |
| x86_64-auto-clean | 2 events, max 1 MiB live, last 1 MiB | no actual GC trace observed |
| x86_64-fixed-clean | no actual GC trace observed | no actual GC trace observed |
| x86_64-fixed-weak | 1 events, max 1 MiB live, last 1 MiB | no actual GC trace observed |
| x86_64-game4-fec-clean | 3 events, max 1 MiB live, last 1 MiB | 4 events, max 4 MiB live, last 4 MiB |
| x86_64-normal-clean | no actual GC trace observed | no actual GC trace observed |

Native WBD_M0_TCP_INFO per-flow buffers not enabled in main baseline: requires costly WBD_M0_ACK_PROBE observer, previously perturbed mixed traffic. Memory retention measured directly by endpoint RSS/PSS plus actual native Stop drain, mapped allocation classes, Go natural GC events, socket/kernel state; not extrapolated from unobserved live-capacity counters. Focused independent allocator diagnosis needed for distinction between live allocations and glibc arena retention, not part of main matrix.
