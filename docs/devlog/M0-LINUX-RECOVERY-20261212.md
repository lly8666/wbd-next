# M0 Linux client Recovery crossover (experiment only)

The existing Middle BBR1 Recovery candidate is shared between Windows and Linux. Linux client already settles its native attempts through the M4 owner callback into the same Conn. No additional transport logic or default change is needed for this qualification.

Six independently hosted native Linux x86 runners consume one exact-source build. Each runs uncapped single-flow TCP300, GE0 upload ABBA/BAAB and GE20 upload/download AB/BA, with only the actual sender Recovery switch changed. Both endpoints use actual L4 COPY and Fixed6/P2. Report observed egress drops, exact application hashes/EOF, receive gaps, endpoint and host CPU, last observed Recovery counters, M4 and owned Stop. GE0 uses fixed 200 ms each direction; GE20 uses 20 ms correlated Pareto-normal jitter and the existing GE parameters. No physical, ARM or release claim. Failed periods remain incomplete.

```feature-impact
{"kind":"none","ids":[],"reason":"Native Linux experiment using the existing off-by-default Middle TCP Recovery implementation; no supported product defaults or wire changes."}
```
