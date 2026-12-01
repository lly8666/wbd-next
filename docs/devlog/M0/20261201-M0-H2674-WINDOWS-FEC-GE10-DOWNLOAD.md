# H2674 — Windows Fixed Maximum download under correlated GE10

User requested missing Windows FEC download under simulated Internet 10% loss and high jitter. H2673 six Windows and three ARM jobs already in actual business step when refreshed; leave untouched. This separate matrix uses two independent Windows hosted runners, same-runner CBBC and BCCB, one download flow, 180s per leg, existing 500M cap and outer MTU1460. Fixed Maximum (existing fixed6 path), not Auto or Game. Both arms exact H2672/H2668 native Win and x86 Linux artifacts already qualified, via H2673 frozen reuse, no rebuild. H2673 comparison source and test scripts preserved.

Apply identical H2664 ARM internet damage law to both guest netem directions (eth0 and ifbwlm0): one-way base200ms, jitter50ms, delay correlation50%, distribution paretonormal; loss gemodel p3.09375000%, r25%, bad loss90%, good loss0.1%, stationary nominal10%, mean bad-state run four packets; queue limit262144 (fixture, not product). Record actual configured readback text/JSON and per-direction observed drop rates. This is a reproducible parameterized simulated Internet path, not a captured real Internet trace or guaranteed same random draw. Preserve same existing exact app/peer hashes, bytes, EOF, owner Stop, CPU SKU, actual outer down/up rate and unit CPU, FEC recovered/first delivery, Middle sender retrans/timeout/model, per-endpoint ingress offered/full. Compare within runner; not cross-CPU raw speed. Add internet profile selector only to test fixture and workflow; previous IID and platform-GE paths unchanged. Existing WSL import lifecycle unchanged; old blocked job separate.

No product source, outer TCP-like/TLS-like, cold TLS1.3, FEC contract or HOL changes. No main merge.

```feature-impact
{"kind":"none","ids":[],"reason":"Additional frozen Windows FEC download test fixture GE10 and evidence only; no product source changes."}
```
