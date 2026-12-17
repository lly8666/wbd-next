# H3001 — native outer address family, post-authentication handoff

Resumed PR80 at H3000 27f74e65, no pending product run. The existing private Go→Rust WBGH handoff now carries both complete IPv6 addresses and the original ports, receive boundary, feature bits and observed MSS (1220 when absent). IPv4 V1/2 remain 32 bytes; only the local IPv6 handoff uses V3/4, 56 bytes. No change to TLS, protected control exchange, encryption, outer TCP ordering, inner IPv4 or user settings. Original Linux Go raw IPv6 socket and exact detached receive filters are available as internal entry points. Windows Game sibling and rotation geometry now retain the same cold budget as the first lane. Public IPv6 selection, OS binding and steady workers are still being wired. NOT_RUN, no product or physical acceptance.

Batch intent M0-DUAL-RUST-TCP / M0-IPV6-H3001: registered manual PLAN029 launcher on the experiment branch only; source and harness are this exact commit resolved by git, input expected_source, stage build. Once per source, compile and run the address-family component tests on Linux x64/arm64 and Windows x64 before using a separate, integrated source for the controlled IPv6 business + IPv4 regression and Stop smoke. No external endpoint, deployment, merge or release.

```feature-impact
{"kind":"none","ids":[],"reason":"Private native IPv6 handoff and targeted CI, not selected by the public product yet."}
```
