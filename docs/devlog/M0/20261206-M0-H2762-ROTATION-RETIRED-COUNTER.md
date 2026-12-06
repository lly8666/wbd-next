# H2762 — retire stale rotation aggregation reference

H2760 native run47656769043 failed E0609 at Windows rotation counter aggregation. docs/evidence/M0/20261206-H2760-DNS-TCP-ONLY-BUILD-RESULT.json. H2761 governance passed. Delete the obsolete counter reference; retain all other rotation counter and lane logic. No change to wire, FEC, ACK, repair, DNS ownership or other product behavior. Trigger the same focused native Windows build; do not repeat Linux qualification or old splice comparison.

```feature-impact
{"kind":"updated","ids":["dns-split-ipv6"],"reason":"Record H2760 failed native compile and delete stale retired relay counter in rotation aggregation; native qualification pending."}
```
