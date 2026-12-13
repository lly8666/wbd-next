# H2817 — H2816 acceptance, forward-jitter RACK vs sender native pacing

H2816 six groups 24/24 exact; see docs/evidence/M0/20261213-H2816-WIN-GE0-DISCRIMINATE-RESULT.json. App paced 80: 263→0 RTO and 13.13→0.134% retransmitted bytes/ACKed bytes; client ~.82→.40 core but host ~73→72%, combined CPU/GiB worsened. Forward-only vs reverse-only jitter: 127.29→296.52 Mbps, 232→78 RTO, 208→27 zero receive seconds; no qdisc drops. Server ACK/source-copy ratio ~.40-.42 vs .059-.092, L4 full/pending zero. Distinguish causal intervention from attribution. Existing upload sparse probe (m0_up_probe_cold.py) can join copied RTO to receiver sample, not first original/return ACK; do not treat missing sample as loss.

Next six same binary ABBA/BAAB, all app uncapped and forward-only 20ms jitter, reverse constant, 400ms RTT GE0, Recovery OFF. Three RACK KEEP window OFF/ON on Windows Middle sender (existing env, current pinned base 234bd76 flow/scoreboard/conn); three native Middle sender pace ceiling 500 vs 160 Mbps, existing env only. Read back applied config from actual client TCP_INFO; preserve original exact gates. RACK experiment isolates zero-window shortcut, pace experiment tests actual native burst load rather than changing app socket offer. Not a production cap, no added timer/controller, no default. If RACK does not help, do not keep modifying it; use existing upload probe or specific first original/ACK boundary work. Frozen composed source SHA unavailable as direct Git ref; runtime readback required. Independent ZIP replay pending.

```feature-impact
{"kind":"none","ids":[],"reason":"Benchmark interventions using existing product settings and prior scoped evidence."}
```
