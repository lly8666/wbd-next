# H3360 — Linux shared server low-work memory return and last-owner lifecycle

Date 2026-12-31. Selected baseline H3359 `253e6d069aa8f692be15dcba8c25cec7891ff581`. Actual original Linux native artifacts are source A `06e93cd48dcad3b988f10cdafeca62bc73331cac` from H3359 build52908123035; intervening package/GUI/Windows changes do not change Linux native inputs. New candidate B `b57a82b6f61390d4b180e128861f1d0d98eb78f0` low-work tier anon128MiB; C `4a8e582660224748e80b38c28a7f321d3327b9c9` calibrated anon96MiB; D `6a3fa3e14d38cbb05d50945b38fb811c812f266b` adds minimal Go stale retired-reference cleanup. Selection conditional on actual test.

## User observation and confirmed root mechanisms

User observed ~455MB RSS when three connections idle after benchmark (available system memory ~10GB); after all clients disconnected for some time, process RSS plateau~184MB; restart returns to tens of MB. Do not equate RSS with actual live-object bytes, or assume OS free RAM directly determines WBD release. Linux GNU malloc can retain freed arena pages independent of system free memory. Go runtime has separate heap/scavenger; Rust FEC live data/fixed arenas and mapped driver memory are separate. Actual user host was not touched.

Existing [H3284](H3284-FINAL-LINUX-WINDOWS-MEMORY-RESULT.md) observed diagnostic glibc free arena116.57MiB and explicit one-shot trim123.66→22.53MiB; selected existing default process-wide strict idle25s, all worker observation1s fresh≤3.5s, 5s maintenance, 32MiB anon floor, later connected low-water delta16MiB. A single client with continuing trivial traffic blocks the global idle criterion; only one attempt per true all-owner idle epoch can miss freed pages when RSS does not grow. User free-RAM value is not consulted by that policy. Historical actual two-owner test while B continuously loaded had zero trim; after B quiet205.91→110.67MiB, final retirement another~45MiB anon return.

Source audit: Normal/Game FEC expiry >150ms already default and current stop logs show final active bytes zero; Rust TCP buffers lazily allocated and finalized/closed flow drops, fixed arena slabs remain while owner lives. Linux XDP shared XSK UMEM256×2048 (512KiB mapping per shared ring), not 100MiB per client; exact last Arc drops/munmaps. No evidence of an unbounded native live object leak from current clean experiments. Go mixed server had four stale pointer tails after in-place retiring slice compaction; `slices.Delete` clears removed slots on Go1.23 and releases ordinary prior Go record references for collection without changing native Stop ordering.

## Real baseline (two strict actual Linux RAW jobs)

