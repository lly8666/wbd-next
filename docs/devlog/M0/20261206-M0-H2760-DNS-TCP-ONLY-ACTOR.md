# H2760 — remove unreachable Windows kernel business TCP relay

H2759 original Go assembly, tests and client build passed; native Rust test compile failed E0433 in DNS answer test. See docs/evidence/M0/20261206-H2759-REAL-IP-BUILD-RESULT.json. Qualify the test enum explicitly. No native business result inferred.

H2758 already made shared Rust TCP the sole business path and always constructed the legacy actor with business=false. H2760 deletes the disconnected physical connect/relay tables, probes, QPC TX/RX instrumentation and signed experimental post-ingress drain; retains the original DNS/TCP listener, DNS NAT, pending/accept, reverse FIFO, DNS session scheduling and owned Stop. Existing event group and mailbox shape unchanged. Historic fixtures and evidence are retained as history, not current qualification. No external wire, TLS1.3, outer HOL, ARQ/feedback, FEC or pacing change. Native Windows build/test only; no Linux rebuild. Pure historical FakeIP helpers, cold ABI and GUI remnants remain for later source cleanup.

```feature-impact
{"kind":"updated","ids":["dns-split-ipv6"],"reason":"H2759 Rust compile failure retained; H2760 fixes DNS test import and removes unreachable legacy business TCP actor and its probes, retains DNS/TCP lifecycle; native qualification pending."}
```
