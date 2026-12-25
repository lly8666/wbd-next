# H3154 Linux Normal server two-core trial

Base e91ab9dd on experiment/m0-win-android-integration-h3085. Existing glibc 2.31 build and dependencies. No defaults changed. Off means neither experiment. Both require two CPUs in the original server mask. One helper, one exclusive outstanding job. Use different processes for comparison, no simultaneous A+B.

* WBD_H3154=A overlaps ready TCP origin I/O and TCP output generation with the carrier owner during substantial batches. Only already-ready socket service crosses CPUs, no duplicated state. No ACK consumption or timer work by the helper. The owner returns before processing the actual M4 receipts. This is a bounded overlap prototype, not full TCP sharding.
* WBD_H3154=B uses one Fixed6 RS worker for the last 16 rows of a full 16:20 block after four immediate rows. A second occupied job uses the existing inline path. No waiting for a worker in the source path. Slot, block and revision validate returns. Keep original two-flight pressure, deadlines, send order within block, admission and Stop.
* Verify default, A and B under the same CPU mask with real single and dual TCP downloads. Keep the 400 ms GE20 Fixed6 scenario distinct. Read actual helper placement, jobs, TCP bytes/hash, CPU/GiB, and UDP service. No change to Windows, Android or physical qualification. Native Actions pending.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp","fec-fixed"],"reason":"Isolated Linux CPU overlap experiments for server socket readiness and Fixed6 repair tails, default off."}
```
