# M0 2026-12-12: inner Recovery head timeout (experiment only)

Scope: opt-in middle BBR1, parity/native. Neither user-facing defaults nor the outer link change.

- 9ff652d, run 48928889689: 210 Conn tests passed. The First-only candidate gained 1.6s in one controlled later-SACK case.
- e84e5f2, runs 48929569985/992/994/986/998 and 48929570006: 6 valid uncapped DOWN pairs (R6 attempt 1 rejected BIND on both arms before traffic). The candidate never fired despite 31 retained RTO COPY records. No promotion.
- 2962115, run 48936635429: 211 passed. HeadLoss(3/5) already in Recovery, 9261B SACKed, 12B spare after the first RTO, F-RTO Off. Covering ACK loss is not a receive stall.
- New candidate WBD_M0_MIDDLE_RECOVERY_PROBE=1: time out only the same SACK-backed head once after a matching owner attempt. Preserve backoff and original absolute fallback. Count owner attempts, not physical receipts. Compare packet-count and time-window holds before paired measurement. No physical qualification.

```feature-impact
{"kind":"none","ids":[],"reason":"Branch-only off-by-default transport timing experiment and deterministic test coverage. No supported interface, release behavior, mode or feature status is changed."}
```
