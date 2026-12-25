# H3188: independent bounded Elastic-only reserve (fallback experiment)

Server Normal Linux only, cold opt-in `WBD_H3188_ELASTIC_RESERVE=32|64`. Uses the original queue/class turn, reserves additional slots exclusively for unprocessed UDP/Elastic sources (max 64, unchanged original shared TCP/Local credit). No TCP can occupy or evict these dedicated slots; existing UDP sparse-flow replacement and original dynamic missing-class reserve continue for shared capacity. Effective original shared count excludes only the actual occupied extra Elastic slots; exact total remains original+extra. No new worker/queue timer, no rate/ACK/FEC/security/wire/default change. This cannot increase overall backend capacity; it protects scarce ingress UDP from steady TCP queue pressure using bounded memory, not a claim of solving ACK backlog. Actual latency and TCP/UDP impacts including high-PPS must be paired and accepted only if meaningful. Stop reports actual protected occupancy and offers. Unit verifies original class count, all FIFO and extra capacity.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Add optional explicitly bounded Elastic-only admission reserve; original shared credit and service budget/default unchanged."}
```
