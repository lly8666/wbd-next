# H2768 — remove retired FakeIP independent modules and synthetic route dispatch

H2762/H2763 scoped real-IP acceptance unchanged, H2767 independently runs exact frozen products for Game4 return IDs. Delete inactive DNS answer cache, FakeAllocator and durable FakeJournal, synthetic DNS A encoder, old H1713 test-only FFI, dedicated Go fixture and workflow. Delete SplitPolicy mapping and PacketIngress optional lookup, DNS fake eligibility flag and tests requiring synthetic publication. Preserve real IP/domain DNS decisions, flow and DNS pending admission and the existing cold reserved range treatment (also shared with DNS/TCP synthetic listener validation). Existing cold ABI range/journal fields and remaining Go historical fixtures are NOT declared retired yet. No new compatibility layer, protocol change or FEC/ACK/scheduler change. Native Windows build/test includes split and DNS-wire tests; no duplicate Linux rebuild, no repeated old architecture comparison. H2767 diagnostic unaffected by this source change.

```feature-impact
{"kind":"updated","ids":["dns-split-ipv6"],"reason":"Remove obsolete independent FakeIP modules and synthetic mapping route; retain actual real DNS and flow semantics, new native qualification pending."}
```
