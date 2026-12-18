# H3065 single proven head blocking a delivered flight

Observed on released Win W1Q to Linux L4, H3063 AB artifact 17215818523, 400 ms GE20 Fixed6. In one 130,000 B HTTP upload the origin stopped reading application data for 5.312 s while the eventual final read contained 45,906 B. The matching Windows middle sender had no queued fresh data and stayed at 111,442 B outstanding with 110,119 B SACKed and no cumulative ACK advancement. One 1,323 B segment blocked a non-trivial received flight; RTO count rose and backoff stepped from 0 to 2. This is not the prior lonely tail/<=16 MSS hypothesis. Other requests do have shorter tail stalls; a single observed strong case is not an incidence estimate.

Rebase the product experiment on exact released recovery code rather than combine the rejected H3063 timers. Qualify only when the scoreboard's first hole has existing loss/retransmission evidence and all other bytes in a drained flight are positively SACKed; unchanged head only, no neighbouring scan in the first two faster retries. Existing owner admission triggers those timers; no new-data allowance, no speculative retransmission based only on reordering, same retry credit and 10% general budget, unchanged ordinary fallback RTO and bulk logic. No external protocol or carrier changes.

Required first falsifier: deterministic 84-segment flight at 400 ms, a matching gap with ACK progress halted, first recovery attempt not acknowledged. The actual owner should schedule two retries for that head only, retain original RTO and resume prior spacing; reordering without loss and a still-fed sender must not qualify. Then use true same-runner Windows AB/BA and Linux upload/download with exact same frozen release and H3064 resource method. Require repeatable improvement in time and stall tail plus positive real-trigger count, with clean path and downlink controls. No promotion pending.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Compare a drained-flight proven single-head cadence against the released recovery after rejecting the previous short-flight candidate, with original RTO and resource controls."}
```
