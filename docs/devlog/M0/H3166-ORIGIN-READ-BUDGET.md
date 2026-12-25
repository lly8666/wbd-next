# H3166 owner trial correction and read-budget contrast
 
H3165 built both native architectures; independent source review found a failure suffix issue and an overly broad timer-limit change. Keep failed/unattempted dirty IDs when reconciliation returns an error, and preserve the original due-timer 64 gather threshold. Limit only existing socket-ready output aggregation under actual shared debt (multi-flow and existing 128/32 hysteresis). Third independent option READGATE: only when real shared debt, >1 active flow and already-generated tcp_out includes at least one 32-record carrier batch at the actual service boundary, reduce new bytes read per **ordinary established** origin readiness from 64KiB to 16KiB. Never zero; do not limit origin write, connect, error, HUP/RDHUP, existing ACK, timers, generated output, receipt, Stop or per-flow protocol/pacing. No new queue or artificial total rate; kernel socket retains unread data. All owner modes opt-in and default off. H3164 documented independent source write-shape negative result.
 
Unit tests: dirty reconciliation failure retains suffix; existing two-flow refresh and actual origin read bound/real half-close. Performance each mode independent with exact A4, new source off, and actual activation; test diagnostics separate from uninstrumented comparisons. Selection requires no lower actual offered/received throughput from time masking, no UDP loss tradeoff, and no single-flow regression.
 
```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Keep original due timers, retain dirty failure suffix, and isolate nonzero ordinary origin read budget under demonstrated multi-flow output and ingress debt."}
```
