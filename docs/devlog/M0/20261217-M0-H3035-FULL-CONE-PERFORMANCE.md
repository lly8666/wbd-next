# H3035 — same-runner Full Cone backend performance

Product unchanged: `4504949b3d98637e4d0a82bd9eb8434469201912`, the exact H3034 native x86_64 artifact from [50009909059](https://github.com/lly8666/wbd-next/actions/runs/50009909059). Base cursor `ebd90708c2755c20505720980863220870b423f0`. Qualification run is isolated, not physical or public. Do not change NAT code, old RAW carrier or outer wire protocol. Do not promote or release the product.

Within each typical workload, compare A (explicitly disabled; ordinary iptables-nft MASQUERADE), B (native nftables Full Cone enabled), and C (iptables-nft + NFQUEUE Full Cone enabled with nft unavailable in the service PATH). Both B and C use the same real iptables-nft ambient frontend. A is the one repeated baseline, not an imaginary nftables or iptables Full Cone backend when disabled. Establish actual backend and mapping before the measurement. Start original managed service/CLI, L4 IPv4 client and controlled WAN origin, with no additional fixture NAT. Run ABC / CBA in the same runner for each workload and keep all arms, not a best-run selection. Separate runner jobs for mixed and UDP-rate workloads may run in parallel; compare only within each workload.

Both workloads use 24-second samples. Mixed uplink: paced 20 Mb/s TCP plus 25 Mb/s UDP at 1,200 B payload; high-pps uplink: 120 Mb/s UDP at 256 B payload. Both include separate 128 B UDP echoes at 100 pps round-trip. Bulk is client-to-origin, not a downlink bulk claim. Configure only the disposable receiver socket buffer when the canned value is clamped; record effective buffer and receiver overflow for every arm without editing any host sysctl.

Metrics: actual application goodput, sent and received UDP packets and loss, latency with sample denominator, where applicable TCP integrity and gaps, actual Go server/client CPU and whole-runner total/softirq as separate quantities, real NFQUEUE counts and drops, and lifecycle/cleanup. Compare CPU/GiB only when actual received work is comparable. A bottleneck or under-driven sender is reported rather than interpolated or called an advantage. This is not a physical-NIC maximum, weak-net qualification, or a claim for the unbenchmarked legacy frontend. Runtime NOT_RUN at harness freeze.

```feature-impact
{"kind":"none","ids":[],"reason":"Controlled performance fixture only; product binary, config and runtime paths are unchanged."}
```
