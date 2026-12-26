# H3286 final hybrid RTO exact-source representative actual qualification

Final candidate `3f55da5a1a6f9b73e65ae6e6cf38f9aefeec72f1`, tree `d186986de1f55719378282a1f5ba1443ba079858`. This supersedes the first candidate's all-fixed ordinary RTO with first ten base intervals, then doubling capped at 120s, ordinary retry limit 15. Relevant unit evidence separately [51956121110](https://github.com/lly8666/wbd-next/actions/runs/51956121110). Game RAW two product blobs identical to prior `9a49e75c`.

Native no-probe Linux x64 and Android x64 build [51956423565](https://github.com/lly8666/wbd-next/actions/runs/51956423565) **2/2 success**. Actual [51957075757](https://github.com/lly8666/wbd-next/actions/runs/51957075757), fixture commit `72dda30bc125241b3147cf2e308848158ea25e41`, **1/2 green, Linux original red retained**. Both immutable artifact ZIP digest + CRC independently verified. No additional retries, no runtime diagnostic probes.

## Android actual 180s Game2 Off uplink: functional PASS; no confirmed recovery opportunity

Real stock API36 x64 ordinary app UID, native Android RAW/L4 Linux peer, both endpoints exact final native source, actual authenticated Game2 lanes1/2; actual role client/server FEC `mode=off profile=0 auth_original_tls=1 original_M4=1`. Default unset, no false Health retirement, actual owned Stop both. 
- TCP 2/2 exact byte/SHA/EOF, formal 147.521 Mbps; receiver **180/180 seconds positive**, max zero0, last20 all positive.
- UDP 8849/9000 echo (50pps 192B), p99 73.872ms, last10 495/500; real gateway ICMP 172/180, p50/p95/p99 10.8/14.6/41.4ms; true 8/8 short 128B req / 4096B response ≤2s. Client/server native sampled CPU 0.826/0.379 cores.
- Actual loaded authenticated Health C→S copied12/received12, S→C copied12/received11. Both Game RAW lane stop attempt0/reopened0; no `H3286_GAME_RAW_STALL_RECOVERY`, no actual fresh socket/recovery copy.
- Independent TX raw socket inode17389 and17367 both reach229376 bytes at14.4s, both230400 at143.4s and148.8s samples; by154.2s return to55296 and46080, by181.1s69120 and29952, same inodes. Separate RX raw socket queues0. **Real business remains positive throughout t140–155s (123.12–159.67Mbps each second)**, including the two equal high-queue snapshots. A pair of sampled equal queue lengths is not kernel no-copy evidence; these healthy high-water periods correctly did not cause a reopen.

Taken with prior exact `9a49` representative actual Game2 Off and Game4 Fixed6 110s functional success, both modes have real sustained app validation and the candidate avoids false-positive recovery during high queue occupancy. However **an actual Game lane automatic replacement under a confirmed sustained RAW stall has not occurred in the three natural runs**. The controlled Game owner unit tests are separate logic evidence; no physical handset or IPv6 RAW end-to-end replacement is claimed. Stop here rather than rerun seeds solely to produce an event.

Artifact **17915852202** `h3286-hybrid-android-game2-off4`, digest `sha256:00e15c329b832e9403f8303d6fd9cecb5fb1ae84e92e9b33c25f83cebbcfea47`.

## Linux x64 actual weak link Normal Off: sustained recovery integrity PASS, one real post-load short timeout, CI FAIL

400ms underlay RTT + GE20, 110s actual 4 UP/4 DOWN TCP, 2Mbps UDP each, fixture-owned reverse outer TCP port443 outage t30.004–32.014s, actual router dropped4069 packets. Both L4, default/no-probe. 
- Long TCP **8/8 exact byte/SHA/EOF**, 6.645Mbps up, 5.871Mbps down, positive receive buckets110/109, max zero0/1, after outage76/76 positive seconds, last20 each20.
- UDP 122694/143220 up (14.33% loss),120468/143220 down (15.89% loss), p99 660.142/656.368ms. Gateway ping168/230, p99 873ms. True loaded short transactions24/24, slowest4.604s; post-load7/8, sole failed client i5 read TimeoutError after11.811s while origin all8/8 exact request and response generated (raw origin hash). Other seven completed ≤2.403s. No app process failure, native Stop0/0, Health actual7/7 each direction, no false retire.
- 113 actual load samples over112s, sampled server/client native CPU0.174/0.186 cores; not CPU-bound. Neither native log contains ordinary RTO or cumulative15 abort events. Outer M2 opportunistic repair `repair_attempt_limit=1` is unrelated. Cannot establish whether the single short failure involved an ordinary retry or a different return-path delay; no exact higher-retry interval or causal throughput comparison follows from packet loss alone.
- Original CI **red exactly because post-load short exact gate7/8**; no test relabeling or repeat. Prior old 9a49 ARM weak one different whole TCP FIN completion failed; this is real difficulty in extreme weak link, not proof of regression on different runners.

Artifact **17916145125** `h3286-hybrid-linux-x64-normal`, digest `sha256:87a00c488114f12cdd9bb38120b2f32268cb8705c933f7aa15651324ef6654d3`.

## Scope
Earlier 9a49 Windows Fixed6/Android Normal Off/Linux ARM & x64 actual evidence documented separately; not a claim that final 3f55 was rebuilt/run on Windows or ARM. User requested final exact 3f55 two representative native builds only. This actual evidence supplements exact common-state-machine unit tests (first ten, 11th backoff, cap120, retry limit15, valid ACK reset). No further actual reruns or package builds were launched.
