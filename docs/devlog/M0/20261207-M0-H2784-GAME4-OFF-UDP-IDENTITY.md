# H2784 — receive retirement build and isolate H2781 x86 Game4 OFF UDP failure

User asks explicitly to finish the six missing UDP. Remote main4d1f32f and PR80 HEAD ee25724 unchanged at entry. H2782 native Windows build47733202772 PASS, H2783 maintenance47733462402 833 tests PASS; original failure preserved, see docs/evidence/M0/20261207-H2782-H2783-RETIREMENT-RESULT.json. H2781 remains FAIL; prior observed 5 upstream and1 downstream missing with aggregate Shared-TUN full counters, no exact causal mapping. Do not repeat full 14-mode matrix or claim a clean repeat fixes the prior failure.

Use one existing final-native-frozen job on x86 Game4 OFF only, exact H2780 Linux source1da7bb2, same 180s rotating duplex25M per direction, numbered UDP625pps, 400ms added RTT, zero injected loss. Fixture-only tcpdump on both TUNs and origin app0, 96B snaplen and UDP5403 filter; classify original application send/receive sets across the three interfaces, keep pcap and kernel capture-drop receipts. No per-packet production instrumentation, no product source/wire/queue/retry change. Strict zero UDP gate remains. Capture can perturb timing; no reproduction or unqualified capture is not a fix, exact inner boundary may require further discrimination. Native business for H2782 changed Windows source remains NOT_RUN. Retirement remaining NAT-only surface and direction work stay open; PR80 draft, no main integration.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Record actual H2782 build/H2783 maintenance and track H2781 scoped failure; fixture only."}
```
