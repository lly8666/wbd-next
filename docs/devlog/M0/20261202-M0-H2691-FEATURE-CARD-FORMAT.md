# H2691 feature inventory format repair

Exact H2691 checkpoint 457e25e6 failed feature inventory run46833723838 because game-fixed-fec.json was pretty-printed to 17522 bytes, above existing 16KiB limit. Restore compact serialization (16224 bytes), identical parsed values; no verification removed, no rule change, no product or fixture edit. H2691 product SOURCE b0c36bad11de9a2442fdee5f9ba73fec55eab5ec run46833630001 stays in flight; no redispatch. H2690 prior tested-source receipt remains authoritative until new results.

```feature-impact
{"kind":"updated","ids":["game-fixed-fec"],"reason":"Formatting only; retain identical card content within existing size bound."}
```