[52932258818](https://github.com/lly8666/wbd-next/actions/runs/52932258818) same actual server process, 3 independent clients/leases (2 Normal Fixed6 and Game4 Fixed6), receiver-side real bidirectional TCP 8 streams/client 60s, one client1pps UDP echo for180s while other two stay authenticated, then zero app traffic120s with Health, final post-silent exact echo all three. RSS/Anon/PSS measured from /proc; not cgroup total, no forced trim.

| Phase | x64 RSS/Anon/PSS MiB | ARM64 RSS/Anon/PSS MiB |
|---|---|---|
| no clients | 13.7/2.4/11.5 | 12.4/2.3/10.9 |
| three connected baseline | 63.7/50.0/59.1 | 61.9/50.1/58.5 |
| load peak | 142.7/128.8/138.1 | 118.8/106.9/115.3 |
| load end | 141.2/127.3/136.5 | 115.7/103.8/112.2 |
| 180s sparse end | 138.4/124.5/133.7 | 114.5/102.6/111.0 |
| 120s Health-only end | 118.8/104.9/114.2 | 103.7/91.8/100.2 |
| sampled after client exits | 100.6/86.7/98.3 | 77.8/65.8/76.2 |

Both strict PASS, 180/180 sparse UDP echoes. Actual receiver business x64 A/B/C 1.981/2.160/0.605 GB; ARM64 1.313/1.185/0.495 GB. **No trim in 180s 1pps phase**; after ~31s all silent real anon127472→107448KiB (1542us x64),105056→93912KiB (2299us ARM). Preload small returns separately. Both after sequential client process exits still two Normal server owners alive in final sample; **not proof of true zero-native-owner memory plateau**. Exact FEC remaining0 at Stop (all 3), Game repair stop open/charged/queued/outstanding/final all0. Original peak143/119MiB did not reproduce user absolute455MiB; reproduced blocking mechanism. Raw artifacts x64 18317045578, arm18317136481. 

## Candidate policy

Preserve strict 25s fast idle and last retire logic. Add cold low-work path after all fresh workers report no heavy sample for120s, no current hard queue/debt, anon≥96MiB calibrated from source A post-load idle102–125MiB, at least180s between low-work trim calls. Existing cumulative1s DATA/source work delta≥128 or worker CPU delta≥50ms is heavy, so sparse ping/Health is not heavy. Actual immediate hard debt blocks, long-lived idle TCP pending FIN/RTO applies only strict old eligibility, future lane/FEC deadlines not current hard backlog. Still no thread or per-packet locks/counters or new flow scan; same 5s coordinator. Connected no actual RSS growth may receive this extra low-work opportunity, real any-owner retirement strict absolute-floor opportunity. If actual returned <8MiB, delay doubles up to30min; owner change or anon increase32MiB returns to min180s; not unbounded repeated trimming. Only existing allocator free pages via actual malloc_trim; no live-buffer shrinking, no forced GC, no protocol/transport/FEC scheduling changes. Android allocator default OFF remains, Win unchanged. Go stale pointer slice cleanup only standard slices.Delete after exact retirement.

## Actual final-owner diagnostic and candidate tests

### Original actual true last-retire under high BDP

[52934500675 ARM diagnostic](https://github.com/lly8666/wbd-next/actions/runs/52934500675) strict PASS, original exact A, same real three sessions/Linux RAW. 200ms netem per owned router egress (~400ms RTT intent, no independent no-drop claim), actual 120s bidirectional TCP4 streams each direction. Receiver bytes331/329/288MB. Cold RSS/Anon/PSS12.4/2.3/10.9MiB, connected61.7/49.8/58.2, load peak119.1/107.1/115.6. Actual all client processes stop; server reports exact remaining owner flows2→1→0 (authenticated-rust-normal-health90), true zero native owner sample67.0/55.0/65.4. **Natural original last_retire active_owners=0, anon56320→23504KiB,2.884ms**. Same PID +60s zero-owner RSS/Anon/PSS35.0/23.0/33.4MiB, cold anon2.1 mapped anon→zero54.7→+60 22.7, file RSS10.3→12.2, heap8KiB stable, swap0. Diagnostic GODEBUG=gctrace=1,scavtrace=1 server only; actual GCs~0.546,120.547,240.616s all report live Go heap~1MB; scavenging0–384KiB, no forced GC or trim, all final FEC active bytes0. This reproduces original natural near-cold tens of MiB after real last owner retire, not the user's 184MB. It does not prove no process retention on a different long-running workload/host. Historical H3284 exact artifact17906433689 with RAW RX + AF_XDP/L4 actual TX-only slots256, HWM328820KiB and true native zero+125s RSS33816KiB, anon19968KiB, PSS31419KiB; last L4 STOP published=completed12952390, pending0 and last trim66476→19968KiB. User's different actual machine still needs its existing last_retire/anon logs, exact process metric and lifetime; no unsupported claim of 184MB root cause.

### B128MiB threshold actual not selected as final

[52933396950](https://github.com/lly8666/wbd-next/actions/runs/52933396950) two strict PASS exact B, same phase protocol. x64 load-end140.9/127.0/136.3, after180s sparse139.5/125.6/134.8, after120s Health-only120.3/106.4/115.6MiB. ARM load-end135.8/123.9/132.3, sparse134.7/122.7/131.1, silent119.3/107.3/115.8. Both no low-work trim during sparse because anonymous below128MiB despite actual user-like sparse condition. All180/180 echoes per arch: x64 RTT p99 .900ms/max1.935ms; ARM p99 .532ms/max.664ms. Actual B delivered total x64 4.679GB and arm5.443GB, different runners, no controlled throughput/CPU causality claim. B/C/D all exact 2 architecture native builds PASS; H3284 and H3360 coordinator 4/4 unit tests on each. C floor96 / D final Go reference fix based on actual A/B range; C build-only. No user deploy before final decision.

### D final actual selected

[52934500627](https://github.com/lly8666/wbd-next/actions/runs/52934500627) x64 and ARM64 strict whole-job PASS, exact D native artifact, same three real clients and traffic phases, 180/180 actual sparse echo each arch, all3 actual ordinary echo again after Health-only, same process/generation, all clients Stop, actual server native remaining_flows=0 then same PID +60s. Direct measured low-work return with one sparse busy owner, not fake full idle.

| Metric | x64 original A → D | ARM64 original A → D |
|---|---:|---:|
| after load RSS MiB | 141.2 → 140.9 |115.7 → 118.7|
| sparse 180s end RSS MiB |138.4 →121.2 (-12.4%)|114.5 →106.1 (-7.3%)|
| sparse end anon MiB |124.5 →107.3|102.6 →94.2|
| sparse end PSS MiB |133.7 →116.6|111.0 →102.6|
| low-work actual trim anon before→after KiB |130480→111528|109764→98024|
| low-work trim elapsed |1.329ms|2.001ms|
| low-work trim time |~126s into sparse|~126s into sparse|
| actual UDP sparse echo |180/180 →180/180|180/180 →180/180|
| D sparse RTT p99/max |1.040/3.114ms|0.818/0.840ms|
| D true-zero RSS/Anon/PSS MiB |88.0/74.1/85.7|75.3/63.3/73.7|
| D zero+60s RSS/Anon/PSS MiB |32.2/18.3/29.9|24.2/12.2/22.6|

x64 subsequent eligible low-work trim at +397s gives negligible8KiB in301us and backoff; true last_retire75872→18732KiB,2.1ms. ARM true last_retire64844→12508KiB,4.084ms. D clean actual total receiver bytes x64 4.610GB vs A4.746GB (-2.9%), ARM3.107GB vs A2.992GB (+3.8%); distinct runners no performance causality/gate claim, only same test phase memory and true receipt. Native worker sample test covers heavy sibling and stale/actual debt blocking, no claim new cross-runner CPU or high-rate p99 performance proof. No controlled same-runner direct CPU attribution. RSS difference also includes allocator placement variation; same-process actual trim before/after provides direct return evidence. 

**Selection:** D default on existing experiment (Linux GNU only; Android default OFF, Windows unchanged), no new user-facing setting, no bulk/transport policy changes, no forced Go GC or indiscriminate periodic trim. True original A last-owner +60s35MiB and D clean true-zero24/32MiB; not apples-to-apples improvement claim because RTT/load differ. User's 184MiB stable after actual zero not reproduced; exact server logs/smaps on actual host needed to separate missing last_retire from remaining real/live/fragmented memory. No unproven extra final-retire purge selected. Both D actual original FEC STOP records remaining_active=0/remaining_bytes=0 on all three owners; Game open/charged/queued/outstanding/final all0. Raw D artifacts x64 18318410081, ARM64 18316364308. All baseline, intermediate and final evidence retained.

```feature-impact
{"kind":"updated","ids":["idle-memory-reclaim"],"reason":"Refine Linux GNU process-wide memory return to tolerate actual low-work sparse connections, flat anonymous RSS and real owner retirement; clear retired mixed server Go references. No transport/wire or FEC policy change."}
```
