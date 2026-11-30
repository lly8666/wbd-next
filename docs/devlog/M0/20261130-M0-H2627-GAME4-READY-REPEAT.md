# H2627 — counterbalanced Game4 ready turn and 50M loaded check

H2626 run46372410128 exact dual ISA native tests/assembly and governance PASS, business red solely baseline UDP16; independent artifact15355298660 CRC/SHA and raw TUN pcap sets verified, zero capture drops. Candidate 449961/449961 all boundaries; baseline449963→449963→449963→449963→449947 missing IDs46940–46955, queue_full16 vs0 candidate. Both TCP streams exact bytes/hash/EOF, Direct UDP exact, Stop/route cleanup. Candidate RAW reject331 vs796, raw backpressure201 vs524, but echo p99 10.9923 vs10.6696ms and Windows CPU61.296875 vs56.734375s; delayed copy expiry increased, not a broad performance acceptance. H2625 14947-drop magnitude did not recur. See docs/evidence/M0/20261130-H2626-GAME4-READY-SERVICE-RESULT.json.

Reuse frozen 38ae992 baseline and 00bd8fc candidate Linux native x86 and exact 6c2aff0 Windows. Reverse A/B in each VM, two workload jobs: existing 180s 20M UDP + 1M TCP each path static A/B, then candidate 30s lane rotation; second 180s 50M tunnel TCP + 20M tunnel UDP echo plus 1M Direct TCP/5M Direct UDP, static A/B. Both use same fixture capture, origin socket buffer and Game TX sample. This is mixed higher-load diagnostic, not historical Linux pure TCP or a controlled cross-platform comparison. Record actual TCP target delivery, UDP exact sequences, echo P99, RAW, copy expiry and Stop; no gate weakening, no extra product code, no queue enlargement. Candidate retained provisionally, reject if worse actual first delivery. Fixed/Auto M4 and Game2 residual investigation and Linux/Windows matched TCP reference remain open. No main merge.

```feature-impact
{"kind":"none","ids":[],"reason":"Counterbalanced frozen-product validation and evidence only, no production code changes."}
```
