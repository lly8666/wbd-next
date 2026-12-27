# H3301 — Local ACK and independent client CPU decision

## Decision

Do not enable D in the product. The proposed local cumulative ACK optimization demonstrably reduces actual native TUN ACK writes, but this alone does not fix H3300's one-core post-FEC Middle input refusal. Two physical client cores are a useful capacity configuration for heavily loaded devices; this is not a claim of a new product fix or a controlled unit-CPU improvement. No product source, shipped settings or package changes in the central integration branch. H3271, previous accepted defaults, and H3299 delayed retransmission default OFF are unchanged.

The next architectural experiment worth performing is a Linux client kernel transparent TCP socket leg (keep the Rust Middle BBR/AEAD/FEC and TUN for UDP/ICMP). It is not implemented in H3301. Removing CUBIC math alone is not equivalent to eliminating the Rust Local/TUN data path. H3300's independent core causal observation remains valid; do not mechanically remove the entry protection or re-tune the rejected C-series.

## Product and protocol boundaries

The experiment branch `experiment/m0-h3301-local-ack-core` is at `073657e7b8b8570707a98132d4911c58988f947d`. Exact original source `6f8ce85594d3a2f21722153f7b51f62e95e94ef5`, exact D source `f15db518385d1f20c0b7d8ff2aecf9e10fbea24c`. D is opt-in, Linux Normal native client Local CUBIC only. Explicit `WBD_H3301_LOCAL_ACK=0` observes unchanged behavior, 1 trials the candidate. Both D arms have identical instrumentation. It defers assembly for a healthy, contiguous second full MSS where the window would contract, bounded by the earlier of the original deadline and 1ms; immediate feedback for anomalies, window reopening, third segment, timer, etc. unchanged. It does not suppress completed ACKs after assembly nor change Middle TCP, FEC, wire protocol or security.

D's native TUN witness counts actual per-class write/writev calls and success, separately from logical frame counts, and fractionally samples thread CPU and wall time at the syscall boundary with clock calibration. One sampled CPU estimate is not an exact process-wide ACK CPU attribution.

## Measured D result, Normal Fixed6 GE20/400ms, 120s mixed 2+2, client/server pinned one core

| Metric | x64 OFF→ON | ARM64 OFF→ON |
|---|---:|---:|
| Formal UP Mbps | 130.994→121.973 | 139.365→142.478 |
| Formal DOWN Mbps | 180.172→183.833 | 207.352→214.685 |
| Aggregate throughput | −1.72% | +3.00% |
| Client CPU seconds/GiB | 25.529→25.817 | 22.421→21.893 |
| DOWN logical retransmit % | 4.718→4.309 | 5.243→5.065 |
| Client Middle refused | 111282→101308 | 149717→149962 |
| Actual ACK-only TUN writev | 1133231→994362 | 1220215→1146702 |
| ACK-only writes / received Local DATA | 0.712291→0.666299 | 0.718062→0.661319 |
| Estimated ACK-write thread CPU s | 13.245→12.799 | 12.842→12.173 |
| Owner full CPU s | 76.973→75.821 | 71.404→71.869 |
| Short P99 ms | 876.05→828.56 | 854.94→867.61 |

D really deferred and settled 187222 and 221188 ACK opportunities (none pending); actual write calls match pure ACK generation, all writev succeeded. Calibration-corrected sampled syscall ACK-only cost is ~17–18% of baseline owner thread CPU, but D saves only ~0.45–0.67s/session at that boundary, and is not the entire Local TCP ACK work. Reduction of absolute calls is 12.25% and 6.02%, normalized reduction is 6.46% / 7.90%. The state machine confirms those opportunities were on the app upload-facing Local path, not directly suppressing Linux application's ACKs for downloads. Remaining Middle refusal and high retry demonstrate insufficient effect; directions/platforms have mixed CPU/throughput effects. No short flow slower than two seconds in D; no systematic UDP degradation. One pair per architecture is insufficient to select even a universal moderate throughput gain.

## Physical core comparisons at requested 120/190 and lower 100/160 Mbps

