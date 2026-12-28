# H3315 — WinDivert Game4 FEC expiry-aware relay feedback

2026-12-28 UTC. User-approved one focused follow-up to [H3314](./H3314-WINDIVERT-GAME-REPAIR-ROWS.md), whose exact candidate improved Game2 timely planned M4 from88.0% to98.0%, and Game4 saturated same-host59.19% to66.49%, with actual math/offered bottleneck and negligible post-generation loss. Game4 live debt frequently disappeared through expiry, not positive M4, so row-only grant was limited in1165/53943 turns and zero5; dynamic ready service alone insufficient. H3314 remains exact baseline logic for both arms. No unrelated mode/backend change, no Game2 rerun, no TTL/queue/FEC math/physical offset changes.

Only WinDivert Game4 FEC with H3314 row mode1 uses new explicit cold flag `WBD_H3315_DIVERT_GAME_REPAIR_LOSS_FEEDBACK=1`; unset/0 actual H3314. Existing source/repair/control state and physical M4 accounting continue. Each existing monotonic sample window, actual resolved rows = change in cumulative closed r_planned + live_old − live_new (queued + active ungenerated + uncredited first-copy rows, not provisional OPEN rows). Actual good = delta positive timely first-M4 copy. The difference is abandoned/expired or failed admission work, not repayment; no fabricated positive credit. Only sufficiently populated real loss windows can activate feedback. Measured source payload rate × real completion fraction supplies bounded adaptive initial allowance; subsequent significant loss reduces, healthy/sparse demand recovers or releases, no fixed Mbps. Independent actual authorized−remaining relay settlement, min existing row and feedback allowance, no fake token usage; new TCP source grant only, preserve ACK/UDP/ICMP/retransmission/control. No added timer, existing wait path may wake on real available relay grant. Exact source `da2c582f45273a88ea19a417966ac497fb2c2c12`, four product files from H3314. Five targeted tests (expiry-not-completion/invalid exclusion, dynamic rate/recovery, actual capped token settlement and wake, selector default off, zero-copy/sparse recovery). Sample1s; first rate bounded by at least 1/4 observed source and one-group-per-window allowance, bad windows 15% max reduction, healthy +5% search; three healthy or sparse low-demand windows can release, two idle windows release. Cold report cap bytes/sec, no fake success from incomplete samples. Actual evidence below.

Planned actual Game4 Fixed6 UP GE20 RTT400ms, 60s 2 bulk, two same-host AB/BA pairs, same exact Windows package H3314=1, H3315=0/1; peer original exact485a7ee3 from52224407970. Evaluate true repair plan/math/offer/M4, completed/abandoned debt, actual outer byte/PPS CPU, business speed/latency/UDP, runner pressure. Do not claim physical line arrival from source driver positive copy. No other mode experiments.


## Final native package and actual receipts (2026-12-28 UTC)

