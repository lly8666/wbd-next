# H2635 — requested maximum FEC / Auto clean download saturation

User authorizes M0 write and asks to continue upload repair plus fresh maximum FEC and Auto download single TCP saturation. Recovered H2634 606365eb4e1132cc0088d05f36bbc18e85bb2034 already pushed; run 46389627624 native x86/ARM and Windows builds PASS, actual upload/Normal download A/B still in flight. Keep that run intact, do not stack an unmeasured upload intervention. H2633 Normal upload 459→646.78M but Linux ingress full104262→133688, Game uploads unqualified; H2634 exact platform-only ready refresh and Game4 OFF physical credit candidate remains OPEN.

New fixture-only run: four independent Windows hosted VM jobs Fixed Maximum, Auto (existing automatic policy), Game2 Maximum, Game4 Maximum. Each one 120s unpaced single TCP download, no upload or rotation, MTU1460, 200ms each direction, zero injected loss/jitter and existing clean actual netem drop gate. Reuse H2634 exact native build run46389627624 x86 artifact15363810029 and Windows artifact15362647888; manifest and actual binary hashes verified by existing fixture. Preserve existing target-port ACK probe, actual hash/EOF/Stop, CPU, M4/RAW, XDP, FEC/ingress, window/retrans/DSACK/RTO, physical driver and route receipts. Separate VM results are descriptive, not controlled cross-mode rank. No product code, TCP algorithm, FEC, wire, cold TLS, queues or defaults changed. Do not claim upload fixed before H2634 actual evidence. No main merge.

```feature-impact
{"kind":"none","ids":[],"reason":"User-requested exact frozen H2634 download fixture only."}
```
