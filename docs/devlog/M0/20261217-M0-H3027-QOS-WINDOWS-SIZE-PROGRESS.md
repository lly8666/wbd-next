# H3027 Check Windows W1Q large-flow progress on the same runner

Fixture only. Use the same exact H3020 c4f7990c429b475e98ee18b0cc2570fdafa8ff4b source and independently verified Windows and Linux native artifacts. One hosted Windows/WSL2 runner, Normal IPv6 and unchanged high client priority; original W1Q Connect and Stop for each arm in same-runner flow-fair, then small-strict order. Recreate only the test-owned route/lease outputs after the first exact Stop. This Windows uplink product size-ordering check does not assume its sender/driver CPU load equals Linux’s downlink or either rank fixture.

During each 60-second pressure arm offer three distinguishable inner IPv4 business flows: target 44kpps 128 B UDP payload, 12kpps 1152 B UDP, and 160 Mb/s TCP. Keep actual accepted and received per second, exact payload/source-sequence validation, TCP SHA/EOF and censored max receive gap, Stop/WAL, XDP credit/readback and genuine single ready-worker pre-seal reorder counts. Compare qualified actual UDP offers and origin drop counts, not just declared rates; range overlap, successful gaps and absence of a generic starvation guarantee stay separate. Do not declare every turn saturated from a terminal reorder count. Archive only curated measurements and bounded sanitized logs, no secrets or native installer/fixture binaries. Remains an experiment, no product changes, feature promotion, merge or deployment.

```feature-impact
{"kind":"updated","ids":["linux-client-qos"],"reason":"H3027 Check Windows W1Q large-flow progress on the same runner"}
```
