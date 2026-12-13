 # H2816 — H2815 acceptance and two causal interventions

H2815 six complete same-binary Windows GE0 UP runner pairs, 24/24 exact. See docs/evidence/M0/20261213-H2815-WIN-GE0-UP-RESULT.json. OFF/ON mean 152.39/151.99 Mbps, ordinary RTO 438/447, retransmitted segments 4,972,596/5,012,425, zero receive seconds 288/311. Actual qdisc drops zero. Client process ~0.80 core, almost all one unnamed thread, no host saturation proof. Recovery not promoted.

H2816 six groups, three load and three direction, same pinned binaries, Recovery OFF both arms. Load B uncapped vs C 80 Mbps QPC application pacing, both directions jitter20. Receiver unchanged. Direction B only forward DATA path jitter20, C only reverse ACK path jitter20; both uncapped; RTT 400 ms, zero injection loss. ABBA/BAAB within host. Existing probes: actual qdisc options/drops, application accepted rate/bytes/hash/EOF, Stop, last TCP counters, FEC counts, endpoint CPU, host and guest CPU snapshots, existing PAWS/SACK/ACK2/M4 receipts. Direction path also transports control; not pure packet class isolation. No new per-packet instrumentation; prior download-only causal probes cannot directly be reused in upload. If load is causal, paced arm should reduce normalized RTO/retrans and gaps. If jitter direction dominates, compare isolated directional results; both may contribute. No production rate cap or product change. Independent artifact replay pending.

```feature-impact
{"kind":"none","ids":[],"reason":"Benchmark-only same-binary interventions and prior scoped acceptance."}
```
