# H3014 — original default dual-family Linux server and per-client CPU ownership

User authorized construction from exact H3013 00012b11, native source 91c030c45. Main 2b6eed3f and draft PR #80 refreshed; no competing writes or in-flight tests. No merge, production router change, install or release.

This candidate uses dual auto only if --local-ip or a managed explicit listen address is omitted. One configured NIC, one original authenticated server registry, one original IPv4 lease/TUN reader. Original cold IPv4 and IPv6 sockets stay exact to concrete local IP/interface/port; per-family MSS and record budgets and the shared conservative actual TUN MTU are distinct. Only the existing private post-authentication data owners are used. Address events select stable preferred non-tentative addresses rather than refusing multiple valid candidates. A still-valid old address may drain owners, never accept new SYNs; disappearance retires only affected original associations and owners, no authenticated tuple transplant. Exact owned local RST rules per auto endpoint are removed at Stop. Existing explicit settings and verification stay intact. No change to TCP-like, TLS-like, record sequence, outer ordering, credential or routing scope, and no new inner IPv6 listener.

Use current original Linux server TX/inner owner only: reserve a stable allowed CPU per verified IPv4 lease, distribute concurrent owners independent of outer family, unchanged RX and shared TUN. The holder survives exact /32 owner overlap; no per-packet core migration or claim on IRQ/physical core. Log worker TID and observed logical CPU on actual copied work. A restricted single-core runner or failed placement is not evidence of multiple cores.

Functional batch intent M0/M0-DUAL-RUST-TCP, experiment only, 422279122 stage dual-smoke, request `outer-dual-smoke-base-<S>`, candidate source=harness exact S; compile native x64 and arm64 once, then independent real IPv4/IPv6 clients concurrently on one default server with original TCP/UDP hash/EOF, no loan leaks, single shared reader and actual TX CPU evidence. Candidate is NOT_RUN at freeze, no physical/throughput claim. Next scope (not launched yet) reuses exact candidate artifacts for single stack, DAD/renumbering, authorized private NAT/firewall, representative 60s concurrent load and flow-specific Stop, no external network or arbitrary capacity guarantee.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp","dns-split-ipv6","path-mtu-budget"],"reason":"H3014 — original default dual-family Linux server and per-client CPU ownership"}
```