Same exact original product, same native build, same four verified independent physical cores; client masks [0] and [0,2], server [1], application [3], reverse-order pairs. Application offer is actual payload accepted by formal sendall, not a product cap or qdisc shaping.

- 120/190 target, near actual 285–288 Mbps combined delivery. Client Middle refused 12980→0 and 12303→0; Local refused174→0 and73→0; down retries 0.628→0.027% and 0.587→0.027%. Client per-GiB CPU 22.790→20.694 / 23.418→22.595. The single client core averaged 79–80% busy (only 0/2 one-second intervals ≥95%), so short-time service/queue pressure matters even without sustained 100%. In both groups two physical CPU cores eliminate the observed client entry loss. Short P99 roughly stable, one 2.247s short tail in the B two-core leg. FEC source-to-candidate gaps 658–907/~2.45M.
- 100/160 target, actual combined delivery ~239–244 Mbps. A Middle refusal 1810→0, Local33→0, down retry 0.156→0.034%; B baseline already no admission refusal, down retry ~0.046% in either leg. A single client CPU mean63%, B40% (different runner performance); compare only within-pair. Unit CPU in A improved but B client increased, not uniform. All short flows ≤2s, minor UDP differences.
- **Neither target formed a strict same offered load in any pair.** All 32 fixed-flow receipts miss the nominal ±2% requirement and/or steady-rate qualification. At higher target real per-flow maximum sendall wall duration 614–1653ms. At lower target direct attribution: only four of all skipped 4ms scheduled instants were outside the prior sendall interval (one per A two-core flow); sleep overshoot P99 <0.64ms, sendall max 375–1295ms. Application CPU had headroom. A sender-side blocking wall interval can include scheduler descheduling, but this directly rules out mere pacing wake-up jitter as the explanation. Catch-up bursts would not restore a genuinely matched sustained workload. Four paired observations are retained as *diagnostic evidence*, not strict equal-load efficiency proof. Do not repeat target sweeps to obtain favorable numbers.

## Qualification and limitations

- Exact original native ARM build [52079567206](https://github.com/lly8666/wbd-next/actions/runs/52079567206); exact candidate production native x64/ARM64 builds [52080630789](https://github.com/lly8666/wbd-next/actions/runs/52080630789), new 5 core tests plus 1 actual syscall platform unit on each architecture, retained core/mailbox/H3299 regressions and release manifests. The pre-existing black-hole regression has the same preserved failure as the frozen historical baseline; not introduced by D. First D build [52079986313](https://github.com/lly8666/wbd-next/actions/runs/52079986313) had actual 5/5 new core tests PASS on ARM, but interleaved stderr/name-grep caused a workflow receipt failure. Only test output capture was repaired, not the product; no actual business arms discarded.
- [120/190 physical-core business](H3301-ARM-EQUAL-OFFER-RESULT.md), [100/160 physical-core business](H3301-ARM-LOWER-OFFER-RESULT.md), [D actual local ACK business](H3301-LOCAL-ACK-D-RESULT.md).
- Actual runs 52080586442, 52081700316, 52081700378: six business jobs all successful, twelve actual arms, 48/48 bulk TCP hashes/EOF, 96/96 complete short TCP flows, 95/96 within 2s, normal Stop and cleanup. Four fixed-load pairs explicitly failed *offered-rate* qualification despite functional business success; two D pairs qualified. No reruns of actual arms and no hidden exclusions. No Android/Windows/Game qualification is claimed.

## Next step (not yet implemented)

Avoid further ACK ratio experiments without an identified specific safe excess reason. D quantifies the actual syscall contribution and its practical limited benefit. Investigate the independent Linux transparent kernel client's socket-based application leg (historical H2417 server prototype and current native ServerFlow are references). First isolate IPv4 local TCP, preserve authenticated transport and route exclusions, original UDP/ICMP TUN behavior and lifecycle. This can remove per-packet Local TCP encode/TUN read/write/ACK work in userspace while retaining normal kernel TCP behavior and existing authenticated Middle protocol. Measure exact delivery, per-thread CPU and per-GiB, short/UDP quality, and post-FEC candidate admission at 400ms GE20 before any rollout. Do not claim benefit until measured.
