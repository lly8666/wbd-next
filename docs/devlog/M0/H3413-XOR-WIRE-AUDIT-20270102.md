# H3413 isolated actual XOR outer packet audit (2027-01-02)

User requested actual packet-capture review of steady XOR transfer appearance. Reuse the H3412 exact production-source x86_64 and ARM64 bundles, with fixture-only delta verified. Each native job compares ChaCha and XOR in Normal/off, Fixed6, and Auto. Record cold TLS first-flight separately, then active real TCP and UDP, low-rate 80B/20ms echo, and 200ms RTT + 2% random loss per direction. Observe router's actual Ethernet/IPv4 TCP443 frames outside the endpoint TX path; report IP/TCP headers, MTU, flags, record length parsing, exact repeated sequence payload consistency, actual checksums and aggregate body byte statistics. Capture stays ephemeral; no raw PCAP or per-record bytes/digests published. The audit is structural, not a claim of full standard TLS in steady state or of traffic-classifier equivalence. No product implementation changes. Results pending.

```feature-impact
{"kind":"none","ids":[],"reason":"Adds isolated capture measurement fixture/workflow only; no product implementation, behavior, protocol, configuration, or defaults changed."}
```
