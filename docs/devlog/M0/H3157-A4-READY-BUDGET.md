# H3157 A4 preserve A2 overlap; bound unnecessary ready work
H3156 A3 measured six same-run paired Actions; five candidate legs avoided local admission loss, but x86 repeat2 still had 1591 local UDP refusals/evictions, 1016/1024 peak and 1.216s max sampled ingress dwell. Candidate A3 vs A2 median -3.78% TCP. Do not select A3.

A4 starts from frozen A2 code, retains its original 16-event helper allowance and ordinary low-pressure order. A helper that already generated at least one original carrier-sized batch of output completes required state reconciliation but leaves additional origin readiness to the next service turn, rather than generating another unnecessary batch. On actual existing mailbox backlog, restore inline order earlier and keep it until debt falls to one normal turn; no new queue, timer, admission limit, protocol, authentication, wire, rate or default-mode change. Existing optional mode off. Counters: actual helper outputs/inputs, skipped redundant readiness and pressure turns. Test exact same-run A1 base/A1 A/A2 A/A4 A, original 600/500, three native runners per ISA. Include UDP loss, queue admission, dwell and CPU/GiB; only select if robust against A2 UDP regression while retaining paired throughput benefits.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Retain A3 failed selection evidence and trial A4 optional bounded ready work with existing backlog hysteresis."}
```

## Scoped positive selection

6/6 independent native Actions and 24/24 matched business legs passed. Six ZIP digests/CRC, exact source and per-leg/summary values, raw work admission receipts independently verified. See `docs/evidence/M0/H3157-A4-RESULT.json`. A4 six legs: server TCP and UDP refused=0, UDP evicted=0, peak191–262/1024, max sampled ingress dwell37.701ms. Same-run A2 five pressure legs reached 1016, total local UDP refusals+evictions10229/10910 missing; A4 missing297/281250 (0.1056%). A4 +6.46/+10.64/+10.03% vs base on x86 and +9.58/+19.53/+8.96% ARM; six-pair median +9.80% vs base, +8.13% vs A1, -1.79% vs A2. CPU/GiB -1.44% vs base, +1.38% vs A2. Local admission regression resolved throughout this scoped matrix. Retain optional A4, no default-on or physical claim. Separate one-run anchors on the other three prior scenario families (single GE20 and single/dual GE0, both native ISAs) to check obvious regression without new product source.
