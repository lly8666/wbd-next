# P1 Linux shared TUN TCPv4 upload
Branch `experiment/m0-linux-tun-gso-p1` from integration e91ab9dd155442562414b8375f983c6b171fa627. M0 scoped experiment requested by user. No promotion. Resume here without moving the Android/Windows cursor.

The sole Linux client shared VNET reader explicitly enables TUN_F_CSUM | TUN_F_TSO4 on opt-in WBD_LINUX_TUN_RX_GSO=1. The earlier Go rx_gso=0 message describes initial setup only. Require WBD_P1_TUN_RX_GSO enabled=1 and real aggregates on Stop. Non-VNET, direct L3, L1, Android and server retain old paths. No wire/crypto/FEC/MTU changes. GSO uses the kernel MSS and true IP/TCP header offsets, completes partial checksums, splits in the same scratch buffer and keeps a single route generation for each skb. At most one aggregate per read turn. Existing per-segment admission, queue limits, worker and first-delivery rules remain.

Next gate is a same-binary Normal Off clean upload plus 192B UDP at 2 Mbps on each native ISA, one paired case per Action, 60s per leg. Compare TCP exact EOF/hash, goodput, CPU/GiB, UDP first arrival p99/missing, stall time and Stop. Do not infer a win from an ioctl, an individual good run or unit tests. Do not enable by default without repeatable benefit and mixed traffic guard. Actions NOT_RUN at commit.

```feature-impact
{"kind":"updated","ids":["linux-raw-tun"],"reason":"Opt-in Linux shared-client TCPv4 TUN ingress segmentation and partial checksums. Default unchanged."}
```

## Source and branch check
Product candidate a81e7a8552e769a917bbdc75ab95f235c2b7d21d. First branch governance 51597362737 failed while scanning inherited history from 93b249e6: H2905 and H2962 both declared no change but omitted the required empty IDs. Supply only those two metadata fields, no historical outcome edits. Direct parent and full fork comparisons both required. The Linux test jobs use the unchanged candidate.

First x86 51597363004 and ARM64 51597363090 both passed Rust TUN tests (8/8) but the historical H3134 assembler rejected the newer Linux overlay blob, so both network measurements are NOT_RUN. Switch the fixture to the current H3152 Linux product builder with its explicit same-host A/B mode, without editing product files, manifests, or hash checks. Branch feature check 51597644462 passed, including local full-fork validation.

First clean mixed pair (product ace44ddea7e95a1c8f4610b48971d61fa848839b) passed TCP hashes/EOF and Stop with zero UDP missing in 51597824956 and 51597824766. Throughput approached the existing 500 Mbps middle ceiling. Small CPU change needs one mirrored pair per ISA, same archived ZIP digest and same manifest source, no rebuild or tuning.

Additional diagnostic only. H2644 (v4_rust_tcp/flow.rs) sets middle pacing at 62,500,000 B/s per flow even when application offer is unrestricted. First two A/B hosts used roughly 1.9 CPU equivalents. One additional pair per architecture sets the existing WBD_M0_NATIVE_PACE_MBPS=0 in both arms and both endpoints. Same frozen products and fixture, native ceiling diagnostic only. Leave product defaults untouched. No escalation after capacity pressure.

## Paired results and handoff

[Frozen product and per-arm evidence](../../evidence/M0/P1-LINUX-TUN-GSO.json). Same binary on each platform. A is the original reader, B opts in. Each row is one VM. The two 500 Mbps pairs run in opposite orders on different VMs. The last two runs remove only the pre-existing per-flow pacing limit for both arms. Each arm runs 60 seconds, no added loss or delay, one TCP upload and concurrent 192 B UDP at 2 Mbps. CPU changes are per delivered GiB, negative means less CPU.

| Run | ISA | Middle cap Mbps | Order | TCP Mbps A → B | Client CPU | Both CPU | UDP sampled p99 ms A → B | TUN full A → B |
|---|---|---|---|---|---|---|---|---|
| [51597824956](https://github.com/lly8666/wbd-next/actions/runs/51597824956) | x86_64 | 500 | AB | 499.60 → 499.75 | -4.27% | -2.56% | 0.1750 → 0.1765 | 0 → 0 |
| [51597824766](https://github.com/lly8666/wbd-next/actions/runs/51597824766) | aarch64 | 500 | AB | 497.87 → 496.82 | -3.72% | -1.26% | 0.8729 → 0.8123 | 0 → 0 |
| [51598963908](https://github.com/lly8666/wbd-next/actions/runs/51598963908) | x86_64 | 500 | BA | 499.60 → 499.63 | -3.29% | -1.66% | 0.1642 → 0.1807 | 0 → 0 |
| [51598964108](https://github.com/lly8666/wbd-next/actions/runs/51598964108) | aarch64 | 500 | BA | 495.98 → 496.55 | -4.58% | -1.59% | 0.9736 → 0.9394 | 0 → 0 |
| [51599083881](https://github.com/lly8666/wbd-next/actions/runs/51599083881) | x86_64 | off | AB | 436.78 → 444.83 | -5.32% | -2.55% | 1.0592 → 0.9077 | 59 → 60 |
| [51599083851](https://github.com/lly8666/wbd-next/actions/runs/51599083851) | aarch64 | off | AB | 843.94 → 882.76 | -9.04% | -5.74% | 0.9208 → 0.9085 | 70 → 74 |

All twelve arms closed TCP with exact crossed bytes, SHA-256 and EOF. All 937,500 UDP packets arrived with zero duplicates, invalid payloads and socket drops. All shared readers joined. Each B arm produced genuine TCPv4 aggregates with zero rejected ingress frames. All eight default-rate arms had zero TUN queue drops. In uncapped runs both variants hit the existing client work budget (see raw credit counts), with no UDP evictions. Do not label that pressure-free or extrapolate line rate from hosted runners.

Decision: retain the experimental switch, default OFF. CPU/GiB improved in all six paired observations. The default throughput is already near the 500 Mbps middle limit. Uncapped gains are single-pair observations per ISA. No evidence of a multiple-fold gain. Actual network MTU/rotation, weak networks, private forwarding, Game and FEC are unqualified. No change to server, Android or Windows defaults. Next if continuing: measure the repeated per-segment checksum/parse, queue, and drive CPU before changing the local TCP owner. Preserve per-segment credit, independent UDP service and generation boundaries.

```feature-impact
{"kind":"updated","ids":["linux-raw-tun"],"reason":"Scoped functional evidence for the opt-in Linux reader and paired CPU/throughput comparisons only."}
```
