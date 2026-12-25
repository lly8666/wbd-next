# H3172 isolated historical recovery profile result

Exact candidate source `469c650b161eba92a636edf23d1b4827718940e8` native build 51741679839 x86_64/AArch64. Four same-runner native Actions 51742811601, 51742811591, 51742825160, 51742825170. Each 2 TCP flows×80Mbps and 8×20Mbps, plus 8 unrestricted, GE20 from business handshake, 2Mbps 192B UDP, Fixed6, current vs exact historic H2931 parameter branch both endpoints. Active flag verified in actual Middle recovery probes on each peer. All 24 business legs exact, actual UDP offered, zero UDP application socket drops. Artifact SHA256 and ZIP CRC audited. Per-flow cumulative counters aggregate latest probe only; time boundaries use recorded paired monotonic/wall clock sample, one-second probe resolution.

Historic vs current, four same-runner pairs per workload (median individual pair changes):
- 2-flow160: extra DATA -40.18%, all retrans bytes -21.97%, client pure ACK +1.05%, TCP -1.21%, UDP +0.019 point. All eight zero local refusal.
- 8-flow160: extra DATA -37.93%, all retrans bytes -0.72%, client pure ACK +1.02%, actual admission TCP refusal +14.58%, TCP throughput +0.85%, UDP +0.170 point, server CPU/GiB -0.40%.
- 8-flow unrestricted: extra DATA -20.46%, all retrans bytes +10.15%, client pure ACK +0.044%, actual TCP refusal +2.46%, TCP throughput +1.09% (range -2.90% to +5.53%), UDP +0.435 point, server CPU/GiB -0.58%.

All 16 eight-flow legs still reached 1016. Slow EPYC7763 capped eight-flow main TX ~84–89% and other runners ~52–55%; capacity rows retained, not pooled as equivalent machine performance. Historical extra repair generated less in 7/8 eight-flow pairs, but no material consistent pure ACK or congestion reduction. Clock-aligned early samples show sparse extra active before or during some startup queue events (at t=3 up to2646 bytes), not enough magnitude to explain >100k extra ACK over business. Current policy retains historical H2953 user-selected weak-link continuity benefit. Do not promote H2931 comparator or alter ordinary RTO backoff. No default change.

Raw counts, per-run CPU, admission/UDP, extra and total retransmission, ACK cause and SACK-compression counters and time samples are in the JSON receipt.
