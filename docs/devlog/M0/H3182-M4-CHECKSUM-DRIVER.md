# H3182 exact outer checksum acceleration and M4 driver decomposition

H3178 stage profile: steady H3176 TX seal inclusive ~33.7% median, M4 driver ~28.3%, settle10.9%; queue+prefix ~1%. The actual driver first validates tuple/route/MTU, builds strict header/checksum over immutable ciphertext, then L4 UMEM copy+descriptor/QoS/publish/kick/CQ completion. It is not all kernel syscall.

Independent opt-in WBD_H3182_CHECKSUM=1 uses exact scalar-compatible unfolded u64 network-word sum via 32-byte loop-unrolled SWAR, no unsafe/approximation/offload assumption and same odd-byte handling. Only Linux len>=64; small header and defaults original. Applies all original checksum validation/builder callers, no weakening. Detached source 7e591f24 reviewed; native release scalar/SWAR dispatch oracle plus exhaustive lengths/misalignment/carry/random and original packet envelope tests; separate ignored release microbenchmark genuine CPU arithmetic, not product throughput.

Separate WBD_H3182_DRIVER_PROFILE=1 sparse rotated 1/32 per-stage main thread CPU/wall, one-second and Stop summaries including actual borrowed route/lock, header checksum, endpoint/ring lock, actual frame length precheck, UMEM copy+descriptor, CQ reap, real NEED_WAKEUP kick syscall, release publication, RAW submission if applicable. Existing CQ/credit paths included in totals, not all within earlier TxDriver timing; count actual accepted/published/kicks and outputs, no per-packet logs. No change to actual M4 serialized ownership, validation before first submission, accepted prefix, generation/Stop, ring capacity or kick semantics. Calibrate independently, then checksum A/B actual cap/unlimited and healthy/weak workload. Default off.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Optimize exact existing checksum arithmetic experimentally and decompose actual M4 driver cost without modifying validation, carrier publication or receipts."}
```
