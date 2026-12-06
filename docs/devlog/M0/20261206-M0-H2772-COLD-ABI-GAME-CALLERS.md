# H2772 — remove actual remaining Game/embedded CN cold callers

H2770 native run47663474101 failed Go compilation after exact overlay assembly, see docs/evidence/M0/20261206-H2770-COLD-ABI-BUILD-RESULT.json. Remove only deleted FakeJournalPath/PolicyFlags reads from Game2/4 cold entry and actual embedded CN domain test. Retain DNS-only all/off check, exact receipt cn_domain_fakeip=false and current DNS/Direct data behavior. Sync both actual overlay blobs; explicitly run existing Rust repr(C) cold layout test (Go already tests matching layout). No product queue, outer wire, TLS1.3, HOL or FEC change. H2771's previous frozen source dependency fails; update it to this next exact successful build, no old-product substitution. No Linux rebuild.

```feature-impact
{"kind":"updated","ids":["dns-split-ipv6"],"reason":"Record H2770 failed Go compile; remove concrete stale cold ABI callers, explicitly qualify layout, new native result pending."}
```
