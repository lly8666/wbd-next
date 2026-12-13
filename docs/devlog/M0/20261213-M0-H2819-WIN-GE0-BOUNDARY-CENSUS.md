# H2819 — H2818 scoped acceptance; locate pressure boundary instead of tuning caps

H2818 15 exact, 3 incomplete, 6 NOT_RUN. Pace 500→160 gives 197.15→151.93Mbps, 100→0 RTO, .04150→.000804 retrans/acked, combined CPU/GiB69.71→83.75. All five exact 160M arms zero RTO. Quantum one complete host 299.81→312.03Mbps and 10→1 RTO, not qualified. Three failures business exit, client Stop false and peer receipt missing; unknown cause, preserve. See docs/evidence/M0/20261213-H2818-WIN-GE0-PACE-QUANTUM-RESULT.json.

H2819 six parallel ABBA/BAAB direction crossovers, three Fixed6/P2, three Normal FEC off. Each runner holds mode and frozen products constant, app uncapped, 500M native default, Recovery OFF, forward-only vs reverse-only jitter20, RTT400 GE0. Mode comparisons across hosts descriptive only, not proof of FEC causation. New cold census from existing endpoint logs: socket raw RX drops at Stop, Linux TCP ingress full/service, Windows direct inbox full and owner attempts/copies, XDP RX/TX Stop, FEC diagnostics, actual XSK completion, sampled per-flow TCP timeline, named worker OS TID CPU where available. Preserve missing markers as absent, not zero; locally relative timestamps, no cross-clock one-way inference or individual packet conservation. No full ACK trace (historical trace flag emits every ACK, perturbs load). Failure code summaries no private raw logs. Existing exact gates unchanged. This tests whether forward-only pathology persists without FEC and whether pressure appears at a measured boundary. No product changes; no independent historical ZIP replay.

```feature-impact
{"kind":"none","ids":[],"reason":"Cold evidence collection and existing mode-stratified direction controls only."}
```
