# H3112 Native first-send batch lifetime

```feature-impact
{"kind":"updated","ids":["fec-fixed"],"reason":"Use one synchronous M1 enqueue/loan queue-age sample for already reserved first sends on Windows and shared Linux/Android client/server; preserve independent deadlines and cryptographic identities."}
```

The observed Windows TX owner stopped after its mixed source/parity batch
expected 11 frozen records and obtained 10. The paired server service reached
its own health timeout and cleaned up the one session. The original field
logs do not record M1 expiry counts; this patch does not assert they establish
the exact trigger. A monotonic-clock regression does reproduce 11 → 10 with
the prior per-record/admission and drain sampling pattern.

Capture one M1 first-send clock in the existing reserved, bounded and
synchronous transmit turn. Apply it to fresh DATA, parity and applicable
in-turn controls until the immutable loan. The existing 50 ms expiry
still applies to work from earlier turns; FEC, health, admission, pacing,
peer replay and real driver completion retain their existing clocks and
semantics. No transfer of PN/SEQ or wire bytes between records, no resealing,
no change to the handshake, record cipher, authentication, FEC math, or DNS.
An unexpected batch invariant failure still uses the original Stop. Game uses
its separate existing Ready/driver owner and is regression-checked, not changed.

Qualification: native Windows mixed FEC controlled-pause regression, the
cross-platform M1 queue regression including stale expiry and next turn,
packaged Windows/WSL Fixed6, Linux dual native x64/ARM64 application traffic
and systemd lifecycle, and an isolated Android emulator with real owned peer
traffic. Physical Android, AX200, real public long-running load and on-device
rollout require distinct evidence.
