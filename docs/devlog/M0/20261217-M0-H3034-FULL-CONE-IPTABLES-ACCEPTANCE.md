# H3034 — Full Cone with nftables preference and both iptables frontends

**PASS, scoped hosted experiment.** Native product `4504949b3d98637e4d0a82bd9eb8434469201912` built independently on x86_64 and ARM64 in [50009909059](https://github.com/lly8666/wbd-next/actions/runs/50009909059). Final harness `5ae356b8156ae1ca97d926bd57db24c9545ba577` in [50011399093](https://github.com/lly8666/wbd-next/actions/runs/50011399093) reused those exact artifacts. Five archives independently passed GitHub digest and ZIP CRC; their product manifest hashes, real native L4 AF_XDP COPY receipts, kernel rules and business records were verified.

| Backend and architecture | Result | Original artifact |
|---|---|---|
| x86_64 nftables preferred | PASS, true kernel dataplane when nft is present | [17095831329](https://github.com/lly8666/wbd-next/actions/runs/50011399093/artifacts/17095831329) |
| x86_64 iptables-nft | PASS, including 130.000115 s natural idle and restart | [17095328142](https://github.com/lly8666/wbd-next/actions/runs/50011399093/artifacts/17095328142) |
| x86_64 iptables-legacy | PASS, including 130.000078 s natural idle and restart | [17096780428](https://github.com/lly8666/wbd-next/actions/runs/50011399093/artifacts/17096780428) |
| ARM64 iptables-nft | PASS, scoped lifecycle without deep idle/restart | [17096521157](https://github.com/lly8666/wbd-next/actions/runs/50011399093/artifacts/17096521157) |
| ARM64 iptables-legacy | PASS, scoped lifecycle without deep idle/restart | [17096211840](https://github.com/lly8666/wbd-next/actions/runs/50011399093/artifacts/17096211840) |

Every iptables job removed the nft executable from only the service's PATH, selected the named real xtables variant, and read the kernel rules back. On omitted policy, the original managed server admitted two authenticated L4 leases with equal inner UDP port but distinct mappings. A and B saw the same external mapping per socket, an uncontacted C reached that active mapping, and an unmapped port and the other lease received nothing. A pre-existing FORWARD DROP observed exactly one packet and blocked delivery; unrelated host UDP still worked both ways. Explicit JSON false and foreground CLI false over JSON true retained ordinary MASQUERADE and denied that uncontacted source. In each xtables job the negative missing-NFQUEUE plugin started real ordinary network setup but failed Full Cone with a clear opt-out, no ready/APPLIED claim, and no owned residue. On x86_64 the expired rule and external tuple stopped admitting traffic, a new mapping opened, and a restart rejected the old tuple before creating a new one.

Each actual service mode preserved TCP 65,573 B up / 131,101 B down with matching hashes and EOF, four UDP packets / 2,887 B each way including a near-MTU datagram, and exact Go/TUN/Rust-owned Stop and firewall restoration. Separate local x64 managed startup/Stop also passed with the independently checked Ubuntu WSL iptables 1.8.7 variants and 14 exact-source Go tests; not a substitute for hosted UDP business evidence.

Retained earlier outcomes: the original run's fallback arms stopped on the fixture's text check when xtables 1.8.10 named the missing `--queue-num` option rather than the unavailable target; [50011078591](https://github.com/lly8666/wbd-next/actions/runs/50011078591) advanced through backend startup/off/negative but compared the actual /24 TUN scope to the narrower /25 lease pool. Both fixes touched only the test harness and kept the immutable product. No physical, peak throughput, upstream NAT, deployment, merge or release claim. For performance continue to prefer the nftables kernel path; both backends need NFQUEUE and the iptables fallback enters userspace for the scoped UDP data.

```feature-impact
{"kind":"updated","ids":["linux-server-udp-full-cone-nat","server-management-cli"],"reason":"Record same-source x64 and ARM64 iptables-nft/legacy compatibility and unchanged nftables preference, CLI opt-out and missing-capability reporting."}
```
