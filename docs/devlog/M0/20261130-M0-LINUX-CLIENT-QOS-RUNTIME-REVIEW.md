# QoS runtime evidence and same-host scheduling comparison

SOURCE `2680cbc862719b74d4fe2570b567346834443399`: both native builds and governance passed. Eight original continuous TCP+UDP lane cases passed; two-client controlled Normal UDP competition passed in both exchanged-rank arms. Game4 Maximum retained as failed original job: all 360841216 TCP bytes/hash/EOF and 600/600 UDP delivered, but pre-Stop snapshot missed final server promotion. Downloaded artifact 15385833377 contains all eleven server matches, last client 14:07:43, last server 14:07:44. No product lane logic change.

Fix fixture to freeze the client tuple set at application end, wait at most five seconds for every exact server tuple, and retain original assertions. Add same-host ABBA fair/strict/strict/fair comparisons (Normal x86, Game4 Maximum ARM, 500M offered cap, real 60s TCP bytes/hash/EOF, 10ms UDP probe RTT P99/loss, product CPU/GiB). Saturated probe missing is measured, not treated as zero latency or functional success. No hot-path change. Current run still needed; no performance claim.

Evidence: docs/evidence/M0/20261130-LINUX-CLIENT-QOS-RUNTIME-RESULT.json; Actions https://github.com/lly8666/wbd-next/actions/runs/46434414048.

```feature-impact
{"kind":"updated","ids":["linux-client-qos"],"reason":"Record real native QoS evidence, correct observation timing and add same-host scheduling comparison."}
```
