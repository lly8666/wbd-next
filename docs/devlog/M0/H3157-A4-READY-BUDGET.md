# H3157 A4 preserve A2 overlap; bound unnecessary ready work
H3156 A3 measured six same-run paired Actions; five candidate legs avoided local admission loss, but x86 repeat2 still had 1591 local UDP refusals/evictions, 1016/1024 peak and 1.216s max sampled ingress dwell. Candidate A3 vs A2 median -3.78% TCP. Do not select A3.

A4 starts from frozen A2 code, retains its original 16-event helper allowance and ordinary low-pressure order. A helper that already generated at least one original carrier-sized batch of output completes required state reconciliation but leaves additional origin readiness to the next service turn, rather than generating another unnecessary batch. On actual existing mailbox backlog, restore inline order earlier and keep it until debt falls to one normal turn; no new queue, timer, admission limit, protocol, authentication, wire, rate or default-mode change. Existing optional mode off. Counters: actual helper outputs/inputs, skipped redundant readiness and pressure turns. Test exact same-run A1 base/A1 A/A2 A/A4 A, original 600/500, three native runners per ISA. Include UDP loss, queue admission, dwell and CPU/GiB; only select if robust against A2 UDP regression while retaining paired throughput benefits.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Retain A3 failed selection evidence and trial A4 optional bounded ready work with existing backlog hysteresis."}
```
