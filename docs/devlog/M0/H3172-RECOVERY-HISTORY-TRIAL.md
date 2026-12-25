# H3172 isolated historical recovery profile trial

Retain H3171 optional proof candidate, default unchanged. Compare exact current H2940/H2953 accelerated region parameters vs the historic H2931 source `ecf9baa1d48f0e484bb03bdff14961c7fd32dc74` using opt-in `WBD_H3172_H2931=1` on both ends. Only five region functions' parameters restored: early gate32 MSS; early normal/large RTT/2 and RTT/4; pressure RTT/4; historical u16 saturated 256 MSS head/pressure (65535 bytes at 1335/1460 MSS); region wide threshold256 with 7/15 neighbours; true sparse loss limit15. Current 31 slot scratch capacity retained, but old practical output bounds preserved. Existing BBR1 recovery gain, RACK/RTO/TLP, 10% extra DATA budget, 8 waves, ACK2, SACK policy, outer repair, FEC, authentication, timers and data admission unchanged. Current ordinary RTO backoff remains; fresh measured SACK progress has its original separate path. This is not an off switch or default candidate.

Raw H3165 two native runners: two flows same 720MB first generated, extra218657/242047 bytes; eight-flow four rows121531–255610 bytes. Client generated pure ACK150663/160226 vs269597–283657. Immediate ACK17634–31625 vs132512–163115; timer15053–16203 vs76763–80173. All ordinary TCP retransmission bytes672096–730944 vs327205–681577. No direct evidence excess aggressive extra repair caused this multi-flow feedback increase; isolated historical parameter A/B tests are still needed. Raw probe relative to first observed business data, not exact app gate; first 3 seconds four eight-flow rows extra0.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Isolate exactly the historical H2931 region parameter profile for an opt-in comparative test without changing BBR, ordinary RTO, ACK or FEC policy."}
```
