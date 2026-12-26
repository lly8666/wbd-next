# H3243 combined unrestricted Linux client source-path result

UTC 2026-12-26. Exact product source `1769f1f27cd1254264ccee7cb06d5440a265211b`, based on qualified H3232 product. Independent H3239 `c67b09e9993d234b2b5b200c7707b02f5a61028f` Local natural ready relay prefix; hardened H3240 `83a0db9fc51c54f58bce7f101a04c1f44c0f946b` Linux owned-client Normal VNET input. Product changes merged in the one frozen source; no main, release or deployment.

* H3239 receives every original packet through existing TCP state, with genuine advertised receive/window/sequence and Middle-room predicates, eligible natural prefix max4, performs payload relay drive once. Original Control/FIN/OOO fallback, ingress credit, actual M4 receipt, FEC and ordering preserved. Incompatible with manual gate, split/client A4 and H3218 priority trial.
* H3240 only explicitly selected Linux owned-client Normal autoIPv4 VNET source uses CSUM|TSO4, verifies new TUN exclusive ownership, FD/ABI, binding role, complete strict IPv4/TCP/non-GSO TCP/UDP partial checksum normalization and one bounded raw carry, original logical packet/slot accounting and generation/Stop ownership. Unknown unsupported offload metadata immediately produces bounded classified diagnosis and closes logical use rather than silently dropping whole superpackets; caller can cold restart with flag disabled. Existing standard input path untouched. No claims for Android VPN/root hardware, Windows, server or Game.
* Both flags remain **OFF by default** (`WBD_H3240_TUN_RX_GSO=1` and `WBD_H3239_LOCAL_RELAY_READY=1` for explicit Linux Normal experiments). Existing H3226 Linux/Android Normal shared-TUN sparse UDP default and H3232 manual gates still unchanged. No static cap, authentication/FEC downgrade or new permanent ingress capacity.

## Qualification

[Actions 51883279232](https://github.com/lly8666/wbd-next/actions/runs/51883279232) **8/8 jobs PASS**: exact x64 + ARM64 native builds with relevant unit/admission/relay/normalization tests; six crossed same-host independent two-arm jobs, twelve actual Off/Fixed6 business legs. Both candidate flags explicit 0 vs 1, original H3226 unset behavior, no manual rate gates or app caps, no TBF/HTB/CAKE or netem rate; symmetric netem50ms delay each direction, GE0 or injected GE20, same CPU group within row. Real 40s receiver delivery (not app accepted or post-window tail), all per-flow exact bytes/SHA/EOF, qualified UDP offers/socket0, both owned Stop. Actual GSO offload negotiation, logical records=reads−GSO reads+segments, genuine GSO/partial UDP, same-flow relay real witness; no rejected/retired/estimated rejected or fatal metadata across six ON arms. No hidden queue capacity. See raw artifact ZIPs.

| actual same-host workload | combined OFF→ON TCP Mbps | Δ | CPU/GiB Δ | UDP loss OFF→ON | gateway ping successes OFF→ON; P50/P99 ms | successful kernel records OFF→ON |
|---|---:|---:|---:|---:|---|---:|
| x64 Off8 GE0 |716.326→756.152|+5.56%|−4.87%|0→0%|40→40,114/116→113/119|2,770,300→262,316|
| ARM Off8 GE0 |676.326→713.756|+5.53%|−4.81%|0→0.0768%|40→40,114/124→114/123|2,619,816→261,913|
| x64 Fixed6 8 GE20 |286.096→290.891|+1.68%|−2.52%|0.1229→0.1459%|39→40,133/145→134/152|1,170,522→233,998|
| ARM Fixed6 8 GE20 |338.025→344.315|+1.86%|−1.94%|0.2112→0.0269%|40→37,130/151→130/150|1,367,672→230,010|
| x64 Off1 GE0 |484.422→480.395|−0.83%|−3.65%|0→0%|40→40,100/101→100/102|1,927,422→220,640|
| ARM Off1 GE0 |481.168→481.207|+0.01%|−2.51%|0→0%|40→40,101/101→100/101|1,898,462→174,070|

Rows are matched, not valid cross-runner CPU or absolute Mbps comparisons. Successful kernel records exclude failed read attempts, not exact all syscall counts. GSO logical records all same credit accounting and no observed reject/fatal/retired; max actual GSO group 48–49 segments across rows (greater than original8 reader and32 owner turn; bounded one carry necessary). Off8 H3239 actual groups x64 254,565 /955,982 packets, ARM224,901 /840,333 packets; Fixed6 8 only225/265 groups (strict window/credit qualifies far less), Off1 only11/21 groups; do not add the separate candidate speedups or claim every mode has high relay opportunity. CPU/GiB decreases in every row, main TX still pressure-limited under 8 flows. GE0 actual outer qdisc loss0; GE20 only ~20% imposed loss, actual qdisc does not enforce rate. Very small GE20 mixture differences include ARM Fixed8 3 fewer ping replies, x64 tail latency up7ms, x64 Off1 0.83% throughput decline; no claim universal improvement of every quality metric. Single flow remains close to original per-flow pacing ceiling.

Raw artifacts: x64 Off8 17886019008, ARM Off8 17886293339, x64 Fixed8 17886972015, ARM Fixed8 17886457749, x64 Off1 17887017829, ARM Off1 17887345331. See previous exact independent H3239 [51881918664](https://github.com/lly8666/wbd-next/actions/runs/51881918664), H3240 [51881965298](https://github.com/lly8666/wbd-next/actions/runs/51881965298) reports and source scopes. Historical H3234 paired direction baseline [51879788703](https://github.com/lly8666/wbd-next/actions/runs/51879788703) showed main owner pressure UP8 relative DOWN −15.76–20.46%; H3241 sparse stage profile localized excess Local queue/owner cost rather than per-record M4/seal. Current H3243 proved incremental UP gains (~5.5% Off8, ~1.7–1.9% Fixed6 8 and lower unit CPU); it is **not** a fresh UP/DOWN same-runner parity proof (do not compare absolute values across runners).

## Selection

Keep the validated source on the experimental integration branch with scoped opt-in flags only, all previous product defaults preserved. This is a real software throughput improvement without a physical rate cap or downgraded FEC. It is not evidence for global defaults on arbitrary kernel/offload ABI, alternative platforms or modes. Explicit GSO fail-closed behavior and GE20 quality tradeoffs warrant no blind promotion; no automatic bandwidth governor and no hidden increase of queue slots. No additional finite-line or redundant optimization experiments opened after this qualification.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Combined opt-in Normal Linux client source GSO/strict checksum completion and bounded same-flow Local relay readiness; exact no-rate business-qualified, retains existing product defaults and capacity/authentication/FEC, no main or release."}
```
