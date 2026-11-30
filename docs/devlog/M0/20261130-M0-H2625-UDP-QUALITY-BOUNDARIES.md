# H2625 — sequence-boundary acceptance and actual local loss

H2624 46368290585 three ZIP SHA256/CRC checked, all five native TUN pcap independently decoded and matched receipt sets; capture kernel drops zero; both TCP flows in all five exact bytes/SHA/EOF, Stop/route cleanup. Adjacent a484b82 vs 38ae992 only six production-line diff. BA Fixed missing A95/B86, Auto A22/B139, all after Linux TUN return. H2623 AB Fixed88/124 Auto53/58 (not adjacent). No stable network-quality benefit for H2622. Do not grant causal PASS or add more schedule tweaks. H2622 stays unqualified.

Game4 20M static 450001 sends → 449838 TUN up → 449430 origin → 449430 TUN down → 449430 Windows; 163 before TUN, 408 after TUN before origin, none down. 19.9747M, first echo RTT p99 19.2064ms (capture diagnostic not perf qualification). Actual server FEC expired257, RAW reject1412/backpressure1097 missed records, no tun_fail/commit_fail. Windows firstsend1012959 x4 matches server authenticated_some1012959 + duplicate_none3038897 =4051836, aggregate not per-PN equality. Cannot claim wire loss or exact origin socket overflow. Evidence docs/evidence/M0/20261130-H2624-UDP-BOUNDARY-RESULT.json.

Next single static case per Fixed/Auto/Game2 Fixed/Game4 Fixed, same exact frozen current Linux/Windows binaries. No duplicate A/B. For Fixed/Auto enable existing WBD_FEC_EGRESS_DIAG (500ms cumulative existing source, M4, parity, host pressure, route refresh counters); for Game4 fixture only, set origin UDP SO_RCVBUF 1MiB request and record real per-socket /proc/net/udp drop count and buffer at shutdown (not product buffer change). Existing TUN sequence capture remains. Game2 Fixed original 125M mixed to locate remaining prior 111 misses. No new product counter/queue/thread/controller; no protocol change. Game4 50M same-environment Linux/Windows TCP comparison still open, after quality localization. Governance H2624 latest evidence schema correction PASS; retain historical failures.

```feature-impact
{"kind":"none","ids":[],"reason":"Retain actual negative and directional evidence; use existing FEC diagnostic and fixture origin socket receipt, no product modifications."}
```
