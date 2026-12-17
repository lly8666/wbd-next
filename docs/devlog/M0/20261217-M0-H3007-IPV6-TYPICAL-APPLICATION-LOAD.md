# H3007 — characterize the tested native IPv6 product and default server bindings

H3005 product `b3c3b3eee003a7d19da0d28352d2bc088e6a0284` is immutable. H3006 original padding run 49959755749 in flight; two Linux Normal/flows jobs currently fail only in the server padding receipt check. Preserve exact outcomes; no product PASS inferred from incomplete results.

Native pressure: original protected product CLI and exact native A→B paths. Linux x64 and arm64, Windows WinXDP + WSL2 Linux on one runner. IPv6 Normal clean upstream, Fixed6 400ms added RTT / GE20, Windows Game2 Fixed6 reverse, and Linux x64 IPv4 Fixed6 control. 60s single TCP at nominal 80 Mbit/s feed and independent UDP echoes at 100pps. Treat delivered throughput, receive-gap clock, steady seconds, echo RTT p99/loss, capacity and Stop separately. Each scenario is a single profile, not a causal comparison across runners. Compare actual qdisc results, exact source/application hashes/EOF and same-process Stop. Capture the short validation traffic only; no stored raw packets or measurement on public or production endpoints.

Default listener: Linux on a real dual-family test NIC. Ordinary CLI and managed entry each default, explicit IPv4 and explicit IPv6. Positive TLS/Rust session, unselected but reachable exact addresses must not handshake, require owned Stop and state retention. No product listener or exposure change.

Functional batch intent M0/M0-DUAL-RUST-TCP, registered 422279122 stage characterize, experiment branch only, `outer-characterize-base-<harness>`, frozen H3003 binary_run 49956554776. Logs record input config digest and exact source/harness. Unselected, unverified and failed rows stay explicit. This is a pressure characterization, not an A/B speed promotion or physical claim.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp","dns-split-ipv6"],"reason":"Run representative original native IPv6 loads, IPv4 control and observe default versus explicitly selected server family."}
```
