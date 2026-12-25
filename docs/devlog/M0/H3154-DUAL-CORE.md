# H3154 Linux Normal server two-core trial

Base e91ab9dd on experiment/m0-win-android-integration-h3085. Existing glibc 2.31 build and dependencies. No defaults changed. Off means neither experiment. Both require two CPUs in the original server mask. One helper, one exclusive outstanding job. Use different processes for comparison, no simultaneous A+B.

* WBD_H3154=A overlaps ready TCP origin I/O and TCP output generation with the carrier owner during substantial batches. Only already-ready socket service crosses CPUs, no duplicated state. No ACK consumption or timer work by the helper. The owner returns before processing the actual M4 receipts. This is a bounded overlap prototype, not full TCP sharding.
* WBD_H3154=B uses one Fixed6 RS worker for the last 16 rows of a full 16:20 block after four immediate rows. A second occupied job uses the existing inline path. No waiting for a worker in the source path. Slot, block and revision validate returns. Keep original two-flight pressure, deadlines, send order within block, admission and Stop.
* Verify default, A and B under the same CPU mask with real single and dual TCP downloads. Keep the 400 ms GE20 Fixed6 scenario distinct. Read actual helper placement, jobs, TCP bytes/hash, CPU/GiB, and UDP service. No change to Windows, Android or physical qualification. Native Actions pending.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp","fec-fixed"],"reason":"Isolated Linux CPU overlap experiments for server socket readiness and Fixed6 repair tails, default off."}
```

## Frozen comparison harness

Reuse native run 51705219740, product 3c2e2ad875c7d6b55084a59bba74075940fc98d0. Server and client receive disjoint CPU masks, two logical CPUs for server, remaining guest CPUs for client. The actual transport server TX remains pinned to one CPU in the baseline and both candidates. Verify a separate allowed helper CPU and nonzero work. The kernel, apps and IRQs are not isolated. Measure process CPU per delivered GiB, helper CPU, host busy, short UDP delivery, profile and real TCP integrity. Shared setup, new processes and connections each leg.

Fixed6, down, one or two TCP flows concurrently plus 2 Mbps UDP in one tunnel. One case per Action. Healthy 24s without per-flow pace ceiling, GE20 36s at existing default pace, router impairment from before first TCP SYN (200ms each direction plus correlated 20ms jitter and 20% GE). No order comparison across hosts. x86_64 sequence base-A-B and ARM64 B-A-base. This is a screening experiment only.

First x86 harness (4e166f89, 51705610276, 51705610169, 51705610320, 51705610093) rejected temporary fixture key permissions before any business. Fixed fixture creation mask 0077. No product change.

ARM64 build passed on the same source and glibc 2.31. Start reverse B-A-base on native ARM.

## A1 activation finding

Native x86 51705693261/51705693072/51705693091/51705693087 and ARM 51705904608/51705904974/51705904426/51705904407 all ended red. Logs show both healthy single streams had zero helper output despite real wakes, so they failed the activation assertion. Every artifact upload also failed due to the fixture umask applying to root-owned output. Trial lines are diagnostic only. B produced rows but no large healthy win.

A2 gives the same exclusive TCP owner a prefix of already authenticated TCP inputs before sealing. Use only remaining slots of the 32-input turn, max 16, after staging at least 8 outputs. Never wake an empty helper. Preserve first other packet at the existing FIFO head. Process readiness after these inputs, still no timer, M4 receipt or sealing in the worker. All other paths stay inline. Restore runner ownership only on the evidence directory at exit.

A2 native build 51706448676 on ae1d25e659f9785c4a2ccbb77937e85f19b0db2d. Both targets passed 17 focused tests. Repeat the eight cases on the frozen A2 binaries with B unchanged.
