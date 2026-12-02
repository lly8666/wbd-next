# H2703 — repair H2702 fixture workflow assembly

H2702 SOURCE ef829e3927169997c86251f172f58b02a16efd12 run46918701612 failed workflow parsing before jobs; no product test ran. JS replace interpreted regex `$'` in the inserted go test command as suffix expansion and duplicated the workflow. Reconstruct intended workflow from exact H2699 with literal replacement, preserving H2702 only cold cancel product change and H2700 diagnostic removal. Same explicit two Game2 OFF arms per replica; no repeated completed job, no product or policy change. NOT_RUN until new source CI.

```feature-impact
{"kind":"none","ids":[],"reason":"Only repair CI workflow assembly; product code identical to H2702."}
```
