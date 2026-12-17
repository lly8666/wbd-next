# H3035 — Full Cone backend cost measured on matched native Linux

**12/12 business arms valid.** [50014604097](https://github.com/lly8666/wbd-next/actions/runs/50014604097), harness `9452db8f3931e0ae853ad2c72b1918b492701844`, reused exact x86_64 product `4504949b3d98637e4d0a82bd9eb8434469201912` from [50009909059](https://github.com/lly8666/wbd-next/actions/runs/50009909059). [Mixed artifact](https://github.com/lly8666/wbd-next/actions/runs/50014604097/artifacts/17097211770) and [UDP-rate artifact](https://github.com/lly8666/wbd-next/actions/runs/50014604097/artifacts/17095949525) independently validated digest, archive CRC, native manifests and per-arm receipts. Each workload's six arms ran ABC/CBA on its own x64 runner with original IPv4 managed normal L4 (AF_XDP COPY), no extra NAT, and matching offered and received work. The same iptables-nft frontend supplied ordinary NAT in all arms.

| Workload and metric, two-arm median | OFF, MASQUERADE | nftables Full Cone | iptables-nft Full Cone |
|---|---:|---:|---:|
| Mixed: server CPU s/GiB | 15.86 | 16.82 | 24.49 |
| Mixed: both product processes CPU s/GiB | 33.68 | 35.15 | 42.94 |
| Mixed: small UDP echo p99, ms | 0.694 | 0.706 | 0.805 |
| 256 B UDP at 120 Mb/s: server CPU s/GiB | 43.32 | 48.78 | 89.57 |
| 256 B UDP at 120 Mb/s: both product processes CPU s/GiB | 101.39 | 108.57 | 150.31 |
| 256 B UDP at 120 Mb/s: small UDP echo p99, ms | 0.961 | 2.069 | 3.002 |
| 256 B UDP at 120 Mb/s: aggregate runner CPU busy | 53.45% | 56.58% | 74.83% |

Mixed delivered TCP 20.01 plus UDP 25.00 Mb/s per arm; TCP bytes/hash/EOF matched, receive-gap medians were 26.86–27.88 ms, and there were no whole empty seconds. High-rate delivered approximately 120.00 Mb/s (58,593 UDP packets/s) in every arm. No bulk loss or receive-socket overflow in either workload, all 4,800 of 4,800 echoes per treatment/profile succeeded, and all owned rules and queues drained and were removed. Reported p99 is the median of two run-level p99s, not a pooled percentile. Host timing includes app generators and runner work; process CPU/GiB is divided by actual same-window received business bytes. The separate x64 runners must not be compared to each other.

Relative to OFF, nftables used +6.0% mixed and +12.6% high-rate server CPU/GiB; iptables-nft used +54.4% and +106.7%. Relative to nftables, iptables-nft used +45.6% mixed and +83.6% high-rate server CPU/GiB. Actual NFQUEUE IDs in one high-rate iptables arm: 1,408,650 outbound including probes, 2,400 inbound, and zero kernel queue/socket-delivery drops; native nftables had only cold learning and zero in the warm workload. This is consistent with full-packet copy and reinjection in the compatibility path. Peak throughput, independent downlink bulk, physical NIC, legacy-frontend performance and rate effects beyond these profiles are not measured.

The [original run](https://github.com/lly8666/wbd-next/actions/runs/50013667484) is retained as a fixture failure: newly materialized empty raw/security tables were not in the pre-test nft snapshot, even though the measured iptables arms reached successful owned Stop. The fixture-only retry initializes identical generic tables before all arms and verifies exact subsequent cleanup without relaxing the rule checks. The first run showed the same cost direction; results from different runners/runs were not pooled.

Recommendation: keep the current nftables path preferred and iptables+NFQUEUE as a compatibility fallback. If removing the nft executable dependency becomes worthwhile on systems whose kernels already have the required nf_tables features, evaluate the same atomic rule/map transactions through the [kernel nftables Netlink API](https://docs.kernel.org/netlink/specs/nftables.html). It could avoid unnecessary fallback and cold subprocess launches, but is not demonstrated to improve the current kernel steady path. Do not infer that a specialized kernel full-cone module or hardware offload is needed or available. No product, policy, packaging or deployment change in H3035.

```feature-impact
{"kind":"updated","ids":["linux-server-udp-full-cone-nat"],"reason":"Record exact comparable backend performance, demonstrated high-packet-rate fallback CPU cost, and scope limits; no product behavior changed."}
```
