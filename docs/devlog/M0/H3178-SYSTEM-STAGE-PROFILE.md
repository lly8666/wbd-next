# H3178 exact H3176 system stage profiling

User asks to increase actual overall consumption, not simply widen entry. Start with independent sparse CPU/elapsed profiling on exact latest H3176 data path, no transport algorithm change. Opt-in `WBD_M0_STAGE_PROBE=1` per process. Existing thread CPU/readback boundaries remain. Per-thread stage counters and one rotated sample per32 calls (avoid repeated phase of FEC group); each sample Instant + thread CPU, true calls and sampled input count, aggregate at one second and Stop with actual wall-clock and thread CPU total. No per-packet logging, default off no extra clocks or TLS sampling. Probe calibrate off/on identical binary/workload before trusting CPU differences; output-only scope counts attempted work, not all copied. FEC Source/Due subsets nested within seal inclusive; RxOffer nested inside RxConsume. Service wall includes waits/joins and CPU main thread only (actual helper/thread measured independently). Independent subagent detached source 2beb5d1d reviewed; added actual shard Middle batch, queue prefix, Owner refresh and output staging, live snapshots and rotated sample.

Collect at 8 flows cap160 and unrestricted GE20 Fixed6, exact A4 mode and H3176 shards+budget+real-ready, both probe off/on on each of four native runners. Actual simultaneous per-core/thread/app CPU incl softirq/steal; wall/monotonic business gate and original queue/driver/FEC counters. Distinguish first 3–5s and steady from final aggregate. Preserve original 600/500, cap1024, packet/FEC/authentication/PN/receipt semantics. No claim of benefit from probe itself.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Add opt-in sparse stage CPU and wall diagnostic without changing any transport behavior."}
```
