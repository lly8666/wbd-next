# H3015 — rebuild exact dual-family candidate after test-only compile error

H3014 source 620f9c99d / run 49966169118 built the Rust IPv6 and lease CPU unit-test stages, but both Linux product jobs stopped at Go compilation before any live measurement: peer_linux_test.go:223 referenced faketcp.DefaultMSS, which exists only in the faketcp test package. Preserve the original failure receipt; correct just the test’s deferred ordinary 1460-byte IPv4 MSS restore (1420), then rebuild both architectures. No new product runtime behavior since H3014.

Prepare the later exact-source lifecycle matrix: explicit IPv4/IPv6 pins on the dual-address fixture, family-separate retirement evidence (gone listeners/TUN ownership are not the same as all owned rules), and a restricted one-logical-CPU control. No claim of testing these until their native artifacts are audited.

Functional intent M0/M0-DUAL-RUST-TCP, experiment only, workflow 422279122 dual-smoke `outer-dual-smoke-base-<S>`, exact harness=source S. x86_64 and aarch64 each compile and run concurrent independent IPv4/IPv6 application clients against one selected-NIC default server; require same two native associations, hashes/EOF, surviving peer after other Stop and actual CPU evidence. Candidate NOT_RUN at freeze; reuse only exact successful artefacts for follow-up.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp","dns-split-ipv6","path-mtu-budget"],"reason":"H3015 — rebuild exact dual-family candidate after test-only compile error"}
```
