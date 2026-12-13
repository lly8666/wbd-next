# H2818 — accept H2817 and separate native rate from burst quantum

H2817 RACK 12/12 exact, 180.56→180.09 Mbps, combined CPU/GiB 80.38→84.04, RTO163→174, zero seconds125→162; reject simple KEEP switch. Three pace jobs failed configuration assertion, actual 500M not requested 160M. Source of fixture failure: env assignment before GE0 cleanup `env.pop(WBD_M0_NATIVE_PACE_MBPS)`. Preserve all failure records; no inference about pace effect. See docs/evidence/M0/20261213-H2817-WIN-GE0-RACK-PACE-RESULT.json.

Six new ABBA/BAAB groups, same frozen Windows/Linux products, app uncapped, forward-only jitter20, reverse constant, RTT400, actual GE0, Recovery OFF. Three native pace 500 vs160 (assign after GE0 cleanup/profile selection, actual TCP_INFO gate); three native quantum 32 vs8 MSS with 500 cap both (existing WBD_M0_NATIVE_PACE_QUANTUM8, actual quantum and ceiling readback). This isolates actual sender work granularity without changing maximum pacing in the quantum arm. Prior historical quantum work concerned other paths/configurations; do not infer gain here. Evaluate normalized retrans/RTO, throughput, both CPU/GiB, ACK/source copy, Stop, actual no qdisc drops. Not a production cap or algorithm change; independent ZIP replay pending. No main merge/default promotion.

```feature-impact
{"kind":"none","ids":[],"reason":"Fix benchmark parameter order and compare existing pacing quantum; record scoped result."}
```
