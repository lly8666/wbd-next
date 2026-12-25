# H3176 isolate work-conserving actual ready predicate

H3174 real two-lane state service achieved steady UDP reduction but no repeatable TCP gain, with severe capped-host regression on a low-capacity runner. Raw H3174 capped root epoll counted ~94–158k ingress wake tokens but only 8.5–14k socket readiness events on three capable runners. The root epoll readiness check cannot distinguish ingress notification from actual root TCP socket/timer work. Under H3174 this sometimes creates unnecessary synchronous helper dispatch and splits original soft budget when only child has work.

Opt-in WBD_H3176_REAL_READY=1 with H3174 shards: collect root's already selected (max16) epoll events once if both descriptors ready, inspect actual existing root flow ID or due deadline. If only ingress Wake/stale entries and no due TCP timer, clear the already observed Wake exactly as existing service and process actual child with original full soft ready/timer budget, no unnecessary helper transfer. Otherwise preserve original H3174 split and execute prefetched root events exactly once. No new queue, no higher event credit or rate limit, no receipt/ACK/FEC/timer semantics change. Root still drains ingress in the existing outer turn. Record actual ready/due/wake, skipped false-ready jobs, CPU/UDP/throughput; independent same build old H3174 combined vs corrected combined, exact A4 third arm. Default unchanged. No performance conclusion before evidence.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Isolate actual root readiness from shared ingress notification to avoid unnecessary synchronous dual lane reservation while keeping original full service budget."}
```
