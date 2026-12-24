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
