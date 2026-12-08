# M0 Windows Normal: definitely-copied FEC parity ACK bound

The outbound optional presentation ACK index was advanced on accepted source records, but not at a trailing FEC parity record. The Linux peer's existing AEAD/replay-unique parity path may acknowledge that exact copied interval before further source traffic. A stale bound therefore discards a lawful ACK/SACK until the next copied source.

Track the last definitely copied record in the existing mixed and parity-only native Windows paths if its kind is parity. Use the original full M1 sequence; a frame outside the accepted copy prefix, including uncertain completion, grants no new bound. This does not make parity a shadow/candidate, allocate another PN, alter a wire frame, change 9%/10% accounting, modify authentication/epoch/Health, or add outer ordering or DATA PTO.

Qualification is isolated Windows x64 MSVC/WinXDP unit testing: simulated driver prefix on original Fixed6 sealed frames and mixed 32-bit wrap, old no-op boundary assertion then restored exact source success. No release artifact, routed throughput promise, or claim about the separate inner TCP stall.

```feature-impact
{"kind":"updated","ids":["outer-opportunistic-repair"],"reason":"Keep the optional Windows Normal Fixed/Auto ACK high-water on original definitely copied parity tails, with distinct legacy-red/current-green exact WinXDP tests; no first-send, shadow, budget, TLS, or delivery-policy change."}
```
