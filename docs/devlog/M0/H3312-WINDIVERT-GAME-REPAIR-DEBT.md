# H3312 — WinDivert Game repair-debt scheduling and hysteresis

2026-12-28 UTC. Follow-up to [H3311](./H3311-WINDIVERT-GAME-FEC-REPAIR-AUDIT.md). User explicitly closed WinXDP development/audit and requested WinDivert FEC protection be made effective, accepting one small follow-up adjustment rather than broad tuning. Existing product baseline H3310B exact `367c3d2dced685db0ff49c5c634b80ba9884dba0` (native package 52260297225), peer exact `485a7ee3f6d3c3f3b6e5fb13a97a1f7b134f486b`. Main unchanged. WinDivert manual compatibility selection only; preserve original WinXDP/Normal/Off/Android/Linux business behavior, no protocol/TTL/driver change, no owned RX or expired-stage/D candidate. No physical NIC claim.

## Architecture

L3 Game FEC only, use actual closed queued parity jobs + active flights with unfinished generation or real uncredited M4 rows (not open source groups, ring estimates or hypothetical wire congestion). On real repair debt at least two, pause only existing Local→Middle new TCP relay grant, after settling actual previous grant and original feedback sample. Do not fabricate token usage, do not block ACK/retx/UDP/ICMP or stop Wintun. Existing pending Middle data may still send; no new source queue or timer. Old mature Linux bound: total up to four ready repair quanta each turn, up to three before new sources, preserving first original post-source opportunity and Health/control priority; stage only genuinely ready work, each prior actual M4 settles first. Existing five-ms repair deadline and Game4 stagger constraints unchanged. Existing H3303 Game2 C3 behavior outside repair pause; Game4 no adaptive gate (observe-only to collect exact receipts). Explicit other legacy manual gates take precedence over pause. Cold Stop existing owner report only: `r_planned`, finalized `r_sent`, actually offered/copied, pressure_sources/jobs, queued and flight expiry, queue/outstanding before Stop, turns/pauses/pre-staged. No new hot measurement fixture. `r_sent` is real positively copied logical first repair, not physical receipt, equal to `parity_kernel_copied` after finalized stop. Normal peer typed parity exact exists; Game peer unique parity count not available, actual recovered and late-completed repair receipt prove reception, not a precise line-arrival percentage.

Fixed6 nominal full protection equivalent `repair_copied / (1.25 * source_offered)`; exact closed planned/copy separately from unretained pressure singleton sources and final residual. Partial groups round up; Game is not Normal-only dense-full trim. Do not count physical stagger copies as unique parity, queued expirations as row count, or Middle offered/rejected as physical network loss.

## H3312 initial debt threshold >=2, release <2

