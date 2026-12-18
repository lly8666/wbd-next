# H3064 browser recovery resource accounting

- Same experimental branch and H3063 candidate code; no further changes to the recovery algorithm, carrier or protocol. The exact executable comparison remains installed source 0553189ddd90cdbaa3247df671a9f75bf8879e06 vs the H3063 head-only/terminal-tail recovery candidate compiled from this checkout.
- Real Windows Edge W1Q and Linux Chromium L4, same runner for each A/B pair, bidirectional identical business shape and automated Stop as in H3063.
- Snapshot only at each direction/impairment arm boundary, never per packet. Windows client PID uses process kernel+user CPU, Linux guest server uses its actual exec PID, Linux standalone measures both actual product PIDs. Report CPU seconds and normalized seconds per GiB of hash-verified application bytes (all work in that arm, browser and Python control). Windows host busy CPU includes WSL, so Windows host and Linux guest percentages/seconds must not be added. Peak working set/VmHWM are process-lifetime high-water marks, not isolated per-arm memory. Probe instrumentation stays explicit.
- Peak memory is for product processes, not browser; host busy includes browser, runner tooling and virtualization. Very short arms are susceptible to startup/snapshot overhead; focus on paired weak sustained arms and report unequal delivered rates.
- H2925/H2927 had already reproduced and improved long stalls in both directions; historical Windows uplink Fixed6 400ms GE20 221.336 -> 257.311 Mbit/s with CPU 67.356 -> 64.846 s/GiB. That workload is not the present browser experiment.
- Qualification pending until both actual resource and business receipts complete.
 
The H3063 follow-up commit 88ca779d1 added only gating for owned diagnostics; its separate feature-catalog workflow flagged that the follow-up diff did not include a changed devlog. The H3063 product qualification run is not governance or a release decision. H3064 changes fixture accounting only and keeps its record here.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Record follow-up diagnostics gating and add same-runner resource accounting to the real browser recovery candidate qualification; no promotion."}
```
