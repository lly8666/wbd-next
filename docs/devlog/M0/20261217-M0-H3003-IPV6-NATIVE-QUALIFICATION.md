# H3003 — complete native outer qualification after controlled smoke

H3001 / 49953861569 build FAIL and H3002 / 49955250627 smoke FAIL receipts checked in separately. H3002 caf180805 produced all three native binaries; verified every ZIP digest and the exact binaries. Linux x86_64 + arm64 Normal4/6 and Game2 IPv6 Fixed6 and Windows Game2 IPv6 Fixed6 passed complete checks. Windows Normal6 application and Stop were successful but the short wire capture wrote 216 of 453 filter hits. Windows Normal4 rejected a fixture-owned /32. Do not accept either failed job.

Keep the /32 owned by the Windows product; provision the actual routed /30 as in the original fixture. Use immediate capture into an anonymous file, with no relaxation of TLS, MSS, frame, UDP size or Stop checks. Track the one inner IPv4 address separately from any kernel link-local IPv6 address. Block Windows generation restart after an unconfirmed Stop, release pre-adoption Wintun after native cleanup only, and test IPv6 Auto with absent peer MSS. No change to outer protocol, TLS establishment or ordering.

Functional batch intent: M0 / M0-DUAL-RUST-TCP, experiment/m0-dual-rust-tcp only. Workflow .github/workflows/m0-plan029-linux-dual-isa-native.yml; source_sha=harness_sha=the exact product commit containing this entry (S); request_id=outer-smoke-full-<S>, supersedes M0-IPV6-H3002. Single build per native ISA; scenarios Normal6, Normal4, Game2/Fixed6, Fixed6, AAAA Auto, Game2, Game4 and Game4/Fixed6 on x86_64 and arm64 Linux namespaces and same-runner Windows/WSL2. 24 isolated functional jobs; one sample each, no synthetic impairment (seed=0). Config hash from the freeze job over sorted compact UTF-8 JSON {stage:smoke, binary_run:"", cases:[...], seed:0}. Verify exact products, real routed TCP and UDP hashes, MTU, first flight, driver and owner Stop. NOT_RUN at source freeze; no performance, physical, main or release claim.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp","dns-split-ipv6","path-mtu-budget"],"reason":"Preserve observed failures, complete Windows owner cleanup and correct route and capture fixtures for native IPv6 functional qualification."}
```