Exact `c5ddefc0617648b79f1bfa61d1bb9835cee68d88`, native no-probe [52274878902](https://github.com/lly8666/wbd-next/actions/runs/52274878902), two new debt/grant and two ready/M4 native tests, ABI99/99 GUI477/477, artifact18042136612, inner ZIP13,933,286B SHA256 6c0089463116649576ee6e8d9a08d1925040b60133a99f815954bd97de7c0e5d. [52275911981](https://github.com/lly8666/wbd-next/actions/runs/52275911981) Game4 Fixed6 UP both actual 60s exact TCP SHA/EOF/owned Stop, artifact [18040234725](https://github.com/lly8666/wbd-next/actions/runs/52275911981/artifacts/18040234725). Game2 job never entered real business due WSL stage3 import stuck past bounded timeout; cancel requested only after Game4 complete; no duplicate old-H3312 Game2 business. All actual GE outer-only, RTT400ms, original flow-fair, two bulk TCP and independent UDP/voice/direct. Old→H3312 Game4:
- TCP50.99→46.07M (−9.65%), generated Middle retry15.781→2.917%, same-turn actual12.172→3.018%, small/bulk UDP42/64→1/0.
- Win CPU/GiB153.72→185.92 (+20.95%), abs55.83→61.16s, Linux unit231.29→265.65, host ≥95% intervals6→5, direct19.60→15.17ms no loss. Voice100 P50 411→581ms, P99 611→757ms, extra 100ms deadline miss634→3665, echo missing292→130; real latency tradeoff.
- Source396013→315974; offered repair219283→352238, actual logical copied191389→351478 (87.28→99.78% of generated); actual nominal5/4 protection equivalent38.66→88.99%. New exact owner cold Stop r_planned401642, r_sent351478 (=kernel copied), 87.51% of planned; planned-offered49404, offered-copied760, pressure source/job0/0, queued-expired jobs257, flight-expired7966 (old19075), queued/outstanding at Stop0/0. Paused15414/83621 turns18.43%, pause entries/exits6355/6355, maxqueued4 maxbusy2, prequanta52385 (poll attempts not all generated), pre_staged948599. Stagger deadline302350/2461184→18823/2672848. Peer recovered41681→47667, received late repair skips171957→303829; server Middle full40604/363760→8126/293400, UDP refused348→182, RAW and softnet drops0 both, actual GE20 up20.012→20.002%.
This establishes genuine benefit in throughput-quality tradeoff and nearly full nominal repair vs prior Game. Remaining source/repair oscillation and interactive delay are substantial. User approved **one** small hysteresis follow-up: still enter at >=2 but resume new relay only at zero real debt, same idle predicate. Not a new source limiter or a WinXDP experiment.

## H3312B final — one hysteresis change

Exact `296c64753cb0c9b5003ebf2090383a30df0b7cac`, only `v4_windows_game_owner.rs` changed from H3312, prior five product files remain scope-limited; strict debt unit and new no-work equality/manual-exclusion test. Native build [52277130637](https://github.com/lly8666/wbd-next/actions/runs/52277130637). Final two direct baseline same-host Fixed6 UP pairs planned; no further blind trials.

Native build completed with debt/hysteresis, grant ownership/manual exclusion and idle/no-work equality tests plus original ready/M4/quantum tests. ABI99/99; GUI477/477; no runtime fixture in the portable release. [Build artifact 18041363724](https://github.com/lly8666/wbd-next/actions/runs/52277130637/artifacts/18041363724) outer artifact SHA256 `64f57a1091514c3b3861026fca9ffa59f72c808446e49973accfab71188e5fca`; inner release ZIP 13,933,314 bytes, SHA256 `7f4b5c7676332c01e09e31686613e8bd372c3a2741565421836a31e2473f9cf3`. The inner ZIP may be distributed under candidate filename `WBD-Windows-x64-H3312B-WinDivert-candidate.zip` without changing a byte. This is not an upgrade of the default branch package.

[Final actual 52278036851](https://github.com/lly8666/wbd-next/actions/runs/52278036851) **2/2 jobs SUCCESS, four actual business arms passed TCP exact SHA/EOF/native owned Stop**. AB/BA within a host/mode; GE20 outer-only IPv6, RTT400ms, 60-second 2 TCP upload, independent small/bulk UDP and voice/control. Original package 52260297225 exact 367c; candidate 52277130637 exact 296c; identical Linux peer 485a7ee3. Original C3 Game2 normal adaptive=1 quality=0 in both; Game4 observe-only adaptive=0 quality=0 both. No configured bandwidth cap, no H3299 override (Win UP OFF, Linux default ON). Both [Game2 18044115363](https://github.com/lly8666/wbd-next/actions/runs/52278036851/artifacts/18044115363) and [Game4 18043725733](https://github.com/lly8666/wbd-next/actions/runs/52278036851/artifacts/18043725733) retain raw evidence. One pair per mode; different runners across modes/rounds. Not an isolated within-host A→B hysteresis comparison.

| Actual same-runner result | Game2 Fixed6 original → B | Game4 Fixed6 original → B |
|---|---:|---:|
| TCP business Mbps | 61.46 → 47.20 (−23.2%) | 105.02 → 50.20 (−52.2%) |
| Actual positive-copy Middle retransmission % | 2.304 → 0.247 | 44.73 → 4.446 |
| Generated logical Middle retry % | 2.304 → 0.247 | 18.869 → 4.398 |
| Small/bulk UDP loss count | 58/30 → 16/3 | 101/142 → 0/0 |
| Voice100 P50 RTT ms | 437 → 721 | 514 → 424 |
| Voice100 P99 RTT ms | 789 → 780 | 639 → 677 |
| Voice100 additional 100ms deadline misses | 2590 → 5309 | 3885 → 1616 |
| Voice50/100 echo missed | 29/43 → 8/14 | 148/336 → 77/159 |
| Win CPU seconds | 59.58 → 62.27 | 58.55 → 56.36 |
| Win CPU seconds/GiB delivered TCP | 136.56 → 184.90 | 79.06 → 157.55 |
| Linux CPU seconds/GiB delivered TCP | 162.60 → 216.24 | 112.76 → 211.67 |
| Host >=95% sampled intervals | 7 → 3 | 3 → 3 |
| Direct control P99 ms, no loss both | 23.92 → 12.36 | 7.73 → 20.33 |
| softnet drops | 0 → 0 | 0 → 402 |
| RAW lane drops | 0 → 0 | 0 → 0 |
| Actual scoped GE loss % | 19.998 → 19.991 | 19.985 → 20.016 |
| Source offered | 413355 → 313847 | 803334 → 345564 |
| Repair offered | 169456 → 351063 | 226931 → 404726 |
| Repair actual kernel copied | 169456 → 351063 | 66546 → 403825 |
| Copied / offered % | 100 → 100 | 29.32 → 99.777 |
| Nominal Fixed6 parity equivalent % | 32.80 → 89.49 | 6.63 → 93.49 |
| Final B exact planned / actual copied | 398358 / 351063 (88.13%) | 438705 / 403825 (92.05%) |
| B planned but not offered | 47295 | 33979 |
| B offered but not copied | 0 | 901 |
| B pressure singleton source/job | 0/0 | 0/0 |
| B queued expired jobs | 134 | 168 |
| Flight expiry | 21975 → 9160 | 48325 → 5783 |
| B queue / outstanding before Stop | 0/0 | 0/0 |
| B paused turns / turns | 17040/48285 (35.29%) | 19816/110952 (17.86%) |
| B pause entries / exits | 6638/6638 | 4511/4511 |
| B max queued / busy | 3/2 | 4/2 |
| Peer authentically reconstructed candidate | 24086 → 26310 | 81583 → 55569 |
| Peer late-complete repair skip | 134216 → 303283 | 125292 → 348103 |
| Peer Middle full / offered | 5520/388403 → 647/291241 (1.421→0.222%) | 93744/751200 → 13272/323035 (12.48→4.11%) |

Further evidence: Game2 receiver decoder failure 9441→14616, UDP entry refusal0, observed original C3 gate98 →0. Voice50 P50 437→721ms, P99 938→781ms, deadline misses1301→2657. Game4 voice UDP offered counts original6000/6000→5977/5979 (report actual offer denominator), UDP entry refuse326→245; stagger expiry1425764/4121060→36395/3001160 (34.60%→1.21%). Actual Game4 WFP copies2800098→3045265 frames; physical bytes3.890→4.194GB, calls337493→330174; uncertain0, CPU per actual physical copy20.91→18.51us (−11.5%). The latter comparison is not CPU per *business* GiB, which rises when the high-protection parity load is really delivered. Whole host/WSL can affect throughput, but both real source/repair accounting and receiver evidence confirm the old Game4 arm was grossly underprotected.

## Closeout / decision

Keep B as the exact **WinDivert Game FEC candidate**, not a default promotion. The actual repairs are vastly more reliable and both UDP and TCP retry improve; this directly addresses the user's requirement that high FEC must transmit genuine repair rows, not merely offer them. But actual planned repair is still 88–92%, not 100%, and actual physical GE20 inevitably drops packets. The receiver currently has no typed unique Game repair denominator, so we cannot claim an exact peer arrival percentage. Game2 voice median/deadline materially worsens, despite better P99 and loss, and throughput declines23%. Game4's baseline nominal high FEC only actually copied 6.6% of nominal coverage, while B is93.5%, so its speed fell52% with far more real redundancy; P50/deadline and loss improved, slight P99 penalty. These are measured tradeoffs, not a general throughput speedup or all-grade performance claim. All Game FEC grades share the mechanism; measured actual modes only Game2/4 Fixed6 UP; no new Down test. B not merged into the central experiment product to avoid silently imposing Game2 latency/throughput tradeoff; exact candidate portable available separately. H3310B remains central default; WinXDP, Normal/Auto, Game Off, Linux/Android, driver, on-wire protocol and TTL unchanged. User requested stop WinXDP work and no more scope expansion. No further business tests, repeated runs or additional speculative changes. H3311 previous Normal/WinXDP evidence stays in its own report.

```feature-impact
{"kind":"updated","ids":["windows-native-transport"],"reason":"Record completed H3312B WinDivert Game repair-debt candidate and tradeoffs; retain H3310B product defaults, no WinXDP/Normal changes."}
```