Exact no-probe native [52308893829](https://github.com/lly8666/wbd-next/actions/runs/52308893829) SUCCESS, all five new strict tests and previous H3314/B contracts passed, ABI99/99 GUI477/477, artifact [18056711528](https://github.com/lly8666/wbd-next/actions/runs/52308893829/artifacts/18056711528) outer ZIP SHA256 d7e4793daf7a0a3dba9feef84b8b00b58d17a2411b3fd9fa3885ce6775f788a5; inner portable ZIP 13,940,612 bytes SHA256 8ee0a4577ae38a87ad9fb194d165dda8acce8b630e44d723fcab6f8dc0dd09c2, source da2c582f45273a88ea19a417966ac497fb2c2c12, runtime experimental flags UNSET. Distribution may rename the exact inner ZIP to `WBD-Windows-x64-H3315-WinDivert-candidate.zip` without modifying contents. No new deployment, package is candidate not default promotion.

[Actual52310185092](https://github.com/lly8666/wbd-next/actions/runs/52310185092) 2/2 jobs SUCCESS, 4 exact TCP SHA/EOF/owned Stop, actual known source and immutable artifact. Game4 Fixed6 UP IPv6 outer-scoped GE20 RTT400ms, 60s 2 bulk TCP with independent voice/UDP/direct; H3314=1 both, H3315=0/1. Peer unchanged 485a7ee3 build52224407970, Win exact same binary. AB same host base→feedback, BA same host feedback→base. Both normalized below 0→1. No Game2 repetition.

| Actual H3314 → H3315 | BA [18056281912](https://github.com/lly8666/wbd-next/actions/runs/52310185092/artifacts/18056281912) | AB [18056931163](https://github.com/lly8666/wbd-next/actions/runs/52310185092/artifacts/18056931163) |
|---|---:|---:|
| TCP business Mbps |38.520→26.430 (−31.39%)|37.151→29.148 (−21.54%)|
| Source offered |266120→197210|257690→214740|
| r_planned |339599→257847|329509→279256|
| actual math generated=offered |280184→252486|282213→273608|
| timely positive M4 copied |280181→252486|282209→273608|
| planned row fulfilment % |82.503→97.921|85.645→97.977|
| math generated→copy % |99.999→100|99.999→100|
| copied/source |1.0528→1.2803|1.0952→1.2741|
| pending expired jobs |237→21|192→20|
| expired active flights |8363→823|6951→813|
| pressure sources/jobs, stop residual |0/0, 0 both|0/0, 0 both|
| actual Middle retry % |1.842→1.130|1.783→1.484|
| generated Middle retry % |1.867→1.121|1.684→1.474|
| UDP small/bulk missing |0/0→0/0|0/0→0/0|
| voice50/100 P50 ms |743/741→407/407|741/741→407/407|
| voice50/100 P99 ms |844/841→466/454|845/846→502/502|
| voice50/100 added100ms deadline misses |2811/5617→27/79|2514/5033→63/139|
| voice50/100 echo missing |32/78→15/58|38/74→33/80|
| Win process CPU seconds |63.47→62.13|61.58→61.69|
| Win CPU s/real L3 RX+TX GiB (approx.) |21.569→25.137 (+16.54%)|21.157→22.857 (+8.03%)|
| Win CPU s/million real RX+TX packets (approx.) |21.321→22.971 (+7.74%)|20.832→21.370 (+2.58%)|
| Win TX packets/bytes |2214753/2992678804→1900003/2477697928|2194459/2958817130→2054237/2716148522|
| Win RX packets/bytes |762116/166952978→804452/175991842|761506/166293626→832451/181716114|
| approx TX/RX PPS |31492/10837→27010/11436|31210/10830→29203/11834|
| Host whole busy>=95% samples |4→4|2→5|
| Direct control RTT P99 ms, zero loss |12.23→13.40|14.86→17.45|
| Actual scoped GE UP % |20.093→19.952|20.123→19.929|
| Linux actual RAW RX packets (drop0) |1770k→1521k|1753118→1645122|
| Linux CPU s/million actual RAW RX |48.65→54.27|46.79→50.29|
| Linux Middle rejected/offered |4380/243543→1836/174645|3821/235117→2743/192173|
| Linux recovery candidates |37509→22907|37402→25236|
| Linux late completed repair skip |242103→229121|244230→247816|
| Linux UDP entry refusal |122→69|113→109|
| Physical Game4 stagger deadline expired/planned |12809/2185216→4313/1798784 (0.586→0.240%)|16095/2159612→3535/1953392 (0.745→0.181%)|

Whole-generation actual Win driver IP bytes/packets paired with ~70s process CPU sample: near but not strict same time boundary. Linux RAW RX only, missing full TX/byte totals explicitly NA. All native RAW and softnet drops0; time_squeeze BA318→343, AB297→305. GE matched within0.2pp, not enough to explain 12–15pp parity fulfilment/voice changes; actual acceptance is not precise unique authenticated peer row denominator. Short groups can round up, so copied/source>1.25 valid; true plan denominator used. Both test hosts exercised actual feedback and improved main metrics independent of AB ordering. Saturated runner still relevant.

Cold feedback explicitly accounts for **abandoned repair work not repaid**. No invalid samples, outstanding-at-Stop0, both flag0 all policy counters0:
- BA feedback windows85, active50,bad3,healthy49,idle4; resolved257847 =252486 actual first positive M4 copied +5361 missing (not considered successful); activates2/reduces1/increases31/releases2, dynamic cap 2,250,648→5,875,965 bytes/sec range, end0; grant1,010,297,959B, actual settled used148,808,984B, accepted source239,619,430B. The grant counter is repeated authorizations, not data or CPU accounting.
- AB feedback windows83, active54,bad3,healthy51,idle5; resolved279256 =273608 actual first positive M4 +5648 missing; activates2/reduces1/increases34/releases2, cap range3,805,339→10,096,681 bytes/sec, end0; grant2,147,461,630B, used200,565,033B, accepted source264,711,480B.
- H3314 continued row policy peaks BA live72→50/queued52→43/active40→40/uncredited8→8/provisional64→55; AB live80→80/queued80→80/active40→40/uncredited8→8/provisional68→68. Positive pre/post service opportunities BA4061/104940→6173/188652, AB4959/127494→5677/189680; real existing due drain opportunities321→7 and335→15. Counts are opportunities, not generated rows. New feedback allows more frequent shorter source turns; total tx turns BA40999→133456 and AB64158→130030, unit outer CPU tradeoff remains measurable.

## Decision / user trial

H3315 exactly addresses observed H3314 expiry mistaken as new admission room: timely plan fulfilment now reproducibly ~98% and actual math/offered/copied match; feedback cold window equations equal actual complete-plan totals in both samples. Still not 100% sender plan, and physical GE20 can lose legitimate copies. Near-base interactive RTT roughly407ms vs old queueing741ms, with materially fewer deadlines, is valuable. However real delivered TCP throughput falls21.5–31.4%, CPU per actual outer byte increases8.0–16.5%, per outer packet2.6–7.7%. Not a throughput win or zero-cost repair. H3314 Game2 actual 98% repair at near-neutral outer CPU, and Game4 same-source row work improvements documented separately. **Keep exact H3315 candidate for user trial; no default promotion without user decision.** Central H3310B runtime unchanged, no code promotion; candidate unset is H3312B logic, selected manual flags are tested new behavior. No further tests.

To try the exact archived portable package on the user's Windows system, close all existing WBD tray/client processes, extract it, use an elevated PowerShell in the extracted directory, set per-process env:
```powershell
$env:WBD_H3314_DIVERT_GAME_REPAIR_ROWS='1'
$env:WBD_H3315_DIVERT_GAME_REPAIR_LOSS_FEEDBACK='1'
Start-Process .\WBD.exe
```
Then choose the existing GUI WinDivert compatibility backend. Game2 Fixed uses H3314 only; Game4 Fixed uses H3314+H3315; Normal and WinXDP path unchanged on this exact candidate. To compare/disable feedback, use H3315=0 (and H3314=1) before launch; to return candidate's own original B behavior, close and launch without either variable. These env variables are scoped to that process tree, not system variables; GUI child ProcessStartInfo inherits this environment (source audit of pinned Portable.cs and H3310 overlay, not a new physical end-user test). Keep prior original H3310B package if user wants central product defaults. No changes to user's actual machine, drivers, or network settings in this archive/delivery step.

```feature-impact
{"kind":"updated","ids":["game-fixed-fec"],"reason":"Archive completed H3315 two exact Game4 feedback pairs and H3314 history; candidate retained for user trial, no central default/product change."}
```
