# H2786 — qualify final DNS-only NAT actual business

H2785 native build47735510681 PASS, original Windows artifact16024470316 independently CRC/SHA256 and manifests/EXE/DLL hashes checked. DNS NAT3/3, actor5/5, shared Rust TCP394/394, release PASS. H2785 source maintenance/governance PASS; cursor-only47735599975 FAIL because nine context_refs exceeded existing bound (structure.json), feature-check PASS. Next checkpoint keeps bounded references, no rule change. See docs/evidence/M0/20261207-H2785-DNS-TCP-NAT-BUILD-RESULT.json.

Use existing W2 retirement fixture only DNS and lifecycle scenarios, exact Windows H2785 and Linux H2780 frozen bundles; no rebuild or unrelated mode matrix. Check actual DNS and real address/lifecycle with Stop using existing acceptance, CPU diagnostic only; no production code, wire or settings changed. H2781 original rare loss remains recorded; independently rechecked H2784 raw pcap and app sets this session, all112497 in each direction on each interface. H2784 client Shared-TUN queue_full_drops43 vs H2781 265, server0 vs1; no UDP missing despite client drops, aggregate counters cannot identify actual datagrams. Do not speculate or repeat broad tests. User priority retirement first then direction. No main integration.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Record H2785 native build and verify live DNS/TCP and lifecycle with exact frozen source."}
```
