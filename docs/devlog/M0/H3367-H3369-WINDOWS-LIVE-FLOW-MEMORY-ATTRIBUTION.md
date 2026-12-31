# H3367/H3369: Windows actual memory attribution and isolated origin control

H3363's Windows WSL same-host fixtures showed 86.7→397.9MiB WinXDP and 48.6→684.0MiB WinDivert private commit over 15 exact Normal Fixed6 prior-lane stops, with sparse *fixture* UDP but considerable unintended TCP. The observed plateau was not a Windows Go live heap issue (~3.6MiB Go live peak). It was essential to distinguish native live allocs from allocator retention before trying any process heap purge.

## Actual native allocation attribution

H3367 diagnostic feature `h3367_win_alloc_diag` only, exact H3359 Rust behavior `aabe01aac30e1ebc460825b0b039239e885c3345`; original Go executable `0760bf35`, unchanged peer; compile-only allocator accounting and 5s TCP capacity read, no release package and no default feature. DLL SHA `faaab2bd234cff04c31a6c880cd1522c9ff7c4e0165993974242f3b46e819b5f`. Initial build [52972984128](https://github.com/lly8666/wbd-next/actions/runs/52972984128) successful; native business gate did not run because stale workflow-name guard, corrected exact same DLL reused in [52973726446](https://github.com/lly8666/wbd-next/actions/runs/52973726446).

For actual WinDivert:

- Initial private commit 46.47MiB; last before owned Stop 614.61MiB. Rust actual live requested bytes 6.58MiB initially, last 557.94MiB, peak 718.25MiB. Live is measured requested allocation, not Windows working-set/commit estimate.
- At actual Stop `ClientOwner` held 40,121 live TCP entries, 57,337 reported hash-table flow slots, only 149 deadlines. Largest VirtualQueryEx region 422645760B (~403.07MiB) committed private. Per-leg total send/receive/scoreboard capacity also substantial, but very little actual pending data. Given full native heap and enormous live flow count, the primary memory growth is live TCP state and its flow table, not obsolete generations, FEC or allocator-retained free pages. VQ region attribution matches table size/growth but does not independently identify C++ allocation call site.
- Peer actual TCP terminal Drop totals: 21,406 Established, 18,570 CloseWait, 95 FinWait2, 30 SynReceived and 799 Closed (40,900 total), almost exclusively origin ports 80 and 443 in previous H3363 runs, no meaningful outbound response bytes in most retained TCP. This was not a pure UDP workload.
- 25,104/25,104 actual persistent fixture UDP echoes received. All 16 actually released original native Entry Arc strong refcounts were one at release. After full same-PID logical native Stop and old native owner release, live Rust requested bytes dropped to 132672B (129.56KiB) and registry entries zero. No evidence of old lane live object leak.

## Controlled fixture origin isolation

The WSL service uses the Windows test host as its network gateway while Windows installs a public full-tunnel route. This permits WSL public TCP origins to loop back into the Windows tested tunnel, recursively creating new TCP connections. H3369 compared same diagnostic DLL and stock Go, real Wintun/M4 business, with only an owned WSL fixture OUTPUT filter blocking public TCP origins and allowing exact physical peer, loopback and inner tunnel. It never runs on a production device or alters product code. Initial run [52975660293](https://github.com/lly8666/wbd-next/actions/runs/52975660293) did not run business because nftables required explicit `-p tcp` on the TCP reset reject rule; corrected actual [52976190920](https://github.com/lly8666/wbd-next/actions/runs/52976190920) uses the exact same DLL and true native business. Four planned complete business rotations, additional turns during 120s no-fixture-app cooldown, actual final Stop in both arms.

| Metric | WinXDP isolated | WinDivert isolated |
|---|---:|---:|
| Private commit initial→last MiB | 86.72 → 99.73 | 46.91 → 60.86 |
| Max TCP live flows | 9 | 17 |
| Actual external WSL TCP rejected | 196 | 280 |
| Old lane retirements | 7 | 7 |
| Actual fixture UDP echo | 9066/9066 | 9324/9324 |
| Max successful receive gap | 62ms | 47ms |
| Rust final live after full Stop | 72456B | 71616B |

Both isolated actions retain the old aggregate applied-generation postcheck failure under sparse traffic; actual same process memory, exact all old stops, all native releases, zero lost fixture UDP and full native Stop evidence are independently complete. Exactly zero final registry and all old released Arc refs one. The control eliminates the tens of thousands of unintended TCP objects and the nonlinear private commit growth, strongly attributing the prior extreme memory growth to same-host WSL external origin/Windows full-tunnel feedback, not normal lane replacement. The isolated run is shorter than the contaminated 15-rotation run and not a multi-day physical Windows claim; no Window heap purge selected. `Hidden fixture traffic` was not a product steady-state measurement hook; the public fixture topology unintentionally captured unrelated host/guest TCP.

Independent real lifecycle improvement: the common ClientOwner/LinuxOwner/WindowsDirectOwner flow tables retain their high-water backing capacity after real flow removal; H3370 tests a low-water shrink only on actual retired connections. That does not discard any valid live flows, and H3367's 40k live flows do not themselves establish a need for a hard connection cap or new idle TCP timeout. Candidate H3370 is not yet selected pending paired actual flow churn.

Raw sanitized summaries: `docs/evidence/M0/H3367-WINDOWS-LIVE-FLOW-ALLOCATION-ACTUAL.json` and `docs/evidence/M0/H3369-WINDOWS-ISOLATED-ORIGIN-ACTUAL.json`.

```feature-impact
{"kind":"updated","ids":["idle-memory-reclaim"],"reason":"Record actual Windows attribution to live TCP flow-table growth in a same-host feedback fixture, and controlled egress isolation; no Windows allocator purge or protocol change."}
```
