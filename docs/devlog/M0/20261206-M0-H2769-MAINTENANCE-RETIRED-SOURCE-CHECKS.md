# H2769 — retire obsolete maintenance source assertions

H2768 source feature-catalog governance 47661237160 PASS. Full governance-maintenance 47661237233 job146119021806 failed 2 assertions/2 errors among 833 tests: H1972 requires removed signed post-ingress business relay; B3 requires deleted H1713 probe; H1749/H1906 require retired kernel relay diagnostic markers. Align these four source checks with actual retirement, retain H1972 parser negative cases, product IPv6 handling, remaining probe readers, historical fixture and platform half-close/parser assertions. No product source, no rebuild; original failures retained. H2767 frozen Game4 run47661004793 and H2768 native run47661237145 remain exact and independent.

```feature-impact
{"kind":"none","ids":[],"reason":"Retirement maintenance source checks only; no product or qualification change."}
```
