# H3156 A3 bounded CPU overlap fairness
User requested retaining H3154 A2 throughput while removing its reproducible local admission/UDP regression. H3155 restored A1, 600/500 rates, and confirmed 24 legs without server admission refusal/eviction. Prior A2 four GE20 dual-stream legs reached mailbox 1016/1024, 5801/6106 UDP losses accounted by local admission. 

A3 is an optional variation of A2, not a default-mode change: preserve the existing source service ordering under elastic competition, give the overlap helper the remaining original 32-event ingress allowance rather than half a turn, and stop the speculative output-first overlap during actual backlog of eight original input turns. Use one bounded queued-work snapshot only on optional split mode, original mailbox and local Stop counter; no extra packet queue or wire/protocol/crypto/lease/FEC/rate/driver changes. Unit-test snapshot consistency, paired native GE20 dual TCP download + 2 Mbps UDP. Same-run A1 base/A1 A, frozen A2 A, and candidate A3 A; three runners per ISA. Report throughput and CPU/GiB paired, actual raw admission and Stop counts, UDP loss/p99 and queue dwell. Do not claim performance or promotion before evidence.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Optional A3 CPU overlap candidate restores existing ingress service opportunity and uses actual bounded mailbox backlog protection; default off."}
```

## Completed and not selected

6/6 exact native Actions, 24/24 business legs pass; six ZIP hashes/CRC and raw work-credit counters audited in `docs/evidence/M0/H3156-A3-RESULT.json`. A3 reduces local UDP admission loss from 10145 (A2) to 1591 across the six same-run comparisons, but one x86 leg still hits 1016/1024 with UDP 3.56% and sampled TCP ingress dwell max 1.216s. A3 median TCP +5.38% vs base but -3.78% vs A2, CPU/GiB +2.96% vs A2. ARM A3 pressure_turns=0 on all three yet lower throughput than A2; always-on intervention costs useful work overlap even when not pressure-limited. Do not select A3; next isolated A4 uses A2 original low-pressure behavior, bounds unnecessary generated readiness when output already sufficient, and uses actual earlier backlog hysteresis.
